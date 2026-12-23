//! What happens between closing the last window and the browser going away: the sync folder gets
//! the last changes, and the last profile to close saves a backup. A native dialog on its own
//! thread shows that this is happening, because the pages are already shutting down.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOG_NOTIFICATIONS, TASKDIALOGCONFIG, TDF_CALLBACK_TIMER,
    TDF_POSITION_RELATIVE_TO_WINDOW, TDF_SHOW_MARQUEE_PROGRESS_BAR, TDM_CLICK_BUTTON,
    TDM_SET_PROGRESS_BAR_MARQUEE, TDN_CREATED, TDN_TIMER,
};
use windows::Win32::UI::WindowsAndMessaging::{
    MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MessageBoxW, PostMessageW, SetForegroundWindow,
};
use windows_core::{HRESULT, HSTRING, PCWSTR, w};

use crate::{backup, force_quit, guest, paths, profiles, session, sync, tabs};

/// A sync folder that stops answering must not keep the browser open.
const SYNC_LIMIT: Duration = Duration::from_secs(10);
const BACKUP_LIMIT: Duration = Duration::from_secs(30);
/// The first copy of images and recordings is large. What is left goes on at the next close.
const COPY_LIMIT: Duration = Duration::from_secs(180);
/// A backup often takes a fraction of a second. A dialog that flashes by cannot be read.
const SHORTEST_DIALOG: Duration = Duration::from_secs(1);
const CLOSE_NOW: i32 = 100;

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
    let mut dialog = (backs_up && profiles::others_saved(app)).then(|| Dialog::open(owner(app)));
    let skipped = |dialog: &Option<Dialog>| dialog.as_ref().is_some_and(Dialog::skipped);

    let flush_app = app.clone();
    wait_for(SYNC_LIMIT, || skipped(&dialog), move || sync::flush(&flush_app));
    // Asked again after the sync: another profile may have opened, or finished closing.
    let last = profiles::last_to_save(app);
    let mut problem = None;
    if backs_up && last && !skipped(&dialog) {
        dialog.get_or_insert_with(|| Dialog::open(owner(app)));
        let cancel = Arc::new(AtomicBool::new(false));
        let (backup_app, stop) = (app.clone(), cancel.clone());
        let result = wait_for(
            BACKUP_LIMIT,
            || skipped(&dialog),
            move || backup::run(&backup_app, &stop),
        );
        cancel.store(true, Ordering::Relaxed);
        problem = match result {
            Some(Ok(_)) => None,
            Some(Err(error)) => Some(error),
            None if skipped(&dialog) => None,
            None => Some("The sync folder took too long to answer.".into()),
        };
        if problem.is_none() && !skipped(&dialog) {
            let cancel = Arc::new(AtomicBool::new(false));
            let (copy_app, stop) = (app.clone(), cancel.clone());
            let result = wait_for(
                COPY_LIMIT,
                || skipped(&dialog),
                move || backup::copy_bulk(&copy_app, &stop),
            );
            cancel.store(true, Ordering::Relaxed);
            problem = result.and_then(Result::err);
        }
    }
    if let Some(dialog) = dialog {
        dialog.close();
    }
    if let Some(problem) = problem {
        report(&problem);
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

fn report(problem: &str) {
    let text = HSTRING::from(format!(
        "The backup couldn't be saved.\n\n{problem}\n\nYour profiles are still saved on this computer."
    ));
    unsafe {
        MessageBoxW(None, &text, w!("ce-browser"), MB_OK | MB_ICONWARNING | MB_SETFOREGROUND);
    }
}

/// The window the dialog opens over. A minimized or hidden one would hide the dialog too.
fn owner(app: &AppHandle) -> Option<isize> {
    tabs::browser_labels(app).iter().find_map(|label| {
        let window = app.get_window(label)?;
        let shown = window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true);
        shown.then(|| window.hwnd().ok().map(|hwnd| hwnd.0 as isize))?
    })
}

