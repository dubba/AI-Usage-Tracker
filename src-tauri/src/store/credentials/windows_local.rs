//! Windows credentials saved for this PC only (N-10).
//!
//! keyring 3 writes every Windows credential with `CRED_PERSIST_ENTERPRISE`, which on a
//! domain-joined PC with a roaming profile copies the provider tokens to every machine the user
//! signs in to. The app's credentials are now written with `CRED_PERSIST_LOCAL_MACHINE`: the same
//! name, user name, comment and blob keyring writes (so keyring reads them back unchanged), kept on
//! this PC for this user. A builder installed before the first credential is touched makes every
//! `keyring::Entry` write that way, and credentials an older version saved as roaming are rewritten
//! as local once at startup. Their secrets are copied as they are and never logged.

/// The blob keyring writes for a password: UTF-16 code units, little-endian, no terminator. Its
/// `get_password` decodes exactly this, so a credential written here reads back the same.
#[cfg_attr(not(windows), allow(dead_code))]
fn password_blob(password: &str) -> Vec<u8> {
    password.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

#[cfg(windows)]
mod win {
    use super::super::uninstall::{is_app_credential_target, SERVICES};
    use super::password_blob;
    use keyring::credential::{
        Credential, CredentialApi, CredentialBuilderApi, CredentialPersistence,
    };
    use keyring::windows::WinCredential;
    use std::any::Any;
    use std::collections::HashMap;
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_NOT_FOUND, FILETIME};
    use windows_sys::Win32::Security::Credentials::{
        CredEnumerateW, CredFree, CredWriteW, CREDENTIALW, CRED_MAX_CREDENTIAL_BLOB_SIZE,
        CRED_PERSIST_ENTERPRISE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };
    use zeroize::Zeroize;

    /// keyring's credential, with writes kept on this PC.
    #[derive(Debug)]
    struct LocalCredential(WinCredential);

    impl CredentialApi for LocalCredential {
        fn set_password(&self, password: &str) -> keyring::Result<()> {
            let mut blob = password_blob(password);
            let result = self.set_secret(&blob);
            blob.zeroize();
            result
        }

        fn set_secret(&self, secret: &[u8]) -> keyring::Result<()> {
            write_local(&self.0, secret)
        }

        fn get_password(&self) -> keyring::Result<String> {
            self.0.get_password()
        }

        fn get_secret(&self) -> keyring::Result<Vec<u8>> {
            self.0.get_secret()
        }

        fn get_attributes(&self) -> keyring::Result<HashMap<String, String>> {
            self.0.get_attributes()
        }

        fn delete_credential(&self) -> keyring::Result<()> {
            self.0.delete_credential()
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    /// Builds [`LocalCredential`]s with keyring's own naming.
    struct LocalCredentialBuilder;

    impl CredentialBuilderApi for LocalCredentialBuilder {
        fn build(
            &self,
            target: Option<&str>,
            service: &str,
            user: &str,
        ) -> keyring::Result<Box<Credential>> {
            Ok(Box::new(LocalCredential(WinCredential::new_with_target(
                target, service, user,
            )?)))
        }

        fn as_any(&self) -> &dyn Any {
            self
        }

        fn persistence(&self) -> CredentialPersistence {
            CredentialPersistence::UntilDelete
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Writes `secret` under `credential`'s names, kept on this PC.
    fn write_local(credential: &WinCredential, secret: &[u8]) -> keyring::Result<()> {
        if secret.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
            return Err(keyring::Error::TooLong(
                "secret".into(),
                CRED_MAX_CREDENTIAL_BLOB_SIZE,
            ));
        }
        let mut target = wide(&credential.target_name);
        let mut user = wide(&credential.username);
        let mut alias = wide(&credential.target_alias);
        let mut comment = wide(&credential.comment);
        let mut blob = secret.to_vec();
        let record = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            Comment: comment.as_mut_ptr(),
            LastWritten: FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            },
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: alias.as_mut_ptr(),
            UserName: user.as_mut_ptr(),
        };
        // SAFETY: every pointer in `record` points into a buffer above that outlives the call.
        let written = unsafe { CredWriteW(&record, 0) };
        blob.zeroize();
        if written == 0 {
            return Err(keyring::Error::PlatformFailure(Box::new(
                std::io::Error::last_os_error(),
            )));
        }
        Ok(())
    }

    /// Makes every `keyring::Entry` write for this PC only. Call before the first credential is
    /// read or written.
    pub(crate) fn use_local_machine_credentials() {
        keyring::set_default_credential_builder(Box::new(LocalCredentialBuilder));
    }

    /// Rewrites the app's roaming credentials (saved by older versions) as local ones. Returns how
    /// many were rewritten, or `None` when the list could not be read.
    pub(crate) fn make_roaming_credentials_local() -> Option<usize> {
        let mut count: u32 = 0;
        let mut list: *mut *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: a null filter lists every credential; on success Windows sets `count` and `list`
        // to an array of `count` credential pointers, freed below with `CredFree`.
        let listed = unsafe { CredEnumerateW(std::ptr::null(), 0, &mut count, &mut list) };
        if listed == 0 {
            // SAFETY: reads the calling thread's last error, set by the call above.
            return (unsafe { GetLastError() } == ERROR_NOT_FOUND).then_some(0);
        }
        let mut rewritten = 0;
        for index in 0..count as usize {
            // SAFETY: `index < count`, so the pointer is inside the array Windows returned.
            let credential = unsafe { *list.add(index) };
            if credential.is_null() {
                continue;
            }
            // SAFETY: a non-null entry points to a credential that lives until `CredFree`.
            let credential = unsafe { &*credential };
            if credential.Type != CRED_TYPE_GENERIC
                || credential.Persist != CRED_PERSIST_ENTERPRISE
                || credential.TargetName.is_null()
            {
                continue;
            }
            // SAFETY: `TargetName` is a NUL-terminated UTF-16 string owned by the array.
            let target = unsafe { wide_to_string(credential.TargetName) };
            if !is_app_credential_target(&target, &SERVICES) {
                continue;
            }
            // The same record, kept on this PC. Its pointers stay valid until `CredFree`.
            let mut local = *credential;
            local.Persist = CRED_PERSIST_LOCAL_MACHINE;
            // SAFETY: `local` only points into the array Windows returned, which is still alive.
            if unsafe { CredWriteW(&local, 0) } != 0 {
                rewritten += 1;
            }
        }
        // SAFETY: `list` came from `CredEnumerateW` and is freed once.
        unsafe { CredFree(list.cast()) };
        Some(rewritten)
    }

    /// # Safety
    /// `text` must point to a NUL-terminated UTF-16 string.
    unsafe fn wide_to_string(text: *const u16) -> String {
        let mut len = 0;
        // SAFETY: the caller promises a terminating NUL, so every read before it is in bounds.
        while unsafe { *text.add(len) } != 0 {
            len += 1;
        }
        // SAFETY: the `len` units before the NUL were just read.
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len) })
    }
}

