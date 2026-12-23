use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::{files, paths, settings, tabs};

const FILE: &str = "session.json";
const SAVE_DELAY: Duration = Duration::from_millis(800);
const MAX_SAVE_DELAY: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SessionFile {
    pub tabs: Vec<SessionTabFile>,
    pub active_index: Option<usize>,
    pub groups: Vec<SessionGroupFile>,
    pub workspaces: Vec<tabs::Workspace>,
    pub active_workspace: String,
    pub split: Option<SessionSplitFile>,
    /// Recently closed tabs and groups, oldest first. Older files omit this.
    pub closed: Vec<tabs::ClosedEntry>,
    /// Docked side panels for the main window. Older files omit this and start with none open.
    pub side_panels: Vec<tabs::DockRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SessionTabFile {
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub favicon: Option<String>,
    pub muted: bool,
    pub group_id: Option<u32>,
    /// Empty in files written before workspaces. Those tabs belong to `default`.
    pub workspace: String,
    pub refresh_secs: u32,
    pub watch_changes: bool,
    /// Panels open on this tab. Older files omit it.
    pub side_panels: Vec<tabs::DockRecord>,
    /// Position in the file, so the split can find its tabs after pins are merged and sorted.
    #[serde(skip)]
    pub origin: Option<usize>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SessionGroupFile {
    pub id: u32,
    pub name: String,
    pub color: String,
    pub collapsed: bool,
    pub container: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SessionSplitFile {
    /// Indexes into `tabs`.
    pub left: usize,
    pub right: usize,
    pub ratio: f64,
}

pub struct SessionSaver {
    tx: Mutex<Option<SyncSender<()>>>,
    writer: Mutex<()>,
}

impl SessionSaver {
    fn new() -> (Self, Receiver<()>) {
        // A notification means "snapshot the current state". One pending signal
        // covers all changes made while a previous write is waiting on storage.
        let (tx, rx) = mpsc::sync_channel(1);
        let saver = Self {
            tx: Mutex::new(Some(tx)),
            writer: Mutex::new(()),
        };
        (saver, rx)
    }

    fn notify(&self) {
        if let Some(tx) = self.tx.lock().expect("session lock").as_ref() {
            let _ = tx.try_send(());
        }
    }

    fn stop(&self) {
        self.tx.lock().expect("session lock").take();
    }

    fn write(
        &self,
        scheduled: bool,
        save: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        // Serialize snapshot collection as well as replacement. Otherwise an
        // older snapshot could finish after a close or clear operation.
        let _writer = self.writer.lock().expect("session writer");
        if scheduled && self.tx.lock().expect("session lock").is_none() {
            return Ok(());
        }
        save()
    }
}

fn save_wait(elapsed: Duration) -> Duration {
    SAVE_DELAY.min(MAX_SAVE_DELAY.saturating_sub(elapsed))
}

/// Wait for a quiet period, but checkpoint even during continuous tab activity.
fn next_save(rx: &Receiver<()>) -> bool {
    if rx.recv().is_err() {
        return false;
    }
    let first = Instant::now();
    loop {
        let wait = save_wait(first.elapsed());
        if wait.is_zero() {
            return true;
        }
        match rx.recv_timeout(wait) {
            Ok(()) => continue,
            Err(RecvTimeoutError::Timeout) => return true,
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
}

pub fn init(app: &AppHandle) {
    let (saver, rx) = SessionSaver::new();
    app.manage(saver);
    let saver_app = app.clone();
    std::thread::spawn(move || {
        while next_save(&rx) {
            let saver = saver_app.state::<SessionSaver>();
            let _ = saver.write(true, || save_session(&saver_app, false));
        }
    });
}

pub fn schedule(app: &AppHandle) {
    if crate::guest::active() {
        return;
    }
    let Some(saver) = app.try_state::<SessionSaver>() else {
        return;
    };
    saver.notify();
}

pub fn save_now(app: &AppHandle) -> Result<(), String> {
    save_immediately(app, false)
}

/// Writes the session even when no tabs are open. Closing the last window from its
/// last tab uses this so the next start does not bring those tabs back.
pub fn save_cleared(app: &AppHandle) -> Result<(), String> {
    save_immediately(app, true)
}

fn save_immediately(app: &AppHandle, allow_empty: bool) -> Result<(), String> {
    if crate::guest::active() {
        return Ok(());
    }
    let save = || save_session(app, allow_empty);
    match app.try_state::<SessionSaver>() {
        Some(saver) => saver.write(false, save),
        None => save(),
    }
}

fn save_session(app: &AppHandle, allow_empty: bool) -> Result<(), String> {
    let _span = crate::debug::performance::Span("session_save", std::time::Instant::now());
    let saved = tabs::session_tabs(app);
    if saved.tabs.is_empty() && !allow_empty {
        return Ok(());
    }
    let file = SessionFile {
        tabs: saved
            .tabs
            .into_iter()
            .map(|tab| SessionTabFile {
                url: tab.url,
                title: tab.title,
                pinned: tab.pinned,
                favicon: tab.favicon,
                muted: tab.muted,
                group_id: tab.group_id,
                workspace: tab.workspace,
                refresh_secs: tab.refresh_secs,
                watch_changes: tab.watch_changes,
                side_panels: tab.side_panels,
                origin: None,
            })
            .collect(),
        active_index: saved.active,
        groups: saved
            .groups
            .into_iter()
            .map(|group| SessionGroupFile {
                id: group.id,
                name: group.name,
                color: group.color,
                collapsed: group.collapsed,
                container: group.container,
            })
            .collect(),
        workspaces: saved.workspaces,
        active_workspace: saved.active_workspace,
        split: saved
            .split
            .map(|(left, right, ratio)| SessionSplitFile { left, right, ratio }),
        closed: tabs::closed_for_session(app),
        side_panels: tabs::saved_dock(app),
    };
    #[cfg(debug_assertions)]
    crate::debug::performance::mark("session_write");
    files::write_json(&paths::data_file(app, FILE), &file)
}

/// Stops the debounced writer so a late save cannot run after the window is gone.
pub fn shutdown(app: &AppHandle) {
    crate::privacy::close_windows(app);
    crate::panels::close_scripting_window(app);
    crate::page_errors::note_exiting();
    crate::undo::finish_all(app);
    if let Some(saver) = app.try_state::<SessionSaver>() {
        saver.stop();
    }
    if !crate::guest::active() {
        crate::history::flush(app);
        let _ = save_now(app);
        crate::panel_startup::clear(app);
    }
    crate::placement::flush(app);
    crate::status::flush(app);
}

pub fn restore(app: &AppHandle) -> Result<(), String> {
    let _timer = crate::debug::performance::Span("restore", std::time::Instant::now());
    let file: SessionFile = files::read_json(&paths::data_file(app, FILE));
    #[cfg(debug_assertions)]
    crate::debug::performance::mark("session_read");
    restore_file(app, file, settings::get(app).startup == "restore")
}

#[cfg(debug_assertions)]
pub fn benchmark_guest(app: &AppHandle, count: usize) -> Result<(), String> {
    let _timer = crate::debug::performance::Span("restore", std::time::Instant::now());
    let file = SessionFile {
        tabs: (0..count).map(|i| SessionTabFile {
            title: format!("Benchmark {}", i + 1),
            pinned: matches!(count, 5 | 10 | 15) && std::env::args_os().any(|arg| arg == "--ce-bench-pins"),
            url: "ce://history".into(),
            ..Default::default()
        }).collect(),
        active_index: count.checked_sub(1),
        ..Default::default()
    };
    restore_file(app, file, true)
}

fn restore_file(app: &AppHandle, mut file: SessionFile, restore_all: bool) -> Result<(), String> {
    crate::panel_startup::recover(app, &mut file);
    let side_panels = std::mem::take(&mut file.side_panels);
    tabs::restore_closed_list(app, std::mem::take(&mut file.closed));
    let workspaces = tabs::normalize_workspaces(file.workspaces);
    let known = |id: &str| workspaces.iter().any(|workspace| workspace.id == id);
    let active_workspace = if known(&file.active_workspace) {
        file.active_workspace.clone()
    } else {
        tabs::DEFAULT_WORKSPACE.to_string()
    };
    let mut saved: Vec<SessionTabFile> = file
        .tabs
        .into_iter()
        .enumerate()
        .map(|(index, mut tab)| {
            tab.origin = Some(index);
            if !known(&tab.workspace) {
                tab.workspace = tabs::DEFAULT_WORKSPACE.to_string();
            }
            if tab
                .group_id
                .is_some_and(|id| !file.groups.iter().any(|group| group.id == id))
            {
                tab.group_id = None;
            }
            tab
        })
        .filter(|tab| restorable(&tab.url))
        .collect();
    let active_origin = file
        .active_index
        .filter(|index| saved.iter().any(|tab| tab.origin == Some(*index)));
    if !restore_all {
        saved.retain(|tab| tab.pinned);
    }
    let pins = settings::get(app).pinned_tabs;
    saved = merge_startup_pins(saved, &pins);
    let recovering = crate::panel_startup::recovering();
    if saved.is_empty() && !recovering {
        let url = (!restore_all).then(|| tabs::home_url(app).to_string());
        tabs::create_tab(app, url, false, None)?;
        crate::panels::restore_dock(app, &side_panels);
        return Ok(());
    }
    saved.sort_by_key(|tab| !tab.pinned);
    let position_of = |origin: usize| saved.iter().position(|tab| tab.origin == Some(origin));
    let split = if restore_all {
        file.split.as_ref().and_then(|split| {
            Some((
                position_of(split.left)?,
                position_of(split.right)?,
                split.ratio,
            ))
        })
    } else {
        None
    };
    // Append only after resolving saved indices. Never activate a split
    // partner or an external home page while recovering from a startup hang.
    let active = if recovering {
        Some(recovery_tab(&mut saved, &active_workspace, split))
    } else if restore_all {
        active_origin.and_then(position_of)
    } else {
        None
    };
    let groups = if restore_all {
        file.groups
            .into_iter()
            .map(|group| tabs::TabGroup {
                id: group.id,
                name: group.name,
                color: group.color,
                collapsed: group.collapsed,
                container: group.container,
                window: tabs::WINDOW.to_string(),
            })
            .collect()
    } else {
        Vec::new()
    };
    let per_tab = saved.iter().any(|tab| !tab.side_panels.is_empty());
    let restored = saved
        .into_iter()
        .map(|tab| tabs::SessionTab {
            url: tab.url,
            title: tab.title,
            pinned: tab.pinned,
            favicon: tab.favicon,
            muted: tab.muted,
            group_id: if restore_all { tab.group_id } else { None },
            workspace: tab.workspace,
            refresh_secs: if restore_all { tab.refresh_secs } else { 0 },
            watch_changes: restore_all && tab.watch_changes,
            side_panels: tab.side_panels,
        })
        .collect();
    tabs::restore(
        app,
        tabs::RestoreState {
            startup_home: (!restore_all && !recovering).then(|| tabs::home_url(app).to_string()),
            tabs: restored,
            active,
            groups,
            workspaces,
            active_workspace,
            split,
        },
    )?;
    // A file from before panels belonged to tabs keeps that dock on the tab that is showing.
    if !per_tab {
        crate::panels::restore_dock(app, &side_panels);
    }
    Ok(())
}

/// A tab with no address, or one left on `about:blank`, has nothing to reopen.
fn restorable(url: &str) -> bool {
    let url = url.trim();
    !url.is_empty() && !url.to_ascii_lowercase().starts_with("about:blank")
}

fn recovery_tab(
    saved: &mut Vec<SessionTabFile>,
    workspace: &str,
    split: Option<(usize, usize, f64)>,
) -> usize {
    if let Some(index) = saved.iter().enumerate().position(|(i, tab)| {
        tab.url == paths::NEW_TAB
            && tab.workspace == workspace
            && split.is_none_or(|(left, right, _)| i != left && i != right)
    }) {
        return index;
    }
    saved.push(SessionTabFile {
        url: paths::NEW_TAB.into(),
        workspace: workspace.into(),
        ..Default::default()
    });
    saved.len() - 1
}

/// Settings pins open first. A tab already in the session keeps its title and favicon and is pinned.
/// It matches the pin the same way the reopen-pins button does, so a redirected pin is not opened twice.
/// Extra pinned copies of the same address on a pin's site are dropped.
fn merge_startup_pins(saved: Vec<SessionTabFile>, pins: &[String]) -> Vec<SessionTabFile> {
    let open: Vec<(&str, bool)> = saved
        .iter()
        .map(|tab| (tab.url.as_str(), tab.pinned))
        .collect();
    let matches = paths::match_pins(pins, &open);
    let mut used = vec![false; saved.len()];
    let mut merged = Vec::new();
    for (pin, found) in pins.iter().zip(matches) {
        match found {
            paths::PinMatch::Open(index) => {
                let mut tab = saved[index].clone();
                // Site-only pins can resume a redirect. Explicit page pins start at their saved URL.
                if (paths::pin_specificity(pin) > 0 || pin.contains(['?', '#'])) && tab.url != *pin {
                    tab.url.clone_from(pin);
                    tab.title.clone_from(pin);
                }
                tab.pinned = true;
                used[index] = true;
                merged.push(tab);
            }
            paths::PinMatch::Missing => merged.push(SessionTabFile {
                url: pin.clone(),
                pinned: true,
                workspace: crate::tabs::DEFAULT_WORKSPACE.to_string(),
                ..SessionTabFile::default()
            }),
            paths::PinMatch::Duplicate => {}
        }
    }
    let mut kept: Vec<String> = merged.iter().map(|tab| paths::pin_key(&tab.url)).collect();
    for (index, tab) in saved.into_iter().enumerate() {
        if used[index] {
            continue;
        }
        if tab.pinned && pins.iter().any(|pin| paths::same_pin_site(pin, &tab.url)) {
            let key = paths::pin_key(&tab.url);
            if kept.contains(&key) {
                continue;
            }
            kept.push(key);
        }
        merged.push(tab);
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::{SessionFile, SessionTabFile, merge_startup_pins, restorable};

    #[test]
    fn session_bursts_coalesce_and_cannot_postpone_checkpoints_forever() {
        use super::{MAX_SAVE_DELAY, SAVE_DELAY, SessionSaver, save_wait};
        use std::time::Duration;

        let (saver, rx) = SessionSaver::new();
        for _ in 0..10_000 {
            saver.notify();
        }
        assert_eq!(rx.try_iter().count(), 1);
        let tail = Duration::from_millis(20);
        assert_eq!(save_wait(Duration::ZERO), SAVE_DELAY);
        assert_eq!(save_wait(MAX_SAVE_DELAY - tail), tail);
        assert_eq!(save_wait(MAX_SAVE_DELAY + tail), Duration::ZERO);
        saver.notify();
        saver.stop();
        assert!(!super::next_save(&rx));
    }

    #[test]
    fn shutdown_flushes_after_an_active_writer_and_rejects_late_work() {
        use super::SessionSaver;
        use std::sync::mpsc::channel;

        let (saver, rx) = SessionSaver::new();
        let (entered, started) = channel();
        let (release, resume) = channel();
        let (record, order) = channel();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                saver.write(true, move || {
                    entered.send(()).unwrap();
                    resume.recv().unwrap();
                    Ok(())
                }).unwrap();
            });
            started.recv().unwrap();
            // Scheduling another change must never wait on a disk write.
            saver.notify();
            rx.try_recv().unwrap();
            saver.stop();
            assert!(saver.writer.try_lock().is_err());
            release.send(()).unwrap();
            saver.write(false, || {
                record.send("final").unwrap();
                Ok(())
            }).unwrap();
            saver.write(true, || panic!("stale session write")).unwrap();
        });
        assert_eq!(order.try_iter().collect::<Vec<_>>(), ["final"]);
    }

    #[test]
    fn recovery_keeps_saved_pages_lazy_and_reuses_a_safe_tab() {
        let mut saved = vec![tab("https://example.org", true), tab(crate::paths::NEW_TAB, false)];
        saved[1].workspace = "work".into();
        let split = Some((0, 1, 0.5));
        assert_eq!(super::recovery_tab(&mut saved, "work", split), 2);
        assert_eq!(super::recovery_tab(&mut saved, "work", split), 2);
        assert_eq!(saved.len(), 3);
        assert_eq!(saved[0].url, "https://example.org");
        assert_eq!(saved[2].url, crate::paths::NEW_TAB);
        assert_eq!(super::recovery_tab(&mut saved, "home", None), 3);
    }

    fn tab(url: &str, pinned: bool) -> SessionTabFile {
        SessionTabFile {
            url: url.into(),
            title: url.into(),
            pinned,
            ..SessionTabFile::default()
        }
    }

    #[test]
    fn an_older_session_file_still_loads() {
        let file: SessionFile = serde_json::from_str(
            r#"{"tabs":[{"url":"https://a.example","title":"A","pinned":false,"favicon":null}],"activeIndex":0}"#,
        )
        .expect("session parse");
        assert_eq!(file.tabs.len(), 1);
        assert_eq!(file.tabs[0].workspace, "");
        assert!(!file.tabs[0].muted);
        assert!(file.tabs[0].group_id.is_none());
        assert!(file.groups.is_empty());
        assert!(file.split.is_none());
        assert!(file.closed.is_empty());
        assert!(file.side_panels.is_empty());
        assert!(file.tabs[0].side_panels.is_empty());
        assert!(
            crate::tabs::normalize_workspaces(file.workspaces)
                .iter()
                .any(|workspace| workspace.id == crate::tabs::DEFAULT_WORKSPACE)
        );
    }

    #[test]
    fn a_tab_stores_its_own_panels() {
        let file: SessionFile = serde_json::from_str(
            r#"{"tabs":[{"url":"https://a.example","sidePanels":[{"id":"scripting","title":"Scripting","edge":"right","width":480,"collapsed":false}]}],"sidePanels":[{"id":"automations","title":"Automations","edge":"right","width":360,"collapsed":false}]}"#,
        )
        .expect("session parse");
        assert_eq!(file.tabs[0].side_panels[0].id, "scripting");
        assert_eq!(file.side_panels[0].id, "automations");
    }

    #[test]
    fn blank_pinned_tabs_are_not_restored() {
        let saved: Vec<SessionTabFile> = vec![
            tab("about:blank", true),
            tab("https://mail.example.com", true),
            tab(" about:blank#blocked", true),
            tab("", false),
            tab("https://news.example/", false),
        ]
        .into_iter()
        .filter(|tab| restorable(&tab.url))
        .collect();
        let merged = merge_startup_pins(saved, &["https://mail.example.com/".into()]);
        let urls: Vec<&str> = merged.iter().map(|tab| tab.url.as_str()).collect();
        assert_eq!(
            urls,
            vec!["https://mail.example.com", "https://news.example/"]
        );
        assert!(merged[0].pinned);
        assert!(!merged[1].pinned);
    }

    #[test]
    fn startup_pins_lead_and_reuse_open_tabs() {
        let saved = vec![
            tab("https://news.example/", false),
            tab("https://mail.example.com", false),
        ];
        let merged = merge_startup_pins(
            saved,
            &[
                "https://mail.example.com/".into(),
                "https://calendar.example".into(),
            ],
        );
        assert_eq!(merged[0].url, "https://mail.example.com");
        assert!(merged[0].pinned);
        assert_eq!(merged[0].title, "https://mail.example.com");
        assert_eq!(merged[1].url, "https://calendar.example");
        assert!(merged[1].pinned);
        assert!(!merged[2].pinned);
        assert_eq!(merged[2].url, "https://news.example/");
    }

    #[test]
    fn startup_restores_the_full_page_pin_over_a_partial_session_url() {
        let pin = "https://outlook.cloud.microsoft/mail/?actSwt=true";
        let saved = vec![tab("https://outlook.cloud.microsoft/mai", true)];
        let merged = merge_startup_pins(saved, &[pin.into()]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].url, pin);
        assert_eq!(merged[0].title, pin);
    }

    #[test]
    fn redirected_pins_are_reused_and_their_copies_dropped() {
        let sign_in = "https://cms.example/sign-in?redirect_url=%2F";
        let login = "https://app.example/auth/login?success_page=%2Fapp%2Ftoday";
        let saved = vec![
            tab("https://chat.example/", true),
            tab(sign_in, true),
            tab("https://app.example/app/today", true),
            tab(sign_in, true),
            tab(login, true),
            tab(sign_in, true),
            tab(login, true),
            tab("https://chat.example/c/123", true),
            tab("https://news.example/", false),
        ];
        let merged = merge_startup_pins(
            saved,
            &[
                "https://chat.example".into(),
                "https://cms.example".into(),
                "https://app.example/app/today".into(),
            ],
        );
        let urls: Vec<&str> = merged.iter().map(|tab| tab.url.as_str()).collect();
        assert_eq!(
            urls,
            vec![
                "https://chat.example/",
                sign_in,
                "https://app.example/app/today",
                login,
                "https://chat.example/c/123",
                "https://news.example/",
            ]
        );
    }
}
