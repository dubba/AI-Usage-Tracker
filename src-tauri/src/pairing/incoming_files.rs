//! Picks up Sync Devices transfer files as they arrive, so neither device has to open one by hand.
//! AirDrop on a Mac and Quick Share on Windows and Android save what they receive into Downloads;
//! while the receiving device shows its code, the page polls [`IncomingWatch::next_ready`]
//! through `commands::pairing`.
//!
//! Only files that appear after the watch begins count: whatever was already there (a file from
//! an earlier attempt) is noted at the start and left alone. A file is read only once its size and modified time held still
//! for one poll, so one being written is not taken half-received. Each file is offered once.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// The transfer files' extension (`commands::pairing::TRANSFER_FILE_EXTENSION`).
const EXTENSION: &str = "aiutpair";

/// How many times a settled file whose read failed transiently (for example, Windows sharing
/// violation while Quick Share or antivirus still holds the file open) is retried before giving up.
/// The page polls twice a second and a file settles again before each retry: about 20 seconds.
const MAX_READ_RETRIES: u8 = 20;

/// A file's size and modified time: a file whose stamp changed is a different (or growing) file.
type Stamp = (u64, Option<SystemTime>);

pub struct IncomingWatch {
    dirs: Vec<PathBuf>,
    /// Files present at the start, or already offered, with the stamp they had then.
    seen: HashMap<PathBuf, Stamp>,
    /// New files with their stamp at the last poll: offered once it is the same at the next.
    settling: HashMap<PathBuf, Stamp>,
    /// Consecutive read failures per path, so a transient OS file lock is retried without looping
    /// forever on a permanently unreadable file.
    read_failures: HashMap<PathBuf, u8>,
}

impl IncomingWatch {
    /// Watches `dirs` (and the folders directly inside them, such as Android's
    /// `Download/Quick Share`), noting every transfer file already there.
    pub fn start(dirs: Vec<PathBuf>) -> Self {
        let seen = candidates(&dirs).into_iter().collect();
        Self {
            dirs,
            seen,
            settling: HashMap::new(),
            read_failures: HashMap::new(),
        }
    }

    /// A transfer file that arrived since the start and has finished arriving, at most once each.
    pub fn next_ready(&mut self) -> Option<PathBuf> {
        let found = candidates(&self.dirs);
        let mut ready = None;
        let mut settling = HashMap::new();
        for (path, stamp) in found {
            if self.seen.get(&path) == Some(&stamp) {
                continue;
            }
            if ready.is_none() && self.settling.get(&path) == Some(&stamp) {
                ready = Some(path);
                continue;
            }
            settling.insert(path, stamp);
        }
        self.settling = settling;
        let path = ready?;
        let stamp = stamp_of(&path)?;
        self.seen.insert(path.clone(), stamp);
        Some(path)
    }

    /// Schedules `path` to be tried again on a later poll after a transient read failure (such as
    /// a Windows sharing violation while Quick Share or antivirus still holds the file). Returns
    /// `true` if it will be retried, or `false` once the retry budget is exhausted.
    pub fn retry_later(&mut self, path: &Path) -> bool {
        let failures = self.read_failures.entry(path.to_path_buf()).or_insert(0);
        *failures = failures.saturating_add(1);
        if *failures <= MAX_READ_RETRIES {
            self.seen.remove(path);
            true
        } else {
            false
        }
    }
}

fn stamp_of(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    (meta.is_file() && meta.len() > 0).then(|| (meta.len(), meta.modified().ok()))
}

/// Recognizes `.aiutpair` files, including OS duplicate suffixes appended after the extension
/// (for example macOS/iOS AirDrop's `AI Usage Tracker accounts.aiutpair 2` or `...aiutpair (2)`).
pub(crate) fn is_transfer_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    let dot_ext = format!(".{EXTENSION}");
    if let Some(stem) = lower.strip_suffix(&dot_ext) {
        return !stem.is_empty();
    }
    if let Some((prefix, suffix)) = lower.rsplit_once(&dot_ext) {
        if prefix.is_empty() {
            return false;
        }
        let trimmed = suffix.trim();
        let digits = trimmed
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .or_else(|| trimmed.strip_prefix('-'))
            .or_else(|| trimmed.strip_prefix('_'))
            .unwrap_or(trimmed);
        return !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    }
    false
}

