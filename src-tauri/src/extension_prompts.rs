//! Keeps Chromium's extension permission prompt at the top center of the page.
//!
//! WebView2 has no event for this prompt. Chromium draws it in its own window, anchored to
//! the webview that asked. An extension popup is parked off screen as soon as the prompt
//! takes focus, and Chromium then moves the prompt to the corner of the primary monitor.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Manager};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW, GA_ROOTOWNER, GWL_EXSTYLE, GWL_STYLE,
    GetAncestor, GetClassNameW, GetClientRect, GetWindowLongPtrW, GetWindowRect, IsIconic,
    IsWindowVisible, OBJID_WINDOW, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    SetWindowPos, WINEVENT_OUTOFCONTEXT, WS_EX_DLGMODALFRAME, WS_POPUP, WS_SYSMENU,
};

use crate::tabs;

/// Space between the top of the page and the prompt, in CSS pixels.
const TOP_GAP: f64 = 8.0;

static APP: OnceLock<AppHandle> = OnceLock::new();
static QUEUED: AtomicBool = AtomicBool::new(false);
/// Held while prompts are placed, so an older position cannot land after a newer one. Never
/// taken on the main thread, which placing waits for.
static PLACING: Mutex<()> = Mutex::new(());

fn watched() -> &'static Mutex<HashSet<u32>> {
    static WATCHED: OnceLock<Mutex<HashSet<u32>>> = OnceLock::new();
    WATCHED.get_or_init(Default::default)
}

fn prompts() -> &'static Mutex<HashSet<isize>> {
    static PROMPTS: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();
    PROMPTS.get_or_init(Default::default)
}

/// Follows prompts from the browser process behind `core`. Containers and a restarted
/// browser have their own process, and each is hooked once. Main thread only: the events
/// arrive on the message loop of the thread that asked for them.
pub fn watch(app: &AppHandle, core: &ICoreWebView2) {
    let mut process = 0u32;
    if unsafe { core.BrowserProcessId(&mut process) }.is_err() || process == 0 {
        return;
    }
    let _ = APP.set(app.clone());
    let Ok(mut watched) = watched().lock() else {
        return;
    };
    if !watched.insert(process) {
        return;
    }
    for event in [EVENT_OBJECT_SHOW, EVENT_OBJECT_LOCATIONCHANGE] {
        let hook = unsafe {
            SetWinEventHook(
                event,
                event,
                None,
                Some(window_event),
                process,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if hook.is_invalid() {
            eprintln!("extension prompts: could not watch browser process {process}");
        }
    }
}

unsafe extern "system" fn window_event(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    if object != OBJID_WINDOW.0 || child != 0 || !is_prompt(hwnd) {
        return;
    }
    if let Ok(mut prompts) = prompts().lock() {
        prompts.insert(hwnd.0 as isize);
    }
    follow();
}

/// The extension prompt is a Chromium window with a modal dialog frame. Menus, select lists,
/// date pickers and tooltips have the same class without that frame.
fn is_prompt(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let (style, extended) = unsafe {
        (
            GetWindowLongPtrW(hwnd, GWL_STYLE) as u32,
            GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32,
        )
    };
    if !has_prompt_frame(style, extended) || !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return false;
    }
    let mut class = [0u16; 32];
    let length = unsafe { GetClassNameW(hwnd, &mut class) }.max(0) as usize;
    String::from_utf16_lossy(&class[..length]) == "Chrome_WidgetWin_1"
        && unsafe { GetAncestor(hwnd, GA_ROOTOWNER) } != hwnd
}

fn has_prompt_frame(style: u32, extended: u32) -> bool {
    let wanted = WS_POPUP.0 | WS_SYSMENU.0;
    style & wanted == wanted && extended & WS_EX_DLGMODALFRAME.0 != 0
}

/// Puts every open prompt back over its browser window. Call it when a window moves or
/// changes size: a prompt whose popup is parked does not follow the window by itself.
pub fn follow() {
    let Some(app) = APP.get() else {
        return;
    };
    if prompts().lock().map_or(true, |prompts| prompts.is_empty())
        || QUEUED.swap(true, Ordering::AcqRel)
    {
        return;
    }
    // The page area needs the tab list, which the main thread may be holding right now.
    tauri::async_runtime::spawn_blocking(move || {
        let _placing = PLACING.lock().unwrap_or_else(|error| error.into_inner());
        QUEUED.store(false, Ordering::Release);
        let open: Vec<isize> = match prompts().lock() {
            Ok(mut prompts) => {
                prompts.retain(|prompt| is_prompt(HWND(*prompt as *mut _)));
                prompts.iter().copied().collect()
            }
            Err(_) => return,
        };
        for prompt in open {
            place(app, HWND(prompt as *mut _));
        }
    });
}

fn place(app: &AppHandle, prompt: HWND) {
    let root = unsafe { GetAncestor(prompt, GA_ROOTOWNER) };
    if root.0.is_null() || root == prompt || unsafe { IsIconic(root) }.as_bool() {
        return;
    }
    let Some(area) = page_on_screen(app, root) else {
        return;
    };
    let mut frame = RECT::default();
    if unsafe { GetWindowRect(prompt, &mut frame) }.is_err() {
        return;
    }
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let nearest = unsafe { MonitorFromWindow(root, MONITOR_DEFAULTTONEAREST) };
    if !unsafe { GetMonitorInfoW(nearest, &mut monitor) }.as_bool() {
        return;
    }
    let dpi = unsafe { GetDpiForWindow(root) }.max(96);
    let gap = (TOP_GAP * f64::from(dpi) / 96.0).round() as i32;
    let (x, y) = top_center(area, frame, monitor.rcWork, gap);
    if (x, y) == (frame.left, frame.top) {
        return;
    }
    let _ = unsafe {
        SetWindowPos(
            prompt,
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        )
    };
}

/// The page area of a browser window, or the whole client area of any other window, in
/// physical screen pixels.
fn page_on_screen(app: &AppHandle, root: HWND) -> Option<RECT> {
    let mut origin = POINT::default();
    if !unsafe { ClientToScreen(root, &mut origin) }.as_bool() {
        return None;
    }
    let browser = app.windows().into_iter().find_map(|(label, window)| {
        (tabs::is_browser_label(&label) && window.hwnd().is_ok_and(|hwnd| hwnd.0 == root.0))
            .then_some(label)
    });
    if let Some(label) = browser {
        let (position, size) = tabs::page_area(app, &label);
        let left = origin.x + position.x;
        let top = origin.y + position.y;
        return Some(RECT {
            left,
            top,
            right: left + size.width as i32,
            bottom: top + size.height as i32,
        });
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(root, &mut client) }.ok()?;
    Some(RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + client.right,
        bottom: origin.y + client.bottom,
    })
}

