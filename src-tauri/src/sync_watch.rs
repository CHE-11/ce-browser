//! A hint for the polling loop, never used to decide a conflict or authorize a write.
use std::collections::HashMap;
use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Identity {
    len: u64,
    modified: SystemTime,
    created: SystemTime,
    index: u64,
    volume: u32,
}

pub fn identity(path: &Path) -> Option<Identity> {
    // Attributes only, including file index for atomic same-size replacements.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .access_mode(0)
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe {
        GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info).ok()?;
    }
    Some(Identity {
        len: meta.len(),
        modified: meta.modified().ok()?,
        created: meta.created().ok()?,
        index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        volume: info.dwVolumeSerialNumber,
    })
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn FindFirstChangeNotificationW(path: *const u16, subtree: i32, filter: u32) -> isize;
    fn FindNextChangeNotification(handle: isize) -> i32;
    fn FindCloseChangeNotification(handle: isize) -> i32;
    fn WaitForSingleObject(handle: isize, milliseconds: u32) -> u32;
}

pub struct Notification(isize);

impl Notification {
    pub fn open(root: &Path, subtree: bool) -> Option<Self> {
        let path: Vec<u16> = root.as_os_str().encode_wide().chain([0]).collect();
        // File names, directory names, size and last write. Drain once per
        // reconciliation tick, coalescing bursts from atomic replacements.
        let handle = unsafe { FindFirstChangeNotificationW(path.as_ptr(), i32::from(subtree), 1 | 2 | 8 | 16) };
        (handle != -1 && handle != 0).then(|| Self(handle))
    }

    pub fn changed(&self) -> bool {
        unsafe {
            match WaitForSingleObject(self.0, 0) {
                258 => false, // WAIT_TIMEOUT
                0 => {
                    FindNextChangeNotification(self.0);
                    true
                }
                _ => true,
            }
        }
    }
}

impl Drop for Notification {
    fn drop(&mut self) {
        unsafe {
            FindCloseChangeNotification(self.0);
        }
    }
}

#[derive(Default)]
pub struct Watch {
    root: PathBuf,
    notify: Option<Notification>,
    last_scan: Option<Instant>,
    audit: Option<Instant>,
    retry: bool,
    clean: HashMap<PathBuf, (Identity, String)>,
    discovery: Option<Instant>,
    pub documents: Vec<PathBuf>,
    pub copies: Vec<(String, String)>,
}

