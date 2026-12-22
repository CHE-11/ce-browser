//! API keys for Shopping summaries, encrypted with Windows DPAPI for the current user.
//! Ciphertext lives under local app data, never in the syncable profile folder.

use std::fs;
use std::path::PathBuf;

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::{files, paths, profiles};

const FILE_NAME: &str = "keys.json";
pub const UNREADABLE: &str = "The saved key could not be read on this computer.";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiKeyStatus {
    pub has_key: bool,
    /// Last four characters, when a key could be read. Never the full key.
    pub hint: String,
    /// A matching environment variable is set and no saved key is in use.
    pub from_env: bool,
    /// Ciphertext is present but DPAPI could not decrypt it.
    pub unreadable: bool,
    pub approved_origin: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct SecretFile {
    keys: Vec<SecretSlot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SecretSlot {
    provider: String,
    ciphertext: String,
}

// The destination and provider are protected together with the key. Old entries
// contain only a key. Only fixed-origin providers can use those automatically.
#[derive(Serialize, Deserialize)]
struct Credential {
    provider: String,
    origin: Option<String>,
    key: String,
}

const PREFIX: &str = "ce-key-v1\0";

impl Credential {
    fn decode(provider: &str, plain: String) -> Result<Self, ()> {
        if let Some(payload) = plain.strip_prefix(PREFIX) {
            let saved: Self = serde_json::from_str(payload).map_err(|_| ())?;
            return (saved.provider == provider).then_some(saved).ok_or(());
        }
        Ok(Self {
            provider: provider.into(),
            origin: None,
            key: plain,
        })
    }

    fn for_origin(self, origin: &str) -> Result<String, String> {
        if matches!(self.provider.as_str(), "custom" | "local")
            && self.origin.as_deref() != Some(origin)
        {
            return Err(
                "Approve this destination in AI settings before using the saved key.".into(),
            );
        }
        Ok(self.key)
    }
}

pub fn status(app: &AppHandle, provider: &str) -> Result<AiKeyStatus, String> {
    let provider = clean_provider(provider)?;
    Ok(match read_plain(app, &provider) {
        Ok(Some(saved)) => AiKeyStatus {
            has_key: true,
            hint: hint_of(&saved.key),
            approved_origin: saved.origin,
            from_env: false,
            unreadable: false,
        },
        Ok(None) => AiKeyStatus {
            approved_origin: None,
            has_key: false,
            hint: String::new(),
            from_env: env_key(&provider).is_some(),
            unreadable: false,
        },
        Err(_) => AiKeyStatus {
            approved_origin: None,
            has_key: false,
            hint: String::new(),
            from_env: false,
            unreadable: true,
        },
    })
}

pub fn save(
    app: &AppHandle,
    provider: &str,
    key: Option<String>,
    endpoint: &str,
) -> Result<AiKeyStatus, String> {
    let provider = clean_provider(provider)?;
    let origin = crate::ai::credential_origin(&provider, endpoint)?;
    let key = match key {
        Some(key) => key,
        None if matches!(provider.as_str(), "local" | "custom") => {
            read_plain(app, &provider)
                .map_err(|_| UNREADABLE)?
                .ok_or("No saved key to approve.")?
                .key
        }
        None => return Err("Enter a key first.".into()),
    };
    persist(&secret_path(app), provider.clone(), &key, Some(origin))?;
    status(app, &provider)
}

// Import from older settings without trusting a synced custom endpoint.
pub fn store_key(app: &AppHandle, provider: &str, key: &str) -> Result<(), String> {
    let provider = clean_provider(provider)?;
    if read_plain(app, &provider)
        .map_err(|_| UNREADABLE)?
        .is_some()
    {
        return Err("A key is already saved.".into());
    }
    persist(&secret_path(app), provider, key, None)
}

fn persist(
    path: &std::path::Path,
    provider: String,
    key: &str,
    origin: Option<String>,
) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("Enter a key first.".into());
    }
    if key.chars().count() > 512 {
        return Err("That key is too long.".into());
    }
    if key.chars().any(char::is_control) {
        return Err("The key contains invalid characters.".into());
    }
    let payload = serde_json::to_string(&Credential {
        provider: provider.clone(),
        origin,
        key: key.to_owned(),
    })
    .map_err(|_| "Unable to encode key.")?;
    let ciphertext = protect(&format!("{PREFIX}{payload}"))
        .map_err(|_| "Couldn't save the key on this computer.")?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(ciphertext);
    files::update_json(path, |file: &mut SecretFile| {
        file.keys.retain(|slot| slot.provider != provider);
        file.keys.push(SecretSlot {
            provider,
            ciphertext: encoded,
        });
    })
}

