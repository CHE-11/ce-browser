//! What happens between closing the last window and the browser going away: the sync folder gets
//! the last changes, and the last profile to close saves a backup. A custom themed dialog shows
//! progress and errors — reusing the browser's popup host when a window is visible, or opening a
//! standalone borderless dialog window when quitting from the tray while hidden or minimized.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::window::WindowBuilder;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Position, Rect, Size, WebviewUrl,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MessageBoxW,
};
use windows_core::{HSTRING, w};

use crate::{backup, guest, paths, popup, profiles, session, sync, tabs};

/// Label of the standalone fallback dialog window when no browser window is visible.
pub const WINDOW_LABEL: &str = "popup-closing";

/// A sync folder that stops answering must not keep the browser open.
const SYNC_LIMIT: Duration = Duration::from_secs(10);
const BACKUP_LIMIT: Duration = Duration::from_secs(30);
/// The first copy of images and recordings is large. What is left goes on at the next close.
const COPY_LIMIT: Duration = Duration::from_secs(180);
/// A backup often takes a fraction of a second. A dialog that flashes by cannot be read.
const SHORTEST_DIALOG: Duration = Duration::from_secs(1);
/// Fallback delay before showing a standalone closing window if its page has not measured yet.
const STANDALONE_SHOW_FALLBACK: Duration = Duration::from_millis(350);
const STANDALONE_WIDTH: f64 = 420.0;
const STANDALONE_HEIGHT: f64 = 210.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClosingPhase {
    Syncing,
    BackingUp,
    CopyingFiles,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosingDialogState {
    pub phase: ClosingPhase,
    pub problem: Option<String>,
    pub profile_title: String,
}

struct ActiveSession {
    state: ClosingDialogState,
    dismissed: Arc<AtomicBool>,
    dismiss_tx: Option<Sender<()>>,
    standalone_shown: bool,
}

static SESSION: Mutex<Option<ActiveSession>> = Mutex::new(None);

/// Returns the active closing dialog state, if a closing dialog is currently open.
pub fn current_state() -> Option<ClosingDialogState> {
    SESSION
        .lock()
        .expect("closing session")
        .as_ref()
        .map(|session| session.state.clone())
}

/// Called when the user clicks "Close now", clicks "Close" on an error, or closes the standalone dialog.
pub fn dismiss() {
    let mut guard = SESSION.lock().expect("closing session");
    let Some(session) = guard.as_mut() else {
        return;
    };
    session.dismissed.store(true, Ordering::SeqCst);
    if let Some(tx) = session.dismiss_tx.take() {
        let _ = tx.send(());
    }
}

/// Resizes and centers the standalone closing dialog window to match its rendered React content.
pub fn standalone_measured(app: &AppHandle, width: f64, height: f64) {
    if !width.is_finite() || !height.is_finite() || width < 1.0 || height < 1.0 {
        return;
    }
    let width = width.clamp(240.0, 640.0);
    let height = height.clamp(120.0, 560.0);
    let show = {
        let mut guard = SESSION.lock().expect("closing session");
        let Some(session) = guard.as_mut() else {
            return;
        };
        let first = !session.standalone_shown;
        session.standalone_shown = true;
        first
    };
    let Some(window) = app.get_window(WINDOW_LABEL) else {
        return;
    };
    let webview = app.get_webview(WINDOW_LABEL);
    let _ = app.run_on_main_thread(move || {
        let _ = window.set_size(Size::Logical(LogicalSize::new(width, height)));
        let _ = window.center();
        if let (Some(webview), Ok(inner)) = (&webview, window.inner_size()) {
            let _ = webview.set_bounds(Rect {
                position: Position::Physical(PhysicalPosition::new(0, 0)),
                size: Size::Physical(inner),
            });
        }
        if show {
            let _ = window.show();
            let _ = window.set_focus();
            if let Some(webview) = &webview {
                let _ = webview.set_focus();
            }
        }
    });
}

/// Saves everything, then calls `finish` from another thread. Later calls do nothing.
pub fn save_then(app: &AppHandle, finish: impl FnOnce(&AppHandle) + Send + 'static) {
    if !sync::begin_close() {
        return;
    }
    session::shutdown(app);
    let app = app.clone();
    std::thread::spawn(move || {
        save(&app);
        sync::allow_close();
        finish(&app);
    });
}

/// Quit from the tray. It ends the app without closing the windows one by one.
pub fn quit(app: &AppHandle) {
    if sync::configured(app) {
        save_then(app, |app| app.exit(0));
    } else {
        session::shutdown(app);
        app.exit(0);
    }
}

fn save(app: &AppHandle) {
    let backs_up = !guest::active() && paths::storage_root().is_some();
    let mut dialog = (backs_up && profiles::others_saved(app))
        .then(|| Dialog::open(app, ClosingPhase::Syncing, None))
        .flatten();
    let skipped = |dialog: &Option<Dialog>| dialog.as_ref().is_some_and(Dialog::skipped);

    let flush_app = app.clone();
    wait_for(SYNC_LIMIT, || skipped(&dialog), move || {
        sync::flush(&flush_app)
    });
    // Asked again after the sync: another profile may have opened, or finished closing.
    let last = profiles::last_to_save(app);
    let mut problem = None;
    if backs_up && last && !skipped(&dialog) {
        if let Some(dialog) = &dialog {
            dialog.set_phase(app, ClosingPhase::BackingUp);
        } else {
            dialog = Dialog::open(app, ClosingPhase::BackingUp, None);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let (backup_app, stop) = (app.clone(), cancel.clone());
        let result = wait_for(BACKUP_LIMIT, || skipped(&dialog), move || {
            backup::run(&backup_app, &stop)
        });
        cancel.store(true, Ordering::Relaxed);
        problem = match result {
            Some(Ok(_)) => None,
            Some(Err(error)) => Some(error),
            None if skipped(&dialog) => None,
            None => Some("The sync folder took too long to answer.".into()),
        };
        if problem.is_none() && !skipped(&dialog) {
            if let Some(dialog) = &dialog {
                dialog.set_phase(app, ClosingPhase::CopyingFiles);
            }
            let cancel = Arc::new(AtomicBool::new(false));
            let (copy_app, stop) = (app.clone(), cancel.clone());
            let result = wait_for(COPY_LIMIT, || skipped(&dialog), move || {
                backup::copy_bulk(&copy_app, &stop)
            });
            cancel.store(true, Ordering::Relaxed);
            problem = result.and_then(Result::err);
        }
    }
    match (dialog, problem) {
        (Some(dialog), Some(problem)) => dialog.show_error(app, problem),
        (None, Some(problem)) => {
            if let Some(dialog) = Dialog::open(app, ClosingPhase::Error, Some(problem.clone())) {
                dialog.wait_error(app);
            } else {
                report_fallback(&problem);
            }
        }
        (Some(dialog), None) => dialog.close(app),
        (None, None) => {}
    }
}

/// None when `work` ran past `limit` or the user stopped waiting. The work itself is left to
/// end with the process.
fn wait_for<T: Send + 'static>(
    limit: Duration,
    stopped: impl Fn() -> bool,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (done, result) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(work());
    });
    let started = Instant::now();
    while started.elapsed() < limit && !stopped() {
        match result.recv_timeout(Duration::from_millis(50)) {
            Ok(value) => return Some(value),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
    None
}

/// Last-resort fallback if the custom webview dialog itself could not be created.
fn report_fallback(problem: &str) {
    let text = HSTRING::from(format!(
        "The backup couldn't be saved.\n\n{problem}\n\nYour profiles are still saved on this computer."
    ));
    unsafe {
        MessageBoxW(
            None,
            &text,
            w!("ce-browser"),
            MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
        );
    }
}

/// Visible, unminimized browser windows, with the primary owner first.
fn visible_browser_windows(app: &AppHandle) -> Vec<(String, isize)> {
    tabs::browser_labels(app)
        .into_iter()
        .filter_map(|label| {
            let window = app.get_window(&label)?;
            let shown =
                window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true);
            let hwnd = shown.then(|| window.hwnd().ok().map(|hwnd| hwnd.0 as isize))??;
            Some((label, hwnd))
        })
        .collect()
}

