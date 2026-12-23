//! This computer's working copy of the open profile, kept in step with the sync folder.
//!
//! The browser reads and writes its JSON stores in local app data. Only the sync thread touches
//! the copies in the sync folder, so a cloud client that is hashing, uploading or downloading a
//! file can never hold up a page load or a settings change. Bulk folders such as extensions and
//! board images stay in the sync folder.
//!
//! For each file the engine compares three copies: the live one here, the one in the sync folder,
//! and the base, which is the last content both agreed on. One changed side is copied over the
//! other. Two changed sides are merged.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, RwLock, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};

use crate::sync_conflicts::{self, SyncStamp};
use crate::sync_watch::{Identity, Notification, identity};
use crate::{file_lock, files, paths, profiles, sync_merge};

/// Wait for a burst of edits to end, but not forever.
const QUIET: Duration = Duration::from_secs(3);
const LONGEST_WAIT: Duration = Duration::from_secs(15);
/// Change notifications can be missed, and some virtual drives never send them.
const POLL: Duration = Duration::from_secs(30);
/// How soon to look again after an error or a damaged file.
const RETRY: Duration = Duration::from_secs(5);
/// A provider can keep a file's size and time across a write. Read everything this often.
const AUDIT: Duration = Duration::from_secs(600);
/// A damaged file in the sync folder may be a download still in progress.
const DAMAGED_GRACE: Duration = Duration::from_secs(30);
/// A locked file or a drive that is reconnecting is normal. Report it once it lasts.
const ERROR_GRACE: Duration = Duration::from_secs(60);
/// Startup does not wait longer than this for the sync folder once a local copy exists.
const STARTUP_LIMIT: Duration = Duration::from_secs(4);
const FIRST_COPY_LIMIT: Duration = Duration::from_secs(60);

/// Files that change with ordinary browsing upload less often.
fn spacing(name: &str) -> Duration {
    Duration::from_secs(match name {
        "history-text.json" => 300,
        "history.json" | "session.json" | "stats.json" | "downloads.json" | "prices.json"
        | "model-prices.json" | "window.json" => 60,
        _ => 0,
    })
}

/// Stores that can take new content while the browser runs. The others keep their state in
/// memory, so a change from another computer waits for the next start or close.
fn reloadable(name: &str) -> bool {
    matches!(
        name,
        "settings.json" | "bookmarks.json" | "history.json" | "extensions.json"
            | "host-extensions.json" | "boards.json"
    )
}

/// Older versions of the browser on other computers order these files by their stamp.
fn stamped(name: &str) -> bool {
    matches!(
        name,
        "settings.json" | "bookmarks.json" | "history.json" | "extensions.json"
            | "host-extensions.json"
    )
}

fn replicated(name: &str) -> bool {
    name.ends_with(".json")
        && !name.starts_with(['~', '.'])
        && name != "profiles.json"
        && !sync_conflicts::is_conflict_name(name)
        && sync_conflicts::numbered_original(name).is_none()
}