/// Subfolders inside Downloads where Quick Share / Nearby Share may nest received files one level
/// deeper (e.g. `Downloads/Quick Share/<device>/...`).
fn is_nearby_share_dir(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    matches!(
        name.to_ascii_lowercase().as_str(),
        "quick share" | "quickshare" | "nearby share" | "nearbyshare"
    )
}

/// The transfer files in `dirs` and the folders directly inside them (plus one extra level inside
/// Quick Share / Nearby Share folders), with their stamps. A folder that cannot be listed
/// (missing, or no permission) is skipped.
fn candidates(dirs: &[PathBuf]) -> Vec<(PathBuf, Stamp)> {
    let mut out = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                let scan_nested = is_nearby_share_dir(&path);
                let Ok(inner) = std::fs::read_dir(&path) else {
                    continue;
                };
                for file in inner.flatten() {
                    let file_path = file.path();
                    if scan_nested && file.file_type().is_ok_and(|t| t.is_dir()) {
                        if let Ok(deeper) = std::fs::read_dir(&file_path) {
                            for nested in deeper.flatten() {
                                push_file(&mut out, nested.path());
                            }
                        }
                    } else {
                        push_file(&mut out, file_path);
                    }
                }
            } else {
                push_file(&mut out, path);
            }
        }
    }
    out
}

fn push_file(out: &mut Vec<(PathBuf, Stamp)>, path: PathBuf) {
    if !is_transfer_file(&path) {
        return;
    }
    if let Some(stamp) = stamp_of(&path) {
        out.push((path, stamp));
    }
}

