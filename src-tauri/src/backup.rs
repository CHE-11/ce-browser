//! A zip of every profile, saved in the sync folder when the last browser window closes.
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::AppHandle;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::{accelerator, downloads, files, paths, profiles, replica};

/// Sits beside the profile folders, so no profile may use this name.
pub const FOLDER: &str = "_backups_";
/// Holds one copy of each file from the `BULK` folders, laid out like the profiles.
const FILES: &str = "files";
/// Images, extension files and recordings reach hundreds of megabytes. Uploading them again on
/// every close would keep the cloud client busy, so they are copied once and not zipped.
const BULK: &[&str] = &["boards", "extensions", "recordings"];
/// Backups kept for each computer. Every computer only removes its own.
const KEEP: usize = 50;

/// None when the sync folder is not there, such as an unplugged drive.
pub fn run(app: &AppHandle, cancel: &AtomicBool) -> Result<Option<PathBuf>, String> {
    let Some(root) = paths::storage_root() else {
        return Ok(None);
    };
    if !root.join("profiles.json").is_file() {
        return Ok(None);
    }
    let bytes = pack(&root, &profiles::folders(app), cancel)?;
    let computer = downloads::computer_name();
    let dir = root.join(FOLDER);
    let path = files::unique_path(&dir, &file_name(&accelerator::local_stamp(), &computer));
    files::write_bytes_atomic(&path, &bytes)?;
    // The new backup is safe by now, so a file that will not go away can wait for the next one.
    remove_old(&dir, &computer);
    Ok(Some(path))
}

/// Copies images, extension files and recordings that have no backup yet. Every finished file
/// counts, so a copy that was stopped goes on at the next close. Nothing is ever removed.
pub fn copy_bulk(app: &AppHandle, cancel: &AtomicBool) -> Result<(), String> {
    let Some(root) = paths::storage_root() else {
        return Ok(());
    };
    if !root.join("profiles.json").is_file() {
        return Ok(());
    }
    copy_bulk_in(&root, &profiles::folders(app), cancel).map(|_| ())
}

/// Returns how many files were copied.
fn copy_bulk_in(root: &Path, folders: &[String], cancel: &AtomicBool) -> Result<usize, String> {
    let mut copied = 0;
    for folder in folders {
        for bulk in BULK {
            let to = root.join(FOLDER).join(FILES).join(folder).join(bulk);
            copy_new(&root.join(folder).join(bulk), &to, *bulk == "extensions", cancel, &mut copied)?;
        }
    }
    Ok(copied)
}

/// An extension update replaces its files, and the backup follows. Any other changed file is
/// saved beside the first copy, so a damaged original never replaces a good backup.
fn copy_new(
    from: &Path,
    to: &Path,
    replace: bool,
    cancel: &AtomicBool,
    copied: &mut usize,
) -> Result<(), String> {
    let entries = match fs::read_dir(from) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("Could not read {}: {error}", from.display())),
    };
    for entry in entries {
        if cancel.load(Ordering::Relaxed) {
            return Err("The backup was stopped.".into());
        }
        let entry = entry.map_err(|error| format!("Could not read {}: {error}", from.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        let source = entry.path();
        if kind.is_dir() {
            copy_new(&source, &to.join(&name), replace, cancel, copied)?;
            continue;
        }
        if !kind.is_file() || skipped(&name) {
            continue;
        }
        let meta = entry
            .metadata()
            .map_err(|error| format!("Could not read {}: {error}", source.display()))?;
        let mut target = to.join(&name);
        if let Ok(saved) = fs::metadata(&target) {
            let same = saved.len() == meta.len()
                && (!replace
                    || saved.modified().ok() == meta.modified().ok()
                    || files::read_busy(&source).ok() == files::read_busy(&target).ok());
            if same {
                continue;
            }
            if !replace {
                // The size names the version, so the same change is not saved twice.
                target = to.join(format!("{}-{name}", meta.len()));
                if target.exists() {
                    continue;
                }
            }
        }
        files::copy_atomic(&source, &target)?;
        *copied += 1;
    }
    Ok(())
}

fn file_name(stamp: &str, computer: &str) -> String {
    files::sanitize_file_name(&format!("{stamp}_{computer}.zip"))
}

/// Removes this computer's backups past the newest `KEEP`. Only a name this module writes counts,
/// so a renamed backup, or anything else put in the folder, stays.
fn remove_old(dir: &Path, computer: &str) {
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            name.get(..STAMP.len()).is_some_and(|stamp| is_stamp(stamp) && *name == file_name(stamp, computer))
        })
        .collect();
    // The date comes first, so the order by name is the order by age.
    names.sort_unstable_by(|left, right| right.cmp(left));
    for name in names.iter().skip(KEEP) {
        if let Err(error) = fs::remove_file(dir.join(name)) {
            eprintln!("backup: could not remove {name}: {error}");
        }
    }
}

