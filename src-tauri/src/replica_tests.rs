use super::*;
use serde_json::json;

/// One computer: its own live folder, sharing `root` with the others.
struct Computer {
    engine: Replica,
    now: Instant,
}

impl Computer {
    fn new(dir: &Path, name: &str) -> Self {
        let live = dir.join(name);
        fs::create_dir_all(state_dir(&live).join("base")).unwrap();
        let root = dir.join("cloud");
        let engine = Replica::new(live, root.clone(), root.join("Default"), name.into());
        Self { engine, now: Instant::now() }
    }

    fn write(&self, name: &str, value: Value) {
        files::write_json(&self.engine.live.join(name), &value).unwrap();
    }

    fn read(&self, name: &str) -> Value {
        read_content(&self.engine.live.join(name)).unwrap()
    }

    fn pass(&mut self, phase: Phase, force: bool, after: u64) -> Report {
        self.now += Duration::from_secs(after);
        self.engine.pass(phase, force, self.now, &|| phase != Phase::Startup)
    }

    fn sync(&mut self) {
        let report = self.pass(Phase::Running, true, 1);
        assert_eq!(report.error, None);
        for name in report.reload {
            stale().remove(&self.engine.live.join(name));
        }
    }
}

fn shared(name: &str) -> PathBuf {
    let dir = files::test_dir(name).canonicalize().unwrap();
    fs::create_dir_all(dir.join("cloud").join("Default")).unwrap();
    fs::write(dir.join("cloud").join("profiles.json"), "{}").unwrap();
    dir
}

fn cloud(dir: &Path, name: &str) -> PathBuf {
    dir.join("cloud").join("Default").join(name)
}

#[test]
fn edits_from_two_computers_both_arrive_and_then_everything_is_quiet() {
    let dir = shared("replica-merge");
    let (mut a, mut b) = (Computer::new(&dir, "a"), Computer::new(&dir, "b"));
    a.write("settings.json", json!({"theme": "zinc", "home": "x", "downloadDir": "A"}));
    a.sync();
    b.sync();
    b.write("settings.json", json!({"theme": "nord", "home": "x", "downloadDir": "B"}));
    a.write("settings.json", json!({"theme": "zinc", "home": "y", "downloadDir": "A"}));
    a.sync();
    b.sync();
    a.sync();
    assert_eq!(a.read("settings.json"), json!({"theme": "nord", "home": "y", "downloadDir": "A"}));
    assert_eq!(b.read("settings.json"), json!({"theme": "nord", "home": "y", "downloadDir": "B"}));
    let stamp = |dir: &Path| split_stamp(read_value(&cloud(dir, "settings.json")).unwrap()).1;
    let settled = stamp(&dir);
    assert_eq!(settled.revision, 3);
    for _ in 0..3 {
        a.sync();
        b.sync();
    }
    assert_eq!(stamp(&dir).revision, settled.revision, "no computer answers its own echo");
}

#[test]
fn a_burst_of_saves_is_one_upload_and_history_waits_a_minute() {
    let dir = shared("replica-burst");
    let mut a = Computer::new(&dir, "a");
    a.write("history.json", json!({"items": []}));
    a.write("keywords.json", json!({"n": 0}));
    a.sync();
    let uploaded = |name: &str| read_content(&cloud(&dir, name)).unwrap();
    for n in 1..=2 {
        a.write("keywords.json", json!({"n": n}));
        a.write("history.json", json!({"items": [], "n": n}));
        assert!(a.pass(Phase::Running, false, 1).waiting > 0);
        assert_eq!(uploaded("keywords.json"), json!({"n": 0}));
    }
    a.pass(Phase::Running, false, 4);
    assert_eq!(uploaded("keywords.json"), json!({"n": 2}));
    assert_eq!(uploaded("history.json"), json!({"items": []}));
    a.pass(Phase::Running, false, 60);
    assert_eq!(uploaded("history.json"), json!({"items": [], "n": 2}));
}

