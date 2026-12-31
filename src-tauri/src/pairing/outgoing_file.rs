//! The transfer file this device made last, kept in the app's cache folder to be shared or saved.
//! It holds every sign-in, encrypted with the link code (`file_transfer`), so it does not stay: it
//! goes once its code can no longer open it, at the next start, and with Delete All.

use std::{
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use tauri::{AppHandle, Manager};

/// The cache subfolder, also named in Android's `res/xml/file_paths.xml`.
pub(crate) const DIR: &str = "transfer-files";
pub const FILE_NAME: &str = "AI Usage Tracker accounts.aiutpair";
/// How long a file is kept. Its code lasts `SESSION_TIMEOUT_SECS` (5 minutes), after which no
/// device can open it; the rest is for AirDrop or Quick Share still sending it.
pub const KEPT_FOR: Duration = Duration::from_secs(10 * 60);

/// Counts the files made, so an old file's timer leaves a newer file alone.
static MADE: AtomicU64 = AtomicU64::new(0);

/// Starts a new file's lifetime and returns its number, for [`is_latest`].
pub fn next_number() -> u64 {
    MADE.fetch_add(1, Ordering::SeqCst) + 1
}

pub fn is_latest(number: u64) -> bool {
    MADE.load(Ordering::SeqCst) == number
}

pub fn dir(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_cache_dir().ok()?.join(DIR))
}

/// Writes `bytes` as the only file in `dir`, readable by this user alone.
pub fn write(dir: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    // Best effort: Windows keeps a file another app still has open, and that must not stop a new one.
    let _ = remove(dir);
    let path = dir.join(FILE_NAME);
    // Windows' per-user cache folder is already private to the user, and a changed ACL could keep
    // the share panel's own processes from reading the file.
    #[cfg(unix)]
    crate::platform::fs_util::atomic_write_private(&path, bytes).map_err(io::Error::other)?;
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir)?;
        std::fs::write(&path, bytes)?;
    }
    Ok(path)
}

/// Deletes the folder and what is in it. Nothing there is not an error.
pub fn remove(dir: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_file_is_kept_and_only_its_owner_can_read_it() {
        let cache = tempfile::tempdir().unwrap();
        let dir = cache.path().join(DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("older.aiutpair"), b"old").unwrap();

        let path = write(&dir, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&path), 0o600);
            assert_eq!(mode(&dir), 0o700);
        }
    }

    #[test]
    fn removing_takes_the_file_and_a_missing_folder_is_fine() {
        let cache = tempfile::tempdir().unwrap();
        let dir = cache.path().join(DIR);
        let path = write(&dir, b"secret").unwrap();
        remove(&dir).unwrap();
        assert!(!path.exists() && !dir.exists());
        remove(&dir).unwrap();
    }

    #[test]
    fn an_old_files_timer_leaves_a_newer_file_alone() {
        let first = next_number();
        assert!(is_latest(first));
        let second = next_number();
        assert!(!is_latest(first));
        assert!(is_latest(second));
    }

    #[test]
    fn a_file_outlives_its_code_but_not_by_much() {
        let code = Duration::from_secs(crate::pairing::transport::SESSION_TIMEOUT_SECS);
        assert!(KEPT_FOR > code && KEPT_FOR <= code * 2);
    }
}