#[derive(Default)]
struct Signals {
    done: AtomicBool,
    skip: AtomicBool,
}

struct Dialog {
    signals: Arc<Signals>,
    closed: Receiver<()>,
    opened: Instant,
}

impl Dialog {
    fn open(owner: Option<isize>) -> Self {
        let signals = Arc::new(Signals::default());
        let (gone, closed) = mpsc::channel();
        let shared = signals.clone();
        std::thread::spawn(move || {
            let pressed = show(owner, &shared);
            if pressed == Some(CLOSE_NOW) && !shared.done.load(Ordering::SeqCst) {
                shared.skip.store(true, Ordering::SeqCst);
            }
            let _ = gone.send(());
        });
        Self {
            signals,
            closed,
            opened: Instant::now(),
        }
    }

    fn skipped(&self) -> bool {
        self.signals.skip.load(Ordering::SeqCst)
    }

    fn close(self) {
        let left = SHORTEST_DIALOG.saturating_sub(self.opened.elapsed());
        // Returns early when the user closed it, or when it could not be shown.
        if self.closed.recv_timeout(left) == Err(RecvTimeoutError::Timeout) {
            self.signals.done.store(true, Ordering::SeqCst);
            // The owner window may be stuck, and closing the dialog talks to it.
            let _ = self.closed.recv_timeout(Duration::from_secs(2));
        }
    }
}

fn show(owner: Option<isize>, signals: &Signals) -> Option<i32> {
    let buttons = [TASKDIALOG_BUTTON {
        nButtonID: CLOSE_NOW,
        pszButtonText: w!("Close now"),
    }];
    let content = HSTRING::from(
        "Updating the sync folder and saving a backup. The first backup copies all images and \
         recordings, so it takes longer. Your changes are already saved on this computer.",
    );
    let config = TASKDIALOGCONFIG {
        cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: HWND(owner.unwrap_or(0) as *mut _),
        dwFlags: TDF_SHOW_MARQUEE_PROGRESS_BAR
            | TDF_CALLBACK_TIMER
            | TDF_POSITION_RELATIVE_TO_WINDOW,
        pszWindowTitle: w!("ce-browser"),
        pszMainInstruction: w!("Saving your profiles…"),
        pszContent: PCWSTR(content.as_ptr()),
        cButtons: buttons.len() as u32,
        pButtons: buttons.as_ptr(),
        pfCallback: Some(dialog_event),
        lpCallbackData: std::ptr::from_ref(signals) as isize,
        ..Default::default()
    };
    force_quit::show_task_dialog(&config)
}

unsafe extern "system" fn dialog_event(
    hwnd: HWND,
    event: TASKDIALOG_NOTIFICATIONS,
    _wparam: WPARAM,
    _lparam: LPARAM,
    data: isize,
) -> HRESULT {
    // `show` keeps the signals alive until the dialog is gone.
    let signals = unsafe { &*(data as *const Signals) };
    let post = |message: i32, value: usize| unsafe {
        let _ = PostMessageW(Some(hwnd), message as u32, WPARAM(value), LPARAM(0));
    };
    if event == TDN_CREATED {
        post(TDM_SET_PROGRESS_BAR_MARQUEE.0, 1);
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
    } else if event == TDN_TIMER && signals.done.load(Ordering::SeqCst) {
        post(TDM_CLICK_BUTTON.0, CLOSE_NOW as usize);
    }
    HRESULT(0)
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

    /// The test program has no manifest, so it needs one beside it for the current dialog style.
    #[test]
    #[ignore = "opens a window"]
    fn the_dialog_shows_and_closes_itself() {
        let dialog = Dialog::open(None);
        std::thread::sleep(Duration::from_secs(4));
        assert!(dialog.closed.try_recv().is_err(), "the dialog did not open");
        assert!(!dialog.skipped());
        let signals = dialog.signals.clone();
        let started = Instant::now();
        dialog.close();
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(signals.done.load(Ordering::SeqCst) && !signals.skip.load(Ordering::SeqCst));
    }
}
