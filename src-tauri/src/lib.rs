mod accelerator;
mod accent;
mod adblock;
mod ai;
mod answer;
mod automation;
mod backdrop;
mod boards;
mod bookmark_health;
mod bookmark_chat;
mod bookmarks;
mod browsers;
mod capture;
mod coupons;
mod debug;
mod devtools;
mod downloads;
mod dupes;
mod engine;
mod extension_actions;
mod extension_popouts;
mod extension_store;
mod extensions;
mod external_apps;
mod favicons;
mod file_lock;
mod files;
mod find;
mod force_quit;
mod guest;
mod hang_guard;
mod history;
mod history_index;
mod host_extensions;
mod keywords;
mod library;
mod media;
mod microphone;
mod model_prices;
#[path = "network_speed.rs"]
mod net_speed;
mod notify;
mod ocr;
mod page_console;
mod page_dialogs;
mod page_errors;
mod panel_startup;
mod page_menu;
mod page_rules;
mod password;
mod paths;
mod peek;
mod placement;
mod popup;
mod prices;
mod print;
mod print_images;
mod privacy;
mod profile_archive;
mod profile_icons;
mod profiles;
mod rewrite;
mod scripting;
mod search_stop;
mod secrets;
mod session;
mod settings;
mod shopping;
mod shortcuts;
mod site_info;
mod speed_test;
mod status;
mod storage;
mod sync;
mod sync_conflicts;
mod system;
mod tab_sleep;
mod tabs;
mod text_rewrite;
mod thumbnails;
mod tools;
mod undo;
mod update;
mod user_styles;
mod wallet;
mod webview2;
mod what_runs;

use std::path::PathBuf;

use tauri::{AppHandle, Emitter, Manager, Webview, Window, WindowEvent};

use adblock::AdblockStats;
use bookmarks::{BookmarkNode, BookmarkTree};
use capture::PageCaptureResult;
use downloads::DownloadItem;
use extensions::ExtensionInfo;
use history::HistoryItem;
use popup::{PopupRequest, PopupShow};
use print::{ExtractedPage, PdfOptions};
use profiles::{ProfileIconChoice, ProfileInfo};
use settings::BrowserSettings;
use sync::SyncStatus;
use tabs::TabsSnapshot;
use what_runs::PageTechnologies;

/// How long closing the last window waits for the sync folder before it closes anyway.
const SYNC_CLOSE_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

/// The browser window a command came from. A popup's command acts on the window it belongs to.
fn browser_window(window: &Window) -> String {
    popup::owner_of(window.label())
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

// Tabs and navigation. These are async: creating or moving a page view waits on the main thread.

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileMode {
    ephemeral: bool,
    minimal: bool,
}

#[tauri::command]
fn profile_mode() -> Result<ProfileMode, String> {
    Ok(ProfileMode { ephemeral: guest::active(), minimal: guest::minimal() })
}

#[tauri::command]
async fn print_guest_tab(app: AppHandle, id: u32) -> Result<(), String> {
    if !guest::minimal() {
        return Err("Guest printing is unavailable".into());
    }
    let view = tabs::page_view(&app, id).ok_or("Tab closed")?;
    webview2::show_print_dialog(&view)
}

#[tauri::command]
async fn list_tabs(app: AppHandle) -> TabsSnapshot {
    tabs::snapshot(&app)
}

#[tauri::command]
async fn create_tab(
    app: AppHandle,
    window: Window,
    url: Option<String>,
    background: Option<bool>,
    index: Option<usize>,
    allow_http: Option<bool>,
) -> Result<u32, String> {
    let window = browser_window(&window);
    let background = background.unwrap_or(false);
    if allow_http == Some(true) {
        tabs::create_tab_allowing_http(&app, &window, url, background, index)
    } else {
        tabs::create_tab_on(&app, &window, url, background, index)
    }
}

#[tauri::command]
async fn close_tab(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::close_tab(&app, id)
}

#[tauri::command]
async fn close_selected_tabs(app: AppHandle) -> Result<(), String> {
    tabs::close_selected(&app)
}

#[tauri::command]
async fn toggle_tab_selection(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::toggle_selected(&app, id)
}

#[tauri::command]
async fn select_tab_range(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::select_range(&app, id)
}

#[tauri::command]
async fn close_other_tabs(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::close_other_tabs(&app, id)
}

#[tauri::command]
async fn close_tabs_to_right(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::close_tabs_to_right(&app, id)
}

#[tauri::command]
async fn activate_tab(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::activate(&app, id)
}

#[tauri::command]
async fn navigate(
    app: AppHandle,
    id: u32,
    input: String,
    allow_http: Option<bool>,
) -> Result<(), String> {
    tabs::note_user_navigation(&app, id);
    if allow_http == Some(true) {
        tabs::navigate_allowing_http(&app, id, &input)
    } else {
        tabs::navigate(&app, id, &input)
    }
}

#[tauri::command]
async fn go_back(app: AppHandle, id: u32) {
    tabs::go_back(&app, id);
}

#[tauri::command]
async fn go_forward(app: AppHandle, id: u32) {
    tabs::go_forward(&app, id);
}

#[tauri::command]
async fn reload(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::reload(&app, id)
}

#[tauri::command]
async fn clear_site_cache(app: AppHandle, id: u32) -> Result<(), String> {
    blocking(move || tabs::clear_site_cache(&app, id)).await
}

#[tauri::command]
fn get_adblock_stats(id: u32) -> Result<AdblockStats, String> {
    Ok(adblock::stats(id))
}

#[tauri::command]
async fn adblock_element(
    app: AppHandle,
    id: u32,
    host: String,
    action: String,
    selector: Option<String>,
) -> Result<serde_json::Value, String> {
    blocking(move || adblock::element_action(&app, id, &host, &action, selector)).await
}

#[tauri::command]
async fn stop(app: AppHandle, id: u32) {
    tabs::stop(&app, id);
}

/// Ends the renderer of a page that stopped responding. The tab then shows its crash page.
#[tauri::command]
async fn end_page(app: AppHandle, id: u32) -> Result<(), String> {
    blocking(move || {
        let pids = status::renderer_pids(&app, id);
        if pids.is_empty() {
            return Err("Couldn't find this page's process.".into());
        }
        let ended = pids
            .into_iter()
            .filter(|pid| status::terminate(*pid))
            .count();
        if ended == 0 {
            return Err("Windows would not end this page's process.".into());
        }
        Ok(())
    })
    .await
}

/// Loads the failed page again, passing its certificate error for the rest of this session.
#[tauri::command]
async fn allow_certificate(app: AppHandle, id: u32) -> Result<(), String> {
    let failure = tabs::failure_of(&app, id).ok_or("This page has no certificate error.")?;
    page_errors::allow_certificate(&failure.url)?;
    tabs::navigate(&app, id, &failure.url)
}

#[tauri::command]
async fn move_tab(app: AppHandle, id: u32, index: usize) {
    tabs::move_tab(&app, id, index);
}

#[tauri::command]
async fn pin_tab(app: AppHandle, id: u32) {
    tabs::set_pinned(&app, id, true);
}

#[tauri::command]
async fn unpin_tab(app: AppHandle, id: u32) {
    tabs::set_pinned(&app, id, false);
}

#[tauri::command]
async fn restore_pinned_tabs(app: AppHandle, window: Window) -> Result<(), String> {
    tabs::restore_saved_pins(&app, &browser_window(&window))
}

#[tauri::command]
async fn duplicate_tab(app: AppHandle, id: u32) -> Result<u32, String> {
    tabs::duplicate_tab(&app, id)
}

#[tauri::command]
async fn reopen_closed_tab(app: AppHandle) -> Result<Option<u32>, String> {
    tabs::reopen_closed(&app)
}

#[tauri::command]
fn list_recently_closed(app: AppHandle) -> Vec<tabs::ClosedEntry> {
    tabs::recently_closed(&app)
}

#[tauri::command]
async fn restore_closed(app: AppHandle, id: Option<u32>) -> Result<Option<u32>, String> {
    tabs::restore_closed(&app, id)
}

#[tauri::command]
async fn tab_thumbnail(app: AppHandle, id: u32) -> Result<Option<String>, String> {
    blocking(move || Ok(thumbnails::thumbnail(&app, id))).await
}

/// Bytes one tab's page uses now. Null when it has no page view or the renderer can't be read.
#[tauri::command]
async fn tab_memory(app: AppHandle, id: u32) -> Result<Option<u64>, String> {
    blocking(move || Ok(status::tab_memory(&app, id))).await
}

#[tauri::command]
async fn undo_action(app: AppHandle, id: u32) -> Result<(), String> {
    undo::undo(&app, id)
}

#[tauri::command]
async fn dismiss_toast(app: AppHandle, window: Window, id: u32) {
    undo::dismiss(&app, &browser_window(&window), id);
}

#[tauri::command]
async fn set_ui_insets(
    app: AppHandle,
    window: Window,
    top: f64,
    left: f64,
    right: f64,
    bottom: f64,
) {
    tabs::set_ui_insets(&app, &browser_window(&window), top, left, right, bottom);
}

#[tauri::command]
async fn set_tabs_muted(app: AppHandle, ids: Vec<u32>, muted: bool) -> Result<(), String> {
    tabs::set_muted(&app, &ids, muted)
}

#[tauri::command]
async fn toggle_selected_muted(app: AppHandle) -> Result<(), String> {
    tabs::toggle_selected_muted(&app)
}

#[tauri::command]
async fn sleep_tab(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::sleep_tab(&app, id)
}

#[tauri::command]
async fn sleep_other_tabs(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::sleep_other_tabs(&app, id)
}

#[tauri::command]
async fn never_sleep_site(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::never_sleep_site(&app, id)
}

// Split view

#[tauri::command]
async fn split_with(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::split_with(&app, id)
}

#[tauri::command]
async fn open_in_split(app: AppHandle, window: Window, url: String) -> Result<u32, String> {
    tabs::open_in_split(&app, &browser_window(&window), &url)
}

#[tauri::command]
async fn swap_split(app: AppHandle, window: Window) -> Result<(), String> {
    tabs::swap_split(&app, &browser_window(&window))
}

#[tauri::command]
async fn exit_split(app: AppHandle, window: Window) -> Result<(), String> {
    tabs::exit_split(&app, &browser_window(&window))
}

#[tauri::command]
async fn set_split_ratio(app: AppHandle, window: Window, ratio: f64) {
    tabs::set_split_ratio(&app, &browser_window(&window), ratio);
}

#[tauri::command]
async fn set_devtools_ratio(app: AppHandle, window: Window, ratio: f64) {
    tabs::set_devtools_ratio(&app, &browser_window(&window), ratio);
}

// Tab groups

#[tauri::command]
async fn create_group(app: AppHandle, ids: Vec<u32>) -> Result<u32, String> {
    tabs::create_group(&app, &ids)
}

#[tauri::command]
async fn add_to_group(app: AppHandle, ids: Vec<u32>, group_id: u32) -> Result<(), String> {
    tabs::add_to_group(&app, &ids, group_id)
}

#[tauri::command]
async fn remove_from_group(app: AppHandle, ids: Vec<u32>) -> Result<(), String> {
    tabs::remove_from_group(&app, &ids)
}

#[tauri::command]
async fn update_group(
    app: AppHandle,
    id: u32,
    name: Option<String>,
    color: Option<String>,
    collapsed: Option<bool>,
) -> Result<(), String> {
    tabs::update_group(&app, id, name, color, collapsed)
}

#[tauri::command]
async fn ungroup(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::ungroup(&app, id)
}

#[tauri::command]
async fn close_group(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::close_group(&app, id)
}

#[tauri::command]
async fn new_tab_in_group(app: AppHandle, id: u32) -> Result<u32, String> {
    tabs::new_tab_in_group(&app, id)
}

#[tauri::command]
async fn save_group_to_bookmarks(app: AppHandle, id: u32) -> Result<BookmarkNode, String> {
    let (name, links) = tabs::group_links(&app, id)?;
    bookmarks::add_folder_of_links(&app, &name, &links)
}

#[tauri::command]
async fn open_folder_as_group(app: AppHandle, window: Window, id: String) -> Result<u32, String> {
    let (title, links) = bookmarks::folder_links(&app, &id)?;
    tabs::open_as_group(&app, &browser_window(&window), &title, &links)
}

#[tauri::command]
async fn group_by_site(app: AppHandle, window: Window) -> Result<usize, String> {
    tabs::group_by_site(&app, &browser_window(&window))
}

/// Ctrl is down right now. The tab switcher closes when it is released.
#[tauri::command]
fn ctrl_held() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL};
    unsafe { GetAsyncKeyState(i32::from(VK_CONTROL.0)) < 0 }
}

// Workspaces

fn workspaces_on(app: &AppHandle) -> Result<(), String> {
    if settings::get(app).workspaces_enabled {
        Ok(())
    } else {
        Err("Workspaces are turned off in Settings.".into())
    }
}

#[tauri::command]
async fn create_workspace(app: AppHandle, name: String, color: String) -> Result<String, String> {
    workspaces_on(&app)?;
    tabs::create_workspace(&app, &name, &color)
}

#[tauri::command]
async fn rename_workspace(
    app: AppHandle,
    id: String,
    name: String,
    color: String,
) -> Result<(), String> {
    workspaces_on(&app)?;
    tabs::rename_workspace(&app, &id, &name, &color)
}

#[tauri::command]
async fn delete_workspace(app: AppHandle, id: String) -> Result<(), String> {
    workspaces_on(&app)?;
    tabs::delete_workspace(&app, &id)
}

#[tauri::command]
async fn switch_workspace(app: AppHandle, window: Window, id: String) -> Result<(), String> {
    workspaces_on(&app)?;
    tabs::switch_workspace(&app, &browser_window(&window), &id)
}

#[tauri::command]
async fn move_tabs_to_workspace(
    app: AppHandle,
    ids: Vec<u32>,
    workspace: String,
) -> Result<(), String> {
    workspaces_on(&app)?;
    tabs::move_tabs_to_workspace(&app, &ids, &workspace)
}

// Peek

#[tauri::command]
fn peek_state(app: AppHandle, window: Window) -> Option<peek::PeekInfo> {
    peek::info(&app, &browser_window(&window))
}

#[tauri::command]
async fn close_peek(app: AppHandle, window: Window) {
    peek::close(&app, &browser_window(&window));
}

/// Shows `url` in a peek over the caller's window, as Shift+click on a link does.
#[tauri::command]
async fn peek_url(app: AppHandle, window: Window, url: String) -> Result<(), String> {
    let url = url::Url::parse(url.trim()).map_err(|_| "That address isn't valid.".to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Only web addresses can be previewed.".into());
    }
    peek::open(&app, &browser_window(&window), url)
}

#[tauri::command]
async fn peek_to_tab(app: AppHandle, window: Window) -> Result<u32, String> {
    peek::to_tab(&app, &browser_window(&window))
}

#[tauri::command]
async fn peek_to_split(app: AppHandle, window: Window) -> Result<u32, String> {
    peek::to_split(&app, &browser_window(&window))
}