/// Shape of `accelerator::local_stamp`, with 0 for any digit.
const STAMP: &str = "0000-00-00_00-00-00";

fn is_stamp(text: &str) -> bool {
    text.len() == STAMP.len()
        && text.bytes().zip(STAMP.bytes()).all(|(byte, shape)| match shape {
            b'0' => byte.is_ascii_digit(),
            other => byte == other,
        })
}

/// Leftovers from an interrupted save, and copies of files that were already damaged.
fn skipped(name: &str) -> bool {
    name.starts_with('~') || name.ends_with(".tmp") || name.ends_with(".bak")
}

fn pack(root: &Path, folders: &[String], cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    add_file(&mut zip, &root.join("profiles.json"), "profiles.json")?;
    for folder in folders {
        add_folder(&mut zip, &root.join(folder), folder, true, cancel)?;
    }
    let cursor = zip.finish().map_err(|error| error.to_string())?;
    Ok(cursor.into_inner())
}

fn add_folder(
    zip: &mut ZipWriter<Cursor<Vec<u8>>>,
    dir: &Path,
    prefix: &str,
    top: bool,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        // A profile that has not been opened yet can be in the list without a folder.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("Could not read {}: {error}", dir.display())),
    };
    for entry in entries {
        if cancel.load(Ordering::Relaxed) {
            return Err("The backup was stopped.".into());
        }
        let entry = entry.map_err(|error| format!("Could not read {}: {error}", dir.display()))?;
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let stored = format!("{prefix}/{name}");
        if kind.is_dir() {
            if !(top && BULK.contains(&name.as_str())) {
                add_folder(zip, &entry.path(), &stored, false, cancel)?;
            }
        } else if kind.is_file() && !skipped(&name) {
            add_file(zip, &replica::freshest(dir, &name), &stored)?;
        }
    }
    Ok(())
}