pub fn clear_key(app: &AppHandle, provider: &str) -> Result<(), String> {
    clear_at(&secret_path(app), provider)
}

fn clear_at(path: &std::path::Path, provider: &str) -> Result<(), String> {
    let provider = clean_provider(provider)?;
    files::update_json(path, |file: &mut SecretFile| {
        file.keys.retain(|slot| slot.provider != provider);
    })
}

/// Saved key, or the provider's environment variable when nothing is saved.
/// The value is for the request only. Callers must not log it or return it.
pub fn resolve(app: &AppHandle, provider: &str, origin: &str) -> Result<Option<String>, String> {
    let provider = clean_provider(provider)?;
    match read_plain(app, &provider) {
        Ok(Some(saved)) => saved.for_origin(origin).map(Some),
        Ok(None) => Ok(env_key(&provider)),
        Err(_) => Err(UNREADABLE.to_string()),
    }
}

pub fn env_key(provider: &str) -> Option<String> {
    let names: &[&str] = match provider {
        "openai" => &["OPENAI_API_KEY"],
        "claude" => &["ANTHROPIC_API_KEY", "CLAUDE_API_KEY"],
        _ => return None,
    };
    names.iter().find_map(|name| {
        std::env::var(name)
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    })
}

fn clean_provider(provider: &str) -> Result<String, String> {
    match provider {
        "openai" | "claude" | "custom" | "local" => Ok(provider.into()),
        _ => Err("Unknown AI provider.".into()),
    }
}

fn hint_of(key: &str) -> String {
    if key.chars().take(9).count() < 9 {
        return String::new();
    }
    key.chars()
        .rev()
        .take(4)
        .collect::<String>()
        .chars()
        .rev()
        .collect()
}

fn secret_path(app: &AppHandle) -> PathBuf {
    key_path(app, &profiles::active_id())
}

fn key_path(app: &AppHandle, id: &str) -> PathBuf {
    profile_secret_file(app, id, FILE_NAME)
}

fn profile_secret_file(app: &AppHandle, id: &str, file: &str) -> PathBuf {
    let name = if id == profiles::DEFAULT_ID {
        file.to_string()
    } else {
        format!("{id}-{file}")
    };
    paths::root_local_dir(app).join("secrets").join(name)
}

/// Copies this user's saved API keys from one profile to another. The ciphertext stays
/// DPAPI-protected and is never written into the syncable profile folder.
pub fn copy_keys(app: &AppHandle, from_id: &str, to_id: &str) -> Result<(), String> {
    let from = key_path(app, from_id);
    if !from.is_file() {
        return Ok(());
    }
    let to = key_path(app, to_id);
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    fs::copy(&from, &to).map_err(|error| format!("Could not copy saved keys: {error}"))?;
    Ok(())
}

fn read_plain(app: &AppHandle, provider: &str) -> Result<Option<Credential>, ()> {
    read_at(&secret_path(app), provider)
}

fn read_at(path: &std::path::Path, provider: &str) -> Result<Option<Credential>, ()> {
    let file: SecretFile = files::read_json_checked(path)
        .map_err(|_| ())?
        .unwrap_or_default();
    let Some(slot) = file.keys.iter().find(|slot| slot.provider == provider) else {
        return Ok(None);
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(slot.ciphertext.trim())
        .map_err(|_| ())?;
    let plain = unprotect(&bytes).map_err(|_| ())?;
    if plain.trim().is_empty() {
        return Ok(None);
    }
    Credential::decode(provider, plain).map(Some)
}

fn protect(plain: &str) -> Result<Vec<u8>, ()> {
    protect_bytes(plain.as_bytes())
}

fn unprotect(ciphertext: &[u8]) -> Result<String, ()> {
    let bytes = unprotect_bytes(ciphertext)?;
    String::from_utf8(bytes).map_err(|_| ())
}

#[cfg(windows)]
fn protect_bytes(plain: &[u8]) -> Result<Vec<u8>, ()> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };

    if plain.is_empty() {
        return Err(());
    }
    let input = CRYPT_INTEGER_BLOB {
        cbData: plain.len() as u32,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &input,
            windows::core::PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|_| ())?;
        if output.pbData.is_null() || output.cbData == 0 {
            return Err(());
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        for i in 0..output.cbData as usize {
            output.pbData.add(i).write_volatile(0);
        }
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut _)));
        if bytes.windows(plain.len()).any(|window| window == plain) {
            return Err(());
        }
        Ok(bytes)
    }
}