#[tauri::command]
async fn zoom_tab(app: AppHandle, id: u32, change: String) -> Result<f64, String> {
    tabs::zoom(&app, id, &change)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn find_in_page(
    app: AppHandle,
    id: u32,
    query: String,
    backwards: bool,
    case_sensitive: Option<bool>,
    whole_word: Option<bool>,
    step: Option<bool>,
    select: Option<i32>,
    list: Option<bool>,
) -> Result<find::FindResult, String> {
    blocking(move || {
        find::find(
            &app,
            id,
            &query,
            backwards,
            case_sensitive.unwrap_or(false),
            whole_word.unwrap_or(false),
            step.unwrap_or(true),
            select,
            list.unwrap_or(false),
        )
    })
    .await
}

#[tauri::command]
async fn clear_find(app: AppHandle, id: u32) -> Result<(), String> {
    blocking(move || {
        find::clear(&app, id);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn find_in_tabs(
    app: AppHandle,
    window: Window,
    query: String,
    case_sensitive: bool,
    whole_word: bool,
) -> Result<Vec<find::FindTabResult>, String> {
    let label = browser_window(&window);
    blocking(move || {
        Ok(find::find_in_tabs(
            &app,
            &label,
            &query,
            case_sensitive,
            whole_word,
        ))
    })
    .await
}

#[tauri::command]
async fn open_devtools(app: AppHandle, id: u32) -> Result<(), String> {
    engine::reject_hosted(&app, id, "DevTools")?;
    tabs::open_devtools(&app, id);
    Ok(())
}

#[tauri::command]
async fn open_ui_devtools(app: AppHandle, window: Window) {
    let label = browser_window(&window);
    tabs::open_ui_devtools(&app, &label);
}

#[tauri::command]
async fn open_popup(
    app: AppHandle,
    webview: Webview,
    request: PopupRequest,
) -> Result<bool, String> {
    popup::open(&app, &webview, request)
}

/// `scope` is `this` for the popup that asked and those opened from it, `above` for only
/// those opened from it, and anything else for every popup of the window.
#[tauri::command]
async fn close_popup(app: AppHandle, webview: Webview, scope: Option<String>) {
    let label = webview.label();
    match scope.as_deref() {
        Some("this") if popup::is_popup_label(label) => popup::close_level(&app, label),
        Some("above") if popup::is_popup_label(label) => popup::close_above(&app, label),
        Some("above") => {}
        // Popups are kept per browser window. The browser UI and page views are webviews
        // inside it whose labels (`ui`, `tab-3`) differ from the window's.
        _ if popup::is_popup_label(label) => popup::close_all(&app, label, true),
        _ => popup::close_all(&app, webview.window().label(), true),
    }
}

#[tauri::command]
async fn set_popup_pinned(app: AppHandle, webview: Webview, pinned: bool) {
    if popup::is_popup_label(webview.label()) {
        popup::set_pinned(&app, webview.label(), pinned);
    }
}

#[tauri::command]
async fn popup_measured(
    app: AppHandle,
    webview: Webview,
    token: u64,
    width: f64,
    height: f64,
    ready: bool,
) {
    popup::measured(&app, webview.label(), token, width, height, ready);
}

#[tauri::command]
async fn resize_popup(
    app: AppHandle,
    webview: Webview,
    width: f64,
    height: f64,
    left: bool,
    top: bool,
) -> Result<(), String> {
    popup::resize_overview(&app, webview.label(), width, height, left, top)
}

#[tauri::command]
async fn popup_current(app: AppHandle, webview: Webview) -> Option<PopupShow> {
    popup::current(&app, webview.label())
}

#[tauri::command]
async fn detach_tab(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::detach_tab(&app, id)
}

/// A dragged tab was released at a screen point. A strip there takes it. Anywhere else opens a window.
#[tauri::command]
async fn drop_tab(app: AppHandle, id: u32, x: f64, y: f64) -> Result<(), String> {
    tabs::drop_tab(&app, id, x, y)
}

#[tauri::command]
async fn report_tab_strip(label: String, layout: tabs::TabStripLayout) {
    tabs::report_tab_strip(&label, layout);
}

#[tauri::command]
async fn forget_tab_strip(label: String) {
    tabs::forget_tab_strip(&label);
}

#[tauri::command]
async fn open_in_window(app: AppHandle, url: String) -> Result<(), String> {
    tabs::open_url_window(&app, &url)
}

// Built-in page tools. They wait on WebView2 on the main thread, so they run on the blocking pool.

#[tauri::command]
async fn capture_page_png(
    app: AppHandle,
    id: u32,
    full_page: bool,
    load_lazy: bool,
    path: String,
) -> Result<PageCaptureResult, String> {
    blocking(move || capture::save_png(&app, id, full_page, load_lazy, &PathBuf::from(path))).await
}

#[tauri::command]
async fn copy_page_png(
    app: AppHandle,
    id: u32,
    full_page: bool,
    load_lazy: bool,
) -> Result<PageCaptureResult, String> {
    blocking(move || capture::copy_png(&app, id, full_page, load_lazy)).await
}

#[tauri::command]
async fn capture_region(app: AppHandle, id: u32) -> Result<PageCaptureResult, String> {
    blocking(move || capture::capture_region(&app, id)).await
}

#[tauri::command]
async fn store_visible_png(app: AppHandle, id: u32) -> Result<PageCaptureResult, String> {
    blocking(move || capture::store_visible(&app, id)).await
}

#[tauri::command]
async fn last_capture_png() -> Result<String, String> {
    blocking(capture::last_png_base64).await
}

#[tauri::command]
async fn save_edited_png(data: String, path: String) -> Result<(), String> {
    blocking(move || {
        let bytes = capture::decode_png(&data)?;
        capture::save_edited_png(&bytes, &PathBuf::from(path))
    })
    .await
}

#[tauri::command]
async fn copy_edited_png(data: String) -> Result<(), String> {
    blocking(move || {
        let bytes = capture::decode_png(&data)?;
        capture::copy_edited_png(&bytes)
    })
    .await
}

#[tauri::command]
async fn start_recording(
    app: AppHandle,
    id: u32,
    kind: String,
    path: String,
) -> Result<(), String> {
    blocking(move || capture::start_recording(&app, id, &kind, PathBuf::from(path))).await
}

#[tauri::command]
async fn stop_recording() -> Result<(), String> {
    capture::stop_recording();
    Ok(())
}

#[tauri::command]
async fn list_media(app: AppHandle) -> Result<Vec<media::MediaElement>, String> {
    blocking(move || Ok(media::list_playing(&app))).await
}

#[tauri::command]
async fn set_all_media_muted(app: AppHandle, muted: bool) -> Result<(), String> {
    blocking(move || media::set_all_muted(&app, muted)).await
}

#[tauri::command]
async fn control_media(
    app: AppHandle,
    tab: u32,
    index: u32,
    action: String,
    time: Option<f64>,
) -> Result<(), String> {
    blocking(move || media::control(&app, tab, index, &action, time)).await
}

#[tauri::command]
async fn page_media(app: AppHandle, id: u32) -> Result<Vec<media::PageMedia>, String> {
    blocking(move || media::page_media(&app, id)).await
}

#[tauri::command]
async fn download_page_media(app: AppHandle, id: u32, urls: Vec<String>) -> Result<u32, String> {
    blocking(move || media::download_media(&app, id, &urls)).await
}

#[tauri::command]
async fn save_page_html(app: AppHandle, id: u32, path: String) -> Result<(), String> {
    blocking(move || media::save_html(&app, id, &PathBuf::from(path))).await
}

#[tauri::command]
async fn save_page_markdown(app: AppHandle, id: u32, path: String) -> Result<(), String> {
    blocking(move || media::save_markdown(&app, id, &PathBuf::from(path))).await
}

#[tauri::command]
fn write_text_file(path: String, text: String) -> Result<(), String> {
    files::write_text_file(&PathBuf::from(path), &text)
}

/// A file this browser just wrote, such as a saved Markdown page. It joins the download list.
#[tauri::command]
fn record_completed_download(
    app: AppHandle,
    url: String,
    path: String,
    mime_type: String,
) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !path.is_file() {
        return Err("That file is no longer on disk.".into());
    }
    downloads::record_completed(&app, &url, &path, &mime_type);
    Ok(())
}

#[tauri::command]
async fn ocr_visible(app: AppHandle, id: u32) -> Result<String, String> {
    blocking(move || ocr::recognize_visible(&app, id)).await
}

#[tauri::command]
async fn ocr_region(app: AppHandle, id: u32) -> Result<String, String> {
    blocking(move || ocr::recognize_region(&app, id)).await
}

#[tauri::command]
async fn extract_page(app: AppHandle, id: u32) -> Result<ExtractedPage, String> {
    blocking(move || print::extract_page(&app, id)).await
}

#[tauri::command]
async fn print_page_facts(url: String) -> Result<print::PrintPageFacts, String> {
    blocking(move || print::page_facts(&url)).await
}

#[tauri::command]
async fn detect_technologies(app: AppHandle, id: u32) -> Result<PageTechnologies, String> {
    blocking(move || what_runs::detect_technologies(&app, id)).await
}

#[tauri::command]
async fn print_tab_to_pdf(
    app: AppHandle,
    id: u32,
    options: PdfOptions,
    path: String,
) -> Result<(), String> {
    blocking(move || print::print_tab_to_pdf(&app, id, options, &PathBuf::from(path))).await
}

#[tauri::command]
async fn print_html_to_pdf(
    app: AppHandle,
    html: String,
    options: PdfOptions,
    path: String,
    tab_id: Option<u32>,
) -> Result<(), String> {
    blocking(move || print::print_html_to_pdf(&app, &html, options, &PathBuf::from(path), tab_id))
        .await
}

#[tauri::command]
async fn print_html_dialog(
    app: AppHandle,
    html: String,
    tab_id: Option<u32>,
) -> Result<(), String> {
    blocking(move || print::print_html_dialog(&app, &html, tab_id)).await
}

#[tauri::command]
async fn embed_print_images(
    app: AppHandle,
    html: String,
    page_url: String,
    tab_id: Option<u32>,
) -> Result<String, String> {
    blocking(move || Ok(print_images::embed(&app, &html, &page_url, tab_id))).await
}

#[tauri::command]
async fn open_saved_file(path: String) -> Result<(), String> {
    blocking(move || print::open_file(&path)).await
}

#[tauri::command]
async fn show_saved_file(path: String) -> Result<(), String> {
    blocking(move || print::show_file(&path)).await
}

// Bookmarks

#[tauri::command]
fn list_bookmarks(app: AppHandle) -> BookmarkTree {
    bookmarks::tree(&app)
}

#[tauri::command]
async fn ask_bookmarks(
    app: AppHandle,
    question: String,
    history: String,
    model: String,
) -> Result<bookmark_chat::Answer, String> {
    blocking(move || bookmark_chat::ask(&app, &question, &history, &model)).await
}

#[tauri::command]
fn add_bookmark(
    app: AppHandle,
    parent_id: String,
    title: String,
    url: Option<String>,
    index: Option<usize>,
    separator: Option<bool>,
) -> Result<BookmarkNode, String> {
    let node = bookmarks::add(
        &app,
        &parent_id,
        &title,
        url,
        index,
        separator.unwrap_or(false),
    )?;
    if node.url.is_none() && !node.separator {
        let folder_id = node.id.clone();
        let remembered = settings::update(&app, |settings| {
            settings.bookmark_editor_last_place = Some(settings::BookmarkEditorLastPlace {
                parent_id: folder_id,
                bookmark_id: String::new(),
                index: 0,
            });
        });
        if let Err(error) = remembered {
            eprintln!("bookmark editor place: {error}");
        }
    }
    Ok(node)
}

#[tauri::command]
fn update_bookmark(
    app: AppHandle,
    id: String,
    title: String,
    url: Option<String>,
) -> Result<(), String> {
    bookmarks::update(&app, &id, &title, url)
}

#[tauri::command]
fn duplicate_bookmark(app: AppHandle, id: String) -> Result<BookmarkNode, String> {
    bookmarks::duplicate(&app, &id)
}

#[tauri::command]
fn copy_bookmark(app: AppHandle, id: String) -> Result<bookmarks::BookmarkClipboardInfo, String> {
    bookmarks::copy(&app, &id)
}

#[tauri::command]
fn bookmark_clipboard(app: AppHandle) -> Option<bookmarks::BookmarkClipboardInfo> {
    bookmarks::clipboard(&app)
}

#[tauri::command]
fn paste_bookmark(
    app: AppHandle,
    parent_id: String,
    target_id: Option<String>,
) -> Result<BookmarkNode, String> {
    bookmarks::paste(&app, &parent_id, target_id.as_deref())
}

#[tauri::command]
fn move_bookmark(
    app: AppHandle,
    id: String,
    parent_id: String,
    index: Option<usize>,
) -> Result<(), String> {
    bookmarks::move_to(&app, &id, &parent_id, index)
}

#[tauri::command]
fn sort_bookmarks(app: AppHandle, parent_id: String, sort: String) -> Result<(), String> {
    bookmarks::sort_folder(&app, &parent_id, &sort)
}

#[tauri::command]
async fn delete_bookmark(app: AppHandle, window: Window, id: String) -> Result<(), String> {
    delete_bookmarks(app, window, vec![id]).await
}

/// Deletes bookmarks and offers one Undo for all of them.
#[tauri::command]
async fn delete_bookmarks(app: AppHandle, window: Window, ids: Vec<String>) -> Result<(), String> {
    let mut removed = Vec::new();
    let mut failure = None;
    for id in &ids {
        match bookmarks::delete_returning(&app, id) {
            Ok(entry) => removed.push(entry),
            Err(error) => {
                failure = Some(error);
                break;
            }
        }
    }
    let message = match removed.as_slice() {
        [] => None,
        [(node, _, _)] if node.separator => Some("Deleted divider".to_string()),
        [(node, _, _)] if node.url.is_none() => {
            Some(format!("Deleted folder \u{201c}{}\u{201d}", node.title))
        }
        [(node, _, _)] => Some(format!("Deleted bookmark \u{201c}{}\u{201d}", node.title)),
        many => Some(format!("Deleted {} bookmarks", many.len())),
    };
    if let Some(message) = message {
        undo::offer(
            &app,
            &browser_window(&window),
            &message,
            undo::UndoAction::Bookmarks(removed),
        );
    }
    match failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

#[tauri::command]
fn find_bookmark(app: AppHandle, url: String) -> Option<BookmarkNode> {
    bookmarks::find_by_url(&app, &url)
}

#[tauri::command]
async fn site_favicons(
    app: AppHandle,
    urls: Vec<String>,
) -> Result<std::collections::HashMap<String, String>, String> {
    blocking(move || Ok(favicons::lookup(&app, &urls))).await
}

#[tauri::command]
async fn import_bookmarks_html(app: AppHandle, path: String) -> Result<usize, String> {
    blocking(move || bookmarks::import_html(&app, &PathBuf::from(path))).await
}

#[tauri::command]
async fn export_bookmarks_html(app: AppHandle, path: String) -> Result<(), String> {
    blocking(move || bookmarks::export_html(&app, &PathBuf::from(path))).await
}

// Downloads

#[tauri::command]
fn list_downloads(app: AppHandle) -> Vec<DownloadItem> {
    downloads::list(&app)
}

#[tauri::command]
fn computer_name() -> String {
    downloads::computer_name()
}

#[tauri::command]
fn browse_local(app: AppHandle, path: Option<String>) -> Result<library::BrowseResult, String> {
    let path = path
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| settings::get(&app).download_dir(&app));
    library::browse(&path)
}

#[tauri::command]
fn open_local_file(path: String) -> Result<(), String> {
    files::open_with_default(std::path::Path::new(&path))
}

#[tauri::command]
async fn pause_download(app: AppHandle, id: u32) -> Result<(), String> {
    blocking(move || downloads::pause(&app, id)).await
}

#[tauri::command]
async fn resume_download(app: AppHandle, id: u32) -> Result<(), String> {
    blocking(move || downloads::resume(&app, id)).await
}

#[tauri::command]
async fn cancel_download(app: AppHandle, id: u32) -> Result<(), String> {
    blocking(move || downloads::cancel(&app, id)).await
}

#[tauri::command]
async fn open_download(app: AppHandle, window: Window, id: u32) -> Result<(), String> {
    let label = window.label().to_string();
    blocking(move || downloads::open(&app, id, &label)).await
}

#[tauri::command]
async fn print_download(app: AppHandle, webview: Webview, id: u32) -> Result<(), String> {
    let label = webview.label().to_string();
    let from_popup = popup::is_popup_label(&label);
    let window = if from_popup {
        popup::owner_of(&label)
    } else {
        webview.window().label().to_string()
    };
    blocking(move || {
        let path = downloads::completed_path(&app, id)?;
        // The downloads panel is an owned window, so it stays above a print dialog.
        if from_popup {
            popup::close_all(&app, &window, false);
        }
        print::print_saved_file(&app, &path).inspect_err(|error| {
            if !from_popup {
                return;
            }
            let params = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("id", "0")
                .append_pair("message", error)
                .append_pair("undo", "0")
                .finish();
            let _ = tabs::show_toast(&app, &window, &params);
        })
    })
    .await
}

#[tauri::command]
async fn show_download_in_folder(app: AppHandle, id: u32) -> Result<(), String> {
    blocking(move || downloads::show_in_folder(&app, id)).await
}

#[tauri::command]
async fn rename_download(app: AppHandle, id: u32, name: String) -> Result<(), String> {
    blocking(move || downloads::rename(&app, id, &name)).await
}

/// Synchronous so `DoDragDrop` runs on the UI thread, which already owns a message loop.
#[tauri::command]
fn drag_download(app: AppHandle, window: Window, id: u32) -> Result<(), String> {
    downloads::drag_file(&app, &window, id)
}

#[tauri::command]
async fn remove_download(app: AppHandle, id: u32) -> Result<(), String> {
    blocking(move || downloads::remove(&app, id)).await
}

#[tauri::command]
fn clear_downloads(app: AppHandle) {
    downloads::clear(&app);
}

#[tauri::command]
async fn open_downloads_folder(app: AppHandle) -> Result<(), String> {
    blocking(move || {
        let dir = settings::get(&app).download_dir(&app);
        std::fs::create_dir_all(&dir)
            .map_err(|error| format!("Could not create {}: {error}", dir.display()))?;
        files::reveal_path(&dir)
    })
    .await
}

// History. Saved as history.json beside this profile's other data files.

#[tauri::command]
fn list_history(app: AppHandle) -> Vec<HistoryItem> {
    history::list(&app)
}

#[tauri::command]
async fn remove_history(app: AppHandle, window: Window, id: u32) {
    if let Some(item) = history::take(&app, id) {
        undo::offer(
            &app,
            &browser_window(&window),
            "Removed from history",
            undo::UndoAction::History {
                items: vec![item],
                cleared: false,
            },
        );
    }
}

/// `since` and `until` are millisecond timestamps. A missing bound is open.
/// Both missing clears every entry.
#[tauri::command]
async fn clear_history(app: AppHandle, window: Window, since: Option<u64>, until: Option<u64>) {
    let (items, cleared) = history::take_between(&app, since, until);
    if items.is_empty() {
        return;
    }
    let message = format!(
        "Cleared {} history {}",
        items.len(),
        if items.len() == 1 { "entry" } else { "entries" }
    );
    undo::offer(
        &app,
        &browser_window(&window),
        &message,
        undo::UndoAction::History { items, cleared },
    );
}

/// `text` is what was typed into the address bar. It is resolved the way navigation resolves it.
#[tauri::command]
fn note_typed(app: AppHandle, text: String) {
    history::note_typed(tabs::resolve(&app, &text).as_str());
}

#[tauri::command]
async fn site_info(app: AppHandle, id: u32) -> Result<site_info::SiteInfo, String> {
    blocking(move || site_info::site_info(&app, id)).await
}

// Extensions. Every call waits for WebView2 on the main thread, so they run on the blocking pool.

#[tauri::command]
async fn list_extensions(app: AppHandle) -> Result<extensions::Inventory, String> {
    blocking(move || Ok(extensions::inventory(&app))).await
}

#[tauri::command]
fn list_extension_actions() -> Vec<extension_actions::ExtensionActionState> {
    extension_actions::list()
}

#[tauri::command]
async fn install_extension_folder(app: AppHandle, path: String) -> Result<ExtensionInfo, String> {
    blocking(move || extensions::install_folder(&app, &PathBuf::from(path))).await
}

#[tauri::command]
async fn install_extension_zip(app: AppHandle, path: String) -> Result<ExtensionInfo, String> {
    blocking(move || extensions::install_zip(&app, &PathBuf::from(path))).await
}

#[tauri::command]
async fn install_extension_from_store(
    app: AppHandle,
    url: String,
) -> Result<ExtensionInfo, String> {
    blocking(move || extensions::install_from_store(&app, &url)).await
}

#[tauri::command]
async fn check_extension_updates(app: AppHandle) -> Result<Vec<ExtensionInfo>, String> {
    blocking(move || extensions::check_store_updates(&app, false)).await
}

#[tauri::command]
async fn update_extension(app: AppHandle, id: String) -> Result<ExtensionInfo, String> {
    blocking(move || extensions::update_extension(&app, &id)).await
}

#[tauri::command]
async fn set_extension_enabled(app: AppHandle, id: String, enabled: bool) -> Result<(), String> {
    blocking(move || extensions::set_enabled(&app, &id, enabled)).await
}

#[tauri::command]
async fn remove_extension(app: AppHandle, id: String) -> Result<(), String> {
    blocking(move || extensions::remove(&app, &id)).await
}

#[tauri::command]
async fn list_host_extensions(app: AppHandle) -> Vec<host_extensions::HostExtensionInfo> {
    host_extensions::list(&app)
}

#[tauri::command]
async fn install_host_extension_folder(
    app: AppHandle,
    path: String,
) -> Result<host_extensions::HostExtensionInfo, String> {
    blocking(move || host_extensions::install_folder(&app, &PathBuf::from(path))).await
}

#[tauri::command]
async fn set_host_extension_enabled(
    app: AppHandle,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    blocking(move || host_extensions::set_enabled(&app, &id, enabled)).await
}

#[tauri::command]
async fn remove_host_extension(app: AppHandle, id: String) -> Result<(), String> {
    blocking(move || host_extensions::remove(&app, &id)).await
}

#[tauri::command]
async fn toggle_host_panel(app: AppHandle, window: Window, id: String) -> Result<bool, String> {
    let window = browser_window(&window);
    host_extensions::toggle_panel(&app, &window, &id)
}

#[tauri::command]
async fn open_extension_panel(app: AppHandle, window: Window, id: String) -> Result<bool, String> {
    let window = browser_window(&window);
    host_extensions::toggle_store_extension_panel(&app, &window, &id)
}

#[tauri::command]
async fn place_extension_panel(app: AppHandle, window: Window, id: String) -> Result<(), String> {
    let window = browser_window(&window);
    host_extensions::place_store_extension_panel(&app, &window, &id)
}

#[tauri::command]
async fn set_host_panel_layout(app: AppHandle, id: String, side: String) -> Result<(), String> {
    host_extensions::set_panel_layout(&app, &id, &side)
}

#[tauri::command]
fn set_host_page_toolbar_side(app: AppHandle, id: String, side: String) -> Result<(), String> {
    host_extensions::set_page_toolbar_side(&app, &id, &side)
}

#[tauri::command]
fn set_host_page_toolbar_open(app: AppHandle, id: String, open: bool) -> Result<(), String> {
    host_extensions::set_page_toolbar_open(&app, &id, open)
}

#[tauri::command]
async fn open_host_popout(app: AppHandle, id: String) -> Result<(), String> {
    host_extensions::open_popout(&app, &id)
}

#[tauri::command]
async fn set_host_bookmarks_bounds(
    app: AppHandle,
    window: Window,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let window = browser_window(&window);
    host_extensions::place_bookmarks_bar(&app, &window, x, y, width, height);
    Ok(())
}

#[tauri::command]
async fn open_extension_options(app: AppHandle, id: String) -> Result<u32, String> {
    let url = extensions::options_url(&app, &id)?;
    tabs::open(&app, tabs::OpenTab::new(url))
}

// Settings

#[tauri::command]
fn list_permissions(app: AppHandle) -> Vec<privacy::PermissionGrant> {
    privacy::grants(&app)
}

#[tauri::command]
fn set_permission(
    app: AppHandle,
    origin: String,
    kind: String,
    allow: bool,
    persist: Option<bool>,
) -> Result<(), String> {
    privacy::set_permission(&app, &origin, &kind, allow, persist)
}

#[tauri::command]
fn answer_permission(app: AppHandle, id: u64, choice: String) {
    webview2::answer_permission(&app, id, &choice);
}

#[tauri::command]
async fn list_microphones() -> Result<Vec<microphone::MicrophoneDevice>, String> {
    blocking(microphone::list).await
}

#[tauri::command]
fn watch_microphone(app: AppHandle, device_id: String, epoch: u64) {
    microphone::watch(app, device_id, epoch);
}

#[tauri::command]
fn unwatch_microphone(epoch: u64) {
    microphone::unwatch(epoch);
}

#[tauri::command]
fn set_microphone_device(
    app: AppHandle,
    origin: String,
    device_id: String,
    device_label: String,
) -> Result<(), String> {
    privacy::set_microphone_device(&app, &origin, &device_id, &device_label)
}

#[tauri::command]
fn list_containers(app: AppHandle) -> Vec<privacy::Container> {
    privacy::containers(&app)
}

#[tauri::command]
fn create_container(
    app: AppHandle,
    name: String,
    color: String,
) -> Result<privacy::Container, String> {
    privacy::create_container(&app, &name, &color)
}

#[tauri::command]
fn delete_container(app: AppHandle, id: String) -> Result<(), String> {
    privacy::delete_container(&app, &id)
}

#[tauri::command]
async fn set_group_container(
    app: AppHandle,
    group_id: u32,
    container: String,
) -> Result<(), String> {
    tabs::set_group_container(&app, group_id, &container)
}

#[tauri::command]
async fn create_ephemeral_tab(app: AppHandle, window: Window) -> Result<u32, String> {
    tabs::create_ephemeral_tab(&app, &browser_window(&window))
}

#[tauri::command]
fn network_log(app: AppHandle, id: u32) -> Vec<privacy::NetworkEntry> {
    privacy::network_log(&app, id)
}

#[tauri::command]
fn clear_network_log(app: AppHandle, id: u32) {
    privacy::clear_network_log(&app, id);
}

#[tauri::command]
async fn open_network_window(app: AppHandle, window: Window, id: u32) -> Result<(), String> {
    let owner = browser_window(&window);
    privacy::open_window(&app, &owner, id)
}

#[tauri::command]
fn list_keywords(app: AppHandle) -> Vec<keywords::Keyword> {
    keywords::list(&app)
}

#[tauri::command]
fn save_keywords(
    app: AppHandle,
    keywords: Vec<keywords::Keyword>,
) -> Result<Vec<keywords::Keyword>, String> {
    keywords::save(&app, keywords)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct OmniboxExtra {
    title: String,
    url: String,
    answer: bool,
}

#[tauri::command]
fn omnibox_extra(app: AppHandle, text: String) -> Option<OmniboxExtra> {
    if let Some(hit) = keywords::expand(&keywords::list(&app), &text) {
        return Some(OmniboxExtra {
            title: hit.title,
            url: hit.url,
            answer: false,
        });
    }
    answer::answer(&text).map(|answer| OmniboxExtra {
        title: answer.title,
        url: answer.url,
        answer: answer.answer,
    })
}

#[tauri::command]
fn list_shortcuts(app: AppHandle) -> Vec<shortcuts::ShortcutBinding> {
    shortcuts::list(&app)
}

#[tauri::command]
fn save_shortcuts(
    app: AppHandle,
    bindings: Vec<shortcuts::ShortcutBinding>,
) -> Result<Vec<shortcuts::ShortcutBinding>, String> {
    shortcuts::save(&app, bindings)
}

#[tauri::command]
fn reset_shortcut(
    app: AppHandle,
    action: String,
) -> Result<Vec<shortcuts::ShortcutBinding>, String> {
    shortcuts::reset_action(&app, &action)
}

#[tauri::command]
fn reset_shortcuts(app: AppHandle) -> Result<Vec<shortcuts::ShortcutBinding>, String> {
    shortcuts::reset_all(&app)
}

#[tauri::command]
fn get_page_rules(app: AppHandle) -> page_rules::PageRules {
    page_rules::get(&app)
}

#[tauri::command]
fn update_site_control(
    app: AppHandle,
    host: String,
    patch: page_rules::SitePatch,
) -> Result<page_rules::PageRules, String> {
    page_rules::update_site(&app, &host, patch)
}

#[tauri::command]
fn save_user_script(
    app: AppHandle,
    script: page_rules::UserScript,
) -> Result<page_rules::PageRules, String> {
    page_rules::save_script(&app, script)
}

#[tauri::command]
fn delete_user_script(app: AppHandle, id: String) -> Result<page_rules::PageRules, String> {
    page_rules::delete_script(&app, &id)
}

#[tauri::command]
fn get_scripting(app: AppHandle) -> scripting::ScriptFile {
    scripting::get(&app)
}

#[tauri::command]
fn save_page_script(
    app: AppHandle,
    script: scripting::PageScript,
) -> Result<scripting::ScriptFile, String> {
    scripting::save_script(&app, script)
}

#[tauri::command]
fn delete_page_script(app: AppHandle, id: String) -> Result<scripting::ScriptFile, String> {
    scripting::delete_script(&app, &id)
}

#[tauri::command]
fn pyodide_ready(app: AppHandle) -> bool {
    scripting::pyodide_ready(&app)
}

#[tauri::command]
async fn run_page_script(
    app: AppHandle,
    tab_id: u32,
    language: String,
    source: String,
    expression: Option<bool>,
    run_id: Option<u64>,
) -> Result<scripting::ScriptRun, String> {
    let expression = expression.unwrap_or(false);
    let run_id = run_id.unwrap_or(0);
    blocking(move || scripting::run(&app, tab_id, &language, &source, expression, run_id)).await
}

#[tauri::command]
async fn stop_page_script(app: AppHandle, tab_id: u32, run_id: u64) -> Result<(), String> {
    blocking(move || scripting::stop(&app, tab_id, run_id)).await
}

#[tauri::command]
async fn start_zapper(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::run_zapper(&app, id)
}

#[tauri::command]
async fn start_inspector(app: AppHandle, id: u32) -> Result<(), String> {
    tabs::run_inspector(&app, id)
}

#[tauri::command]
fn translation_active(id: u32) -> bool {
    tools::translated_now(id)
}

#[tauri::command]
async fn translate_page(app: AppHandle, id: u32, language: String) -> Result<(), String> {
    blocking(move || tools::translate_page(&app, id, &language)).await
}

#[tauri::command]
async fn restore_translation(app: AppHandle, id: u32) -> Result<(), String> {
    blocking(move || tools::restore_page(&app, id)).await
}

#[tauri::command]
async fn translate_selection(app: AppHandle, text: String) -> Result<String, String> {
    blocking(move || tools::translate_selection(&app, &text)).await
}

#[tauri::command]
fn generate_password(
    length: usize,
    upper: bool,
    lower: bool,
    digits: bool,
    symbols: bool,
    min_symbols: usize,
    avoid_ambiguous: bool,
    exclude: String,
) -> Result<String, String> {
    tools::random_password(
        length,
        upper,
        lower,
        digits,
        symbols,
        min_symbols,
        avoid_ambiguous,
        &exclude,
    )
}

#[tauri::command]
fn password_settings(app: AppHandle) -> password::PasswordSettings {
    password::get(&app)
}

#[tauri::command]
fn save_password_settings(
    app: AppHandle,
    settings: password::PasswordSettings,
) -> Result<password::PasswordSettings, String> {
    password::save(&app, settings)
}

#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    ocr::copy_text(&text)
}

#[tauri::command]
fn clipboard_text() -> Result<String, String> {
    ocr::read_text()
}

#[tauri::command]
fn rewrite_settings(app: AppHandle) -> text_rewrite::RewriteSettings {
    text_rewrite::get(&app)
}

#[tauri::command]
fn save_rewrite_settings(
    app: AppHandle,
    settings: text_rewrite::RewriteSettings,
) -> Result<text_rewrite::RewriteSettings, String> {
    text_rewrite::save(&app, settings)
}

#[tauri::command]
async fn rewrite_text(
    app: AppHandle,
    text: String,
    formality: String,
    format: String,
    model: Option<String>,
    context: Option<Vec<text_rewrite::RewriteContext>>,
) -> Result<String, String> {
    let model = model.unwrap_or_default();
    let context = context.unwrap_or_default();
    blocking(move || text_rewrite::run(&app, &text, &formality, &format, &model, &context)).await
}

#[tauri::command]
async fn ask_ai(app: AppHandle, prompt: String, model: Option<String>) -> Result<String, String> {
    blocking(move || text_rewrite::ask(&app, &prompt, model.as_deref().unwrap_or_default())).await
}

#[tauri::command]
async fn rewrite_page_context(
    app: AppHandle,
    id: u32,
    selection: bool,
) -> Result<text_rewrite::RewriteContext, String> {
    blocking(move || text_rewrite::page_context(&app, id, selection)).await
}

#[tauri::command]
async fn show_notice(app: AppHandle, window: Window, message: String) {
    undo::notice(&app, &browser_window(&window), &message);
}

#[tauri::command]
async fn reading_stats(app: AppHandle, id: u32) -> Result<tools::ReadingStats, String> {
    blocking(move || tools::page_reading(&app, id)).await
}

#[tauri::command]
async fn network_speed() -> Result<net_speed::NetworkSpeed, String> {
    blocking(|| Ok(net_speed::snapshot())).await
}

#[tauri::command]
async fn run_speed_test(app: AppHandle) -> Result<speed_test::SpeedTestResult, String> {
    blocking(move || speed_test::run(&app)).await
}

#[tauri::command]
async fn cancel_speed_test() {
    speed_test::cancel();
}

#[tauri::command]
fn last_speed_test() -> Option<speed_test::SpeedTestResult> {
    speed_test::last()
}

#[tauri::command]
fn list_prices(app: AppHandle) -> Vec<tools::ProductPrice> {
    tools::list_prices(&app)
}

#[tauri::command]
async fn track_price(app: AppHandle, id: u32) -> Result<tools::ProductPrice, String> {
    blocking(move || tools::track_price(&app, id)).await
}

#[tauri::command]
async fn check_prices(
    app: AppHandle,
    ids: Option<Vec<String>>,
) -> Result<Vec<tools::ProductPrice>, String> {
    blocking(move || tools::check_prices(&app, ids.as_deref())).await
}

#[tauri::command]
fn untrack_price(app: AppHandle, id: String) -> Result<Vec<tools::ProductPrice>, String> {
    prices::untrack_price(&app, &id)
}

#[tauri::command]
async fn check_price(app: AppHandle, id: String) -> Result<Vec<tools::ProductPrice>, String> {
    blocking(move || prices::check_price(&app, &id)).await
}

#[tauri::command]
async fn preview_price_url(url: String) -> Result<tools::ProductPrice, String> {
    blocking(move || prices::preview_url(&url)).await
}

#[tauri::command]
async fn add_price_url(app: AppHandle, url: String) -> Result<Vec<tools::ProductPrice>, String> {
    blocking(move || prices::add_url(&app, &url)).await
}

#[tauri::command]
fn update_tracked_price(
    app: AppHandle,
    patch: prices::TrackedPricePatch,
) -> Result<Vec<tools::ProductPrice>, String> {
    prices::update_tracked(&app, patch)
}

// Saved coupons and gift cards for a site.

#[tauri::command]
fn list_wallet(app: AppHandle) -> wallet::Wallet {
    wallet::list(&app)
}

#[tauri::command]
fn save_wallet_coupon(
    app: AppHandle,
    input: wallet::WalletCouponInput,
) -> Result<wallet::Wallet, String> {
    wallet::save_coupon(&app, input)
}

#[tauri::command]
fn save_wallet_gift_card(
    app: AppHandle,
    input: wallet::WalletGiftCardInput,
) -> Result<wallet::Wallet, String> {
    wallet::save_gift_card(&app, input)
}

#[tauri::command]
fn delete_wallet_item(app: AppHandle, id: String) -> Result<wallet::Wallet, String> {
    wallet::delete_item(&app, &id)
}

#[tauri::command]
fn set_wallet_domain_muted(
    app: AppHandle,
    domain: String,
    muted: bool,
) -> Result<wallet::Wallet, String> {
    wallet::set_muted(&app, &domain, muted)
}

#[tauri::command]
async fn show_wallet_prompt(app: AppHandle, tab_id: u32) -> Result<(), String> {
    blocking(move || wallet::show_prompt(&app, tab_id)).await
}

// Boards: an asset library of pins in nested folders.

#[tauri::command]
fn list_boards(app: AppHandle) -> boards::BoardsSnapshot {
    boards::snapshot(&app)
}

#[tauri::command]
fn create_board_folder(
    app: AppHandle,
    name: String,
    parent_id: Option<String>,
) -> Result<boards::BoardFolder, String> {
    boards::create_folder(&app, &name, parent_id.as_deref())
}

#[tauri::command]
fn rename_board_folder(app: AppHandle, id: String, name: String) -> Result<(), String> {
    boards::rename_folder(&app, &id, &name)
}

#[tauri::command]
fn move_board_folder(app: AppHandle, id: String, parent_id: Option<String>) -> Result<(), String> {
    boards::move_folder(&app, &id, parent_id.as_deref())
}

#[tauri::command]
fn update_board_folder(
    app: AppHandle,
    id: String,
    patch: boards::FolderPatch,
) -> Result<(), String> {
    boards::update_folder(&app, &id, &patch)
}

#[tauri::command]
async fn delete_board_folder(app: AppHandle, id: String) -> Result<usize, String> {
    blocking(move || boards::delete_folder(&app, &id)).await
}

#[tauri::command]
fn duplicate_board_folder(app: AppHandle, id: String) -> Result<boards::BoardFolder, String> {
    boards::duplicate_folder(&app, &id)
}

#[tauri::command]
async fn export_board_folder(app: AppHandle, id: String, dir: String) -> Result<String, String> {
    blocking(move || {
        boards::export_folder(&app, &id, &PathBuf::from(dir))
            .map(|path| path.to_string_lossy().into_owned())
    })
    .await
}

#[tauri::command]
async fn export_pins(app: AppHandle, ids: Vec<String>, dir: String) -> Result<usize, String> {
    blocking(move || boards::export_pins(&app, &ids, &PathBuf::from(dir))).await
}

#[tauri::command]
fn update_pin(app: AppHandle, id: String, patch: boards::PinPatch) -> Result<(), String> {
    boards::update_pin(&app, &id, &patch)
}

#[tauri::command]
fn add_pins_to_folder(app: AppHandle, ids: Vec<String>, folder_id: String) -> Result<(), String> {
    boards::add_pins_to_folder(&app, &ids, &folder_id)
}

#[tauri::command]
fn remove_pins_from_folder(
    app: AppHandle,
    ids: Vec<String>,
    folder_id: String,
) -> Result<(), String> {
    boards::remove_pins_from_folder(&app, &ids, &folder_id)
}

#[tauri::command]
fn move_pins(
    app: AppHandle,
    ids: Vec<String>,
    from: Option<String>,
    to: String,
) -> Result<(), String> {
    boards::move_pins(&app, &ids, from.as_deref(), &to)
}

#[tauri::command]
fn add_pin_tags(app: AppHandle, ids: Vec<String>, tags: Vec<String>) -> Result<(), String> {
    boards::add_pin_tags(&app, &ids, &tags)
}

#[tauri::command]
fn remove_pin_tags(app: AppHandle, ids: Vec<String>, tags: Vec<String>) -> Result<(), String> {
    boards::remove_pin_tags(&app, &ids, &tags)
}

#[tauri::command]
fn rename_board_tag(app: AppHandle, from: String, to: String) -> Result<(), String> {
    boards::rename_tag(&app, &from, &to)
}

#[tauri::command]
fn delete_board_tag(app: AppHandle, name: String) -> Result<(), String> {
    boards::delete_tag(&app, &name)
}

#[tauri::command]
fn trash_pins(app: AppHandle, ids: Vec<String>) -> Result<(), String> {
    boards::trash_pins(&app, &ids)
}

#[tauri::command]
fn restore_pins(app: AppHandle, ids: Vec<String>) -> Result<(), String> {
    boards::restore_pins(&app, &ids)
}

#[tauri::command]
async fn delete_pins_forever(app: AppHandle, ids: Vec<String>) -> Result<(), String> {
    blocking(move || boards::delete_pins_forever(&app, &ids)).await
}

#[tauri::command]
async fn empty_board_trash(app: AppHandle) -> Result<usize, String> {
    blocking(move || boards::empty_trash(&app)).await
}

#[tauri::command]
fn mark_pins_used(app: AppHandle, ids: Vec<String>) -> Result<(), String> {
    boards::mark_used(&app, &ids)
}

#[tauri::command]
async fn pin_page(
    app: AppHandle,
    id: u32,
    folder_id: String,
    full_page: bool,
) -> Result<boards::Pin, String> {
    blocking(move || boards::pin_page(&app, id, &folder_id, full_page)).await
}

#[tauri::command]
async fn pin_region(app: AppHandle, id: u32, folder_id: String) -> Result<boards::Pin, String> {
    blocking(move || boards::pin_region(&app, id, &folder_id)).await
}

#[tauri::command]
async fn pin_element(app: AppHandle, id: u32, folder_id: String) -> Result<boards::Pin, String> {
    blocking(move || boards::pin_element(&app, id, &folder_id)).await
}

#[tauri::command]
async fn pin_link(app: AppHandle, id: u32, folder_id: String) -> Result<boards::Pin, String> {
    blocking(move || boards::pin_link(&app, id, &folder_id)).await
}

#[tauri::command]
async fn pin_images(
    app: AppHandle,
    id: u32,
    folder_id: String,
    urls: Vec<String>,
) -> Result<Vec<boards::Pin>, String> {
    blocking(move || boards::pin_images(&app, id, &folder_id, &urls)).await
}

#[tauri::command]
async fn copy_pin_image(app: AppHandle, id: String) -> Result<(), String> {
    blocking(move || boards::copy_image(&app, &id)).await
}

#[tauri::command]
async fn save_pin_image(app: AppHandle, id: String, path: String) -> Result<(), String> {
    blocking(move || boards::save_image_as(&app, &id, &PathBuf::from(path))).await
}

#[tauri::command]
async fn import_board_items(
    app: AppHandle,
    folder_id: String,
    items: Vec<boards::BoardImportItem>,
) -> Result<boards::BoardImportResult, String> {
    blocking(move || boards::import_items(&app, &folder_id, &items)).await
}

#[tauri::command]
fn start_board_import(
    app: AppHandle,
    paths: Vec<String>,
    folder_id: String,
) -> Result<String, String> {
    boards::start_import(&app, paths, &folder_id)
}

#[tauri::command]
fn import_eagle_library(app: AppHandle, path: String, folder_id: String) -> Result<String, String> {
    boards::import_eagle_library(&app, &path, &folder_id)
}

#[tauri::command]
fn cancel_board_import(job_id: String) {
    boards::cancel_import(&job_id);
}

#[tauri::command]
async fn paste_board_clipboard(
    app: AppHandle,
    folder_id: String,
) -> Result<boards::BoardImportResult, String> {
    blocking(move || boards::paste_clipboard(&app, &folder_id)).await
}

#[tauri::command]
async fn open_pin_file(app: AppHandle, id: String) -> Result<(), String> {
    blocking(move || boards::open_pin_file(&app, &id)).await
}

#[tauri::command]
async fn reveal_pin_file(app: AppHandle, id: String) -> Result<(), String> {
    blocking(move || boards::reveal_pin_file(&app, &id)).await
}

#[tauri::command]
async fn save_pin_file(app: AppHandle, id: String, path: String) -> Result<(), String> {
    blocking(move || boards::save_file_as(&app, &id, &PathBuf::from(path))).await
}

#[tauri::command]
async fn find_deals(
    app: AppHandle,
    id: u32,
    force: Option<bool>,
) -> Result<shopping::ShoppingDeals, String> {
    blocking(move || shopping::find_deals(&app, id, force.unwrap_or(false))).await
}

#[tauri::command]
async fn find_deals_for_product(
    app: AppHandle,
    url: String,
    title: String,
    force: Option<bool>,
) -> Result<shopping::ShoppingDeals, String> {
    blocking(move || shopping::find_deals_for_product(&app, &url, &title, force.unwrap_or(false)))
        .await
}

#[tauri::command]
async fn find_dupes(
    app: AppHandle,
    id: u32,
    force: Option<bool>,
) -> Result<dupes::ShoppingDupes, String> {
    blocking(move || dupes::find_dupes(&app, id, force.unwrap_or(false))).await
}

#[tauri::command]
fn set_coupon_feedback(
    app: AppHandle,
    key: String,
    code: String,
    action: String,
) -> Result<shopping::ShoppingDeals, String> {
    shopping::set_coupon_feedback(&app, &key, &code, &action)
}

#[tauri::command]
async fn find_coupons(
    app: AppHandle,
    id: u32,
    force: Option<bool>,
) -> Result<coupons::CouponSearch, String> {
    blocking(move || coupons::find_coupons(&app, id, force.unwrap_or(false))).await
}

#[tauri::command]
async fn try_coupons(
    app: AppHandle,
    id: u32,
    codes: Vec<String>,
) -> Result<coupons::CouponSearch, String> {
    blocking(move || coupons::try_codes(&app, id, codes)).await
}

#[tauri::command]
fn cancel_coupon_try() {
    coupons::cancel();
}

#[tauri::command]
fn cancel_shopping_search(kind: String, key: String) {
    if matches!(kind.as_str(), "coupons" | "prices" | "dupes") && !key.is_empty() {
        search_stop::request(&kind, &key);
    }
}

#[tauri::command]
fn set_store_coupon_feedback(
    app: AppHandle,
    store: String,
    code: String,
    action: String,
) -> Result<coupons::CouponSearch, String> {
    coupons::set_feedback(&app, &store, &code, &action)
}

#[tauri::command]
async fn detect_coupon_field(app: AppHandle, id: u32) -> Result<coupons::CouponField, String> {
    blocking(move || coupons::detect_field(&app, id)).await
}

#[tauri::command]
fn ai_key_status(app: AppHandle, provider: String) -> secrets::AiKeyStatus {
    secrets::status(&app, &provider)
}

#[tauri::command]
fn set_ai_key(
    app: AppHandle,
    provider: String,
    key: String,
) -> Result<secrets::AiKeyStatus, String> {
    secrets::store_key(&app, &provider, &key)?;
    Ok(secrets::status(&app, &provider))
}

#[tauri::command]
fn clear_ai_key(app: AppHandle, provider: String) -> Result<secrets::AiKeyStatus, String> {
    secrets::clear_key(&app, &provider)?;
    Ok(secrets::status(&app, &provider))
}

#[tauri::command]
async fn test_ai_connection(app: AppHandle) -> Result<(), String> {
    blocking(move || ai::test_connection(&app)).await
}

#[tauri::command]
async fn list_ai_models(app: AppHandle) -> Result<Vec<String>, String> {
    blocking(move || ai::list_models(&app)).await
}

#[tauri::command]
async fn ai_model_prices(
    app: AppHandle,
    ids: Vec<String>,
) -> Result<std::collections::BTreeMap<String, model_prices::ModelPrice>, String> {
    blocking(move || Ok(model_prices::prices(&app, &ids))).await
}

#[tauri::command]
fn install_site(app: AppHandle, id: u32) -> Result<(), String> {
    system::install_site(&app, id)
}

#[tauri::command]
fn open_default_apps() -> Result<(), String> {
    system::open_default_settings()
}

#[tauri::command]
async fn set_viewport(
    app: AppHandle,
    window: Window,
    width: u32,
    height: u32,
    cutout: bool,
    home_bar: bool,
    installed: bool,
    keyboard: bool,
    inset_top: u32,
    inset_right: u32,
    inset_bottom: u32,
    inset_left: u32,
    max_inset_top: u32,
    max_inset_right: u32,
    max_inset_bottom: u32,
    max_inset_left: u32,
    cutout_style: String,
    platform: String,
    user_agent: String,
    navigator_platform: String,
    max_touch_points: u32,
    mobile: bool,
    client_platform: String,
    client_platform_version: String,
    client_model: String,
) {
    tabs::set_viewport(
        &app,
        &browser_window(&window),
        width,
        height,
        cutout,
        home_bar,
        installed,
        keyboard,
        [inset_top, inset_right, inset_bottom, inset_left],
        [
            max_inset_top,
            max_inset_right,
            max_inset_bottom,
            max_inset_left,
        ],
        &cutout_style,
        &platform,
        webview2::PageBrowser {
            user_agent,
            navigator_platform,
            max_touch_points,
            mobile,
            client_platform,
            client_platform_version,
            model: client_model,
        },
    );
}

#[tauri::command]
async fn clear_viewport(app: AppHandle, window: Window) {
    tabs::clear_viewport(&app, &browser_window(&window));
}

#[tauri::command]
fn set_viewport_bar(app: AppHandle, window: Window, height: f64) {
    tabs::set_viewport_bar(&app, &browser_window(&window), height);
}

#[tauri::command]
fn list_rewrite_rules(app: AppHandle) -> Vec<rewrite::RewriteRule> {
    rewrite::list(&app)
}

#[tauri::command]
fn save_rewrite_rules(
    app: AppHandle,
    rules: Vec<rewrite::RewriteRule>,
) -> Result<Vec<rewrite::RewriteRule>, String> {
    rewrite::save(&app, rules)
}

#[tauri::command]
fn installed_browsers() -> Vec<browsers::ExternalBrowser> {
    browsers::installed()
}

#[tauri::command]
fn open_in_browser(kind: String, url: String) -> Result<(), String> {
    browsers::open(&kind, &url)
}

#[tauri::command]
async fn list_cookies(app: AppHandle, id: u32) -> Result<Vec<webview2::SiteCookie>, String> {
    blocking(move || storage::cookies(&app, id)).await
}

#[tauri::command]
async fn set_cookie(app: AppHandle, id: u32, name: String, value: String) -> Result<(), String> {
    blocking(move || storage::set_cookie(&app, id, &name, &value)).await
}

#[tauri::command]
async fn delete_cookie(
    app: AppHandle,
    id: u32,
    name: String,
    domain: String,
    path: String,
) -> Result<(), String> {
    blocking(move || storage::delete_cookie(&app, id, &name, &domain, &path)).await
}

#[tauri::command]
async fn clear_site_data(app: AppHandle, id: u32) -> Result<storage::SiteDataCleared, String> {
    blocking(move || storage::clear_site_data(&app, id)).await
}

#[tauri::command]
async fn list_local_storage(app: AppHandle, id: u32) -> Result<Vec<storage::StoragePair>, String> {
    blocking(move || storage::local_items(&app, id)).await
}

#[tauri::command]
async fn set_local_storage(
    app: AppHandle,
    id: u32,
    key: String,
    value: String,
) -> Result<(), String> {
    blocking(move || storage::set_local(&app, id, &key, &value)).await
}

#[tauri::command]
async fn delete_local_storage(app: AppHandle, id: u32, key: String) -> Result<(), String> {
    blocking(move || storage::delete_local(&app, id, &key)).await
}

#[tauri::command]
async fn set_tab_refresh(app: AppHandle, id: u32, secs: u32, watch: bool) -> Result<(), String> {
    tabs::set_refresh(&app, id, secs, watch)
}

#[tauri::command]
async fn open_reader(app: AppHandle, id: u32) -> Result<(), String> {
    let page = blocking({
        let app = app.clone();
        move || print::extract_page(&app, id)
    })
    .await?;
    page_rules::store_reader(&app, page);
    tabs::navigate(&app, id, "ce://reader")
}

#[tauri::command]
fn reader_page(app: AppHandle) -> Option<print::ExtractedPage> {
    page_rules::reader(&app)
}

#[tauri::command]
async fn show_reader_original(app: AppHandle, webview: tauri::Webview) -> Result<(), String> {
    let id = webview
        .label()
        .strip_prefix("tab-")
        .and_then(|id| id.parse().ok())
        .ok_or("This page is not a tab.")?;
    let url = page_rules::reader(&app)
        .map(|page| page.url)
        .filter(|url| !url.is_empty())
        .ok_or("The original page is no longer available.")?;
    tabs::navigate(&app, id, &url)
}

#[tauri::command]
fn get_settings(app: AppHandle) -> BrowserSettings {
    settings::get(&app)
}

/// Writes pin location, pin status, and toolbar order for built-in tools this profile has not saved yet.
#[tauri::command]
fn ensure_builtin_toolbar(
    app: AppHandle,
    tools: Vec<settings::BuiltinToolbarSeed>,
) -> Result<BrowserSettings, String> {
    let mut current = settings::get(&app);
    if !settings::fill_builtin_toolbar(&mut current, &tools) {
        return Ok(current);
    }
    settings::save(&app, current)
}

#[tauri::command]
fn save_settings(app: AppHandle, settings: BrowserSettings) -> Result<BrowserSettings, String> {
    let saved = settings::save(&app, settings)?;
    if let Err(error) = system::register_browser(&app) {
        eprintln!("file handlers: {error}");
    }
    automation::mcp::sync(&app);
    Ok(saved)
}

/// Print choices for the active profile. Other settings stay as they are.
#[tauri::command]
fn save_print_settings(
    app: AppHandle,
    print_editor: settings::PrintEditorSettings,
) -> Result<BrowserSettings, String> {
    settings::update(&app, |settings| {
        settings.print_editor = print_editor;
    })
}

/// Settings as a new profile gets them, so the settings page can mark changed values.
#[tauri::command]
fn default_settings() -> BrowserSettings {
    let mut settings = BrowserSettings::default().normalize();
    settings::settle_dev_tools(&mut settings, false, !tauri::is_dev());
    settings
}

#[tauri::command]
fn backdrop_support(app: AppHandle) -> backdrop::BackdropSupport {
    backdrop::support(&app)
}

#[tauri::command]
async fn application_path(reveal: bool) -> Result<String, String> {
    blocking(move || {
        let path = std::env::current_exe().map_err(|error| error.to_string())?;
        if reveal {
            files::reveal_path(&path)?;
        }
        Ok(path.to_string_lossy().into_owned())
    })
    .await
}

#[tauri::command]
fn update_status(app: AppHandle) -> update::UpdateStatus {
    update::status(&app)
}

#[tauri::command]
async fn check_for_update(app: AppHandle) -> Result<update::UpdateStatus, String> {
    update::check(&app).await
}

/// Downloads and runs the installer. The browser closes and the new version opens.
#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    update::install(&app).await
}

#[tauri::command]
async fn release_notes(app: AppHandle, version: String) -> Result<update::ReleaseNotes, String> {
    blocking(move || update::release_notes(&app, &version)).await
}

#[tauri::command]
fn default_download_dir(app: AppHandle) -> String {
    BrowserSettings::default()
        .download_dir(&app)
        .to_string_lossy()
        .into_owned()
}

/// A path for `name` in the download folder that no file uses yet.
#[tauri::command]
fn unique_download_path(app: AppHandle, name: String) -> String {
    let dir = settings::get(&app).download_dir(&app);
    files::unique_path(&dir, &name)
        .to_string_lossy()
        .into_owned()
}

#[tauri::command]
fn windows_color_scheme(app: AppHandle) -> String {
    if settings::windows_uses_light(&app) {
        "light".into()
    } else {
        "dark".into()
    }
}

#[tauri::command]
fn set_windows_color_scheme(app: AppHandle, scheme: String) -> Result<String, String> {
    let light = match scheme.as_str() {
        "light" => true,
        "dark" => false,
        _ => return Err("Color scheme must be light or dark.".into()),
    };
    settings::write_windows_color_scheme(light)?;
    webview2::pin_windows_scheme(&app, light);
    settings::notify_windows_color_scheme();
    tabs::apply_page_background(&app);
    let value = if light { "light" } else { "dark" };
    let _ = app.emit("windows-color-scheme", value);
    Ok(value.to_string())
}

#[tauri::command]
fn get_user_styles(app: AppHandle) -> Result<user_styles::UserStyles, String> {
    user_styles::get(&app)
}

#[tauri::command]
fn save_user_styles(app: AppHandle, css: String) -> Result<user_styles::UserStyles, String> {
    user_styles::save(&app, &css)
}

#[tauri::command]
fn reload_user_styles(app: AppHandle) -> Result<user_styles::UserStyles, String> {
    user_styles::reload(&app)
}

#[tauri::command]
fn show_user_styles(app: AppHandle) -> Result<(), String> {
    user_styles::show(&app)
}

#[tauri::command]
fn show_sync_folder(app: AppHandle) -> Result<(), String> {
    sync::show_folder(&app)
}

#[tauri::command]
fn default_user_styles() -> String {
    user_styles::template().to_string()
}

#[tauri::command]
async fn create_sync_folder(app: AppHandle, path: String) -> Result<SyncStatus, String> {
    blocking(move || sync::create(&app, &path)).await
}

#[tauri::command]
async fn select_sync_folder(app: AppHandle, path: String) -> Result<SyncStatus, String> {
    blocking(move || sync::select(&app, &path)).await
}

#[tauri::command]
async fn clear_sync_folder(app: AppHandle) -> Result<SyncStatus, String> {
    blocking(move || sync::clear(&app)).await
}

#[tauri::command]
fn sync_status(app: AppHandle) -> SyncStatus {
    sync::status(&app)
}

#[tauri::command]
fn list_sync_conflicts(app: AppHandle) -> Vec<sync_conflicts::SyncConflict> {
    sync_conflicts::list(&app)
}

#[tauri::command]
async fn resolve_sync_conflict(app: AppHandle, id: String, choice: String) -> Result<(), String> {
    blocking(move || sync_conflicts::resolve(&app, &id, &choice)).await
}

#[tauri::command]
async fn clean_sync_overlaps(app: AppHandle) -> Result<(), String> {
    blocking(move || sync_conflicts::clean(&app)).await
}

#[tauri::command]
async fn export_profile_archive(
    app: AppHandle,
    path: String,
    password: String,
) -> Result<(), String> {
    blocking(move || profile_archive::export_archive(&app, std::path::Path::new(&path), &password))
        .await
}

#[tauri::command]
async fn import_profile_archive(
    app: AppHandle,
    path: String,
    password: String,
) -> Result<profile_archive::ImportedProfile, String> {
    let notify = app.clone();
    let imported = blocking(move || {
        profile_archive::import_archive(&app, std::path::Path::new(&path), &password)
    })
    .await?;
    let _ = notify.emit("profiles-changed", profiles::list(&notify));
    Ok(imported)
}

#[tauri::command]
async fn search_history(
    app: AppHandle,
    query: String,
) -> Result<Vec<history_index::HistoryHit>, String> {
    blocking(move || Ok(history_index::search(&app, &query))).await
}

#[tauri::command]
async fn check_bookmark_health(
    app: AppHandle,
) -> Result<bookmark_health::BookmarkHealthReport, String> {
    blocking(move || bookmark_health::check(&app)).await
}

fn publish_profiles(app: &AppHandle, profiles: Vec<ProfileInfo>) -> Vec<ProfileInfo> {
    let _ = app.emit("profiles-changed", &profiles);
    profiles
}

#[tauri::command]
fn list_profiles(app: AppHandle) -> Vec<ProfileInfo> {
    profiles::list(&app)
}

#[tauri::command]
fn create_profile(app: AppHandle, name: String) -> Result<Vec<ProfileInfo>, String> {
    profiles::create(&app, &name).map(|profiles| publish_profiles(&app, profiles))
}

#[tauri::command]
fn import_style_metrics(app: AppHandle, profile_id: String) -> Result<BrowserSettings, String> {
    settings::import_style_metrics(&app, &profile_id)
}

#[tauri::command]
async fn copy_profile(
    app: AppHandle,
    id: String,
    name: String,
    parts: Vec<String>,
) -> Result<Vec<ProfileInfo>, String> {
    let notify = app.clone();
    blocking(move || profiles::copy(&app, &id, &name, &parts))
        .await
        .map(|profiles| publish_profiles(&notify, profiles))
}

#[tauri::command]
fn open_profile(id: String) -> Result<(), String> {
    profiles::open(&id)
}

#[tauri::command]
fn install_profile_shortcut(app: AppHandle, id: String) -> Result<Vec<ProfileInfo>, String> {
    profiles::install_shortcut_for(&app, &id).map(|profiles| publish_profiles(&app, profiles))
}

#[tauri::command]
fn save_profile_shortcut(app: AppHandle, id: String, path: String) -> Result<(), String> {
    profiles::save_shortcut(&app, &id, std::path::Path::new(&path))
}

#[tauri::command]
async fn delete_profile(app: AppHandle, id: String) -> Result<Vec<ProfileInfo>, String> {
    let notify = app.clone();
    blocking(move || profiles::delete(&app, &id))
        .await
        .map(|profiles| publish_profiles(&notify, profiles))
}

#[tauri::command]
fn list_profile_icons() -> Vec<ProfileIconChoice> {
    profiles::icon_choices()
}

#[tauri::command]
fn list_profile_icon_colors() -> Vec<ProfileIconChoice> {
    profiles::icon_color_choices()
}

#[tauri::command]
fn set_profile_icon(
    app: AppHandle,
    id: String,
    icon_id: String,
    path: Option<String>,
) -> Result<Vec<ProfileInfo>, String> {
    let profiles = profiles::set_icon(&app, &id, &icon_id, path.as_deref());
    if id == profiles::active_id() {
        if let Some(window) = app.get_window(tabs::WINDOW) {
            profiles::apply_window_icon(&app, &window);
        }
    }
    profiles.map(|profiles| publish_profiles(&app, profiles))
}

#[tauri::command]
fn set_profile_icon_color(
    app: AppHandle,
    id: String,
    color_id: String,
) -> Result<Vec<ProfileInfo>, String> {
    let profiles = profiles::set_icon_color(&app, &id, &color_id);
    if id == profiles::active_id() {
        if let Some(window) = app.get_window(tabs::WINDOW) {
            profiles::apply_window_icon(&app, &window);
        }
    }
    profiles.map(|profiles| publish_profiles(&app, profiles))
}

#[tauri::command]
fn pin_profile_taskbar(app: AppHandle, id: String) -> Result<Vec<ProfileInfo>, String> {
    profiles::pin_taskbar(&app, &id).map(|profiles| publish_profiles(&app, profiles))
}

#[tauri::command]
fn unpin_profile_taskbar(app: AppHandle, id: String) -> Result<Vec<ProfileInfo>, String> {
    profiles::unpin_taskbar(&app, &id).map(|profiles| publish_profiles(&app, profiles))
}

// Agent. Runs work on their own threads; these commands start, steer and read them.

#[tauri::command]
fn agent_start(
    app: AppHandle,
    tab_id: u32,
    goal: String,
    options: Option<automation::agent::StartOptions>,
) -> Result<u32, String> {
    automation::agent::start_with(&app, tab_id, &goal, options.unwrap_or_default())
}

#[tauri::command]
fn agent_continue(
    app: AppHandle,
    run_id: u32,
    text: String,
    tab_id: Option<u32>,
    attachments: Option<Vec<automation::agent::AgentAttachment>>,
) -> Result<(), String> {
    automation::agent::continue_run(
        &app,
        run_id,
        &text,
        tab_id,
        attachments.as_deref().unwrap_or(&[]),
    )
}

#[tauri::command]
fn agent_set_autonomy(app: AppHandle, run_id: u32, autonomy: String) -> Result<(), String> {
    automation::agent::set_autonomy(&app, run_id, &autonomy)
}

#[tauri::command]
fn agent_set_access(
    app: AppHandle,
    run_id: u32,
    access: automation::agent::AgentAccess,
) -> Result<(), String> {
    automation::agent::set_access(&app, run_id, access)
}

#[tauri::command]
fn list_desktop_windows() -> Vec<automation::desktop::DesktopWindow> {
    automation::desktop::list_windows()
}

#[tauri::command]
fn list_desktop_programs() -> Vec<automation::desktop_programs::DesktopProgramRef> {
    automation::desktop_programs::list()
}

#[tauri::command]
fn agent_update_plan(
    app: AppHandle,
    run_id: u32,
    plan: Vec<automation::agent::PlanItem>,
) -> Result<(), String> {
    automation::agent::update_plan(&app, run_id, plan)
}

#[tauri::command]
fn agent_allow_risk(app: AppHandle, run_id: u32, risk: String) -> Result<(), String> {
    automation::agent::allow_risk(&app, run_id, &risk)
}

#[tauri::command]
fn agent_cockpit(app: AppHandle, run_id: u32, action: String) -> Result<(), String> {
    automation::agent::cockpit(&app, run_id, &action)
}

#[tauri::command]
fn agent_delete_run(app: AppHandle, run_id: u32) {
    automation::agent::delete(&app, run_id);
}

#[tauri::command]
fn agent_run(run_id: u32) -> Option<automation::agent::AgentRun> {
    automation::agent::run_detail(run_id)
}

#[tauri::command]
async fn agent_save_flow(app: AppHandle, window: Window, run_id: u32) -> Result<String, String> {
    let id = automation::agent::save_flow(&app, run_id)?;
    automation::flows::open_page(&app, &browser_window(&window), Some(&format!("flow={id}")))?;
    Ok(id)
}

#[tauri::command]
fn agent_memory(app: AppHandle) -> Vec<automation::agent::memory::MemoryItem> {
    automation::agent::memory::list(&app)
}

#[tauri::command]
fn agent_memory_save(
    app: AppHandle,
    item: automation::agent::memory::MemoryItem,
) -> Result<automation::agent::memory::MemoryItem, String> {
    automation::agent::memory::save(&app, item)
}

#[tauri::command]
fn agent_memory_delete(app: AppHandle, id: String) {
    automation::agent::memory::delete(&app, &id);
}

#[tauri::command]
fn agent_rate_step(
    app: AppHandle,
    run_id: u32,
    step_index: usize,
    rating: i8,
    note: String,
    save_correction: bool,
) -> Result<automation::agent::AgentRun, String> {
    automation::agent::rate_step(&app, run_id, step_index, rating, note, save_correction)
}

#[tauri::command]
fn agent_set_run_gold(
    app: AppHandle,
    run_id: u32,
    gold: bool,
) -> Result<automation::agent::AgentRun, String> {
    automation::agent::set_run_gold(&app, run_id, gold)
}

#[tauri::command]
fn agent_preview_prompt_context(
    app: AppHandle,
    url: String,
    goal: String,
) -> automation::agent::memory::PromptMemorySelection {
    automation::agent::preview_prompt_context(&app, &url, &goal)
}

#[tauri::command]
async fn agent_pick_target(
    app: AppHandle,
    tab_id: u32,
    mode: String,
) -> Result<Option<automation::driver::AgentPickedTarget>, String> {
    blocking(move || automation::driver::pick_target(&app, tab_id, &mode)).await
}

#[tauri::command]
fn agent_set_assertions(
    app: AppHandle,
    run_id: u32,
    assertions: Vec<automation::assert::AssertionSpec>,
) -> Result<automation::agent::AgentRun, String> {
    automation::agent::set_assertions(&app, run_id, assertions)
}

#[tauri::command]
async fn agent_run_assertions(
    app: AppHandle,
    run_id: u32,
    one: Option<automation::assert::AssertionSpec>,
) -> Result<Vec<automation::assert::AssertionResult>, String> {
    blocking(move || automation::agent::run_assertions(&app, run_id, one)).await
}

#[tauri::command]
async fn agent_draft_playbook(
    app: AppHandle,
    run_id: u32,
    step_indices: Option<Vec<usize>>,
    use_ai: bool,
) -> Result<automation::playbook::PlaybookDraft, String> {
    blocking(move || automation::agent::draft_playbook(&app, run_id, step_indices, use_ai)).await
}

#[tauri::command]
fn agent_promote_playbook(
    app: AppHandle,
    run_id: u32,
    draft: automation::playbook::PlaybookDraft,
) -> Result<automation::flows::Flow, String> {
    automation::agent::promote_playbook(&app, run_id, draft)
}

#[tauri::command]
async fn agent_capture_diagnostics(
    app: AppHandle,
    tab_id: u32,
) -> Result<automation::agent::AgentDiagnostics, String> {
    blocking(move || Ok(automation::agent::capture_diagnostics(&app, tab_id))).await
}

#[tauri::command]
fn agent_audit_log(
    app: AppHandle,
    limit: Option<usize>,
    tab: Option<u32>,
    since: Option<u64>,
) -> Vec<automation::AuditEntry> {
    automation::read_audit_log(&app, limit.unwrap_or(80), tab, since)
}

#[tauri::command]
async fn agent_fork_run(
    app: AppHandle,
    run_id: u32,
    step_index: usize,
    options: automation::agent::ForkOptions,
) -> Result<u32, String> {
    blocking(move || automation::agent::fork_at(&app, run_id, step_index, options)).await
}

#[tauri::command]
async fn agent_demo_start(
    app: AppHandle,
    tab_id: u32,
    goal: String,
    scope: Option<String>,
    tab_ids: Option<Vec<u32>>,
) -> Result<automation::recorder::AgentDemoState, String> {
    let scope = scope.unwrap_or_default();
    let tab_ids = tab_ids.unwrap_or_default();
    blocking(move || {
        automation::recorder::start_demonstration(&app, tab_id, &goal, &scope, &tab_ids)
    })
    .await
}

#[tauri::command]
async fn agent_demo_stop(
    app: AppHandle,
    options: automation::recorder::DemoDistillOptions,
) -> Result<Option<automation::recorder::DistilledDemo>, String> {
    blocking(move || automation::recorder::stop_demonstration(&app, options)).await
}

#[tauri::command]
fn agent_demo_current() -> Option<automation::recorder::AgentDemoState> {
    automation::recorder::current_demonstration()
}

#[tauri::command]
fn agent_training_summary(app: AppHandle) -> automation::agent::training::TrainingSummary {
    automation::agent::training::summary(&app)
}

#[tauri::command]
fn agent_list_preferences(app: AppHandle) -> Vec<automation::agent::training::PreferencePair> {
    automation::agent::training::list_preferences(&app)
}

#[tauri::command]
fn agent_delete_preference(app: AppHandle, id: String) -> bool {
    automation::agent::training::delete_preference(&app, &id)
}

#[tauri::command]
fn agent_preview_scrub(
    app: AppHandle,
    run_ids: Vec<u32>,
) -> automation::agent::training::ScrubPreview {
    automation::agent::training::preview_scrub(&app, &run_ids)
}

#[tauri::command]
fn agent_export_dataset(
    app: AppHandle,
    kind: String,
    format: String,
    run_ids: Vec<u32>,
    pair_ids: Vec<String>,
    path: String,
) -> Result<automation::agent::training::DatasetExportResult, String> {
    if kind == "dpo" {
        automation::agent::training::export_dpo_jsonl(&app, &pair_ids, &path)
    } else {
        automation::agent::training::export_sft_jsonl(&app, &format, &run_ids, &path)
    }
}

#[tauri::command]
fn agent_export_finetune_bundle(
    app: AppHandle,
    dir_path: String,
    base_model: String,
    run_ids: Vec<u32>,
) -> Result<automation::agent::training::BundleExportResult, String> {
    automation::agent::training::export_finetune_bundle(&app, &dir_path, &base_model, &run_ids)
}

fn resolve_playbook_export_flow(
    app: &AppHandle,
    flow_id: Option<String>,
    run_id: Option<u32>,
) -> Result<automation::flows::Flow, String> {
    if let Some(id) = flow_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        automation::flows::flow(app, id).ok_or_else(|| "Flow not found.".to_string())
    } else if let Some(rid) = run_id {
        automation::agent::flow_for_export(rid)
    } else {
        Err("Choose a flow or run to export.".into())
    }
}

#[tauri::command]
fn agent_stop_children(app: AppHandle, parent_id: u32) -> usize {
    automation::agent::stop_children(&app, parent_id)
}

#[tauri::command]
fn agent_steer_helpers(app: AppHandle, parent_id: u32, text: String) -> usize {
    automation::agent::steer_helpers(&app, parent_id, &text)
}

#[tauri::command]
async fn agent_start_arena(
    app: AppHandle,
    tab_id: u32,
    goal: String,
    entries: Vec<automation::agent::ArenaEntry>,
    mode: String,
    options: Option<automation::agent::StartOptions>,
) -> Result<automation::agent::ArenaSession, String> {
    blocking(move || automation::agent::start_arena(&app, tab_id, &goal, entries, &mode, options))
        .await
}

#[tauri::command]
fn agent_stop_arena(app: AppHandle, arena_id: String) -> usize {
    automation::agent::stop_arena(&app, &arena_id)
}

#[tauri::command]
fn agent_pick_arena_winner(
    app: AppHandle,
    arena_id: String,
    winner_run_id: u32,
    close_losers: bool,
) -> Result<(), String> {
    automation::agent::pick_arena_winner(&app, &arena_id, winner_run_id, close_losers)
}

#[tauri::command]
async fn list_ai_models_for_provider(
    app: AppHandle,
    provider: String,
) -> Result<Vec<String>, String> {
    blocking(move || ai::list_models_for_provider(&app, &provider)).await
}

#[tauri::command]
fn agent_eval_list(app: AppHandle) -> Vec<automation::agent::evals::EvalSuite> {
    automation::agent::evals::list_suites(&app)
}

#[tauri::command]
fn agent_eval_save_suite(
    app: AppHandle,
    suite: automation::agent::evals::EvalSuite,
) -> Result<automation::agent::evals::EvalSuite, String> {
    automation::agent::evals::save_suite(&app, suite)
}

#[tauri::command]
fn agent_eval_delete_suite(app: AppHandle, id: String) -> Result<bool, String> {
    automation::agent::evals::delete_suite(&app, &id)
}

#[tauri::command]
fn agent_eval_promote_run(
    app: AppHandle,
    run_id: u32,
    suite_id: String,
) -> Result<automation::agent::evals::EvalSuite, String> {
    automation::agent::evals::promote_run_to_case(&app, run_id, &suite_id)
}

#[tauri::command]
fn agent_eval_start(
    app: AppHandle,
    suite_id: String,
    targets: Vec<ai::ModelTarget>,
) -> Result<automation::agent::evals::EvalRun, String> {
    automation::agent::evals::start_eval_run(&app, &suite_id, targets)
}

#[tauri::command]
fn agent_eval_stop(app: AppHandle, eval_run_id: String) -> Result<(), String> {
    automation::agent::evals::stop_eval_run(&app, &eval_run_id)
}

#[tauri::command]
fn agent_eval_results(
    app: AppHandle,
    suite_id: Option<String>,
) -> Vec<automation::agent::evals::EvalRun> {
    automation::agent::evals::list_eval_runs(&app, suite_id.as_deref())
}

#[tauri::command]
fn agent_promote_schedule(
    app: AppHandle,
    run_id: u32,
    request: automation::flows::SchedulePromotionRequest,
) -> Result<automation::flows::Flow, String> {
    automation::agent::promote_schedule(&app, run_id, request)
}

#[tauri::command]
fn preview_cron_times(cron: String, count: Option<usize>) -> Result<Vec<u64>, String> {
    automation::scheduler::preview_cron(&cron, count.unwrap_or(3))
}

#[tauri::command]
async fn playbook_export_preview(
    app: AppHandle,
    flow_id: Option<String>,
    run_id: Option<u32>,
) -> Result<automation::playbook_io::PlaybookExportPreview, String> {
    blocking(move || {
        let flow = resolve_playbook_export_flow(&app, flow_id, run_id)?;
        Ok(automation::playbook_io::export_preview(&app, &flow))
    })
    .await
}

#[tauri::command]
async fn playbook_export(
    app: AppHandle,
    flow_id: Option<String>,
    run_id: Option<u32>,
    path: String,
    format: String,
) -> Result<String, String> {
    blocking(move || {
        let flow = resolve_playbook_export_flow(&app, flow_id, run_id)?;
        automation::playbook_io::export_to_path(&app, &flow, &path, &format)
    })
    .await
}

#[tauri::command]
async fn playbook_import_preview(
    app: AppHandle,
    path: String,
) -> Result<automation::playbook_io::PlaybookImportPreview, String> {
    blocking(move || automation::playbook_io::import_preview(&app, &path)).await
}

#[tauri::command]
async fn playbook_import_commit(
    app: AppHandle,
    bundle: automation::playbook_io::PlaybookBundle,
    variable_overrides: std::collections::BTreeMap<String, String>,
    enable_triggers: bool,
) -> Result<automation::flows::Flow, String> {
    blocking(move || {
        automation::playbook_io::import_commit(&app, bundle, variable_overrides, enable_triggers)
    })
    .await
}

#[tauri::command]
fn agent_stop(app: AppHandle, run_id: u32) {
    automation::agent::stop(&app, run_id);
}

#[tauri::command]
fn agent_stop_desktop(app: AppHandle) -> bool {
    automation::agent::stop_desktop(&app)
}

#[tauri::command]
fn agent_answer(app: AppHandle, run_id: u32, approval_id: u32, allow: bool) {
    automation::agent::answer(&app, run_id, approval_id, allow);
}

#[tauri::command]
fn agent_answer_dialog(
    app: AppHandle,
    run_id: u32,
    accept: bool,
    text: Option<String>,
) -> Result<(), String> {
    let tab = automation::agent::run_tab(run_id).ok_or("That run was removed.")?;
    automation::dialog::answer(&app, tab, accept, text.as_deref().unwrap_or(""))
}

#[tauri::command]
fn agent_reply(
    app: AppHandle,
    run_id: u32,
    text: String,
    attachments: Option<Vec<automation::agent::AgentAttachment>>,
) -> Result<(), String> {
    automation::agent::reply(&app, run_id, &text, attachments.as_deref().unwrap_or(&[]))
}

#[tauri::command]
fn agent_edit_message(
    app: AppHandle,
    run_id: u32,
    step_index: Option<u32>,
    text: String,
) -> Result<(), String> {
    automation::agent::edit_message(&app, run_id, step_index, &text)
}

#[tauri::command]
fn read_attachment_file(path: String) -> Result<automation::agent::AgentAttachment, String> {
    automation::agent::read_attachment_file(&path)
}

#[tauri::command]
fn agent_take_over(app: AppHandle, run_id: u32) {
    automation::agent::take_over(&app, run_id);
}

#[tauri::command]
fn agent_resume(app: AppHandle, run_id: u32) {
    automation::agent::resume(&app, run_id);
}

#[tauri::command]
fn agent_runs() -> Vec<automation::agent::AgentRun> {
    automation::agent::runs()
}

#[tauri::command]
fn agent_clear(app: AppHandle) {
    automation::agent::clear(&app);
}

#[tauri::command]
async fn agent_show_tab(app: AppHandle, tab_id: u32) -> Result<(), String> {
    tabs::unshelve(&app, tab_id)
}

#[tauri::command]
async fn toggle_agent_panel(
    app: AppHandle,
    window: Window,
    open: Option<bool>,
) -> Result<bool, String> {
    automation::panel::toggle(&app, &browser_window(&window), open)
}

#[tauri::command]
async fn toggle_automation_panel(
    app: AppHandle,
    window: Window,
    open: Option<bool>,
) -> Result<bool, String> {
    automation::panel::toggle_automations(&app, &browser_window(&window), open)
}

#[tauri::command]
async fn toggle_scripting_panel(
    app: AppHandle,
    window: Window,
    open: Option<bool>,
) -> Result<bool, String> {
    automation::panel::toggle_scripting(&app, &browser_window(&window), open)
}

#[tauri::command]
async fn open_scripting_window(app: AppHandle, window: Window) -> Result<(), String> {
    automation::panel::open_scripting_window(&app, &browser_window(&window))
}

#[tauri::command]
async fn toggle_console_panel(
    app: AppHandle,
    window: Window,
    open: Option<bool>,
) -> Result<bool, String> {
    automation::panel::toggle_console(&app, &browser_window(&window), open)
}

#[tauri::command]
async fn toggle_shopping_panel(
    app: AppHandle,
    window: Window,
    open: Option<bool>,
) -> Result<bool, String> {
    automation::panel::toggle_shopping(&app, &browser_window(&window), open)
}

#[tauri::command]
async fn open_console_window(app: AppHandle, window: Window) -> Result<(), String> {
    automation::panel::open_console_window(&app, &browser_window(&window))
}

#[tauri::command]
async fn console_arm(app: AppHandle, window: String, tab_id: u32) -> Result<(), String> {
    blocking(move || page_console::arm(&app, &window, tab_id)).await
}

#[tauri::command]
async fn console_disarm(app: AppHandle, window: String) -> Result<(), String> {
    blocking(move || page_console::disarm(&app, &window)).await
}

#[tauri::command]
async fn console_evaluate(
    app: AppHandle,
    tab_id: u32,
    expression: String,
) -> Result<page_console::ConsoleEvaluation, String> {
    blocking(move || page_console::evaluate(&app, tab_id, &expression)).await
}

#[tauri::command]
async fn console_properties(
    app: AppHandle,
    tab_id: u32,
    object_id: String,
) -> Result<Vec<page_console::ConsoleProperty>, String> {
    blocking(move || page_console::properties(&app, tab_id, &object_id)).await
}

#[tauri::command]
async fn console_complete(
    app: AppHandle,
    tab_id: u32,
    expression: String,
) -> Result<Vec<String>, String> {
    blocking(move || page_console::complete(&app, tab_id, &expression)).await
}

#[tauri::command]
async fn console_json(app: AppHandle, tab_id: u32, object_id: String) -> Result<String, String> {
    blocking(move || page_console::json_of(&app, tab_id, &object_id)).await
}

#[tauri::command]
async fn console_reveal(app: AppHandle, tab_id: u32, object_id: String) -> Result<(), String> {
    blocking(move || page_console::reveal(&app, tab_id, &object_id)).await
}

#[tauri::command]
async fn console_pick(app: AppHandle, tab_id: u32, enabled: bool) -> Result<bool, String> {
    blocking(move || page_console::pick(&app, tab_id, enabled)).await
}

#[tauri::command]
async fn resize_agent_panel(app: AppHandle, window: Window) -> Result<(), String> {
    let window = browser_window(&window);
    blocking(move || automation::panel::track_resize(&app, &window)).await
}

#[tauri::command]
async fn set_agent_panel_width(app: AppHandle, window: Window, width: f64) -> Result<(), String> {
    automation::panel::set_width(&app, &browser_window(&window), tabs::AGENT_PANEL_ID, width)
}

#[tauri::command]
async fn collapse_side_panel(
    app: AppHandle,
    window: Window,
    id: String,
    collapsed: Option<bool>,
) -> Result<(), String> {
    let window = browser_window(&window);
    let next = collapsed.unwrap_or_else(|| {
        !tabs::dock_entry(&app, &window, &id).is_some_and(|entry| entry.collapsed)
    });
    if !next && panel_startup::recovering() && tabs::extension_id_of(&id).is_some() {
        return Err(panel_startup::RECOVERY_MESSAGE.into());
    }
    tabs::set_dock_collapsed(&app, &window, &id, next);
    Ok(())
}

#[tauri::command]
async fn close_side_panel(app: AppHandle, window: Window, id: String) -> Result<(), String> {
    tabs::close_dock_panel(&app, &browser_window(&window), &id);
    Ok(())
}

#[tauri::command]
async fn pin_side_panel(
    app: AppHandle,
    window: Window,
    id: String,
    pinned: bool,
) -> Result<(), String> {
    let window = browser_window(&window);
    if !tabs::dock_contains(&app, &window, &id) {
        return Err("That panel is not open on this tab.".into());
    }
    tabs::set_dock_pinned(&app, &window, &id, pinned);
    Ok(())
}

#[tauri::command]
async fn set_side_panel_edge(
    app: AppHandle,
    window: Window,
    id: String,
    side: String,
) -> Result<(), String> {
    if id == tabs::AGENT_PANEL_ID {
        return automation::panel::set_agent_edge(&app, &browser_window(&window), &side);
    }
    let Some(extension_id) = tabs::extension_id_of(&id).map(str::to_string) else {
        return Err("That panel stays on its edge.".into());
    };
    host_extensions::set_extension_panel_side(&app, &browser_window(&window), &extension_id, &side)
}

#[tauri::command]
async fn resize_side_panel(app: AppHandle, window: Window, id: String) -> Result<(), String> {
    let window = browser_window(&window);
    blocking(move || automation::panel::track_panel_resize(&app, &window, &id)).await
}

#[tauri::command]
async fn reorder_side_panel(app: AppHandle, window: Window, id: String) -> Result<(), String> {
    let window = browser_window(&window);
    blocking(move || automation::panel::track_reorder(&app, &window, &id)).await
}

#[tauri::command]
async fn nudge_side_panel(
    app: AppHandle,
    window: Window,
    id: String,
    delta: f64,
) -> Result<(), String> {
    let window = browser_window(&window);
    let current = tabs::dock_entry(&app, &window, &id)
        .filter(|entry| !entry.collapsed)
        .map(|entry| entry.width)
        .unwrap_or(0.0);
    if current <= 0.0 {
        return Ok(());
    }
    automation::panel::set_width(&app, &window, &id, current + delta)
}

#[tauri::command]
fn panel_ready(app: AppHandle, webview: Webview) {
    tabs::mark_panel_view_ready(&app, webview.label());
}

#[tauri::command]
fn automation_secret_names(app: AppHandle) -> Vec<String> {
    secrets::vault_names(&app)
}

#[tauri::command]
fn set_automation_secret(
    app: AppHandle,
    name: String,
    value: String,
) -> Result<Vec<String>, String> {
    secrets::vault_store(&app, &name, &value)?;
    Ok(secrets::vault_names(&app))
}

#[tauri::command]
fn clear_automation_secret(app: AppHandle, name: String) -> Result<Vec<String>, String> {
    secrets::vault_clear(&app, &name)?;
    Ok(secrets::vault_names(&app))
}

// MCP server.

#[tauri::command]
fn mcp_status(app: AppHandle) -> automation::mcp::McpStatus {
    automation::mcp::status(&app)
}

#[tauri::command]
fn regenerate_mcp_token(app: AppHandle) -> Result<automation::mcp::McpStatus, String> {
    automation::mcp::regenerate_token(&app)
}

// Flows and the recorder. Runs work on their own threads.

#[tauri::command]
fn automations_snapshot(app: AppHandle) -> automation::flows::AutomationsSnapshot {
    automation::flows::snapshot(&app)
}

#[tauri::command]
fn save_flow(
    app: AppHandle,
    flow: automation::flows::Flow,
) -> Result<automation::flows::Flow, String> {
    automation::flows::save(&app, flow)
}

#[tauri::command]
fn delete_flow(app: AppHandle, id: String) -> Result<(), String> {
    automation::flows::delete(&app, &id)
}

#[tauri::command]
fn run_flow(
    app: AppHandle,
    id: String,
    tab_id: Option<u32>,
    options: Option<automation::flows::RunOptions>,
) -> Result<u32, String> {
    automation::flows::run_part(&app, &id, tab_id, "manual", options.unwrap_or_default())
}

#[tauri::command]
fn flow_run_shot(app: AppHandle, run_id: u32, index: usize) -> Option<String> {
    automation::flows::run_shot(&app, run_id, index)
}

#[tauri::command]
fn duplicate_flow(app: AppHandle, id: String) -> Result<automation::flows::Flow, String> {
    automation::flows::duplicate(&app, &id)
}

#[tauri::command]
fn export_flow(app: AppHandle, id: String, path: String) -> Result<(), String> {
    automation::flows::export(&app, &id, &path)
}

#[tauri::command]
fn import_flow(app: AppHandle, path: String) -> Result<automation::flows::Flow, String> {
    automation::flows::import(&app, &path)
}

#[tauri::command]
fn set_flow_paused(app: AppHandle, id: String, paused: bool) -> Result<(), String> {
    automation::flows::set_paused(&app, &id, paused)
}

#[tauri::command]
async fn flow_pick_target(
    app: AppHandle,
    tab_id: u32,
) -> Result<Option<automation::flows::FlowTarget>, String> {
    blocking(move || automation::flows::pick_target(&app, tab_id)).await
}

#[tauri::command]
async fn flow_test_target(
    app: AppHandle,
    tab_id: u32,
    target: automation::flows::FlowTarget,
) -> Result<automation::flows::TargetTest, String> {
    blocking(move || automation::flows::test_target(&app, tab_id, &target)).await
}

#[tauri::command]
fn stop_flow_run(app: AppHandle, run_id: u32) {
    automation::flows::stop_run(&app, run_id);
}

#[tauri::command]
fn clear_flow_runs(app: AppHandle) {
    automation::flows::clear_runs(&app);
}

#[tauri::command]
async fn start_flow_recording(
    app: AppHandle,
    tab_id: u32,
    flow_id: Option<String>,
) -> Result<(), String> {
    blocking(move || automation::recorder::start(&app, tab_id, flow_id.as_deref())).await
}

#[tauri::command]
fn recording_remove_step(app: AppHandle, index: usize) -> Result<(), String> {
    automation::recorder::remove_step(&app, index)
}

#[tauri::command]
async fn stop_flow_recording(app: AppHandle, save: bool) -> Result<Option<String>, String> {
    blocking(move || automation::recorder::stop(&app, save)).await
}

#[tauri::command]
fn flow_playwright(app: AppHandle, id: String) -> Result<String, String> {
    automation::flows::playwright(&app, &id)
}

#[tauri::command]
fn flow_step_control(app: AppHandle, run_id: u32, action: String) -> Result<(), String> {
    automation::flows::step_control(&app, run_id, &action)
}

#[tauri::command]
fn flow_set_breakpoints(run_id: u32, indices: Vec<usize>) {
    automation::flows::set_breakpoints(run_id, indices);
}

#[tauri::command]
async fn open_automations(
    app: AppHandle,
    window: Window,
    section: Option<String>,
) -> Result<(), String> {
    let label = browser_window(&window);
    automation::flows::open_page(&app, &label, section.as_deref())
}

// Extraction and datasets. Reading pages waits on the main thread, so these block off it.

#[tauri::command]
async fn extract_pick(
    app: AppHandle,
    tab_id: u32,
) -> Result<Option<automation::extract::ExtractPick>, String> {
    blocking(move || automation::extract::pick(&app, tab_id)).await
}

#[tauri::command]
async fn extract_pick_save(
    app: AppHandle,
    tab_id: u32,
    options: automation::extract::ExtractOptions,
) -> Result<Option<automation::extract::DatasetInfo>, String> {
    blocking(move || automation::extract::pick_and_save(&app, tab_id, &options)).await
}

#[tauri::command]
async fn extract_run(
    app: AppHandle,
    tab_id: u32,
    spec: automation::extract::ExtractSpec,
    options: automation::extract::ExtractOptions,
) -> Result<automation::extract::DatasetInfo, String> {
    blocking(move || automation::extract::run(&app, tab_id, &spec, &options)).await
}

#[tauri::command]
async fn extract_ai(
    app: AppHandle,
    tab_id: u32,
    instruction: String,
    options: automation::extract::ExtractOptions,
) -> Result<automation::extract::DatasetInfo, String> {
    blocking(move || automation::extract::ai(&app, tab_id, &instruction, &options)).await
}

#[tauri::command]
async fn extract_crawl(
    app: AppHandle,
    urls: Vec<String>,
    spec: Option<automation::extract::ExtractSpec>,
    instruction: String,
    name: String,
) -> Result<automation::extract::DatasetInfo, String> {
    blocking(move || automation::extract::crawl(&app, &urls, spec.as_ref(), &instruction, &name))
        .await
}

#[tauri::command]
async fn extract_sniff(
    app: AppHandle,
    tab_id: u32,
) -> Result<Vec<automation::extract::SniffedEndpoint>, String> {
    blocking(move || automation::extract::sniff(&app, tab_id)).await
}

#[tauri::command]
async fn extract_endpoint(
    app: AppHandle,
    tab_id: u32,
    url: String,
    name: String,
) -> Result<automation::extract::DatasetInfo, String> {
    blocking(move || automation::extract::endpoint(&app, tab_id, &url, &name)).await
}

#[tauri::command]
fn get_dataset(app: AppHandle, id: String) -> Result<automation::extract::Dataset, String> {
    automation::extract::get(&app, &id)
}

#[tauri::command]
fn delete_dataset(app: AppHandle, id: String) -> Result<(), String> {
    automation::extract::delete(&app, &id)
}

#[tauri::command]
fn rename_dataset(app: AppHandle, id: String, name: String) -> Result<(), String> {
    automation::extract::rename(&app, &id, &name)
}

#[tauri::command]
fn copy_dataset(app: AppHandle, id: String, format: String) -> Result<(), String> {
    automation::extract::copy(&app, &id, &format)
}

#[tauri::command]
async fn export_dataset(
    app: AppHandle,
    id: String,
    format: String,
    path: String,
) -> Result<(), String> {
    blocking(move || automation::extract::export(&app, &id, &format, &PathBuf::from(path))).await
}

#[tauri::command]
async fn dataset_to_board(app: AppHandle, id: String) -> Result<usize, String> {
    blocking(move || automation::extract::to_board(&app, &id)).await
}

fn build_window(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    tabs::create_browser_window(app, tabs::WINDOW)
        .map_err(|error| -> Box<dyn std::error::Error> { Box::new(std::io::Error::other(error)) })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(debug_assertions)]
    crate::debug::performance::mark("launch");
    engine::bootstrap();
    debug::stderr::capture();
    system::read_args();
    profiles::read_args();
    let mut context = tauri::generate_context!();
    #[cfg(all(windows, debug_assertions))]
    separate_dev_instance(&mut context);
    tauri::Builder::default()
        // Before the dialog plugin, so its alert/confirm replacement is ignored.
        .plugin(page_dialogs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_asynchronous_uri_scheme_protocol("ceboard", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let label = ctx.webview_label().to_string();
            std::thread::spawn(move || responder.respond(boards::serve(&app, &label, &request)));
        })
        .setup(|app| {
            #[cfg(debug_assertions)]
            crate::debug::performance::mark("setup");
            let handle = app.handle().clone();
            debug::init(&handle);
            hang_guard::init(&handle);
            if guest::requested() {
                sync::attach_readonly(&handle);
            } else {
                sync::attach(&handle);
            }
            profiles::init(&handle);
            force_quit::init(&handle);
            if !tauri::is_dev() && !guest::active() {
                let moved_from = update::record_exe(&handle);
                let data_root = paths::data_root(&handle);
                std::thread::spawn(move || profiles::repair_shortcuts(moved_from, &data_root));
            }
            if let Err(error) = profiles::set_process_identity() {
                eprintln!("profile identity: {error}");
            }
            settings::init(&handle);
            page_rules::init(&handle);
            scripting::init(&handle);
            rewrite::init(&handle);
            privacy::init(&handle);
            keywords::init(&handle);
            shortcuts::init(&handle);
            if let Err(error) = user_styles::ensure(&handle) {
                eprintln!("user styles: {error}");
            }
            bookmarks::init(&handle);
            downloads::init(&handle);
            history::init(&handle);
            extensions::init(&handle);
            // Before any webview. WebView2 starts installed extension workers while the
            // environment is created, and Bitwarden's worker crashes that startup.
            panel_startup::begin(&handle);
            extensions::defer_startup_loads(&handle);
            host_extensions::init(&handle);
            tabs::init(&handle);
            peek::init(&handle);
            popup::init(&handle);
            session::init(&handle);
            placement::init(&handle);
            status::init(&handle);
            tab_sleep::init(&handle);
            update::init(&handle);
            boards::init(&handle);
            build_window(&handle)?;
            #[cfg(debug_assertions)]
            crate::debug::performance::mark("window");
            if !guest::minimal() {
                extension_popouts::start(&handle);
            }
            #[cfg(debug_assertions)]
            crate::debug::performance::mark("extension_popouts");
            if !guest::minimal() {
                host_extensions::start(&handle);
            }
            #[cfg(debug_assertions)]
            crate::debug::performance::mark("host_extensions");
            system::start(&handle);
            #[cfg(debug_assertions)]
            crate::debug::performance::mark("system");
            if !guest::minimal() {
                automation::desktop_hud::start(&handle);
            }
            update::start(&handle);
            #[cfg(debug_assertions)]
            crate::debug::performance::mark("update");
            if !guest::active() {
                prices::start(&handle);
                #[cfg(debug_assertions)]
                crate::debug::performance::mark("prices");
                if !panel_startup::recovering() {
                    extension_store::start(&handle);
                    #[cfg(debug_assertions)]
                    crate::debug::performance::mark("extension_store");
                }
                automation::agent::init(&handle);
                #[cfg(debug_assertions)]
                crate::debug::performance::mark("automation::agent");
                automation::mcp::init(&handle);
                #[cfg(debug_assertions)]
                crate::debug::performance::mark("automation::mcp");
                automation::scheduler::init(&handle);
                #[cfg(debug_assertions)]
                crate::debug::performance::mark("automation::scheduler");
            }

            tauri::async_runtime::spawn(async move {
                if guest::active() {
                    #[cfg(debug_assertions)]
                    if let Some(count) = debug::performance::guest_workload() {
                        if let Err(error) = session::benchmark_guest(&handle, count) {
                            eprintln!("benchmark restore: {error}");
                        } else {
                            debug::performance::mark("restored");
                        }
                        return;
                    }
                    if let Err(error) = tabs::create_tab(&handle, None, false, None) {
                        eprintln!("guest: {error}");
                    }
                    system::apply_launch(&handle);
                    return;
                }
                if let Err(error) = session::restore(&handle) {
                    panel_startup::log(&handle, "session restore failed");
                    eprintln!("session restore: {error}");
                    if let Err(error) = tabs::ensure_bookmarks_host(&handle, tabs::WINDOW) {
                        eprintln!("bookmarks: {error}");
                    }
                }
                system::apply_launch(&handle);
                system::open_pending_files(&handle);
                #[cfg(debug_assertions)]
                crate::debug::performance::mark("restored");
                update::note_version(&handle);
                let extensions_app = handle.clone();
                let deferred = extensions::startup_load_is_deferred();
                if panel_startup::recovering() {
                    panel_startup::log(&handle, "skipping extension startup in recovery");
                    panel_startup::resume(&handle);
                    sync::start(&handle);
                    return;
                }
                let result = tauri::async_runtime::spawn_blocking(move || {
                    panel_startup::log(
                        &extensions_app,
                        &format!("extension sync deferred={deferred}"),
                    );
                    if deferred {
                        extensions::release_startup_loads(&extensions_app);
                        panel_startup::log(&extensions_app, "deferred worker release finished");
                    }
                    let ready = match extensions::sync_on_startup(&extensions_app) {
                        Ok(()) if deferred => {
                            let ready = extensions::deferred_extensions_ready(&extensions_app);
                            if !ready {
                                eprintln!(
                                    "extensions: Bitwarden stayed unloaded, so its page was not opened"
                                );
                            }
                            ready
                        }
                        Ok(()) => true,
                        Err(error) => {
                            eprintln!("extensions: {error}");
                            false
                        }
                    };
                    // Opening the page while the extension is still unloaded is the crash
                    // this wait is avoiding. Leave it deferred so a later layout does not
                    // navigate there either.
                    if !deferred || ready {
                        extensions::finish_deferred_loads(&extensions_app);
                    }
                    panel_startup::log(&extensions_app, &format!("extensions ready={ready}"));
                    sync::start(&extensions_app);
                    ready
                })
                .await;
                match result {
                    Ok(true) => panel_startup::log(&handle, "extension sync ready"),
                    Ok(false) => {
                        panel_startup::log(&handle, "extension sync failed or still deferred")
                    }
                    Err(_) => panel_startup::log(&handle, "extension sync worker failed"),
                }
                panel_startup::resume(&handle);
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            let label = window.label().to_string();
            if debug::is_debug_label(&label) {
                debug::window_event(window, event);
                return;
            }
            if label.starts_with("script-") {
                if matches!(event, WindowEvent::Destroyed)
                    && let Some(url) = extension_popouts::closed(&label)
                {
                    host_extensions::popout_closed(window.app_handle(), &url);
                }
                return;
            }
            if label == page_console::POPOUT_LABEL {
                if matches!(event, WindowEvent::Destroyed) {
                    page_console::popout_closed(window.app_handle());
                }
                return;
            }
            if popup::is_popup_label(&label) {
                if matches!(event, WindowEvent::ScaleFactorChanged { .. }) {
                    popup::rescaled(window.app_handle(), &label);
                }
                return;
            }
            if !tabs::is_browser_label(&label) {
                return;
            }
            match event {
                WindowEvent::Moved(_) => {
                    popup::close_all(window.app_handle(), &label, false);
                    placement::note(window);
                    debug::follow(window.app_handle(), &label);
                }
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    placement::note(window);
                    debug::follow(window.app_handle(), &label);
                    tabs::schedule_resize(
                        window.app_handle(),
                        &label,
                        matches!(event, WindowEvent::ScaleFactorChanged { .. }),
                    );
                }
                WindowEvent::ThemeChanged(theme) => {
                    let app = window.app_handle().clone();
                    let light = *theme == tauri::Theme::Light;
                    if !webview2::pin_reported_scheme(&app, light) {
                        return;
                    }
                    tabs::apply_page_background(&app);
                    let scheme = if light { "light" } else { "dark" };
                    let _ = app.emit("windows-color-scheme", scheme);
                }
                WindowEvent::CloseRequested { api, .. } => {
                    let app = window.app_handle().clone();
                    let others = tabs::browser_labels(&app).iter().any(|item| item != &label);
                    if others {
                        tabs::discard_window(&app, &label);
                        return;
                    }
                    placement::note(window);
                    if !sync::configured(&app) || sync::closing_allowed() {
                        session::shutdown(&app);
                        return;
                    }
                    api.prevent_close();
                    if !sync::begin_close() {
                        return;
                    }
                    session::shutdown(&app);
                    // Browser windows are plain windows with child webviews, so a webview-window
                    // lookup never finds them and the window stays open until the next click.
                    let window = window.clone();
                    tauri::async_runtime::spawn(async move {
                        // A sync folder that stops answering must not keep the window open.
                        let flush_app = app.clone();
                        let (done, flushed) = std::sync::mpsc::channel();
                        std::thread::spawn(move || {
                            sync::flush(&flush_app);
                            let _ = done.send(());
                        });
                        let _ = tauri::async_runtime::spawn_blocking(move || {
                            flushed.recv_timeout(SYNC_CLOSE_LIMIT)
                        })
                        .await;
                        sync::allow_close();
                        let _ = window.close();
                    });
                }
                _ => {}
            }
        })
        .invoke_handler(guest::guard(tauri::generate_handler![
            profile_mode,
            print_guest_tab,
            list_tabs,
            create_tab,
            close_tab,
            close_selected_tabs,
            toggle_tab_selection,
            select_tab_range,
            close_other_tabs,
            close_tabs_to_right,
            activate_tab,
            navigate,
            go_back,
            go_forward,
            reload,
            clear_site_cache,
            get_adblock_stats,
            adblock_element,
            stop,
            end_page,
            allow_certificate,
            move_tab,
            detach_tab,
            drop_tab,
            report_tab_strip,
            forget_tab_strip,
            open_in_window,
            pin_tab,
            unpin_tab,
            restore_pinned_tabs,
            duplicate_tab,
            reopen_closed_tab,
            list_recently_closed,
            restore_closed,
            tab_thumbnail,
            tab_memory,
            undo_action,
            dismiss_toast,
            note_typed,
            site_info,
            set_ui_insets,
            set_tabs_muted,
            toggle_selected_muted,
            sleep_tab,
            sleep_other_tabs,
            never_sleep_site,
            split_with,
            open_in_split,
            swap_split,
            exit_split,
            set_split_ratio,
            set_devtools_ratio,
            create_group,
            add_to_group,
            remove_from_group,
            update_group,
            ungroup,
            close_group,
            new_tab_in_group,
            save_group_to_bookmarks,
            open_folder_as_group,
            group_by_site,
            ctrl_held,
            create_workspace,
            rename_workspace,
            delete_workspace,
            switch_workspace,
            move_tabs_to_workspace,
            peek_state,
            close_peek,
            peek_url,
            peek_to_tab,
            peek_to_split,
            zoom_tab,
            find_in_page,
            clear_find,
            find_in_tabs,
            open_devtools,
            open_ui_devtools,
            open_popup,
            close_popup,
            popup_measured,
            set_popup_pinned,
            resize_popup,
            popup_current,
            capture_page_png,
            copy_page_png,
            capture_region,
            store_visible_png,
            last_capture_png,
            save_edited_png,
            copy_edited_png,
            start_recording,
            stop_recording,
            list_media,
            set_all_media_muted,
            control_media,
            page_media,
            download_page_media,
            save_page_html,
            save_page_markdown,
            write_text_file,
            record_completed_download,
            ocr_visible,
            ocr_region,
            extract_page,
            print_page_facts,
            detect_technologies,
            print_tab_to_pdf,
            print_html_to_pdf,
            print_html_dialog,
            embed_print_images,
            open_saved_file,
            show_saved_file,
            list_bookmarks,
            ask_bookmarks,
            add_bookmark,
            update_bookmark,
            duplicate_bookmark,
            copy_bookmark,
            bookmark_clipboard,
            paste_bookmark,
            move_bookmark,
            sort_bookmarks,
            delete_bookmark,
            delete_bookmarks,
            find_bookmark,
            site_favicons,
            import_bookmarks_html,
            export_bookmarks_html,
            list_downloads,
            computer_name,
            browse_local,
            open_local_file,
            pause_download,
            resume_download,
            cancel_download,
            open_download,
            print_download,
            show_download_in_folder,
            rename_download,
            drag_download,
            remove_download,
            clear_downloads,
            open_downloads_folder,
            list_history,
            search_history,
            remove_history,
            clear_history,
            check_bookmark_health,
            list_extensions,
            list_extension_actions,
            install_extension_folder,
            install_extension_zip,
            install_extension_from_store,
            check_extension_updates,
            update_extension,
            set_extension_enabled,
            remove_extension,
            list_host_extensions,
            install_host_extension_folder,
            set_host_extension_enabled,
            remove_host_extension,
            toggle_host_panel,
            open_extension_panel,
            place_extension_panel,
            set_host_panel_layout,
            set_host_page_toolbar_side,
            set_host_page_toolbar_open,
            open_host_popout,
            set_host_bookmarks_bounds,
            open_extension_options,
            list_permissions,
            set_permission,
            answer_permission,
            list_microphones,
            watch_microphone,
            unwatch_microphone,
            set_microphone_device,
            list_containers,
            create_container,
            delete_container,
            set_group_container,
            create_ephemeral_tab,
            network_log,
            clear_network_log,
            open_network_window,
            list_keywords,
            save_keywords,
            omnibox_extra,
            list_shortcuts,
            save_shortcuts,
            reset_shortcut,
            reset_shortcuts,
            get_page_rules,
            update_site_control,
            save_user_script,
            delete_user_script,
            get_scripting,
            save_page_script,
            delete_page_script,
            pyodide_ready,
            run_page_script,
            stop_page_script,
            start_zapper,
            start_inspector,
            translation_active,
            translate_page,
            restore_translation,
            translate_selection,
            generate_password,
            password_settings,
            save_password_settings,
            copy_text,
            clipboard_text,
            rewrite_settings,
            save_rewrite_settings,
            rewrite_text,
            ask_ai,
            rewrite_page_context,
            show_notice,
            reading_stats,
            network_speed,
            run_speed_test,
            cancel_speed_test,
            last_speed_test,
            list_prices,
            track_price,
            check_prices,
            untrack_price,
            check_price,
            preview_price_url,
            add_price_url,
            update_tracked_price,
            list_wallet,
            save_wallet_coupon,
            save_wallet_gift_card,
            delete_wallet_item,
            set_wallet_domain_muted,
            show_wallet_prompt,
            list_boards,
            create_board_folder,
            rename_board_folder,
            move_board_folder,
            update_board_folder,
            delete_board_folder,
            duplicate_board_folder,
            export_board_folder,
            export_pins,
            update_pin,
            add_pins_to_folder,
            remove_pins_from_folder,
            move_pins,
            add_pin_tags,
            remove_pin_tags,
            rename_board_tag,
            delete_board_tag,
            trash_pins,
            restore_pins,
            delete_pins_forever,
            empty_board_trash,
            mark_pins_used,
            pin_page,
            pin_region,
            pin_element,
            pin_link,
            pin_images,
            copy_pin_image,
            save_pin_image,
            import_board_items,
            start_board_import,
            import_eagle_library,
            cancel_board_import,
            paste_board_clipboard,
            open_pin_file,
            reveal_pin_file,
            save_pin_file,
            find_deals,
            find_deals_for_product,
            find_dupes,
            set_coupon_feedback,
            find_coupons,
            try_coupons,
            cancel_coupon_try,
            cancel_shopping_search,
            set_store_coupon_feedback,
            detect_coupon_field,
            ai_key_status,
            set_ai_key,
            clear_ai_key,
            test_ai_connection,
            list_ai_models,
            list_ai_models_for_provider,
            ai_model_prices,
            install_site,
            open_default_apps,
            set_viewport,
            clear_viewport,
            set_viewport_bar,
            list_rewrite_rules,
            save_rewrite_rules,
            installed_browsers,
            open_in_browser,
            list_cookies,
            set_cookie,
            delete_cookie,
            clear_site_data,
            list_local_storage,
            set_local_storage,
            delete_local_storage,
            set_tab_refresh,
            open_reader,
            reader_page,
            show_reader_original,
            get_settings,
            ensure_builtin_toolbar,
            save_settings,
            save_print_settings,
            default_settings,
            backdrop_support,
            update_status,
            application_path,
            check_for_update,
            install_update,
            release_notes,
            default_download_dir,
            unique_download_path,
            windows_color_scheme,
            set_windows_color_scheme,
            get_user_styles,
            save_user_styles,
            reload_user_styles,
            show_user_styles,
            show_sync_folder,
            default_user_styles,
            create_sync_folder,
            select_sync_folder,
            clear_sync_folder,
            sync_status,
            list_sync_conflicts,
            resolve_sync_conflict,
            clean_sync_overlaps,
            export_profile_archive,
            import_profile_archive,
            list_profiles,
            create_profile,
            import_style_metrics,
            copy_profile,
            open_profile,
            install_profile_shortcut,
            save_profile_shortcut,
            delete_profile,
            list_profile_icons,
            list_profile_icon_colors,
            set_profile_icon,
            set_profile_icon_color,
            pin_profile_taskbar,
            unpin_profile_taskbar,
            agent_start,
            agent_continue,
            read_attachment_file,
            agent_set_autonomy,
            agent_set_access,
            list_desktop_windows,
            list_desktop_programs,
            agent_update_plan,
            agent_allow_risk,
            agent_cockpit,
            agent_delete_run,
            agent_run,
            agent_save_flow,
            agent_memory,
            agent_memory_save,
            agent_memory_delete,
            agent_rate_step,
            agent_set_run_gold,
            agent_preview_prompt_context,
            agent_pick_target,
            agent_set_assertions,
            agent_run_assertions,
            agent_draft_playbook,
            agent_promote_playbook,
            agent_capture_diagnostics,
            agent_audit_log,
            agent_fork_run,
            agent_demo_start,
            agent_demo_stop,
            agent_demo_current,
            agent_training_summary,
            agent_list_preferences,
            agent_delete_preference,
            agent_preview_scrub,
            agent_export_dataset,
            agent_export_finetune_bundle,
            agent_stop_children,
            agent_steer_helpers,
            agent_start_arena,
            agent_stop_arena,
            agent_pick_arena_winner,
            agent_eval_list,
            agent_eval_save_suite,
            agent_eval_delete_suite,
            agent_eval_promote_run,
            agent_eval_start,
            agent_eval_stop,
            agent_eval_results,
            agent_promote_schedule,
            preview_cron_times,
            playbook_export_preview,
            playbook_export,
            playbook_import_preview,
            playbook_import_commit,
            agent_stop,
            agent_stop_desktop,
            agent_answer,
            agent_answer_dialog,
            agent_reply,
            agent_edit_message,
            agent_take_over,
            agent_resume,
            agent_runs,
            agent_clear,
            agent_show_tab,
            toggle_agent_panel,
            toggle_automation_panel,
            toggle_scripting_panel,
            open_scripting_window,
            toggle_console_panel,
            toggle_shopping_panel,
            open_console_window,
            console_arm,
            console_disarm,
            console_evaluate,
            console_properties,
            console_complete,
            console_json,
            console_reveal,
            console_pick,
            resize_agent_panel,
            set_agent_panel_width,
            collapse_side_panel,
            close_side_panel,
            pin_side_panel,
            set_side_panel_edge,
            resize_side_panel,
            reorder_side_panel,
            nudge_side_panel,
            panel_ready,
            automation_secret_names,
            set_automation_secret,
            clear_automation_secret,
            mcp_status,
            regenerate_mcp_token,
            automations_snapshot,
            save_flow,
            delete_flow,
            run_flow,
            flow_run_shot,
            duplicate_flow,
            export_flow,
            import_flow,
            set_flow_paused,
            flow_pick_target,
            flow_test_target,
            stop_flow_run,
            clear_flow_runs,
            start_flow_recording,
            recording_remove_step,
            stop_flow_recording,
            flow_playwright,
            flow_step_control,
            flow_set_breakpoints,
            open_automations,
            extract_pick,
            extract_pick_save,
            extract_run,
            extract_ai,
            extract_crawl,
            extract_sniff,
            extract_endpoint,
            get_dataset,
            delete_dataset,
            rename_dataset,
            copy_dataset,
            export_dataset,
            dataset_to_board,
            debug::debug_toggle_hud,
            debug::debug_snapshot,
            debug::debug_record_ipc,
            debug::debug_record_console,
            debug::debug_clear,
            debug::debug_webviews,
            debug::debug_outline,
            debug::debug_clear_outline,
            debug::debug_open_devtools,
            debug::debug_reload_webview,
            debug::debug_paths,
            debug::debug_reveal_path
        ]))
        .build(context)
        .expect("error while running tauri application")
        .run(|_app, event| match event {
            tauri::RunEvent::ExitRequested { .. } => force_quit::arm_exit_deadline(),
            tauri::RunEvent::Exit => {
                force_quit::arm_exit_deadline();
                guest::cleanup();
            }
            _ => {}
        });
}

/// Keep dev profiles and their machine settings together under LocalAppData.
#[cfg(all(windows, debug_assertions))]
fn separate_dev_instance(context: &mut tauri::Context<tauri::Wry>) {
    use tauri::utils::config::{AppDirectoriesOverride, AppDirectoryOverrides};
    const DEV_ID: &str = "com.ce.browser.dev";
    let config = context.config_mut();
    config.identifier = DEV_ID.into();
    for window in &mut config.app.windows {
        window.data_directory = Some(std::path::PathBuf::from("webview-dev"));
        window.title = format!("{} (dev)", window.title);
    }
    let root = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(DEV_ID);
    config.app.app_directories_override =
        Some(AppDirectoriesOverride::Directories(AppDirectoryOverrides {
            config: Some(root.clone()),
            data: Some(root.clone()),
            local_data: Some(root),
            cache: None,
            log: None,
        }));
}