impl Watch {
    pub fn due(&mut self, root: &Path, now: Instant) -> bool {
        if self.root != root {
            *self = Self {
                root: root.into(),
                notify: Notification::open(root, true),
                ..Self::default()
            };
        }
        let changed = self.notify.as_ref().is_some_and(Notification::changed);
        if !changed
            && !self.retry
            && self
                .last_scan
                .is_some_and(|t| now.duration_since(t) < Duration::from_secs(30))
        {
            return false;
        }
        self.retry = false;
        self.last_scan = Some(now);
        // A provider can preserve timestamps, even across an in-place write.
        if self
            .audit
            .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(60))
        {
            self.clean.clear();
            self.audit = Some(now);
        }
        true
    }

    // Atomic saves in a cloud profile can signal continuously. Check known
    // documents at once, but list every profile folder at most once per poll period.
    pub fn discover(&mut self, now: Instant) -> bool {
        if self
            .discovery
            .is_some_and(|last| now.duration_since(last) < Duration::from_secs(30))
        {
            return false;
        }
        self.discovery = Some(now);
        true
    }

    pub fn unchanged(&self, path: &Path, stamp: Option<Identity>, hash: &str) -> bool {
        self.clean
            .get(path)
            .is_some_and(|(old, known)| Some(*old) == stamp && known == hash)
    }

    pub fn remember(&mut self, path: &Path, stamp: Option<Identity>, hash: &str) {
        if let Some(stamp) = stamp {
            self.clean.insert(path.into(), (stamp, hash.into()));
        }
    }

    pub fn invalidate(&mut self, path: &Path) {
        self.clean.remove(path);
    }

    pub fn retry(&mut self) {
        self.retry = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_atomic_replacements_in_an_inactive_profile_are_detected() {
        let root = crate::files::test_dir("watch").canonicalize().unwrap();
        let mut watch = Watch::default();
        let mut docs = Vec::new();
        for profile in ["Default", "Inactive"] {
            let folder = root.join(profile);
            std::fs::create_dir(&folder).unwrap();
            let path = folder.join("settings.json");
            crate::files::write_json(&path, &7u32).unwrap();
            docs.push(path);
        }
        let now = Instant::now();
        assert!(watch.due(&root, now));
        assert!(watch.notify.is_some());
        for path in &docs {
            watch.remember(path, identity(path), "initial");
        }
        let start = Instant::now();
        for _ in 0..100 {
            for path in &docs {
                assert!(watch.unchanged(path, identity(path), "initial"));
            }
        }
        let idle = start.elapsed();
        let start = Instant::now();
        for value in [8u32, 9, 6, 5] {
            crate::files::write_json(&docs[1], &value).unwrap();
            assert!(!watch.unchanged(&docs[1], identity(&docs[1]), "initial"));
            watch.remember(&docs[1], identity(&docs[1]), "initial");
        }
        let burst = start.elapsed();
        assert!(watch.due(&root, now + Duration::from_secs(1)));
        assert!(watch.unchanged(&docs[0], identity(&docs[0]), "initial"));
        assert_eq!(crate::files::read_json_checked::<u32>(&docs[1]).unwrap(), Some(5));
        println!("watch fixture: 200 unchanged checks {idle:?}, four replacements {burst:?}");
    }

    #[test]
    fn clean_documents_skip_repeated_processing_during_a_burst() {
        let mut watch = Watch::default();
        let path = Path::new("src/sync.rs");
        let stamp = identity(path).unwrap();
        let mut reads = 0;
        for tick in 0..1000 {
            let current = Identity {
                index: stamp.index + (tick / 250),
                ..stamp
            };
            if !watch.unchanged(path, Some(current), "ledger") {
                reads += 1;
                watch.remember(path, Some(current), "ledger");
            }
        }
        assert_eq!(reads, 4);
    }

    #[test]
    fn project_files_have_stable_replacement_identity() {
        let path = Path::new("src/sync_watch.rs");
        let first = identity(path).expect("project source metadata");
        assert_eq!(Some(first), identity(path));
        assert_ne!(Some(first), identity(Path::new("src/sync.rs")));
    }

    #[test]
    fn unchanged_files_skip_reads_but_replacements_and_audits_do_not() {
        let mut watch = Watch::default();
        let path = Path::new("Default/bookmarks.json");
        let now = Instant::now();
        let stamp = Identity {
            len: 20,
            modified: SystemTime::UNIX_EPOCH,
            created: SystemTime::UNIX_EPOCH,
            index: 1,
            volume: 2,
        };
        assert!(watch.due(Path::new(""), now));
        assert!(watch.discover(now));
        assert!(!watch.discover(now + Duration::from_secs(1)));
        assert!(watch.discover(now + Duration::from_secs(30)));
        watch.remember(path, Some(stamp), "a");
        assert!(!watch.due(Path::new(""), now + Duration::from_secs(1)));
        assert!(watch.unchanged(path, Some(stamp), "a"));
        assert!(!watch.unchanged(path, Some(Identity { index: 3, ..stamp }), "a"));
        assert!(!watch.unchanged(path, Some(stamp), "b"));
        assert!(!watch.unchanged(path, None, "a"));
        watch.retry();
        assert!(watch.due(Path::new(""), now + Duration::from_secs(2)));
        assert!(watch.due(Path::new(""), now + Duration::from_secs(61)));
        assert!(!watch.unchanged(path, Some(stamp), "a"));
    }
}