#[test]
fn a_zeroed_cloud_file_never_reaches_the_browser_and_is_repaired() {
    let dir = shared("replica-damaged");
    let mut a = Computer::new(&dir, "a");
    let good = json!({"items": [{"id": 1, "url": "https://example.com/"}]});
    a.write("history.json", good.clone());
    a.sync();
    fs::write(cloud(&dir, "history.json"), vec![0u8; 4096]).unwrap();
    a.pass(Phase::Running, false, 31);
    assert_eq!(a.read("history.json"), good);
    assert_eq!(fs::read(cloud(&dir, "history.json")).unwrap()[0], 0, "it may still be downloading");
    a.pass(Phase::Running, false, 31);
    assert_eq!(read_content(&cloud(&dir, "history.json")).unwrap(), good);
    assert_eq!(a.read("history.json"), good);
}

#[test]
fn a_zeroed_live_file_comes_back_at_startup() {
    let dir = shared("replica-local-damage");
    let mut a = Computer::new(&dir, "a");
    let good = json!({"tabs": [1, 2]});
    a.write("session.json", good.clone());
    a.sync();
    let live = a.engine.live.join("session.json");
    fs::write(&live, vec![0u8; 64]).unwrap();
    // The recorded identity matches, as it can after a power loss.
    a.engine.state.files.get_mut("session.json").unwrap().local = identity(&live);
    a.pass(Phase::Startup, true, 1);
    assert_eq!(a.read("session.json"), good);
}

#[test]
fn an_unplugged_sync_folder_changes_nothing_and_is_reported_after_a_while() {
    let dir = shared("replica-missing");
    let mut a = Computer::new(&dir, "a");
    a.write("bookmarks.json", json!({"n": 1}));
    a.sync();
    let (root, away) = (dir.join("cloud"), dir.join("away"));
    // A watched folder cannot be renamed.
    a.engine.cloud_watch = None;
    fs::rename(&root, &away).unwrap();
    a.write("bookmarks.json", json!({"n": 2}));
    assert_eq!(a.pass(Phase::Running, false, 31).error, None);
    assert!(a.pass(Phase::Running, false, 61).error.unwrap().contains("missing"));
    assert!(!root.exists());
    fs::rename(&away, &root).unwrap();
    a.sync();
    assert_eq!(read_content(&cloud(&dir, "bookmarks.json")).unwrap(), json!({"n": 2}));
}

#[test]
fn stores_without_a_reload_wait_for_the_close() {
    let dir = shared("replica-deferred");
    let (mut a, mut b) = (Computer::new(&dir, "a"), Computer::new(&dir, "b"));
    a.write("stats.json", json!({"sites": {"x": 10}}));
    a.sync();
    b.pass(Phase::Startup, true, 1);
    b.write("stats.json", json!({"sites": {"x": 15}}));
    b.sync();
    a.write("stats.json", json!({"sites": {"x": 12}}));
    let report = a.pass(Phase::Running, true, 1);
    assert_eq!(report.waiting, 1);
    assert_eq!(a.read("stats.json"), json!({"sites": {"x": 12}}));
    a.pass(Phase::Closing, true, 1);
    let total = json!({"sites": {"x": 17}});
    assert_eq!(a.read("stats.json"), total);
    assert_eq!(read_content(&cloud(&dir, "stats.json")).unwrap(), total);
}