/// The folder AirDrop or Quick Share saves into, where there is one to watch. iPhone has none:
/// AirDrop hands the file to the app itself (`platform::ios_files`). On Android it needs the
/// user's file access (`platform::android_files::downloads_access`).
pub fn watched_dirs(app: &tauri::AppHandle) -> Vec<PathBuf> {
    #[cfg(target_os = "android")]
    {
        let _ = app;
        crate::platform::android_files::downloads_dir()
            .into_iter()
            .collect()
    }
    #[cfg(target_os = "ios")]
    {
        let _ = app;
        Vec::new()
    }
    #[cfg(windows)]
    {
        use tauri::Manager;
        let mut dirs = Vec::new();
        if let Ok(dir) = app.path().download_dir() {
            dirs.push(dir);
        }
        // When FOLDERID_Downloads is redirected (for example to OneDrive), Quick Share can still
        // save to %USERPROFILE%\Downloads; watch both if they differ.
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let fallback = PathBuf::from(profile).join("Downloads");
            if fallback.is_dir() && !dirs.iter().any(|d| d == &fallback) {
                dirs.push(fallback);
            }
        }
        dirs
    }
    #[cfg(not(any(target_os = "android", target_os = "ios", windows)))]
    {
        use tauri::Manager;
        app.path().download_dir().into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "aiut-incoming-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_file_already_there_at_the_start_is_never_offered() {
        let dir = temp_dir("old");
        std::fs::write(dir.join("AI Usage Tracker accounts.aiutpair"), b"old").unwrap();
        let mut watch = IncomingWatch::start(vec![dir.clone()]);
        assert_eq!(watch.next_ready(), None);
        assert_eq!(watch.next_ready(), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_new_file_is_offered_once_it_holds_still_and_only_once() {
        let dir = temp_dir("new");
        let mut watch = IncomingWatch::start(vec![dir.clone()]);
        let path = dir.join("AI Usage Tracker accounts (1).AIUTPAIR");
        std::fs::write(&path, b"accounts").unwrap();
        // First seen: may still be arriving.
        assert_eq!(watch.next_ready(), None);
        assert_eq!(watch.next_ready(), Some(path));
        assert_eq!(watch.next_ready(), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_still_growing_waits() {
        let dir = temp_dir("growing");
        let mut watch = IncomingWatch::start(vec![dir.clone()]);
        let path = dir.join("accounts.aiutpair");
        std::fs::write(&path, b"part").unwrap();
        assert_eq!(watch.next_ready(), None);
        std::fs::write(&path, b"part and the rest").unwrap();
        assert_eq!(watch.next_ready(), None);
        assert_eq!(watch.next_ready(), Some(path));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_in_a_folder_inside_is_found_and_other_files_are_not() {
        let dir = temp_dir("nested");
        let mut watch = IncomingWatch::start(vec![dir.clone()]);
        std::fs::create_dir_all(dir.join("Quick Share")).unwrap();
        let path = dir
            .join("Quick Share")
            .join("AI Usage Tracker accounts.aiutpair");
        std::fs::write(&path, b"accounts").unwrap();
        std::fs::write(dir.join("photo.jpg"), b"jpg").unwrap();
        std::fs::write(dir.join("aiutpair"), b"no extension").unwrap();
        assert_eq!(watch.next_ready(), None);
        assert_eq!(watch.next_ready(), Some(path));
        assert_eq!(watch.next_ready(), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_old_file_replaced_by_a_new_one_of_the_same_name_is_offered() {
        let dir = temp_dir("replaced");
        let path = dir.join("AI Usage Tracker accounts.aiutpair");
        std::fs::write(&path, b"old").unwrap();
        let mut watch = IncomingWatch::start(vec![dir.clone()]);
        std::fs::write(&path, b"a newer, longer file").unwrap();
        assert_eq!(watch.next_ready(), None);
        assert_eq!(watch.next_ready(), Some(path));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn recognizes_airdrop_and_os_duplicate_suffixes_without_matching_partials() {
        for valid in [
            "AI Usage Tracker accounts.aiutpair",
            "AI Usage Tracker accounts (1).AIUTPAIR",
            "AI Usage Tracker accounts.aiutpair 2",
            "AI Usage Tracker accounts.aiutpair 12",
            "AI Usage Tracker accounts.aiutpair (2)",
            "AI Usage Tracker accounts.aiutpair-2",
            "AI Usage Tracker accounts.aiutpair_2",
        ] {
            assert!(is_transfer_file(Path::new(valid)), "{valid} should match");
        }
        for invalid in [
            "aiutpair",
            ".aiutpair",
            "photo.jpg",
            "accounts.aiutpair.part",
            "accounts.aiutpair.crdownload",
            "accounts.aiutpair.txt",
        ] {
            assert!(
                !is_transfer_file(Path::new(invalid)),
                "{invalid} should not match"
            );
        }
    }

    #[test]
    fn a_missing_folder_finds_nothing() {
        let mut watch = IncomingWatch::start(vec![
            std::env::temp_dir().join("aiut-incoming-does-not-exist")
        ]);
        assert_eq!(watch.next_ready(), None);
    }

    #[test]
    fn empty_placeholder_files_wait_until_bytes_arrive() {
        let dir = temp_dir("empty");
        let mut watch = IncomingWatch::start(vec![dir.clone()]);
        let path = dir.join("AI Usage Tracker accounts.aiutpair");
        std::fs::write(&path, b"").unwrap();
        assert_eq!(watch.next_ready(), None);
        assert_eq!(watch.next_ready(), None);
        std::fs::write(&path, b"encrypted-bytes").unwrap();
        assert_eq!(watch.next_ready(), None);
        assert_eq!(watch.next_ready(), Some(path));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn transient_read_failure_retries_until_budget_exhausted() {
        let dir = temp_dir("retry");
        let mut watch = IncomingWatch::start(vec![dir.clone()]);
        let path = dir.join("AI Usage Tracker accounts.aiutpair");
        std::fs::write(&path, b"locked-file").unwrap();
        assert_eq!(watch.next_ready(), None);
        for _ in 0..MAX_READ_RETRIES {
            assert_eq!(watch.next_ready(), Some(path.clone()));
            assert!(watch.retry_later(&path));
            // Must settle again before the next attempt.
            assert_eq!(watch.next_ready(), None);
        }
        assert_eq!(watch.next_ready(), Some(path.clone()));
        assert!(!watch.retry_later(&path));
        assert_eq!(watch.next_ready(), None);
        assert_eq!(watch.next_ready(), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nested_quick_share_subfolder_is_found_while_unrelated_depth2_is_ignored() {
        let dir = temp_dir("deep-qs");
        let mut watch = IncomingWatch::start(vec![dir.clone()]);
        let qs_nested = dir.join("Quick Share").join("Pixel 9");
        let unrelated_nested = dir.join("Other").join("Sub");
        std::fs::create_dir_all(&qs_nested).unwrap();
        std::fs::create_dir_all(&unrelated_nested).unwrap();
        let expected = qs_nested.join("AI Usage Tracker accounts.aiutpair");
        std::fs::write(&expected, b"accounts").unwrap();
        std::fs::write(
            unrelated_nested.join("AI Usage Tracker accounts.aiutpair"),
            b"ignored",
        )
        .unwrap();
        assert_eq!(watch.next_ready(), None);
        assert_eq!(watch.next_ready(), Some(expected));
        assert_eq!(watch.next_ready(), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
