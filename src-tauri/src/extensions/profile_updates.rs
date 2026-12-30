use super::*;

// Profiles run in separate processes. Release the claim automatically when
// the owner exits, or when a later check no longer sees the update.
pub(super) fn claim_notifications(app: &AppHandle, pending: &mut Vec<PendingUpdate>) {
    use std::collections::HashMap;
    use std::sync::LazyLock;
    static CLAIMS: LazyLock<Mutex<HashMap<String, fs::File>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut claims = CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
    claims.retain(|key, _| pending.iter().any(|item| update_group(&item.id) == key));
    let dir = inbox(app, &paths::data_root(app));
    pending.retain(|item| {
        let key = update_group(&item.id);
        if claims.contains_key(key) {
            return true;
        }
        match claim(&dir, key) {
            Ok(file) => {
                claims.insert(key.to_owned(), file);
                true
            }
            Err(fs::TryLockError::WouldBlock) => false,
            Err(fs::TryLockError::Error(_)) => true,
        }
    });
}

fn claim(dir: &Path, key: &str) -> Result<fs::File, fs::TryLockError> {
    fs::create_dir_all(dir).map_err(fs::TryLockError::Error)?;
    let path = dir.join(format!(
        "{}.lock",
        hex_bytes(&Sha256::digest(key.as_bytes()))
    ));
    let file = fs::File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
        .map_err(fs::TryLockError::Error)?;
    file.try_lock()?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_profile_announces_both_editions_at_a_time() {
        let root = std::env::temp_dir().join(format!("ce-update-claim-{}", std::process::id()));
        let first = claim(&root, update_group(BITWARDEN_IDS[0])).unwrap();
        assert!(matches!(
            claim(&root, update_group(BITWARDEN_IDS[1])),
            Err(fs::TryLockError::WouldBlock)
        ));
        assert!(claim(&root, "other").is_ok());
        drop(first);
        assert!(claim(&root, update_group(BITWARDEN_IDS[1])).is_ok());
        fs::remove_dir_all(root).unwrap();
    }

    fn row(id: &str, folder: &str) -> ExtensionRecord {
        ExtensionRecord {
            id: id.into(),
            folder: folder.into(),
            available_version: "2".into(),
            ..Default::default()
        }
    }

    #[test]
    fn one_bitwarden_action_for_both_stores_but_other_ids_stay_separate() {
        let root = Path::new("missing-fixture");
        let mut rows = vec![
            row(BITWARDEN_IDS[0], "Chrome"),
            row(BITWARDEN_IDS[1], "Edge"),
        ];
        rows[1].available_version = "3".into();
        assert_eq!(pending_updates(root, rows.clone()).len(), 1);
        rows.push(row("unrelated", "Other"));
        assert_eq!(pending_updates(root, rows).len(), 2);
    }

    #[test]
    fn synced_store_editions_resolve_to_one_install_per_profile() {
        let root = files::test_dir("synced-editions");
        for (folder, version) in [
            ("Bitwarden", "2026.11.0"),
            ("Bitwarden-2", "2026.11.2"),
            ("Other", "3"),
        ] {
            let dir = root.join(folder);
            fs::create_dir(&dir).unwrap();
            let manifest = serde_json::json!({"name": "Bitwarden", "version": version});
            fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
        }
        let mut rows = vec![
            row(BITWARDEN_IDS[0], "Bitwarden"),
            row(BITWARDEN_IDS[1], "Bitwarden-2"),
            row("unrelated", "Other"),
        ];
        rows[0].available_version = "2026.11.3".into();
        rows[1].available_version.clear();
        assert_eq!(unique(&root, rows[..1].to_vec())[0].id, BITWARDEN_IDS[0]);
        for _ in 0..2 {
            let saved = unique(&root, rows.clone());
            assert_eq!(saved.len(), 2);
            assert!(saved.iter().any(|r| r.id == "unrelated"));
            let edge = saved.iter().find(|r| r.id == BITWARDEN_IDS[1]).unwrap();
            assert_eq!(edge.folder, "Bitwarden-2");
            assert!(edge.available_version.is_empty());
            // Store preference wins even if Chrome has a newer release.
            fs::write(root.join("Bitwarden/manifest.json"), r#"{"version":"2027"}"#)
                .unwrap();
            rows.reverse();
        }
        let selected = discover(&root, rows.clone()).unwrap();
        assert_eq!(selected.len(), 2);
        assert_eq!(selected[0].id, BITWARDEN_IDS[1]);
        let installed = |id: &str| Installed {
            id: id.into(),
            name: "Bitwarden".into(),
            enabled: true,
        };
        let [chrome, edge] = [BITWARDEN_IDS[0], BITWARDEN_IDS[1]];
        let mut live = vec![installed(chrome)];
        assert!(!obsolete_registration(chrome, &rows, &selected, &live));
        live.push(installed(edge));
        assert!(obsolete_registration(chrome, &selected, &selected, &live));
        assert!(!obsolete_registration(edge, &rows, &selected, &live));
        assert!(!obsolete_registration("unmanaged", &rows, &selected, &live));
        fs::remove_file(root.join("Bitwarden-2/manifest.json")).unwrap();
        assert_eq!(discover(&root, rows).unwrap()[0].id, chrome);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_matching_signed_installs_receive_the_package() {
        let root = std::env::temp_dir().join(format!("ce-profile-updates-{}", std::process::id()));
        let (bytes, id) = extension_store::sample_crx(b"PK\x03\x04fixture");
        let verified = verify_package(&bytes, &id).unwrap();
        assert!(verify_package(&bytes, BITWARDEN_IDS[1]).is_err());
        let key = extension_store::encode_extension_key(&verified.public_key);
        let rows = vec![row(&id, "old"), row(&id, "new")];
        for profile in ["Default", "Work"] {
            let data = root.join(profile);
            let extensions = data.join("extensions");
            for (folder, version) in [("old", "1"), ("new", "2")] {
                let dir = extensions.join(folder);
                fs::create_dir_all(&dir).unwrap();
                let manifest = serde_json::json!({
                    "key": key, "version": version, "update_url": "https://clients2.google.com/service/update2/crx"
                });
                fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
            }
            let saved = unique(&extensions, rows.clone());
            assert_eq!(saved.len(), 1);
            assert_eq!(saved[0].folder, "new");
            for initial in [vec![], rows[..1].to_vec(), saved.clone()] {
                let scanned = discover(&extensions, initial).unwrap();
                assert_eq!(scanned.len(), 1);
                assert_eq!(scanned[0].folder, "new");
                assert_eq!(scanned[0].id, id);
            }
            assert!(pending_updates(&extensions, saved.clone()).is_empty());
            assert_eq!(targets(&data, &saved, &id).len(), 1);
            assert!(targets(&data, &saved, "other").is_empty());
            assert!(matches_install(
                &extensions,
                &saved,
                &id,
                &verified.public_key
            ));
            assert!(!matches_install(&extensions, &saved, &id, b"another key"));
            assert!(!matches_install(
                &extensions,
                &[],
                &id,
                &verified.public_key
            ));
        }
        fs::remove_dir_all(root).unwrap();
    }
}

// Prefer Edge for paired editions. A pending update belongs to its signing
// key, so only combine version metadata within the same edition.
pub(super) fn unique(root: &Path, rows: Vec<ExtensionRecord>) -> Vec<ExtensionRecord> {
    let mut result: Vec<ExtensionRecord> = Vec::new();
    for row in rows {
        let Some(existing) = result
            .iter_mut()
            .find(|r| same_extension(&r.id, &row.id))
        else {
            result.push(row);
            continue;
        };
        let version = |folder: &str| {
            if !safe_folder_name(folder) {
                return None;
            }
            folder_on_disk(root, folder).and_then(|path| Manifest::read(&path).version)
        };
        let current = version(&existing.folder);
        let candidate = version(&row.folder);
        let prefer = match (candidate, current) {
            (Some(_), None) => true,
            (None, Some(_)) => false,
            _ if existing.id != row.id => row.id == BITWARDEN_IDS[1],
            (Some(new), Some(old)) => extension_store::version_is_newer(&new, &old),
            _ => false,
        };
        if existing.id != row.id {
            if prefer {
                *existing = row;
            }
            continue;
        }
        if prefer {
            existing.folder = row.folder;
        }
        existing.enabled_seq = existing.enabled_seq.max(row.enabled_seq);
        if extension_store::version_is_newer(&row.available_version, &existing.available_version) {
            existing.available_version = row.available_version;
        }
    }
    result
}

// A sync client can deliver folders before extensions.json. Choose between
// all available copies before registering any of them with WebView2.
pub(super) fn discover(
    root: &Path,
    mut rows: Vec<ExtensionRecord>,
) -> Result<Vec<ExtensionRecord>, String> {
    rows.retain(|r| safe_folder_name(&r.folder) && folder_on_disk(root, &r.folder).is_some());
    let entries = fs::read_dir(root).map_err(|error| error.to_string())?;
    for entry in entries.flatten() {
        let folder = entry.file_name().to_string_lossy().into_owned();
        if folder.ends_with(HOLD_SUFFIX)
            || !safe_folder_name(&folder)
            || !entry.path().join("manifest.json").is_file()
        {
            continue;
        }
        let id = manifest_id(&entry.path());
        if let Some(row) = rows.iter_mut().find(|r| r.folder == folder) {
            if let Some(id) = id
                && row.id != id
            {
                row.id = id;
                row.available_version.clear();
            }
        } else {
            rows.push(ExtensionRecord {
                id: id.unwrap_or_default(),
                folder,
                ..Default::default()
            });
        }
    }
    Ok(unique(root, rows))
}

// Each profile owns its WebView2 registrations. Hand off the original signed
// package locally so closed profiles can also apply it when next opened.
fn inbox(app: &AppHandle, data: &Path) -> PathBuf {
    paths::root_local_dir(app)
        .join("extension-updates")
        .join(hex_bytes(&Sha256::digest(
            data.as_os_str().as_encoded_bytes(),
        )))
}

fn matches_install(root: &Path, rows: &[ExtensionRecord], id: &str, key: &[u8]) -> bool {
    rows.iter().any(|r| {
        r.id == id
            && safe_folder_name(&r.folder)
            && folder_on_disk(root, &r.folder).is_some_and(|path| {
                let manifest = Manifest::read(&path);
                manifest.store.is_some() && manifest.key.as_deref() == Some(key)
            })
    })
}

struct Target {
    data: PathBuf,
    id: String,
    store: extension_store::Store,
    version: String,
}

fn targets(data: &Path, rows: &[ExtensionRecord], requested: &str) -> Vec<Target> {
    let root = data.join("extensions");
    rows.iter()
        .filter_map(|row| {
            if update_group(&row.id) != update_group(requested) || !safe_folder_name(&row.folder) {
                return None;
            }
            let manifest = Manifest::read(&folder_on_disk(&root, &row.folder)?);
            if extension_store::extension_id(&manifest.key?) != row.id {
                return None;
            }
            Some(Target {
                data: data.to_owned(),
                id: row.id.clone(),
                store: manifest.store?,
                version: manifest.version?,
            })
        })
        .collect()
}

pub(super) fn distribute(
    app: &AppHandle,
    requested: &str,
    verified: &VerifiedCrx,
    bytes: &[u8],
) -> Result<(), String> {
    let active = paths::data_dir(app);
    let mut installs = targets(&active, &records(app), requested);
    let mut errors = Vec::new();
    for profile in crate::profiles::ids(app) {
        if profile == crate::profiles::active_id() || profile == crate::guest::ID {
            continue;
        }
        let data = paths::profile_data_dir(app, &profile);
        let file = match fs::read(data.join(FILE)) {
            Ok(bytes) => {
                serde_json::from_slice::<ExtensionsFile>(&bytes).map_err(|e| e.to_string())
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => Err(e.to_string()),
        };
        match file {
            Ok(file) => {
                let rows = unique(&data.join("extensions"), file.extensions);
                installs.extend(targets(&data, &rows, requested));
            }
            Err(error) => errors.push(format!("{profile}: {error}")),
        }
    }

    // Download each store edition once. Never use another edition's key or archive.
    let mut seen = HashSet::new();
    for target in &installs {
        let id = target.id.as_str();
        if !seen.insert(id) {
            continue;
        }
        let download;
        let other;
        let (package, raw) = if id == requested {
            (verified, bytes)
        } else {
            match extension_store::download_crx(target.store, id)
                .and_then(|b| Ok((verify_package(&b, id)?, b)))
            {
                Ok((v, b)) => {
                    other = v;
                    download = b;
                }
                Err(error) => {
                    errors.push(error);
                    continue;
                }
            }
            (&other, download.as_slice())
        };
        let version = match unpack_zip(&package.zip) {
            Ok(unpacked) => Manifest::read(&unpacked.manifest)
                .version
                .unwrap_or_default(),
            Err(error) => {
                errors.push(error);
                continue;
            }
        };
        let filename = format!("{id}-{}.crx", hex_bytes(&Sha256::digest(raw)));
        for install in installs
            .iter()
            .filter(|t| t.id == id && extension_store::version_is_newer(&version, &t.version))
        {
            let result = if install.data == active {
                update_verified(app, id, package).map(|_| ())
            } else {
                files::write_bytes_atomic(&inbox(app, &install.data).join(&filename), raw)
            };
            if let Err(error) = result {
                errors.push(format!("{}: {error}", install.store.label()));
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "Some extension updates failed: {}",
            errors.join(", ")
        ))
    }
}

pub(super) fn apply(app: &AppHandle) {
    let Ok(entries) = fs::read_dir(inbox(app, &paths::data_dir(app))) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "crx") {
            continue;
        }
        let Some((id, _)) = path
            .file_stem()
            .and_then(|v| v.to_str())
            .and_then(|s| s.split_once('-'))
        else {
            continue;
        };
        let _busy = store_busy();
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let package = verify_package(&bytes, id);
        match package {
            Ok(verified) => {
                if matches_install(
                    &paths::extensions_dir(app),
                    &records(app),
                    id,
                    &verified.public_key,
                ) && let Err(error) = update_verified(app, id, &verified)
                    && error != "That extension is already up to date."
                {
                    eprintln!("extension update {id}: {error}");
                    continue;
                }
            }
            Err(error) => eprintln!("invalid extension update {id}: {error}"),
        }
        let _ = fs::remove_file(path);
    }
}