#[cfg(windows)]
fn unprotect_bytes(ciphertext: &[u8]) -> Result<Vec<u8>, ()> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };

    if ciphertext.is_empty() {
        return Err(());
    }
    let input = CRYPT_INTEGER_BLOB {
        cbData: ciphertext.len() as u32,
        pbData: ciphertext.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|_| ())?;
        if output.pbData.is_null() || output.cbData == 0 {
            return Err(());
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        for i in 0..output.cbData as usize {
            output.pbData.add(i).write_volatile(0);
        }
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut _)));
        Ok(bytes)
    }
}

#[cfg(not(windows))]
fn protect_bytes(_plain: &[u8]) -> Result<Vec<u8>, ()> {
    Err(())
}

#[cfg(not(windows))]
fn unprotect_bytes(_ciphertext: &[u8]) -> Result<Vec<u8>, ()> {
    Err(())
}

#[cfg(test)]
mod tests {
    use super::{hint_of, protect, unprotect};

    #[test]
    fn dpapi_round_trip_hides_the_plaintext() {
        let plain = "sk-test-secret-value";
        let cipher = protect(plain).expect("encrypt");
        assert!(!cipher.is_empty());
        assert!(
            !cipher
                .windows(plain.len())
                .any(|window| window == plain.as_bytes())
        );
        let opened = unprotect(&cipher).expect("decrypt");
        assert_eq!(opened, plain);
        assert_eq!(hint_of(plain), "alue");
    }
}

#[cfg(test)]
mod binding_tests {
    use super::*;
    #[test]
    fn protected_store_round_trip_and_profile_isolation() {
        let root = std::env::temp_dir().join(format!("ce-key-test-{}", rand::random::<u64>()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("keys.json");
        let origin = "https://example.org";
        for key in ["dummy-first-key", "dummy-replacement-key"] {
            persist(&path, "custom".into(), key, Some(origin.into())).unwrap();
            assert!(!fs::read_to_string(&path).unwrap().contains(key));
            assert!(
                read_at(&root.join("other-keys.json"), "custom")
                    .unwrap()
                    .is_none()
            );
            assert!(read_at(&path, "local").unwrap().is_none());
            let saved = read_at(&path, "custom").unwrap().unwrap();
            assert_eq!(saved.for_origin(origin).unwrap(), key);
        }
        assert!(persist(&path, "custom".into(), "", None).is_err());
        assert!(read_at(&path, "custom").unwrap().is_some());
        clear_at(&path, "custom").unwrap();
        assert!(read_at(&path, "custom").unwrap().is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn legacy_and_bound_keys_are_scoped() {
        assert!(clean_provider("other").is_err());
        assert_eq!(hint_of("abcd"), "");
        let origin = "https://example.org";
        assert!(
            Credential::decode("custom", "legacy".into())
                .unwrap()
                .for_origin(origin)
                .is_err()
        );
        let saved = Credential {
            provider: "custom".into(),
            origin: Some(origin.into()),
            key: "sample".into(),
        };
        let payload = format!("{PREFIX}{}", serde_json::to_string(&saved).unwrap());
        assert!(Credential::decode("local", payload.clone()).is_err());
        assert!(
            Credential::decode("custom", payload.clone())
                .unwrap()
                .for_origin("https://other.example")
                .is_err()
        );
        assert_eq!(
            Credential::decode("custom", payload)
                .unwrap()
                .for_origin(origin)
                .unwrap(),
            "sample"
        );
    }
}
