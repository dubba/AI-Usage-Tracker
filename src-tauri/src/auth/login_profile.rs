//! The private, throwaway browser profile each desktop sign-in window runs in (Grok, OpenCode
//! and the provider OAuth windows): created owner-only in the system temp dir, deleted once the
//! window is gone, and swept after startup and before each new login in case a crash left one
//! behind. A sweep never touches the profile of a sign-in that is still open.

use parking_lot::Mutex;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::Duration,
};

/// A sign-in attempt id is a UUID; anything else must not be joined into a path.
const MAX_ATTEMPT_ID_LEN: usize = 64;

/// How long to wait before each try at deleting a profile. The browser process of a WebView2
/// window ends a moment after the window, and Windows refuses to delete files it still has open.
const REMOVE_DELAYS: [Duration; 6] = [
    Duration::ZERO,
    Duration::from_millis(250),
    Duration::from_millis(500),
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];

/// The profiles created by this process and not deleted yet.
static IN_USE: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);

/// Creates `<temp dir>/<prefix><attempt_id>` readable by the current user only.
///
/// Fails closed: if the permissions cannot be restricted, the directory is removed rather than
/// left readable, since it will hold a signed-in browser session.
pub(crate) fn create_private_profile_dir(
    prefix: &str,
    attempt_id: &str,
) -> Result<PathBuf, String> {
    // Validate the attempt id so the joined path cannot escape the temp dir.
    if attempt_id.is_empty()
        || attempt_id.len() > MAX_ATTEMPT_ID_LEN
        || !attempt_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err("Invalid login attempt.".into());
    }
    let dir = std::env::temp_dir().join(format!("{prefix}{attempt_id}"));
    // Before the folder exists, so no sweep can see it as left over.
    IN_USE.lock().insert(dir.clone());
    let created = std::fs::create_dir_all(&dir)
        .map_err(|error| format!("Unable to prepare the private login profile: {error}"))
        .and_then(|()| crate::platform::fs_util::restrict_private_permissions(&dir));
    if let Err(error) = created {
        let _ = std::fs::remove_dir_all(&dir);
        IN_USE.lock().remove(&dir);
        return Err(error);
    }
    Ok(dir)
}

/// Deletes a profile whose window is gone, trying again for a few seconds while the browser still
/// has its files open. Returns at once; what is left after that goes with the next sweep.
pub(crate) fn remove_profile(dir: PathBuf) {
    std::thread::spawn(move || {
        if !remove_with_retries(&dir, &REMOVE_DELAYS, |dir| std::fs::remove_dir_all(dir)) {
            crate::diagnostics::warn(
                "A finished sign-in's temporary profile could not be deleted yet; it will be tried again.",
            );
        }
        IN_USE.lock().remove(&dir);
    });
}

/// Whether `dir` is gone after trying `remove` once per delay.
fn remove_with_retries(
    dir: &Path,
    delays: &[Duration],
    mut remove: impl FnMut(&Path) -> std::io::Result<()>,
) -> bool {
    delays.iter().any(|delay| {
        std::thread::sleep(*delay);
        match remove(dir) {
            Ok(()) => true,
            Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        }
    })
}

/// Best-effort removal of stale profiles: the directories in the system temp dir whose name
/// starts with `prefix`. Files and symlinks are never removed, and neither is anything whose
/// type cannot be read, or the profile of a sign-in this process still has open.
pub(crate) fn sweep_stale_profiles(prefix: &str) {
    sweep_stale_profiles_in(&std::env::temp_dir(), &[prefix]);
}

