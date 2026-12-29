//! Android's side of the Sync Devices transfer files (`commands::pairing`), in `TransferFiles.kt`:
//! the share sheet for the file the app made, reading or writing the `content://` files the
//! system open and save dialogs return, and the file tapped in another app (Quick Share). Failures come back as one fixed sentence each; the Kotlin
//! exception is cleared so the thread stays usable.

use crate::platform::android_context::{call, Arg};

const SHARE_FAILED: &str = "Couldn't open the share sheet. Save the file instead.";
const READ_FAILED: &str = "Couldn't read that file. Choose it again.";
const WRITE_FAILED: &str = "Couldn't save the file. Choose another place and try again.";
/// For a call whose failure nobody is told about.
const UNREPORTED: &str = "";

/// Opens Android's share sheet for the file at `path` (in the cache folder's `transfer-files/`).
pub fn share(path: &str) -> Result<(), String> {
    call(
        SHARE_FAILED,
        "shareTransferFile",
        "(Ljava/lang/String;)V",
        &[Arg::Str(path)],
    )
}

/// Reads the `content://` file at `uri`: at most `max_len + 1` bytes, so the caller can refuse a
/// larger file without it being read whole.
pub fn read(uri: &str, max_len: usize) -> Result<Vec<u8>, String> {
    let max = i32::try_from(max_len).map_err(|_| READ_FAILED.to_string())?;
    call(
        READ_FAILED,
        "readTransferFile",
        "(Ljava/lang/String;I)[B",
        &[Arg::Str(uri), Arg::Int(max)],
    )
}

/// Writes `bytes` to the `content://` file at `uri`, which the save dialog created.
pub fn write(uri: &str, bytes: &[u8]) -> Result<(), String> {
    call(
        WRITE_FAILED,
        "writeTransferFile",
        "(Ljava/lang/String;[B)V",
        &[Arg::Str(uri), Arg::Bytes(bytes)],
    )
}

/// Whether a transfer file was tapped in another app and not taken yet. False if the check fails.
pub fn has_tapped() -> bool {
    call(UNREPORTED, "hasTappedTransferFile", "()Z", &[]).unwrap_or(false)
}

/// Takes the address of the file tapped in another app, once; `None` when there is none.
pub fn take_tapped() -> Result<Option<String>, String> {
    let uri: String = call(
        READ_FAILED,
        "takeTappedTransferFile",
        "()Ljava/lang/String;",
        &[],
    )?;
    // Kotlin returns "" when no file is waiting.
    Ok(Some(uri).filter(|uri| !uri.is_empty()))
}

/// Deletes the tapped file at `uri` once it opened. Best effort: the app that saved it usually
/// refuses, and a used file is harmless (its code is used up).
pub fn delete(uri: &str) {
    let _ = call::<()>(
        UNREPORTED,
        "deleteTransferFile",
        "(Ljava/lang/String;)V",
        &[Arg::Str(uri)],
    );
}

/// Has Android offer this app for a file of any type, or no longer: on while Sync Devices waits for
/// a transfer file, which Quick Share may save as a generic one. Best effort: without it the file
/// is still picked up from Downloads.
pub fn offer_for_any_file(offered: bool) {
    let _ = call::<()>(UNREPORTED, "offerForAnyFile", "(Z)V", &[Arg::Bool(offered)]);
}

/// Whether Sync Devices may read what Quick Share saves into Downloads (All files access, or
/// storage read before Android 11). False if the check fails.
pub fn downloads_access() -> bool {
    call(UNREPORTED, "hasDownloadsAccess", "()Z", &[]).unwrap_or(false)
}

/// Opens the system page (or prompt) that grants [`downloads_access`].
pub fn request_downloads_access() -> Result<(), String> {
    const FAILED: &str = "Couldn't open the file access settings. Allow All files access for this app in Settings → Apps.";
    call(FAILED, "requestDownloadsAccess", "()V", &[])
}

/// The shared Downloads folder, where Quick Share saves what it receives. `None` if it cannot be
/// found.
pub fn downloads_dir() -> Option<std::path::PathBuf> {
    call::<String>(UNREPORTED, "downloadsDir", "()Ljava/lang/String;", &[])
        .ok()
        .filter(|path| !path.is_empty())
        .map(std::path::PathBuf::from)
}