/// Centers `frame` across `page`, just under its top edge, without leaving `screen`.
fn top_center(page: RECT, frame: RECT, screen: RECT, gap: i32) -> (i32, i32) {
    let width = frame.right - frame.left;
    let height = frame.bottom - frame.top;
    let x = page.left + (page.right - page.left - width) / 2;
    let y = page.top + gap;
    (
        x.min(screen.right - width).max(screen.left),
        y.min(screen.bottom - height).max(screen.top),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, width: i32, height: i32) -> RECT {
        RECT { left, top, right: left + width, bottom: top + height }
    }

    #[test]
    fn a_prompt_in_the_corner_moves_to_the_top_center_of_its_page() {
        let page = rect(2020, 220, 1000, 700);
        let screen = rect(1920, 0, 1920, 1040);
        assert_eq!(top_center(page, rect(0, 0, 600, 300), screen, 8), (2220, 228));
    }

    #[test]
    fn a_prompt_stays_on_the_screen_of_its_window() {
        let screen = rect(-1920, 0, 1920, 1040);
        let frame = rect(0, 0, 600, 300);
        assert_eq!(top_center(rect(-2300, 100, 700, 700), frame, screen, 8), (-1920, 108));
        assert_eq!(top_center(rect(-400, 900, 700, 700), frame, screen, 8), (-600, 740));
    }

    #[test]
    fn only_a_dialog_frame_is_a_prompt() {
        // Styles read from WebView2 159: extension prompt, select list, context menu, site prompt.
        assert!(has_prompt_frame(0x9608_0080, 0x0020_0101));
        assert!(!has_prompt_frame(0x9600_0000, 0x0820_0000));
        assert!(!has_prompt_frame(0x9600_0000, 0x0820_0088));
        assert!(!has_prompt_frame(0x9600_0000, 0x0020_0080));
    }
}