fn sweep_stale_profiles_in(dir: &Path, prefixes: &[&str]) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        // Guard against path traversal tricks in exotic temp-dir listings.
        if !prefixes.iter().any(|prefix| name.starts_with(prefix))
            || name.contains('/')
            || name.contains('\\')
            || name.contains("..")
        {
            continue;
        }
        let path = dir.join(name);
        if is_removable_profile(entry.file_type()) && !IN_USE.lock().contains(&path) {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

/// Only a directory (a profile), never a file or symlink. `DirEntry::file_type` does not follow
/// symlinks, and an entry whose type cannot be read is left alone.
fn is_removable_profile(file_type: std::io::Result<std::fs::FileType>) -> bool {
    file_type.is_ok_and(|kind| kind.is_dir())
}

/// Sweeps every kind of login profile, listing the temp dir once. Run once after startup.
pub(crate) fn sweep_all_stale_profiles() {
    sweep_stale_profiles_in(
        &std::env::temp_dir(),
        &[
            crate::auth::grok_login::GROK_PROFILE_PREFIX,
            crate::auth::opencode_login::OPENCODE_PROFILE_PREFIX,
            crate::auth::oauth::PROVIDER_LOGIN_PROFILE_PREFIX,
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A prefix no real profile uses, so tests never touch (or race with) real profiles.
    fn unique_prefix() -> String {
        format!("ai-usage-test-{}-", uuid::Uuid::new_v4())
    }

    #[test]
    fn create_rejects_unsafe_attempt_ids() {
        let prefix = unique_prefix();
        assert!(create_private_profile_dir(&prefix, "").is_err());
        assert!(create_private_profile_dir(&prefix, "../escape").is_err());
        assert!(create_private_profile_dir(&prefix, "a/b").is_err());
        assert!(create_private_profile_dir(&prefix, "a\\b").is_err());
        assert!(create_private_profile_dir(&prefix, &"a".repeat(MAX_ATTEMPT_ID_LEN + 1)).is_err());
        // Nothing was created for any of them.
        let leftovers = std::fs::read_dir(std::env::temp_dir())
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
            .count();
        assert_eq!(leftovers, 0);
    }

    #[test]
    fn create_makes_a_private_directory_with_the_prefix() {
        let prefix = unique_prefix();
        let dir = create_private_profile_dir(&prefix, "ok-attempt-123").unwrap();
        assert_eq!(
            dir,
            std::env::temp_dir().join(format!("{prefix}ok-attempt-123"))
        );
        assert!(dir.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        // Creating it again for the same attempt is fine.
        assert!(create_private_profile_dir(&prefix, "ok-attempt-123").is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_accepts_the_longest_attempt_id() {
        let prefix = unique_prefix();
        let dir = create_private_profile_dir(&prefix, &"a".repeat(MAX_ATTEMPT_ID_LEN)).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sweep_removes_only_matching_directories() {
        let root = std::env::temp_dir().join(unique_prefix());
        std::fs::create_dir_all(&root).unwrap();
        let prefix = "ai-usage-grok-";
        let stale = root.join(format!("{prefix}one"));
        std::fs::create_dir_all(stale.join("nested")).unwrap();
        std::fs::write(stale.join("nested").join("cookies"), b"x").unwrap();
        let other_prefix = root.join("ai-usage-opencode-two");
        std::fs::create_dir_all(&other_prefix).unwrap();
        let plain_file = root.join(format!("{prefix}file"));
        std::fs::write(&plain_file, b"x").unwrap();

        sweep_stale_profiles_in(&root, &[prefix]);

        assert!(!stale.exists(), "matching profile directory is removed");
        assert!(other_prefix.is_dir(), "other prefixes are left alone");
        assert!(plain_file.is_file(), "files are never removed");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn sweep_never_follows_or_removes_symlinks() {
        let root = std::env::temp_dir().join(unique_prefix());
        let outside = root.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("keep"), b"x").unwrap();
        let link = root.join("ai-usage-grok-link");
        std::os::unix::fs::symlink(&outside, &link).unwrap();

        sweep_stale_profiles_in(&root, &["ai-usage-grok-"]);

        assert!(outside.join("keep").is_file());
        assert!(link.symlink_metadata().is_ok(), "the symlink itself stays");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sweep_leaves_entries_whose_type_cannot_be_read() {
        let unreadable = Err(std::io::Error::other("no metadata"));
        assert!(!is_removable_profile(unreadable));
        let dir_type = std::fs::metadata(std::env::temp_dir()).unwrap().file_type();
        assert!(is_removable_profile(Ok(dir_type)));
    }

    /// The sweep after startup can run while the first sign-in window is already open.
    #[test]
    fn a_sweep_leaves_the_profile_of_an_open_sign_in() {
        let prefix = unique_prefix();
        let open = create_private_profile_dir(&prefix, "open").unwrap();
        let left_over = std::env::temp_dir().join(format!("{prefix}left-over"));
        std::fs::create_dir(&left_over).unwrap();

        sweep_stale_profiles(&prefix);
        assert!(open.is_dir());
        assert!(!left_over.exists());

        remove_profile(open.clone());
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while IN_USE.lock().contains(&open) && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!open.exists());
        assert!(!IN_USE.lock().contains(&open));
    }

    #[test]
    fn a_profile_whose_files_are_still_open_is_tried_again() {
        let dir = Path::new("profile");
        let delays = [Duration::ZERO; 3];
        let mut tries = 0;
        assert!(remove_with_retries(dir, &delays, |_| {
            tries += 1;
            if tries < 3 {
                Err(std::io::Error::other("in use"))
            } else {
                Ok(())
            }
        }));
        assert_eq!(tries, 3);
        // Already gone counts as deleted; still in use after the last try does not.
        assert!(remove_with_retries(dir, &delays, |_| {
            Err(std::io::ErrorKind::NotFound.into())
        }));
        assert!(!remove_with_retries(dir, &delays, |_| {
            Err(std::io::Error::other("in use"))
        }));
    }

    #[test]
    fn sweep_of_a_missing_directory_does_nothing() {
        sweep_stale_profiles_in(&std::env::temp_dir().join(unique_prefix()), &["x"]);
    }
}
