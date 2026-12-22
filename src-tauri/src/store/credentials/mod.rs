pub(super) mod cache;
pub(super) mod chunking;
#[cfg(all(target_os = "ios", not(debug_assertions)))]
mod keychain_access;
#[cfg(not(target_os = "android"))]
pub(super) mod keyring_store;
#[cfg(not(target_os = "android"))]
pub(super) mod legacy_cleanup;
#[cfg(not(target_os = "android"))]
mod orphan_sweep;
#[cfg(all(
    any(target_os = "macos", target_os = "ios", windows),
    not(debug_assertions)
))]
pub(crate) use orphan_sweep::sweep_orphaned_credentials;
#[cfg(any(windows, test))]
pub(crate) mod uninstall;
#[cfg(any(windows, test))]
mod windows_local;
#[cfg(windows)]
pub(crate) use windows_local::{make_roaming_credentials_local, use_local_machine_credentials};

use self::cache::{
    cached_secret, cached_secret_is_clean, forget_secret, mark_secret_clean, remember_secret,
    remember_secret_with_state,
};
#[cfg(all(not(target_os = "android"), not(debug_assertions)))]
use self::chunking::{
    decode_provider_secret, parse_credential_manifest, read_credential_generation,
};
// Only the chunked format (Windows and other non-Apple desktops) writes credentials in pieces.
#[cfg(all(
    not(any(target_os = "macos", target_os = "ios", target_os = "android")),
    not(debug_assertions)
))]
use self::chunking::{
    delete_credential_generation, generate_credential_generation, read_credential_manifest,
    split_utf16_chunks, write_credential_generation, write_credential_manifest,
    CredentialGeneration, CredentialManifest, CHUNKED_CREDENTIAL_FORMAT,
    CREDENTIAL_CHUNK_UTF16_UNITS, MAX_CREDENTIAL_CHUNKS,
};
#[cfg(all(not(target_os = "android"), not(debug_assertions)))]
use self::keyring_store::{
    account_credential_entry, account_credential_user, credential_chunk_user, credential_entry,
    credential_entry_for, delete_credential, BRIDGE_TOKEN_USER, LEGACY_CREDENTIAL_SERVICE,
};
use crate::model::ProviderSecret;
#[cfg(any(target_os = "android", debug_assertions))]
use crate::platform::fs_util::ensure_private_dir;
#[cfg(any(target_os = "android", debug_assertions))]
use crate::store::credential_file::{platform_cipher, read_credential_file, write_credential_file};
#[cfg(any(target_os = "android", debug_assertions))]
use crate::store::DATA_DIRS;
use crate::store::{check_account_id, is_valid_account_id, StoreError};
#[cfg(any(target_os = "android", debug_assertions))]
use std::{fs, path::PathBuf};

/// What a pass over the credential folder did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpgradeReport {
    /// Plaintext files rewritten sealed.
    pub upgraded: usize,
    /// Files that are still plaintext because they could not be sealed (or
    /// could not even be read). These stay usable but unprotected.
    pub failed: usize,
    /// Account ids whose `{id}.json` file is still plaintext. Other files,
    /// such as the local API token, are counted in `failed` but are not accounts.
    pub failed_accounts: Vec<String>,
}

pub fn save_provider_secret(account_id: &str, secret: &ProviderSecret) -> Result<(), StoreError> {
    save_provider_secret_with(account_id, secret, persist_provider_secret)
}

pub(crate) fn save_provider_secret_with(
    account_id: &str,
    secret: &ProviderSecret,
    persist: impl FnOnce(&str, &ProviderSecret) -> Result<(), StoreError>,
) -> Result<(), StoreError> {
    check_account_id(account_id)?;
    if cached_secret_is_clean(account_id, secret) {
        return Ok(());
    }
    // Cache the new secret before touching the native store. If the write
    // fails, later loads still return this secret (not the stale, possibly
    // revoked one) and the next save retries the write.
    remember_secret_with_state(account_id, secret.clone(), true);
    // Before writing: the sweep of orphaned entries may be running (`orphan_sweep`).
    #[cfg(not(target_os = "android"))]
    orphan_sweep::SAVED_THIS_RUN.note(account_id);
    persist(account_id, secret)?;
    mark_secret_clean(account_id, secret);
    Ok(())
}