fn set_windows_enabled(app: &AppHandle, hwnds: Vec<isize>, enabled: bool) {
    if hwnds.is_empty() {
        return;
    }
    let _ = app.run_on_main_thread(move || {
        for hwnd in hwnds {
            if hwnd != 0 {
                unsafe {
                    let _ = EnableWindow(HWND(hwnd as *mut _), enabled);
                }
            }
        }
    });
}

enum DialogHost {
    Popup {
        window: String,
        disabled_hwnds: Vec<isize>,
    },
    Standalone,
}

struct Dialog {
    host: DialogHost,
    dismissed: Arc<AtomicBool>,
    dismiss_rx: Receiver<()>,
    opened: Instant,
}

impl Dialog {
    fn open(app: &AppHandle, phase: ClosingPhase, problem: Option<String>) -> Option<Self> {
        let state = ClosingDialogState {
            phase,
            problem,
            profile_title: profiles::window_title(app),
        };
        let (dismissed, dismiss_rx) = install_session(state.clone());
        let visible = visible_browser_windows(app);
        if let Some((owner_label, _)) = visible.first() {
            if popup::open_modal(app, owner_label, "closing", "").is_ok() {
                let disabled_hwnds: Vec<isize> = visible.iter().map(|(_, hwnd)| *hwnd).collect();
                set_windows_enabled(app, disabled_hwnds.clone(), false);
                let _ = app.emit("closing-state", &state);
                return Some(Self {
                    host: DialogHost::Popup {
                        window: owner_label.clone(),
                        disabled_hwnds,
                    },
                    dismissed,
                    dismiss_rx,
                    opened: Instant::now(),
                });
            }
        }
        if open_standalone(app).is_ok() {
            return Some(Self {
                host: DialogHost::Standalone,
                dismissed,
                dismiss_rx,
                opened: Instant::now(),
            });
        }
        clear_session();
        None
    }