fn add_file(
    zip: &mut ZipWriter<Cursor<Vec<u8>>>,
    path: &Path,
    stored: &str,
) -> Result<(), String> {
    let bytes = files::read_busy(path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file(stored, options)
        .map_err(|error| error.to_string())?;
    zip.write_all(&bytes).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::io::Read;

    #[test]
    fn a_backup_holds_every_profile_without_bulk_folders_or_leftovers() {
        let root = files::test_dir("backup");
        for file in [
            "profiles.json",
            "Default/settings.json",
            "Default/history.json.bak",
            "Default/~history.json.1.tmp",
            "Default/boards/image.png",
            "Default/extensions/abc/manifest.json",
            "Default/recordings/clip.webm",
            "Default/datasets/1.json",
            "Default/datasets/boards/kept.json",
            "Work/bookmarks.json",
            "Not a profile/settings.json",
            "_backups_/older.zip",
        ] {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, file).unwrap();
        }
        let folders = ["Default", "Work", "Never opened"].map(String::from);
        let bytes = pack(&root, &folders, &AtomicBool::new(false)).unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut names = BTreeSet::new();
        for index in 0..zip.len() {
            let mut file = zip.by_index(index).unwrap();
            let name = file.name().unwrap().to_string();
            let mut text = String::new();
            file.read_to_string(&mut text).unwrap();
            assert_eq!(text, name);
            names.insert(name);
        }
        let expected = [
            "profiles.json",
            "Default/settings.json",
            "Default/datasets/1.json",
            "Default/datasets/boards/kept.json",
            "Work/bookmarks.json",
        ];
        assert_eq!(names, expected.map(String::from).into());
        assert!(pack(&root, &folders, &AtomicBool::new(true)).is_err());
    }

    #[test]
    fn bulk_files_are_copied_once_and_never_lost() {
        let root = files::test_dir("backup-bulk");
        let write = |file: &str, text: &str| {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let saved = |file: &str| fs::read_to_string(root.join("_backups_/files").join(file)).ok();
        write("Default/boards/a.png", "image");
        write("Default/recordings/r.webm", "clip");
        write("Default/extensions/x/manifest.json", "one");
        write("Default/settings.json", "{}");
        let folders = ["Default".to_string()];
        let go = AtomicBool::new(false);
        assert_eq!(copy_bulk_in(&root, &folders, &go), Ok(3));
        assert_eq!(copy_bulk_in(&root, &folders, &go), Ok(0));
        assert_eq!(saved("Default/recordings/r.webm").as_deref(), Some("clip"));
        assert_eq!(saved("Default/settings.json"), None);

        write("Default/boards/a.png", "");
        write("Default/extensions/x/manifest.json", "two");
        fs::remove_file(root.join("Default/recordings/r.webm")).unwrap();
        assert_eq!(copy_bulk_in(&root, &folders, &go), Ok(2));
        assert_eq!(copy_bulk_in(&root, &folders, &go), Ok(0));
        assert_eq!(saved("Default/boards/a.png").as_deref(), Some("image"));
        assert_eq!(saved("Default/recordings/r.webm").as_deref(), Some("clip"));
        assert_eq!(saved("Default/extensions/x/manifest.json").as_deref(), Some("two"));
        assert!(copy_bulk_in(&root, &folders, &AtomicBool::new(true)).is_err());
    }

    /// Reads the profiles in CE_BACKUP_SOURCE and copies them to a test folder.
    #[test]
    #[ignore = "needs CE_BACKUP_SOURCE"]
    fn real_bulk_files_copy_quickly() {
        let source = PathBuf::from(std::env::var("CE_BACKUP_SOURCE").unwrap());
        let dir = files::test_dir("backup-real");
        for pass in ["first", "second"] {
            let started = std::time::Instant::now();
            let mut copied = 0;
            for profile in fs::read_dir(&source).unwrap().flatten() {
                for bulk in BULK {
                    let to = dir.join(profile.file_name()).join(bulk);
                    let from = profile.path().join(bulk);
                    copy_new(&from, &to, *bulk == "extensions", &AtomicBool::new(false), &mut copied)
                        .unwrap();
                }
            }
            println!("{pass} pass: {copied} files in {:?}", started.elapsed());
        }
    }

    #[test]
    fn only_this_computers_oldest_backups_are_removed() {
        let dir = files::test_dir("backup-old");
        let mine = |minute: usize| file_name(&format!("2026-12-23_14-{minute:02}-05"), "PC");
        for minute in 0..KEEP + 3 {
            fs::write(dir.join(mine(minute)), "x").unwrap();
        }
        let others = [
            "2020-01-01_00-00-00_LAPTOP.zip",
            "2020-01-01_00-00-00_PC keep this.zip",
            "2020-01-01_00-00-00_OTHER PC.zip",
            "before the move PC.zip",
            "notes.txt",
        ];
        for name in others {
            fs::write(dir.join(name), "x").unwrap();
        }
        remove_old(&dir, "PC");
        for minute in 0..KEEP + 3 {
            assert_eq!(dir.join(mine(minute)).exists(), minute >= 3, "minute {minute}");
        }
        assert!(others.iter().all(|name| dir.join(name).exists()));
    }

    #[test]
    fn the_name_has_the_date_and_the_computer() {
        assert_eq!(
            file_name("2026-12-23_14-49-05", "DESK/TOP"),
            "2026-12-23_14-49-05_DESK_TOP.zip"
        );
        let stamp = accelerator::local_stamp();
        assert!(is_stamp(&stamp));
        assert!(stamp.starts_with(&accelerator::local_date()));
    }
}