#[cfg(any(target_os = "android", debug_assertions))]
pub(crate) fn persist_provider_secret(
    account_id: &str,
    secret: &ProviderSecret,
) -> Result<(), StoreError> {
    let payload = crate::secret_json::to_vec(secret)
        .map_err(|error| StoreError::Invalid(error.to_string()))?;
    for _ in 0..3 {
        let dir = match current_credentials_dir() {
            Ok(d) => d,
            Err(_) => continue,
        };
        let _ = ensure_private_dir(&dir);
        let path = dir.join(format!("{account_id}.json"));
        match write_credential_file(platform_cipher(), &path, &payload) {
            Ok(()) => return Ok(()),
            Err(_) => {
                let mut dirs = DATA_DIRS.write();
                dirs.retain(|p| p.exists());
            }
        }
    }
    let dir = current_credentials_dir()?;
    let path = dir.join(format!("{account_id}.json"));
    write_credential_file(platform_cipher(), &path, &payload).map_err(StoreError::Credential)?;
    Ok(())
}

#[cfg(all(any(target_os = "macos", target_os = "ios"), not(debug_assertions)))]
pub(crate) fn persist_provider_secret(
    account_id: &str,
    secret: &ProviderSecret,
) -> Result<(), StoreError> {
    let payload = crate::secret_json::to_vec(secret)
        .map_err(|error| StoreError::Invalid(error.to_string()))?;
    let payload =
        std::str::from_utf8(&payload).map_err(|error| StoreError::Invalid(error.to_string()))?;
    account_credential_entry(account_id)?
        .set_password(payload)
        .map_err(|error| StoreError::Credential(error.to_string()))?;
    // A new item starts readable only while the phone is unlocked.
    #[cfg(target_os = "ios")]
    allow_background_credential_access();
    Ok(())
}

/// Makes the saved sign-ins readable while the phone is locked, so the
/// background refresh can use them. See `keychain_access.rs`.
#[cfg(all(target_os = "ios", not(debug_assertions)))]
pub fn allow_background_credential_access() {
    keychain_access::allow_background_access();
}

#[cfg(all(
    not(any(target_os = "macos", target_os = "ios", target_os = "android")),
    not(debug_assertions)
))]
pub(crate) fn persist_provider_secret(
    account_id: &str,
    secret: &ProviderSecret,
) -> Result<(), StoreError> {
    let payload = crate::secret_json::to_vec(secret)
        .map_err(|error| StoreError::Invalid(error.to_string()))?;
    let payload =
        std::str::from_utf8(&payload).map_err(|error| StoreError::Invalid(error.to_string()))?;
    let chunks = split_utf16_chunks(payload, CREDENTIAL_CHUNK_UTF16_UNITS);
    if chunks.is_empty() || chunks.len() > MAX_CREDENTIAL_CHUNKS {
        return Err(StoreError::Invalid(format!(
            "provider credentials require {} keyring chunks; supported range is 1-{MAX_CREDENTIAL_CHUNKS}",
            chunks.len()
        )));
    }

    let current_manifest = read_credential_manifest(account_id)?;
    if let Some(previous) = current_manifest
        .as_ref()
        .and_then(|manifest| manifest.previous.as_ref())
    {
        delete_credential_generation(account_id, previous)?;
    }

    let active = CredentialGeneration {
        generation: generate_credential_generation(),
        chunks: chunks.len(),
    };
    write_credential_generation(account_id, &active, &chunks)?;

    let manifest = CredentialManifest {
        format: CHUNKED_CREDENTIAL_FORMAT.into(),
        active: active.clone(),
        previous: current_manifest
            .as_ref()
            .map(|manifest| manifest.active.clone()),
    };
    if let Err(error) = write_credential_manifest(account_id, &manifest) {
        let _ = delete_credential_generation(account_id, &active);
        return Err(error);
    }

    if let Some(previous) = manifest.previous.as_ref() {
        if delete_credential_generation(account_id, previous).is_ok() {
            let cleaned_manifest = CredentialManifest {
                previous: None,
                ..manifest
            };
            let _ = write_credential_manifest(account_id, &cleaned_manifest);
        }
    }

    Ok(())
}

