//! Takes a copied secret (the local API token) back off the clipboard after a minute (N-15).
//!
//! The page copies the text itself; Rust only notes the clipboard's change number right after
//! and clears it later if that number is still current. Anything the user copied in between
//! changes the number, so it is never wiped. The clipboard's contents are never read.
//! macOS and Windows have such a number; elsewhere nothing is cleared.

use std::time::Duration;

/// How long a copied secret may stay on the clipboard.
pub(crate) const SECRET_LIFETIME: Duration = Duration::from_secs(60);

/// A number that changes every time anything is copied, or `None` where the OS has none.
pub(crate) fn change_count() -> Option<i64> {
    #[cfg(target_os = "macos")]
    {
        let pasteboard = objc2_app_kit::NSPasteboard::generalPasteboard();
        Some(pasteboard.changeCount() as i64)
    }
    #[cfg(windows)]
    {
        // 0 means the window station has no clipboard access: nothing to compare against.
        let number =
            unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() };
        (number != 0).then_some(i64::from(number))
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        None
    }
}

/// Empties the clipboard if nothing was copied since `count` was taken. Returns whether it did.
pub(crate) fn clear_if_unchanged(count: i64) -> bool {
    #[cfg(target_os = "macos")]
    {
        let pasteboard = objc2_app_kit::NSPasteboard::generalPasteboard();
        if !still_current(Some(pasteboard.changeCount() as i64), count) {
            return false;
        }
        pasteboard.clearContents();
        true
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard,
        };
        // Another program may hold the clipboard open for a moment; try a few times.
        for _ in 0..10 {
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                // Checked again while the clipboard is open, so nothing can be copied in between.
                let current = unsafe { GetClipboardSequenceNumber() };
                let cleared = still_current(Some(i64::from(current)), count)
                    && unsafe { EmptyClipboard() } != 0;
                unsafe { CloseClipboard() };
                return cleared;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = count;
        false
    }
}

/// Clears the clipboard after [`SECRET_LIFETIME`] unless something else was copied by then. Runs
/// on its own thread, so it still happens when the window that copied has closed.
pub(crate) fn forget_after_lifetime() {
    let Some(count) = change_count() else {
        return;
    };
    std::thread::spawn(move || {
        std::thread::sleep(SECRET_LIFETIME);
        if clear_if_unchanged(count) {
            crate::diagnostics::info("Cleared the copied local API token from the clipboard");
        }
    });
}

/// Whether the clipboard still holds what was copied when `copied` was taken.
#[cfg_attr(not(any(target_os = "macos", windows, test)), allow(dead_code))]
fn still_current(now: Option<i64>, copied: i64) -> bool {
    now == Some(copied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_copy_is_never_wiped() {
        assert!(still_current(Some(7), 7));
        // The user copied something else after the token: leave it.
        assert!(!still_current(Some(8), 7));
        // The number could not be read: leave the clipboard alone.
        assert!(!still_current(None, 7));
    }

    #[test]
    fn the_secret_is_cleared_after_a_minute_and_only_by_change_number() {
        assert_eq!(SECRET_LIFETIME, Duration::from_secs(60));
        let source = include_str!("clipboard.rs");
        let production = &source[..source.find("#[cfg(test)]\nmod tests").unwrap()];
        // The clipboard's contents are never read back.
        for reader in ["stringForType", "GetClipboardData", "readText"] {
            assert!(!production.contains(reader), "{reader}");
        }
        // Windows checks the number again while it holds the clipboard open.
        let open = production
            .find("OpenClipboard(std::ptr::null_mut())")
            .unwrap();
        let recheck = production[open..]
            .find("GetClipboardSequenceNumber()")
            .unwrap();
        let empty = production[open..].find("EmptyClipboard()").unwrap();
        assert!(recheck < empty);
    }
}
