//! A guest window is a separate process with a blank, private session.
//!
//! It does not read or write the user's profile. Pages run InPrivate, extensions stay
//! unloaded, and the temporary folder is removed when the process exits. The next guest
//! start removes anything a crash left behind.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::settings::BrowserSettings;

pub const ID: &str = "guest";

static REQUESTED: AtomicBool = AtomicBool::new(false);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static ROOT: OnceLock<PathBuf> = OnceLock::new();

pub fn request() {
    REQUESTED.store(true, Ordering::Relaxed);
}

pub fn requested() -> bool {
    REQUESTED.load(Ordering::Relaxed)
}

pub fn activate() {
    ACTIVE.store(true, Ordering::Relaxed);
}

pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

pub fn launch() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    Command::new(exe)
        .arg("--guest")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("Could not open a guest window: {error}"))?;
    Ok(())
}

/// Creates this process's private folders and drops folders left by a guest that already exited.
pub fn prepare() -> Result<(), String> {
    let base = base_dir();
    fs::create_dir_all(&base).map_err(|error| error.to_string())?;
    let mine = base.join(std::process::id().to_string());
    if let Ok(entries) = fs::read_dir(&base) {
        for entry in entries.flatten() {
            if entry.path() != mine {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
    fs::create_dir_all(mine.join("data")).map_err(|error| error.to_string())?;
    fs::create_dir_all(mine.join("webview")).map_err(|error| error.to_string())?;
    let _ = ROOT.set(mine);
    Ok(())
}

/// Best-effort removal after the window is gone. A locked file is removed on the next guest start.
pub fn cleanup() {
    let Some(root) = ROOT.get() else {
        return;
    };
    if under_guest_root(root) {
        let _ = fs::remove_dir_all(root);
    }
}

pub fn data_dir() -> PathBuf {
    root().join("data")
}

pub fn webview_dir() -> PathBuf {
    root().join("webview")
}

pub fn window_png() -> Vec<u8> {
    crate::profile_icons::encode_png(&crate::profile_icons::guest())
        .unwrap_or_else(|_| crate::profile_icons::default_png().to_vec())
}

/// The taskbar reads its button icon from a file, so the agent is written into the guest folder.
pub fn icon_file() -> Option<PathBuf> {
    static ICON: OnceLock<Option<PathBuf>> = OnceLock::new();
    ICON.get_or_init(|| {
        let ico = crate::profile_icons::encode_ico(&crate::profile_icons::guest()).ok()?;
        let path = root().join("window-icon.ico");
        fs::write(&path, ico).ok()?;
        Some(path)
    })
    .clone()
}

/// Applied both on startup and after any in-memory settings change.
pub fn lock(settings: &mut BrowserSettings) {
    settings.pinned_tabs.clear();
    settings.show_bookmarks_bar = false;
    if !benchmark() {
        settings.peek_on_shift_click = false;
        settings.workspaces_enabled = false;
        settings.show_tools_toolbar = false;
        settings.host_bookmarks_bar.clear();
        settings.host_downloads.clear();
    }
    settings.strip_tracking = true;
    settings.fingerprint_shield = true;
    settings.https_only = true;
    settings.index_page_text = false;
    settings.form_autofill = false;
    settings.adblock.enabled = true;
    settings.sync_folder.clear();
    settings.sync_revision = 0;
    settings.sync_bookmarks_revision = 0;
    settings.sync_extensions_revision = 0;
    settings.sync_settings_revision = 0;
    settings.sync_history_revision = 0;
    settings.shopping_saved_prompt = false;
}

/// First settings for a guest window, before the user has changed anything.
pub fn initial(settings: &mut BrowserSettings) {
    lock(settings);
    settings.search_engine = "duckduckgo".into();
    settings.startup = "home".into();
    settings.home_page = crate::paths::NEW_TAB.into();
    settings.https_exceptions.clear();
    settings.adblock.allowed_sites.clear();
}

fn root() -> PathBuf {
    ROOT.get()
        .cloned()
        .unwrap_or_else(|| base_dir().join(std::process::id().to_string()))
}

fn base_dir() -> PathBuf {
    std::env::temp_dir().join("ce-browser-guest")
}

fn under_guest_root(path: &Path) -> bool {
    path.starts_with(base_dir())
}

/// Synthetic debug sessions exercise regular browser features with disposable storage.
fn benchmark() -> bool {
    #[cfg(debug_assertions)]
    { crate::debug::performance::guest_workload().is_some() }
    #[cfg(not(debug_assertions))]
    { false }
}

pub fn minimal() -> bool {
    active() && !benchmark()
}

// WebView2 supplies these components. Never install or expose them as profile extensions.
pub fn component(id: &str) -> bool {
    matches!(id, "dgiklkfkllikcanfonkcabmbdfmgleag" | "mhjfbmdgcfjbbpaeojofohoefgiehjai")
}

pub fn guard(
    dispatch: impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static,
) -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    move |invoke| {
        if minimal() && !allows_command(invoke.message.command()) {
            invoke.resolver.reject("Unavailable in Guest");
            return true;
        }
        dispatch(invoke)
    }
}

/// Only commands needed by the Guest shell, DevTools, downloads and site prompts.
pub fn allows_command(command: &str) -> bool {
    matches!(command,
        "profile_mode" | "list_profiles" | "list_tabs" | "create_tab" | "close_tab" | "activate_tab"
        | "navigate" | "go_back" | "go_forward" | "reload" | "stop" | "move_tab"
        | "duplicate_tab" | "reopen_closed_tab" | "set_ui_insets" | "zoom_tab"
        | "find_in_page" | "clear_find" | "print_guest_tab" | "allow_certificate"
        | "open_devtools" | "open_ui_devtools" | "set_devtools_ratio"
        | "open_popup" | "close_popup" | "popup_measured" | "resize_popup" | "popup_current"
        | "answer_permission" | "list_microphones" | "get_settings" | "windows_color_scheme"
        | "get_user_styles" | "list_downloads" | "computer_name" | "pause_download"
        | "resume_download" | "cancel_download" | "open_download" | "print_download"
        | "show_download_in_folder" | "rename_download" | "drag_download" | "remove_download"
        | "clear_downloads" | "open_downloads_folder" | "default_download_dir"
    ) || (cfg!(debug_assertions) && matches!(command, "passage_record_ipc" | "passage_record_console"))
}

pub fn page(requested: &str) -> &str {
    match requested.trim_matches('/') {
        "downloads" => "downloads",
        _ => "newtab",
    }
}

pub fn allows_popup(kind: &str) -> bool {
    matches!(kind, "permission" | "guest-menu" | "guest-tab" | "toast")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guest_search_defaults_to_duckduckgo() {
        let mut settings = BrowserSettings::default();
        initial(&mut settings);
        assert_eq!(settings.search_url(), "https://duckduckgo.com/?q=%s");
    }

    #[test]
    fn lock_keeps_the_private_defaults() {
        let mut settings = BrowserSettings::default();
        settings.fingerprint_shield = false;
        settings.https_only = false;
        settings.index_page_text = true;
        settings.form_autofill = true;
        settings.adblock.enabled = false;
        settings.strip_tracking = false;
        settings.sync_folder = "C:\\sync".into();
        settings.shopping_saved_prompt = true;
        settings.pinned_tabs.push("https://example.org".into());
        settings.workspaces_enabled = true;
        settings.show_bookmarks_bar = true;
        settings.show_tools_toolbar = true;
        settings.host_downloads = "addon".into();
        lock(&mut settings);
        assert!(settings.pinned_tabs.is_empty());
        assert!(!settings.show_bookmarks_bar && !settings.workspaces_enabled);
        assert!(!settings.show_tools_toolbar && settings.host_downloads.is_empty());
        assert!(settings.fingerprint_shield);
        assert!(settings.https_only);
        assert!(settings.strip_tracking);
        assert!(settings.adblock.enabled);
        assert!(!settings.index_page_text);
        assert!(!settings.form_autofill);
        assert!(!settings.shopping_saved_prompt);
        assert!(settings.sync_folder.is_empty());
    }

    #[test]
    fn guest_surface_is_opt_in() {
        for name in ["pin_tab", "add_bookmark", "create_group", "create_workspace",
                     "list_extensions", "install_extension", "save_settings", "open_profile"] {
            assert!(!allows_command(name), "{name}");
        }
        for name in ["create_tab", "list_downloads", "answer_permission", "print_guest_tab",
                     "open_devtools", "open_ui_devtools", "set_devtools_ratio"] {
            assert!(allows_command(name), "{name}");
        }
        for name in ["history", "settings", "extensions", "bookmarks", "agent", "popup/host"] {
            assert_eq!(page(name), "newtab");
            assert!(!allows_popup(name));
        }
        assert_eq!(page("downloads"), "downloads");
        assert!(allows_popup("permission"));
        assert!(component("dgiklkfkllikcanfonkcabmbdfmgleag"));
        assert!(component("mhjfbmdgcfjbbpaeojofohoefgiehjai"));
        assert!(!component("Microsoft Edge PDF Viewer"));
        assert!(!component("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"));
    }

    #[test]
    fn a_sibling_temp_folder_is_not_the_guest_root() {
        let base = base_dir();
        assert!(under_guest_root(&base.join("123").join("data")));
        assert!(!under_guest_root(
            &std::env::temp_dir().join("ce-browser-guest-other")
        ));
    }
}