#[cfg(all(not(target_os = "android"), not(debug_assertions)))]
pub(crate) fn load_keychain_secret(account_id: &str) -> Result<ProviderSecret, StoreError> {
    let user = account_credential_user(account_id);
    let (stored, from_legacy) = match credential_entry(&user)?.get_password() {
        Ok(value) => (value, false),
        Err(keyring::Error::NoEntry) => (
            credential_entry_for(LEGACY_CREDENTIAL_SERVICE, &user)?
                .get_password()
                .map_err(|error| StoreError::Credential(error.to_string()))?,
            true,
        ),
        Err(error) => return Err(StoreError::Credential(error.to_string())),
    };

    let manifest = parse_credential_manifest(&stored)?;
    let secret = if let Some(manifest) = manifest.as_ref() {
        let payload = read_credential_generation(account_id, &manifest.active)?;
        decode_provider_secret(&payload)?
    } else {
        decode_provider_secret(&stored)?
    };

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let should_migrate = from_legacy || manifest.is_some();
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    let should_migrate = from_legacy;

    let migrated = should_migrate && persist_provider_secret(account_id, &secret).is_ok();
    // Apple platforms only: a current-service manifest was just rewritten as
    // one item, so its chunks are no longer referenced.
    if migrated && !from_legacy {
        if let Some(manifest) = manifest.as_ref() {
            for generation in std::iter::once(&manifest.active).chain(manifest.previous.as_ref()) {
                for index in 0..generation.chunks {
                    let chunk_user =
                        credential_chunk_user(account_id, &generation.generation, index);
                    let _ = delete_credential(&chunk_user);
                }
            }
        }
    }
    // Removes the legacy root and the chunks it lists once the current service
    // holds the secret. It also runs when the secret came from the current
    // service, which finishes a migration an earlier run started but did not
    // clean up (L-81). A failure leaves the legacy root in place for the next
    // load. Never runs while the legacy entry is the only copy.
    // Once per account per run, or again after a migration (PS-3).
    if migrated || !from_legacy {
        let _ = legacy_cleanup::remove_legacy_credentials_once(
            &legacy_cleanup::Keychain,
            account_id,
            migrated,
        );
    }

    Ok(secret)
}

#[cfg(any(target_os = "android", debug_assertions))]
pub fn load_provider_secret(account_id: &str) -> Result<ProviderSecret, StoreError> {
    check_account_id(account_id)?;
    if let Some(secret) = cached_secret(account_id) {
        return Ok(secret);
    }
    let filename = format!("{account_id}.json");
    let path = find_credential_file(&filename)
        .or_else(|| current_credentials_dir().ok().map(|d| d.join(&filename)));

    if let Some(path) = path.as_ref().filter(|p| p.exists()) {
        let data = read_credential_file(platform_cipher(), path).map_err(StoreError::Credential)?;
        let secret: ProviderSecret = serde_json::from_slice(&data)
            .map_err(|error| StoreError::Invalid(error.to_string()))?;
        remember_secret(account_id, secret.clone());
        return Ok(secret);
    }

    Err(StoreError::Credential(
        "No matching entry found in secure storage".into(),
    ))
}

#[cfg(all(not(target_os = "android"), not(debug_assertions)))]
pub fn load_provider_secret(account_id: &str) -> Result<ProviderSecret, StoreError> {
    check_account_id(account_id)?;
    if let Some(secret) = cached_secret(account_id) {
        return Ok(secret);
    }
    let secret = load_keychain_secret(account_id)?;
    remember_secret(account_id, secret.clone());
    Ok(secret)
}

/// Removes the account's root entries and every chunk they list, under both
/// the current and the legacy service (L-81). See `legacy_cleanup`.
#[cfg(all(not(target_os = "android"), not(debug_assertions)))]
pub(crate) fn delete_keychain_secret(account_id: &str) -> Result<(), StoreError> {
    legacy_cleanup::delete_account_credentials(&legacy_cleanup::Keychain, account_id)
}

#[cfg(any(target_os = "android", debug_assertions))]
pub fn delete_secret(account_id: &str) -> Result<(), StoreError> {
    if !is_valid_account_id(account_id) {
        // Nothing can have been stored under an id we refuse to write, and
        // refusing here would make such an account impossible to remove.
        forget_secret(account_id);
        return Ok(());
    }
    let filename = format!("{account_id}.json");
    let dirs = DATA_DIRS.read().clone();
    for base in dirs {
        let path = base.join("credentials").join(&filename);
        if path.exists() {
            fs::remove_file(&path).map_err(|error| StoreError::Io(error.to_string()))?;
        }
    }
    forget_secret(account_id);
    Ok(())
}

