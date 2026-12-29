//! Bridge to `CredentialVault.kt`: AES-256-GCM sealing with a non-exportable
//! Android Keystore key. The key never leaves the Keystore, so the sealed
//! files are useless without this app on this device.

use crate::platform::android_context::{call_on, with_credential_target, Arg, CallError};
use crate::store::credential_file::SecretCipher;

pub struct AndroidKeystore;

impl SecretCipher for AndroidKeystore {
    fn seal(&self, plaintext: &[u8], context: &[u8]) -> Result<Vec<u8>, String> {
        call("encryptCredential", plaintext, context)
    }

    fn open(&self, sealed: &[u8], context: &[u8]) -> Result<Vec<u8>, String> {
        call("decryptCredential", sealed, context)
    }
}

const FAILURE: &str = "Secure storage is unavailable.";

fn call(method: &str, data: &[u8], context: &[u8]) -> Result<Vec<u8>, String> {
    with_credential_target(FAILURE, |env, target| {
        let args = [Arg::Bytes(data), Arg::Bytes(context)];
        call_on(env, target, method, "([B[B)[B", &args).map_err(|error| match error {
            // The Kotlin side throws on any failure; only the message is used, and it never
            // contains credential data.
            CallError::Threw(Some(message)) => message,
            _ => FAILURE.to_string(),
        })
    })
}
