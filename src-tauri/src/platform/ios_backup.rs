//! Keeps the app's data out of iCloud and computer backups on iPhone and iPad (N-09).
//!
//! The saved sign-ins are already kept out: their Keychain items are `ThisDeviceOnly`
//! (`store/credentials/keychain_access.rs`). Everything else in the app's Library was backed up:
//! the account list (emails, plans, usage), logs, usage history, the Downloads bookmark, and the
//! web view's cookies and site data from provider sign-ins. Each launch marks those folders with
//! `NSURLIsExcludedFromBackupKey`, which also covers everything inside them.
//!
//! A restored backup therefore brings the app back empty, as a new install. It could not have
//! brought working accounts back anyway, since the sign-ins never leave the device.

use std::path::{Path, PathBuf};

/// The folders kept out of backups, relative to the app container's `Library` folder, besides the
/// app data folder itself: the web view's site data, and its and `NSURLSession`'s cookies.
const WEB_FOLDERS: &[&str] = &["WebKit", "Cookies", "HTTPStorages"];

/// The folders to exclude: the app data folder, and the web view folders in the same `Library`.
/// Without a `Library` above the data folder (an unexpected layout) only the data folder is listed.
fn folders_to_exclude(data_dir: &Path) -> Vec<PathBuf> {
    let mut folders = vec![data_dir.to_path_buf()];
    if let Some(library) = data_dir
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "Library"))
    {
        folders.extend(WEB_FOLDERS.iter().map(|name| library.join(name)));
    }
    folders
}

/// Marks the app's folders as excluded from backups, creating them first if needed (the attribute
/// needs an existing folder, and the web view creates its own only once a page stores something).
/// Failures are logged and skipped: the app works the same either way.
#[cfg(target_os = "ios")]
pub(crate) fn exclude_app_data_from_backup(data_dir: &Path) {
    use objc2_foundation::{NSNumber, NSString, NSURLIsExcludedFromBackupKey, NSURL};

    let mut failed = 0;
    for folder in folders_to_exclude(data_dir) {
        if std::fs::create_dir_all(&folder).is_err() {
            failed += 1;
            continue;
        }
        let Some(path) = folder.to_str() else {
            failed += 1;
            continue;
        };
        let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(path), true);
        let yes = NSNumber::new_bool(true);
        // SAFETY: NSURLIsExcludedFromBackupKey takes an NSNumber holding a boolean.
        let result =
            unsafe { url.setResourceValue_forKey_error(Some(&yes), NSURLIsExcludedFromBackupKey) };
        if result.is_err() {
            failed += 1;
        }
    }
    if failed > 0 {
        crate::diagnostics::warn(&format!(
            "Couldn't keep {failed} app folder(s) out of device backups"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_folder_and_the_web_view_folders_are_excluded() {
        let data = Path::new(
            "/var/mobile/Containers/Data/Application/ABC/Library/Application Support/com.dubba.ai.usage.tracker",
        );
        let library = Path::new("/var/mobile/Containers/Data/Application/ABC/Library");
        assert_eq!(
            folders_to_exclude(data),
            vec![
                data.to_path_buf(),
                library.join("WebKit"),
                library.join("Cookies"),
                library.join("HTTPStorages"),
            ]
        );
    }

    #[test]
    fn an_unexpected_layout_still_excludes_the_data_folder_and_nothing_outside_the_container() {
        let data = Path::new("/tmp/somewhere/com.dubba.ai.usage.tracker");
        assert_eq!(folders_to_exclude(data), vec![data.to_path_buf()]);
    }

    #[test]
    fn every_launch_marks_the_folders_before_the_saved_data_is_read() {
        let backend = include_str!("../backend.rs");
        let mark = backend
            .find("exclude_app_data_from_backup(&data_dir)")
            .expect("build_state marks the folders on iOS");
        assert!(mark < backend.find("AppState::new(data_dir.clone())").unwrap());
        let source = include_str!("ios_backup.rs");
        assert!(source.contains("NSURLIsExcludedFromBackupKey)"));
        assert!(source.contains("NSNumber::new_bool(true)"));
    }
}