#[cfg(all(not(target_os = "android"), not(debug_assertions)))]
pub fn delete_secret(account_id: &str) -> Result<(), StoreError> {
    if !is_valid_account_id(account_id) {
        forget_secret(account_id);
        return Ok(());
    }
    let res = delete_keychain_secret(account_id);
    forget_secret(account_id);
    res
}

/// Where debug builds and Android kept the removed Paseo Bridge's access token.
#[cfg(any(target_os = "android", debug_assertions))]
const BRIDGE_TOKEN_FILE: &str = "bridge-token.txt";

/// The Paseo Bridge (local API) was removed. Deletes the access token an older version saved
/// for it, in every data folder the app knows. Run on every launch; a missing file is fine.
#[cfg(any(target_os = "android", debug_assertions))]
pub fn forget_bridge_token() {
    let dirs = DATA_DIRS.read().clone();
    for base in dirs {
        let path = base.join("credentials").join(BRIDGE_TOKEN_FILE);
        match fs::remove_file(&path) {
            Ok(()) => crate::diagnostics::info("Deleted the removed Paseo Bridge's saved token"),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => crate::diagnostics::warn(&format!(
                "Could not delete the removed Paseo Bridge's saved token: {error}"
            )),
        }
    }
}

/// The Paseo Bridge (local API) was removed. Deletes the access token an older version saved
/// for it in the Keychain or Credential Manager, under both service names. Run on every launch;
/// a missing entry is fine.
#[cfg(all(not(target_os = "android"), not(debug_assertions)))]
pub fn forget_bridge_token() {
    if let Err(error) = delete_credential(BRIDGE_TOKEN_USER) {
        crate::diagnostics::warn(&format!(
            "Could not delete the removed Paseo Bridge's saved token: {error}"
        ));
    }
}

/// Seals any plaintext credential files left by earlier versions (Android).
/// A no-op where there is no platform cipher. `failed` in the result is how
/// many credentials are still stored unencrypted.
#[cfg(any(target_os = "android", debug_assertions))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn upgrade_plaintext_credentials() -> UpgradeReport {
    match current_credentials_dir() {
        Ok(dir) => crate::store::credential_file::upgrade_directory(platform_cipher(), &dir),
        Err(_) => Default::default(),
    }
}

/// Desktop release builds keep credentials in the OS keychain, not in files.
#[cfg(all(not(target_os = "android"), not(debug_assertions)))]
pub fn upgrade_plaintext_credentials() -> UpgradeReport {
    Default::default()
}

#[cfg(any(target_os = "android", debug_assertions))]
pub(crate) fn current_credentials_dir() -> Result<PathBuf, StoreError> {
    let mut dirs = DATA_DIRS.write();
    dirs.retain(|p| p.exists());
    let base = dirs.first().cloned().ok_or_else(|| {
        StoreError::Credential("Storage directory has not been initialized".into())
    })?;
    drop(dirs);
    let dir = base.join("credentials");
    ensure_private_dir(&dir).map_err(StoreError::Io)?;
    Ok(dir)
}

#[cfg(any(target_os = "android", debug_assertions))]
pub(crate) fn find_credential_file(filename: &str) -> Option<PathBuf> {
    let dirs = DATA_DIRS.read().clone();
    for base in dirs {
        let path = base.join("credentials").join(filename);
        if path.exists() {
            return Some(path);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    /// Release iOS builds retag every saved sign-in after it is written.
    /// `AfterFirstUnlock` without `ThisDeviceOnly` is eligible for an encrypted
    /// backup restored onto another device, so the source must not use it.
    #[test]
    fn ios_keychain_items_stay_on_this_device() {
        let source = include_str!("keychain_access.rs");
        assert!(
            source.contains("kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly"),
            "locked background refresh must use the this-device-only class"
        );
        let relaxed = source.replace("kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly", "");
        assert!(
            !relaxed.contains("kSecAttrAccessibleAfterFirstUnlock"),
            "items must not use the class an encrypted backup can restore onto another device"
        );
    }
}