#[test]
fn a_save_before_the_reload_keeps_what_arrived() {
    let dir = shared("replica-stale");
    let (mut a, mut b) = (Computer::new(&dir, "a"), Computer::new(&dir, "b"));
    let item = |id: u32| {
        json!({"id": id, "url": format!("https://example.com/{id}"), "title": "t",
            "visitCount": 1, "lastVisited": id, "typedCount": 0})
    };
    a.write("history.json", json!({"items": [item(1)]}));
    a.sync();
    b.pass(Phase::Startup, true, 1);
    b.write("history.json", json!({"items": [item(2), item(1)]}));
    b.sync();
    assert_eq!(a.pass(Phase::Running, true, 1).reload, ["history.json"]);
    // The store still holds only page 1 and records page 3, twice.
    let live = a.engine.live.join("history.json");
    store_live(&live, &json!({"items": [item(3), item(1)]})).unwrap();
    store_live(&live, &json!({"items": [item(4), item(3), item(1)]})).unwrap();
    let ids: Vec<_> = a.read("history.json")["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| (item["lastVisited"].as_u64().unwrap(), item["visitCount"].as_u64().unwrap()))
        .collect();
    assert_eq!(ids, [(4, 1), (3, 1), (2, 1), (1, 1)]);
    stale().remove(&live);
}

#[test]
fn a_locked_cloud_file_does_not_hold_up_a_save() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = shared("replica-locked");
    let mut a = Computer::new(&dir, "a");
    a.write("settings.json", json!({"n": 0}));
    a.sync();
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(cloud(&dir, "settings.json"))
        .unwrap();
    let started = Instant::now();
    a.write("settings.json", json!({"n": 1}));
    let saved = started.elapsed();
    assert!(saved < Duration::from_secs(1), "saving took {saved:?}");
    a.now += Duration::from_secs(1);
    assert!(a.engine.pass(Phase::Running, true, a.now, &|| true).error.is_some());
    assert_eq!(a.read("settings.json"), json!({"n": 1}));
    drop(held);
    a.sync();
    assert_eq!(read_content(&cloud(&dir, "settings.json")).unwrap(), json!({"n": 1}));
}

#[test]
fn an_idle_pass_is_cheap() {
    let dir = shared("replica-idle");
    let mut a = Computer::new(&dir, "a");
    for index in 0..25 {
        a.write(&format!("store-{index}.json"), json!({"text": "x".repeat(20_000)}));
    }
    a.sync();
    a.pass(Phase::Running, false, 1);
    let started = Instant::now();
    for _ in 0..200 {
        assert_eq!(a.pass(Phase::Running, false, 0).waiting, 0);
    }
    println!("200 idle passes over 25 files: {:?}", started.elapsed());
    let started = Instant::now();
    a.pass(Phase::Running, false, 31);
    println!("one full check of 25 files: {:?}", started.elapsed());
}

/// Set CE_SYNC_FIXTURE to a copy of a profile folder. Never point it at a real sync folder.
#[test]
#[ignore = "needs CE_SYNC_FIXTURE"]
fn a_real_profile_survives_the_round_trip() {
    let source = PathBuf::from(std::env::var("CE_SYNC_FIXTURE").unwrap());
    let dir = shared("replica-real");
    let mut names = BTreeSet::new();
    names_in(&source, &mut names);
    for name in &names {
        fs::copy(source.join(name), cloud(&dir, name)).unwrap();
    }
    let mut a = Computer::new(&dir, "a");
    let started = Instant::now();
    assert_eq!(a.pass(Phase::Startup, true, 1).error, None);
    println!("first copy of {} files: {:?}", names.len(), started.elapsed());
    for name in &names {
        assert_eq!(Some(a.read(name)), read_content(&source.join(name)), "{name}");
        assert_eq!(fs::read(source.join(name)).unwrap(), fs::read(cloud(&dir, name)).unwrap());
    }
    let mut again = Computer::new(&dir, "a");
    let started = Instant::now();
    assert_eq!(again.pass(Phase::Startup, true, 1).waiting, 0);
    println!("next start: {:?}", started.elapsed());
    for name in ["bookmarks.json", "boards.json", "history.json", "history-text.json", "downloads.json"] {
        let Some(value) = read_content(&source.join(name)) else { continue };
        let started = Instant::now();
        let merged = sync_merge::merge(name, Some(&value), &value, &value, true);
        assert!(sync_merge::same(name, &merged, &value), "merging {name} with itself changed it");
        println!("merge {name}: {:?}", started.elapsed());
    }
}