fn names_in(dir: &Path, names: &mut BTreeSet<String>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if replicated(&name) && entry.file_type().is_ok_and(|kind| kind.is_file()) {
            names.insert(name);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// No store has read its file yet, so every file can change.
    Startup,
    Running,
    /// Every store has saved for the last time.
    Closing,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Row {
    /// None while the live copy holds something the sync folder does not.
    local: Option<Identity>,
    remote: Option<Identity>,
    revision: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    files: BTreeMap<String, Row>,
}

struct Dirty {
    seen: Option<Identity>,
    since: Instant,
    changed: Instant,
}

enum Remote {
    Missing,
    Damaged,
    Json(Value, SyncStamp),
}

#[derive(PartialEq, Eq)]
enum Step {
    Clean,
    /// Live content changed, or the state moved on. Look at the file again now.
    Again,
    Waiting,
}

#[derive(Default)]
pub struct Report {
    /// Live files that got new content while their stores were loaded.
    pub reload: Vec<String>,
    pub waiting: usize,
    pub error: Option<String>,
}

pub struct Replica {
    live: PathBuf,
    root: PathBuf,
    cloud: PathBuf,
    machine: String,
    state: State,
    changed: bool,
    dirty: HashMap<String, Dirty>,
    pushed: HashMap<String, Instant>,
    damaged: HashMap<String, Instant>,
    /// Sync folder copy already found to need a start or close, so it is not read every second.
    deferred: HashMap<String, Option<Identity>>,
    local_watch: Option<Notification>,
    cloud_watch: Option<Notification>,
    polled: Option<Instant>,
    audited: Instant,
    failing: Option<Instant>,
}

fn state_dir(live: &Path) -> PathBuf {
    live.join(".sync")
}

fn base_file(live: &Path, name: &str) -> PathBuf {
    state_dir(live).join("base").join(name)
}

fn read_value(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Content without the stamp, and the stamp.
fn split_stamp(mut value: Value) -> (Value, SyncStamp) {
    let stamp = value
        .as_object_mut()
        .and_then(|object| object.remove("syncStamp"))
        .and_then(|stamp| serde_json::from_value(stamp).ok())
        .unwrap_or_default();
    (value, stamp)
}

fn read_content(path: &Path) -> Option<Value> {
    read_value(path).map(|value| split_stamp(value).0)
}

fn modified(path: &Path) -> SystemTime {
    fs::metadata(path)
        .and_then(|meta| meta.modified())
        .unwrap_or(UNIX_EPOCH)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

impl Replica {
    pub fn new(live: PathBuf, root: PathBuf, cloud: PathBuf, machine: String) -> Self {
        let state = read_value(&state_dir(&live).join("state.json"))
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default();
        Self {
            local_watch: Notification::open(&live, false),
            cloud_watch: Notification::open(&cloud, false),
            live,
            root,
            cloud,
            machine,
            state,
            changed: false,
            dirty: HashMap::new(),
            pushed: HashMap::new(),
            damaged: HashMap::new(),
            deferred: HashMap::new(),
            polled: None,
            audited: Instant::now(),
            failing: None,
        }
    }

    /// Checks what changed and copies what is due. `force` skips the waits.
    /// `loaded` tells whether stores are holding content they read from the live files.
    pub fn pass(
        &mut self,
        phase: Phase,
        force: bool,
        now: Instant,
        loaded: &dyn Fn() -> bool,
    ) -> Report {
        let local_changed = self.local_watch.as_ref().is_none_or(Notification::changed);
        let cloud_changed = self.cloud_watch.as_ref().is_some_and(Notification::changed);
        let troubled = self.failing.is_some() || !self.damaged.is_empty();
        let wait = if troubled { RETRY } else { POLL };
        let poll = force
            || cloud_changed
            || self.polled.is_none_or(|last| now.duration_since(last) >= wait);
        if !local_changed && !poll && self.dirty.is_empty() {
            return Report {
                waiting: self.deferred.len(),
                ..Report::default()
            };
        }
        let mut report = Report::default();
        // Set before the files are read, so one caught mid-write can ask for another look.
        if poll {
            self.polled = Some(now);
        }
        // An unplugged drive or a cloud client that has not started looks like an empty folder.
        // Nothing may be written there.
        if poll && !self.root.join("profiles.json").is_file() {
            report.error = Some(format!("The sync folder is missing: {}", self.root.display()));
        } else {
            self.copy_due(phase, force, poll, now, loaded, &mut report);
        }
        if self.changed && self.save_state().is_ok() {
            self.changed = false;
        }
        report.waiting = self.dirty.len() + self.deferred.len();
        match &report.error {
            None => self.failing = None,
            Some(_) => {
                let since = *self.failing.get_or_insert(now);
                if !force && now.duration_since(since) < ERROR_GRACE {
                    report.error = None;
                }
            }
        }
        report
    }

    fn copy_due(
        &mut self,
        phase: Phase,
        force: bool,
        poll: bool,
        now: Instant,
        loaded: &dyn Fn() -> bool,
        report: &mut Report,
    ) {
        if poll && now.duration_since(self.audited) >= AUDIT {
            self.audited = now;
            for row in self.state.files.values_mut() {
                row.remote = None;
            }
        }
        let mut names: BTreeSet<String> = self.state.files.keys().cloned().collect();
        names_in(&self.live, &mut names);
        if poll {
            names_in(&self.cloud, &mut names);
        }
        for name in names {
            // A merge writes the live copy first and the sync folder second.
            for _ in 0..3 {
                match self.sync_file(&name, phase, force, poll, now, loaded, report) {
                    Ok(Step::Again) => continue,
                    Ok(_) => {}
                    Err(error) => {
                        report.error.get_or_insert(error);
                    }
                }
                break;
            }
        }
    }

    fn save_state(&self) -> Result<(), String> {
        files::write_json(&state_dir(&self.live).join("state.json"), &self.state)
    }

    fn base(&self, name: &str) -> Option<Value> {
        read_content(&base_file(&self.live, name))
    }

    fn save_base(&self, name: &str, content: &Value) -> Result<(), String> {
        files::write_json(&base_file(&self.live, name), content)
    }

    fn record(&mut self, name: &str, local: Option<Identity>, remote: Option<Identity>, revision: u64) {
        let row = self.state.files.entry(name.to_string()).or_default();
        row.revision = row.revision.max(revision);
        row.local = local;
        row.remote = remote;
        self.changed = true;
        self.deferred.remove(name);
        self.damaged.remove(name);
        if local.is_some() {
            self.dirty.remove(name);
        }
    }

    fn due(&mut self, name: &str, seen: Option<Identity>, now: Instant) -> bool {
        let dirty = self.dirty.entry(name.to_string()).or_insert(Dirty {
            seen,
            since: now,
            changed: now,
        });
        if dirty.seen != seen {
            dirty.seen = seen;
            dirty.changed = now;
        }
        let settled = now.duration_since(dirty.changed) >= QUIET
            || now.duration_since(dirty.since) >= LONGEST_WAIT;
        settled
            && self
                .pushed
                .get(name)
                .is_none_or(|last| now.duration_since(*last) >= spacing(name))
    }

    fn read_remote(&self, name: &str) -> Result<Remote, String> {
        let path = self.cloud.join(name);
        match files::read_settled(&path) {
            Ok(files::Settled::Missing) => Ok(Remote::Missing),
            Ok(files::Settled::Damaged) => Ok(Remote::Damaged),
            Ok(files::Settled::Json(bytes)) => match serde_json::from_slice(&bytes) {
                Ok(value) => {
                    let (content, stamp) = split_stamp(value);
                    Ok(Remote::Json(content, stamp))
                }
                Err(_) => Ok(Remote::Damaged),
            },
            Err(error) => Err(format!(
                "{} is in use by another program: {error}",
                path.display()
            )),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn sync_file(
        &mut self,
        name: &str,
        phase: Phase,
        force: bool,
        poll: bool,
        now: Instant,
        loaded: &dyn Fn() -> bool,
        report: &mut Report,
    ) -> Result<Step, String> {
        let live = self.live.join(name);
        let cloud = self.cloud.join(name);
        let row = self.state.files.get(name).cloned();
        let local_id = identity(&live);
        let known_remote = row.as_ref().and_then(|row| row.remote);
        let remote_id = if poll { identity(&cloud) } else { known_remote };
        // A power loss can leave a file of the right size filled with zeros.
        let intact = phase != Phase::Startup || starts_like_json(&live);
        let local_clean =
            intact && local_id.is_some() && row.as_ref().is_some_and(|row| row.local == local_id);
        let remote_clean = remote_id.is_some() && remote_id == known_remote;
        if local_clean && remote_clean {
            self.dirty.remove(name);
            self.deferred.remove(name);
            return Ok(Step::Clean);
        }
        // An unfinished merge goes out at once: the row has no local copy recorded.
        let unfinished = row.as_ref().is_some_and(|row| row.local.is_none() && row.remote.is_some());
        if !local_clean && !self.due(name, local_id, now) && remote_clean && !force && !unfinished {
            return Ok(Step::Waiting);
        }
        let can_change = phase != Phase::Running && !(phase == Phase::Startup && loaded());
        if !can_change && !reloadable(name) && self.deferred.get(name) == Some(&remote_id) {
            self.dirty.remove(name);
            return Ok(Step::Waiting);
        }

        let local = read_content(&live);
        let remote = self.read_remote(name)?;
        if identity(&cloud) != remote_id || identity(&live) != local_id {
            // Still being written. The next pass sees the finished file.
            self.polled = None;
            return Ok(Step::Waiting);
        }
        let known_revision = row.map_or(0, |row| row.revision);
        let (remote, stamp) = match (remote, &local) {
            (Remote::Json(content, stamp), _) => (content, stamp),
            (Remote::Missing, Some(local)) => {
                return self.push(name, local, local_id, remote_id, known_revision, now);
            }
            (Remote::Missing, None) => {
                self.dirty.remove(name);
                if self.state.files.remove(name).is_some() {
                    self.changed = true;
                }
                return Ok(Step::Clean);
            }
            (Remote::Damaged, _) => {
                return self.repair(name, local.as_ref(), local_id, remote_id, phase, now);
            }
        };
        let revision = stamp.revision.max(known_revision);
        let base = self.base(name);
        let Some(local) = local else {
            return self.pull(name, None, local_id, &remote, &remote, remote_id, revision, can_change, report);
        };
        if sync_merge::same(name, &local, &remote) {
            self.save_base(name, &remote)?;
            self.record(name, local_id, remote_id, revision);
            return Ok(Step::Clean);
        }
        if let Some(base) = &base {
            if sync_merge::same(name, &remote, base) {
                return self.push(name, &local, local_id, remote_id, revision, now);
            }
            if sync_merge::same(name, &local, base) {
                return self.pull(name, Some(&local), local_id, &remote, &remote, remote_id, revision, can_change, report);
            }
        }
        let ours_newer = modified(&live) >= modified(&cloud);
        let merged = sync_merge::merge(name, base.as_ref(), &local, &remote, ours_newer);
        self.pull(name, Some(&local), local_id, &merged, &remote, remote_id, revision, can_change, report)
    }

    /// Writes `content` to the live copy. `remote` becomes the base because the live copy now
    /// includes it, so a merge that fails to upload is retried as a plain upload.
    #[allow(clippy::too_many_arguments)]
    fn pull(
        &mut self,
        name: &str,
        local: Option<&Value>,
        local_id: Option<Identity>,
        content: &Value,
        remote: &Value,
        remote_id: Option<Identity>,
        revision: u64,
        can_change: bool,
        report: &mut Report,
    ) -> Result<Step, String> {
        if !can_change && !reloadable(name) {
            self.dirty.remove(name);
            self.deferred.insert(name.to_string(), remote_id);
            return Ok(Step::Waiting);
        }
        let live = self.live.join(name);
        let mut content = content.clone();
        if name == "settings.json"
            && let Some(local) = local
        {
            sync_conflicts::copy_machine_local(local, &mut content);
        }
        {
            let _lock = file_lock::lock(&live)?;
            if identity(&live) != local_id {
                return Ok(Step::Again);
            }
            if !can_change {
                // Until its store reloads, a save still starts from the content it loaded.
                stale()
                    .entry(live.clone())
                    .or_insert_with(|| local.cloned().unwrap_or(Value::Null));
                report.reload.push(name.to_string());
            }
            files::write_json(&live, &content)?;
            self.save_base(name, remote)?;
        }
        let complete = sync_merge::same(name, &content, remote);
        let written = if complete { identity(&live) } else { None };
        self.record(name, written, remote_id, revision);
        Ok(if complete { Step::Clean } else { Step::Again })
    }

    fn push(
        &mut self,
        name: &str,
        content: &Value,
        local_id: Option<Identity>,
        remote_id: Option<Identity>,
        revision: u64,
        now: Instant,
    ) -> Result<Step, String> {
        let cloud = self.cloud.join(name);
        let revision = revision.saturating_add(1);
        let mut document = content.clone();
        if stamped(name)
            && let Some(object) = document.as_object_mut()
        {
            let stamp = SyncStamp {
                revision,
                machine_id: self.machine.clone(),
                base_revision: revision - 1,
                written_at: now_ms(),
            };
            object.insert(
                "syncStamp".into(),
                serde_json::to_value(stamp).map_err(|error| error.to_string())?,
            );
        }
        if identity(&cloud) != remote_id {
            self.polled = None;
            return Ok(Step::Waiting);
        }
        files::write_json(&cloud, &document)?;
        self.save_base(name, content)?;
        self.record(name, local_id, identity(&cloud), revision);
        self.pushed.insert(name.to_string(), now);
        Ok(Step::Clean)
    }

    /// The copy in the sync folder is empty or not JSON. Never load it. Replace it with the good
    /// copy once it has had time to finish downloading.
    fn repair(
        &mut self,
        name: &str,
        local: Option<&Value>,
        local_id: Option<Identity>,
        remote_id: Option<Identity>,
        phase: Phase,
        now: Instant,
    ) -> Result<Step, String> {
        let cloud = self.cloud.join(name);
        let since = *self.damaged.entry(name.to_string()).or_insert(now);
        let Some(local) = local else {
            if phase == Phase::Startup
                && let Some(base) = self.base(name)
            {
                files::write_json(&self.live.join(name), &base)?;
            }
            return Err(format!("{} is damaged.", cloud.display()));
        };
        if phase != Phase::Running || now.duration_since(since) < DAMAGED_GRACE {
            return Ok(Step::Waiting);
        }
        files::keep_damaged(&cloud);
        self.push(name, local, local_id, remote_id, 0, now)
    }
}

fn starts_like_json(path: &Path) -> bool {
    use std::io::Read;
    let mut first = [0u8; 1];
    fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut first))
        .is_ok_and(|()| first[0] != 0)
}

// ---- The open profile ----

#[derive(Clone)]
struct Open {
    live: PathBuf,
    cloud: PathBuf,
}

static OPEN: RwLock<Option<Open>> = RwLock::new(None);
static ENGINE: Mutex<Option<Replica>> = Mutex::new(None);
/// Changes on every open and close, so a slow startup pass cannot bring back an old folder.
static SESSION: AtomicU64 = AtomicU64::new(0);
static LOADED: AtomicBool = AtomicBool::new(false);
static RELOAD: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Live files newer than what their store has in memory, with the content the store loaded.
static STALE: Mutex<BTreeMap<PathBuf, Value>> = Mutex::new(BTreeMap::new());
static SYNCED_AT: AtomicU64 = AtomicU64::new(0);
static WAITING: AtomicUsize = AtomicUsize::new(0);

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

fn stale() -> MutexGuard<'static, BTreeMap<PathBuf, Value>> {
    hold(&STALE)
}

fn opened() -> Option<Open> {
    OPEN.read().unwrap_or_else(|error| error.into_inner()).clone()
}

/// Live copy of one of the open profile's stores. None when no sync folder is set.
pub fn live_file(name: &str) -> Option<PathBuf> {
    replicated(name).then(opened).flatten().map(|open| open.live.join(name))
}

/// The open profile's folder in the sync folder. Asking the registry reads it from there.
pub fn cloud_dir() -> Option<PathBuf> {
    opened().map(|open| open.cloud)
}

/// Freshest copy of a file when `dir` is the open profile's folder in the sync folder.
pub fn freshest(dir: &Path, name: &str) -> PathBuf {
    opened()
        .filter(|open| open.cloud == dir && replicated(name))
        .map(|open| open.live.join(name))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| dir.join(name))
}

fn is_live(path: &Path) -> Option<Open> {
    opened().filter(|open| path.parent() == Some(open.live.as_path()))
}

fn live_root(app: &AppHandle, root: &Path) -> PathBuf {
    let key = root.to_string_lossy().replace('/', "\\").to_lowercase();
    let digest = Sha256::digest(key.trim_end_matches('\\').as_bytes());
    let hex: String = digest[..8].iter().map(|byte| format!("{byte:02x}")).collect();
    paths::root_local_dir(app).join("sync-live").join(hex)
}

/// Brings the open profile's live copy up to date before its stores load.
pub fn open(app: &AppHandle) {
    close();
    if crate::guest::active() {
        return;
    }
    let Some(root) = paths::storage_root() else {
        return;
    };
    let id = profiles::active_id();
    let folder = profiles::folder_name(app, &id);
    let cloud = root.join(&folder);
    let live = live_root(app, &root).join(&id);
    if let Err(error) = fs::create_dir_all(state_dir(&live).join("base")) {
        // The stores keep using the sync folder directly.
        eprintln!("sync: could not create {}: {error}", live.display());
        return;
    }
    let first = !state_dir(&live).join("state.json").is_file();
    if first {
        adopt_earlier(app, &folder, &live, &cloud);
    }
    let session = SESSION.fetch_add(1, Ordering::SeqCst) + 1;
    LOADED.store(false, Ordering::SeqCst);
    let mut engine = Replica::new(live.clone(), root, cloud.clone(), sync_conflicts::machine_id(app));
    let (done, finished) = mpsc::channel();
    std::thread::spawn(move || {
        let loaded = || LOADED.load(Ordering::SeqCst);
        let report = engine.pass(Phase::Startup, true, Instant::now(), &loaded);
        let mut slot = hold(&ENGINE);
        if SESSION.load(Ordering::SeqCst) == session {
            let _ = accept(report);
            *slot = Some(engine);
        }
        drop(slot);
        let _ = done.send(());
    });
    let limit = if first { FIRST_COPY_LIMIT } else { STARTUP_LIMIT };
    if finished.recv_timeout(limit).is_err() {
        eprintln!("sync: the sync folder is slow, starting from this computer's copy");
    }
    LOADED.store(true, Ordering::SeqCst);
    *OPEN.write().unwrap_or_else(|error| error.into_inner()) = Some(Open { live, cloud });
}

/// The version before this one kept an unresolved edit beside the sync folder, and the last good
/// copy of each file. Both are still worth having on the first run.
fn adopt_earlier(app: &AppHandle, folder: &str, live: &Path, cloud: &Path) {
    for (name, ours, base) in sync_conflicts::held_edits(app, folder) {
        let kept = files::write_json(&live.join(&name), &ours).is_ok();
        if kept && !base.is_null() {
            let _ = files::write_json(&base_file(live, &name), &base);
        }
        if kept {
            sync_conflicts::forget_held(app, &format!("{folder}/{name}"));
        }
    }
    let mut names = BTreeSet::new();
    names_in(cloud, &mut names);
    for name in names {
        if !live.join(&name).exists()
            && !starts_like_json(&cloud.join(&name))
            && let Some(base) = sync_conflicts::earlier_base(app, &format!("{folder}/{name}"))
        {
            let _ = files::write_json(&live.join(&name), &base);
        }
    }
}

pub fn close() {
    SESSION.fetch_add(1, Ordering::SeqCst);
    *hold(&ENGINE) = None;
    *OPEN.write().unwrap_or_else(|error| error.into_inner()) = None;
    stale().clear();
    hold(&RELOAD).clear();
    WAITING.store(0, Ordering::Relaxed);
}

fn accept(report: Report) -> Result<(), String> {
    let mut reload = hold(&RELOAD);
    for name in report.reload {
        if !reload.contains(&name) {
            reload.push(name);
        }
    }
    WAITING.store(report.waiting, Ordering::Relaxed);
    match report.error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn run(phase: Phase, force: bool) -> Result<(), String> {
    let mut slot = hold(&ENGINE);
    let Some(engine) = slot.as_mut() else {
        return if force && opened().is_some() {
            Err("The sync folder is still being read. Try again in a moment.".into())
        } else {
            Ok(())
        };
    };
    let report = engine.pass(phase, force, Instant::now(), &|| true);
    if engine.failing.is_none() {
        // Whole minutes, so the status event does not fire every second.
        SYNCED_AT.store(now_ms() / 60_000 * 60_000, Ordering::Relaxed);
    }
    accept(report)
}

/// One turn of the sync thread. Cheap when nothing changed.
pub fn tick() -> Result<(), String> {
    run(Phase::Running, false)
}

/// Copies everything that can move while the browser is open, without the usual waits.
pub fn sync_now() -> Result<(), String> {
    run(Phase::Running, true)
}

/// Copies everything, for a browser that is closing or changing its sync folder.
pub fn finish() -> Result<(), String> {
    run(Phase::Closing, true)
}

/// Every profile's changes must reach the sync folder before that folder moves, because the
/// copies on this computer are dropped afterwards.
pub fn settle(app: &AppHandle) -> Result<(), String> {
    let Some(root) = paths::storage_root() else {
        return Ok(());
    };
    let active = profiles::active_id();
    let others: Vec<String> = profiles::ids(app).into_iter().filter(|id| *id != active).collect();
    if others.iter().any(|id| profiles::is_open(id)) {
        return Err("Close your other profiles before moving the sync folder.".into());
    }
    finish()?;
    let mut waiting = WAITING.load(Ordering::Relaxed);
    for id in others {
        let live = live_root(app, &root).join(&id);
        if !state_dir(&live).is_dir() {
            continue;
        }
        let cloud = root.join(profiles::folder_name(app, &id));
        let mut engine = Replica::new(live, root.clone(), cloud, sync_conflicts::machine_id(app));
        let report = engine.pass(Phase::Closing, true, Instant::now(), &|| false);
        if let Some(error) = report.error {
            return Err(error);
        }
        waiting += report.waiting;
    }
    if waiting > 0 {
        return Err("Some files are still syncing. Try again in a moment.".into());
    }
    Ok(())
}

/// When the last pass without an error ended, and how many files still wait.
pub fn progress() -> (Option<u64>, usize) {
    let at = SYNCED_AT.load(Ordering::Relaxed);
    ((at > 0).then_some(at), WAITING.load(Ordering::Relaxed))
}

/// Copies the live stores into `dir`. Used when the profile moves back to app data.
pub fn export_to(dir: &Path) -> Result<(), String> {
    let Some(open) = opened() else {
        return Ok(());
    };
    let mut names = BTreeSet::new();
    names_in(&open.live, &mut names);
    for name in names {
        if let Some(value) = read_value(&open.live.join(&name)) {
            files::write_json(&dir.join(&name), &value)?;
        }
    }
    Ok(())
}

/// Drops this computer's copies of the profiles in `root`. Call `settle` first.
pub fn discard(app: &AppHandle, root: &Path) {
    close();
    let _ = fs::remove_dir_all(live_root(app, root));
}

/// Drops the live copy of a deleted profile.
pub fn forget(app: &AppHandle, id: &str) {
    if let Some(root) = paths::storage_root()
        && !id.is_empty()
        && id != profiles::active_id()
    {
        let _ = fs::remove_dir_all(live_root(app, &root).join(id));
    }
}

/// Saves a live store. None when `path` is not one.
pub fn store(path: &Path, value: &impl Serialize) -> Option<Result<(), String>> {
    is_live(path)?;
    Some(store_live(path, value))
}

fn store_live(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let _lock = file_lock::lock(path)?;
    let mut stale = stale();
    let Some(loaded) = stale.get_mut(path) else {
        drop(stale);
        return files::write_json(path, value);
    };
    // The sync folder's change is already on disk and the store has not read it yet.
    let ours = split_stamp(serde_json::to_value(value).map_err(|error| error.to_string())?).0;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let merged = match read_content(path) {
        Some(disk) => sync_merge::merge(&name, Some(loaded), &ours, &disk, true),
        None => ours.clone(),
    };
    files::write_json(path, &merged)?;
    *loaded = ours;
    Ok(())
}

/// Reads a live store. A damaged file falls back to the last synced copy, never to an empty one.
pub fn read_json<T: DeserializeOwned + Default>(path: &Path) -> Option<T> {
    let open = is_live(path)?;
    let value = match files::read_json_checked::<T>(path) {
        Ok(Some(value)) => Some(value),
        Ok(None) | Err(_) => path
            .file_name()
            .and_then(|name| read_content(&base_file(&open.live, &name.to_string_lossy())))
            .and_then(|value| serde_json::from_value(value).ok()),
    };
    Some(value.unwrap_or_default())
}

/// Last synced content of a live store. The outer None means it was never synced.
pub fn base_value(path: &Path) -> Option<Option<Value>> {
    let open = is_live(path)?;
    let base = base_file(&open.live, &path.file_name()?.to_string_lossy());
    base.is_file().then(|| read_content(&base))
}

/// Gives stores the content that arrived from the sync folder. Runs without the sync lock,
/// because a settings change can wait on the main thread.
pub fn apply_reloads(app: &AppHandle) {
    let waiting = std::mem::take(&mut *hold(&RELOAD));
    for name in waiting {
        let Some(path) = live_file(&name) else {
            continue;
        };
        if !reload(app, &name, &path) {
            hold(&RELOAD).push(name);
        }
    }
}

fn reload(app: &AppHandle, name: &str, path: &Path) -> bool {
    for _ in 0..5 {
        let before = identity(path);
        match name {
            "settings.json" => {
                if crate::settings::reload(app).is_err() {
                    return false;
                }
            }
            "bookmarks.json" => crate::bookmarks::reload(app),
            "history.json" => {
                if !crate::history::reload(app) {
                    return false;
                }
            }
            "extensions.json" => crate::extensions::adopt_saved(app),
            "host-extensions.json" => crate::host_extensions::adopt_saved(app),
            "boards.json" => {
                let _ = app.emit("boards-changed", crate::boards::snapshot(app));
            }
            _ => {}
        }
        let Ok(_lock) = file_lock::lock(path) else {
            return false;
        };
        // A save during the reload may hold edits this reload did not see.
        if identity(path) == before {
            stale().remove(path);
            drop(_lock);
            if name == "extensions.json" {
                let _ = crate::extensions::sync_on_startup(app);
            }
            return true;
        }
    }
    false
}

#[cfg(test)]
#[path = "replica_tests.rs"]
mod tests;
