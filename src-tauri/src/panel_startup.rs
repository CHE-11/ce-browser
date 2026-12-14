//! Keep session restore metadata-only until the extension environment has settled.
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use tauri::AppHandle;

use crate::{paths, session::SessionFile, tabs};

static RESTORING: AtomicBool = AtomicBool::new(false);
static LOG: Mutex<()> = Mutex::new(());

pub fn restoring() -> bool {
    RESTORING.load(Ordering::Acquire)
}

// Keep diagnostics local and bounded. Never include document URLs or page content.
pub fn log(app: &AppHandle, event: &str) {
    if crate::guest::active() {
        return;
    }
    let Ok(_guard) = LOG.lock() else {
        return;
    };
    let dir = paths::root_local_dir(app);
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("extension-panels.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() >= 512 * 1024) {
        let _ = fs::rename(&path, dir.join("extension-panels.previous.log"));
    }
    let ms = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{ms} pid={} {event}", std::process::id());
    }
}

pub fn begin(app: &AppHandle) {
    if !crate::guest::active() {
        RESTORING.store(true, Ordering::Release);
        log(app, "startup begin");
    }
}

fn marker(app: &AppHandle) -> std::path::PathBuf {
    paths::profile_dir(app).join("restoring-panels.json")
}

fn collapse_interrupted(file: &mut SessionFile, ids: &[String]) {
    for panel in file.side_panels.iter_mut().chain(
        file.tabs.iter_mut().flat_map(|tab| &mut tab.side_panels),
    ) {
        if tabs::extension_id_of(&panel.id).is_some() && ids.contains(&panel.id) {
            panel.collapsed = true;
        }
    }
}

pub fn recover(app: &AppHandle, file: &mut SessionFile) {
    if let Ok(bytes) = fs::read(marker(app))
        && let Ok(ids) = serde_json::from_slice::<Vec<String>>(&bytes)
    {
        log(app, &format!("interrupted restore, collapsing {ids:?}"));
        collapse_interrupted(file, &ids);
    }
}

pub fn arm(app: &AppHandle) {
    if crate::guest::active() {
        return;
    }
    let ids: Vec<_> = tabs::dock_panels(app, tabs::WINDOW)
        .into_iter()
        .filter(|p| !p.collapsed && tabs::extension_id_of(&p.id).is_some())
        .map(|p| p.id)
        .collect();
    log(app, &format!("expanded panels {ids:?}"));
    if !ids.is_empty()
        && let Err(error) = fs::write(marker(app), serde_json::json!(ids).to_string())
    {
        log(
            app,
            &format!("recovery marker write failed {:?}", error.kind()),
        );
    }
}

pub fn clear(app: &AppHandle) {
    if !crate::guest::active()
        && !crate::page_errors::restarting()
        && fs::remove_file(marker(app)).is_ok()
    {
        log(app, "restore marker cleared");
    }
}

pub fn resume(app: &AppHandle) {
    RESTORING.store(false, Ordering::Release);
    log(app, "resuming panel layout");
    for window in tabs::browser_labels(app) {
        crate::automation::panel::prepare_active_panels(app, &window);
        tabs::place_dock_views(app, &window);
        crate::automation::panel::reveal_active_panels(app, &window);
    }
    // A successful navigate call only queues the WebView2 load.
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(15));
        clear(&app);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_panels_collapse_in_both_session_formats() {
        let mut file: SessionFile = serde_json::from_str(
            r#"{"sidePanels":[{"id":"ext:a","width":400}],
                "tabs":[{"sidePanels":[{"id":"ext:a","pinned":true},
                {"id":"ext:b"},{"id":"agent"}]}]}"#,
        )
        .unwrap();
        collapse_interrupted(&mut file, &["ext:a".into(), "agent".into()]);
        assert!(file.side_panels[0].collapsed);
        assert_eq!(file.side_panels[0].width, 400.0);
        let panels = &file.tabs[0].side_panels;
        assert!(panels[0].collapsed && panels[0].pinned);
        assert!(!panels[1].collapsed && !panels[2].collapsed);
    }
}