#[cfg(windows)]
pub(crate) use win::{make_roaming_credentials_local, use_local_machine_credentials};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blob_is_what_keyring_reads_back() {
        // keyring's Windows `get_password` decodes little-endian UTF-16 with no terminator.
        assert_eq!(password_blob("Aé"), vec![0x41, 0x00, 0xE9, 0x00]);
        assert_eq!(password_blob("😀"), vec![0x3D, 0xD8, 0x00, 0xDE]);
        assert!(password_blob("").is_empty());
    }

    #[test]
    fn writes_stay_on_this_pc_and_old_roaming_ones_are_converted() {
        let source = include_str!("windows_local.rs");
        let production = &source[..source.find("#[cfg(test)]\nmod tests").unwrap()];
        // Every write is local; enterprise persistence only appears as what gets converted.
        assert_eq!(
            production
                .matches("Persist: CRED_PERSIST_LOCAL_MACHINE")
                .count(),
            1
        );
        assert!(production.contains("local.Persist = CRED_PERSIST_LOCAL_MACHINE"));
        assert!(!production.contains("Persist: CRED_PERSIST_ENTERPRISE"));
        assert!(production.contains("credential.Persist != CRED_PERSIST_ENTERPRISE"));
        // Only the app's own credentials are converted.
        assert!(production.contains("is_app_credential_target(&target, &SERVICES)"));
        // The builder is installed and old credentials converted before the app touches any
        // credential: while the state is built, which everything else waits for.
        let backend = include_str!("../../backend.rs");
        let install = backend.find("use_local_machine_credentials()").unwrap();
        let convert = backend.find("make_roaming_credentials_local()").unwrap();
        let built = backend.find("AppState::new(data_dir").unwrap();
        assert!(backend.find("fn build_state").unwrap() < install);
        assert!(install < convert && convert < built);
    }
}