    fn set_phase(&self, app: &AppHandle, phase: ClosingPhase) {
        let updated = {
            let mut guard = SESSION.lock().expect("closing session");
            let Some(session) = guard.as_mut() else {
                return;
            };
            session.state.phase = phase;
            session.state.problem = None;
            session.state.clone()
        };
        let _ = app.emit("closing-state", &updated);
    }

    fn skipped(&self) -> bool {
        self.dismissed.load(Ordering::SeqCst)
    }

    /// Transitions an open saving dialog into the error view and waits until the user dismisses it.
    fn show_error(self, app: &AppHandle, problem: String) {
        let (dismiss_rx, updated) = {
            let mut guard = SESSION.lock().expect("closing session");
            let Some(session) = guard.as_mut() else {
                teardown(app, self.host);
                return;
            };
            let (tx, rx) = mpsc::channel();
            session.dismissed = Arc::new(AtomicBool::new(false));
            session.dismiss_tx = Some(tx);
            session.state.phase = ClosingPhase::Error;
            session.state.problem = Some(problem);
            (rx, session.state.clone())
        };
        let _ = app.emit("closing-state", &updated);
        let _ = dismiss_rx.recv();
        teardown(app, self.host);
    }

    /// Waits on a dialog that was opened directly in the error state.
    fn wait_error(self, app: &AppHandle) {
        let _ = self.dismiss_rx.recv();
        teardown(app, self.host);
    }

    fn close(self, app: &AppHandle) {
        let left = SHORTEST_DIALOG.saturating_sub(self.opened.elapsed());
        if !self.skipped() && !left.is_zero() {
            let _ = self.dismiss_rx.recv_timeout(left);
        }
        teardown(app, self.host);
    }
}

fn install_session(state: ClosingDialogState) -> (Arc<AtomicBool>, Receiver<()>) {
    let dismissed = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let mut guard = SESSION.lock().expect("closing session");
    *guard = Some(ActiveSession {
        state,
        dismissed: dismissed.clone(),
        dismiss_tx: Some(tx),
        standalone_shown: false,
    });
    (dismissed, rx)
}

