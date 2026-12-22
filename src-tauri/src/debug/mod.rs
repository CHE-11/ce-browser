#[cfg(debug_assertions)]
mod passage;
#[cfg(debug_assertions)]
pub(crate) mod performance;
#[cfg(debug_assertions)]
mod protocol;
#[cfg(debug_assertions)]
pub mod stderr;
#[cfg(debug_assertions)]
mod webviews;

#[cfg(debug_assertions)]
use std::collections::VecDeque;

#[cfg(debug_assertions)]
use serde::{Deserialize, Serialize};
#[cfg(debug_assertions)]
use std::sync::{LazyLock, OnceLock};
use std::sync::{Mutex, MutexGuard};
#[cfg(debug_assertions)]
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::webview::{Color, NewWindowResponse};
use tauri::window::WindowBuilder;
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl};
use url::Url;
use windows::Win32::Foundation::{CloseHandle, HWND, POINT};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, GetWindowTextW, GetWindowThreadProcessId, WindowFromPoint,
};
use windows::core::PWSTR;

use crate::{devtools, hang_guard, paths, tabs, webview2};
static HELD_POPUPS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn held_popups() -> MutexGuard<'static, Vec<String>> {
    HELD_POPUPS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Focus moving to a DevTools window does not dismiss a so the popup can be inspected.
pub fn keeps_popups_open(app: &AppHandle, hwnd: isize) -> bool {
    is_devtools_window(app, hwnd)
}

/// A WebView2 DevTools window, or an `inspect-<label>` window this app built for one.
fn is_devtools_window(app: &AppHandle, hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    is_webview_devtools(hwnd)
        || app.windows().iter().any(|(label, window)| {
            label.starts_with("inspect-") && window.hwnd().is_ok_and(|own| own.0 as isize == hwnd)
        })
}

pub fn hold_popups(window: &str) {
    let mut held = held_popups();
    if !held.iter().any(|item| item == window) {
        held.push(window.to_string());
    }
}

/// A mouse button went down at screen px. Returns the browser windows whose held popups that
/// click dismisses: every one, unless it landed in a DevTools window.
pub fn release_held_popups(app: &AppHandle, x: i32, y: i32) -> Vec<String> {
    if held_popups().is_empty() {
        return Vec::new();
    }
    if is_devtools_window(app, root_at(x, y)) {
        return Vec::new();
    }
    std::mem::take(&mut *held_popups())
}

fn root_at(x: i32, y: i32) -> isize {
    let hwnd = unsafe { WindowFromPoint(POINT { x, y }) };
    if hwnd.0.is_null() {
        return 0;
    }
    unsafe { GetAncestor(hwnd, GA_ROOT) }.0 as isize
}

/// A top-level window titled `DevTools…` that belongs to a WebView2 browser process.
fn is_webview_devtools(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    let hwnd = HWND(hwnd as *mut std::ffi::c_void);
    let mut title = [0u16; 16];
    let length = unsafe { GetWindowTextW(hwnd, &mut title) }.max(0) as usize;
    if !String::from_utf16_lossy(&title[..length]).starts_with("DevTools") {
        return false;
    }
    let mut process_id = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process_id)) };
    if process_id == 0 {
        return false;
    }
    let Ok(process) =
        (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) })
    else {
        return false;
    };
    let mut path = [0u16; 1024];
    let mut size = path.len() as u32;
    let named = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut size,
        )
    }
    .is_ok();
    let _ = unsafe { CloseHandle(process) };
    named
        && String::from_utf16_lossy(&path[..size as usize])
            .to_ascii_lowercase()
            .ends_with("msedgewebview2.exe")
}
/// DevTools for webview `label`: the docked inspector for a tab, a DevTools window otherwise.
pub fn open_devtools_for(app: &AppHandle, label: &str) -> Result<(), String> {
    if let Some(id) = label.strip_prefix("tab-").and_then(|id| id.parse().ok()) {
        tabs::open_devtools(app, id);
        return Ok(());
    }
    let webview = app
        .get_webview(label)
        .ok_or_else(|| format!("No webview is labelled {label}."))?;
    let url = webview.url().map(|url| url.to_string()).unwrap_or_default();
    // OpenDevToolsWindow returns success and opens nothing for a chrome-extension document.
    // Those pages, and the popout that hosts one, use the same inspector the tab dock loads.
    if url.starts_with("chrome-extension:")
        || label.starts_with("script-")
        || label.starts_with("extpopup-")
    {
        return open_extension_devtools(app, label);
    }
    webview.open_devtools();
    Ok(())
}

/// A top-level inspector for a page `OpenDevToolsWindow` will not show.
fn open_extension_devtools(app: &AppHandle, label: &str) -> Result<(), String> {
    if hang_guard::on_main_thread() {
        return Err("DevTools is opened off the main thread.".into());
    }
    if let Some(window) = app.get_window(label) {
        let _ = window.unminimize();
        let _ = window.show();
    }
    let webview = app
        .get_webview(label)
        .ok_or_else(|| format!("No webview is labelled {label}."))?;
    let url = devtools::inspector_for(&webview, &paths::profile_dir(app))?;
    let inspect = format!("inspect-{label}");
    let parsed = Url::parse(&url).map_err(|error| error.to_string())?;
    if let Some(existing) = app.get_webview(&inspect) {
        existing
            .navigate(parsed)
            .map_err(|error| error.to_string())?;
        if let Some(window) = app.get_window(&inspect) {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
        return Ok(());
    }
    let mut host = WindowBuilder::new(app, &inspect)
        .title(format!("DevTools — {label}"))
        .inner_size(1100.0, 740.0)
        .min_inner_size(480.0, 320.0)
        .decorations(true)
        .resizable(true)
        .focused(true);
    if let Some(window) = app.get_window(label)
        && let (Ok(origin), Ok(size), Ok(scale)) = (
            window.outer_position(),
            window.outer_size(),
            window.scale_factor(),
        )
        && scale > f64::EPSILON
        && origin.x > -10_000
        && origin.y > -10_000
    {
        host = host.position(
            origin.x as f64 / scale + size.width as f64 / scale + 12.0,
            origin.y as f64 / scale,
        );
    }
    let window = host.build().map_err(|error| error.to_string())?;
    let builder = tabs::base_builder(app, &inspect, WebviewUrl::External(parsed))
        .initialization_script(devtools::PREFER_ELEMENTS_SCRIPT)
        .auto_resize()
        .disable_drag_drop_handler()
        .background_color(Color(24, 24, 27, 255))
        .devtools(true)
        .on_new_window(|_url, _features| NewWindowResponse::Deny);
    let size = window.inner_size().map_err(|error| error.to_string())?;
    let view = match window.add_child(builder, PhysicalPosition::new(0, 0), size) {
        Ok(view) => view,
        Err(error) => {
            let _ = window.close();
            return Err(error.to_string());
        }
    };
    webview2::attach_devtools_hooks(app, &view);
    let _ = window.show();
    let _ = window.set_focus();
    Ok(())
}

#[cfg(debug_assertions)]
include!("diagnostics.rs");