fn clear_session() {
    let mut guard = SESSION.lock().expect("closing session");
    *guard = None;
}

fn open_standalone(app: &AppHandle) -> Result<(), String> {
    if let Some(existing) = app.get_window(WINDOW_LABEL) {
        let _ = existing.destroy();
    }
    let window = WindowBuilder::new(app, WINDOW_LABEL)
        .title(profiles::window_title(app))
        .decorations(false)
        .shadow(true)
        .resizable(false)
        .always_on_top(true)
        .visible(false)
        .focused(true)
        .inner_size(STANDALONE_WIDTH, STANDALONE_HEIGHT)
        .center()
        .build()
        .map_err(|error| error.to_string())?;
    profiles::apply_window_icon(app, &window);
    let surface = tabs::popup_surface_color(app);
    let _ = window.set_background_color(Some(surface));
    let url = paths::internal_url(app, "popup/closing");
    let view = tabs::base_builder(app, WINDOW_LABEL, WebviewUrl::External(url))
        .auto_resize()
        .disable_drag_drop_handler()
        .background_color(surface)
        .focused(true)
        .initialization_script(tabs::popup_paint_script(surface));
    let size = window.inner_size().map_err(|error| error.to_string())?;
    if let Err(error) = window.add_child(view, PhysicalPosition::new(0, 0), size) {
        let _ = window.destroy();
        return Err(error.to_string());
    }
    let app_fallback = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(STANDALONE_SHOW_FALLBACK);
        let should_show = {
            let mut guard = SESSION.lock().expect("closing session");
            match guard.as_mut() {
                Some(session) if !session.standalone_shown => {
                    session.standalone_shown = true;
                    true
                }
                _ => false,
            }
        };
        if !should_show {
            return;
        }
        if let Some(window) = app_fallback.get_window(WINDOW_LABEL) {
            let webview = app_fallback.get_webview(WINDOW_LABEL);
            let _ = app_fallback.run_on_main_thread(move || {
                let _ = window.center();
                let _ = window.show();
                let _ = window.set_focus();
                if let Some(webview) = &webview {
                    let _ = webview.set_focus();
                }
            });
        }
    });
    Ok(())
}

fn teardown(app: &AppHandle, host: DialogHost) {
    clear_session();
    let (done_tx, done_rx) = mpsc::channel();
    match host {
        DialogHost::Popup {
            window,
            disabled_hwnds,
        } => {
            popup::close_modal(app, &window);
            let _ = app.run_on_main_thread(move || {
                for hwnd in disabled_hwnds {
                    if hwnd != 0 {
                        unsafe {
                            let _ = EnableWindow(HWND(hwnd as *mut _), true);
                        }
                    }
                }
                let _ = done_tx.send(());
            });
        }
        DialogHost::Standalone => {
            let app_close = app.clone();
            let _ = app.run_on_main_thread(move || {
                if let Some(window) = app_close.get_window(WINDOW_LABEL) {
                    let _ = window.destroy();
                }
                let _ = done_tx.send(());
            });
        }
    }
    let _ = done_rx.recv_timeout(Duration::from_millis(500));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_ends_with_the_work_the_limit_or_the_user() {
        assert_eq!(wait_for(Duration::from_secs(5), || false, || 7), Some(7));
        let slow = || std::thread::sleep(Duration::from_secs(3));
        let started = Instant::now();
        assert_eq!(wait_for(Duration::from_millis(120), || false, slow), None);
        assert_eq!(wait_for(Duration::from_secs(5), || true, slow), None);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn session_tracks_state_and_wakes_on_dismiss() {
        let initial = ClosingDialogState {
            phase: ClosingPhase::Syncing,
            problem: None,
            profile_title: "ce-browser".into(),
        };
        let (dismissed, rx) = install_session(initial.clone());
        assert_eq!(current_state(), Some(initial));
        assert!(!dismissed.load(Ordering::SeqCst));
        assert!(rx.try_recv().is_err());

        dismiss();
        assert!(dismissed.load(Ordering::SeqCst));
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_ok());

        clear_session();
        assert_eq!(current_state(), None);
    }
}
