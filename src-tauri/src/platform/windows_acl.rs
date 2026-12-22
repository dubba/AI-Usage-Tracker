//! Owner-only access for files and folders on Windows, set through the Win32 security API.
//!
//! The new access list holds one entry, full control for the user this process runs as (inherited
//! by what is created in a folder), and is protected, so nothing is inherited from the folder
//! above. Any other entry is dropped, `SYSTEM` and administrators included.
//!
//! The user is named by the SID in this process's own token, not by the `USERNAME` environment
//! variable, which is unreliable on domain accounts and can be changed by whatever starts the
//! process. No other program is started: earlier versions ran `whoami` and `icacls` here, about
//! ten times per launch.

use std::{ffi::OsStr, os::windows::ffi::OsStrExt, path::Path, ptr, sync::OnceLock};
use windows_sys::Win32::{
    Foundation::{CloseHandle, LocalFree, ERROR_SUCCESS, HANDLE},
    Security::{
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            SetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
        },
        GetSecurityDescriptorDacl, GetTokenInformation, TokenUser, ACL, DACL_SECURITY_INFORMATION,
        PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, TOKEN_QUERY, TOKEN_USER,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

/// Gives the current user full control of `path` and everyone else nothing.
pub(super) fn restrict_to_current_user(path: &Path) -> Result<(), String> {
    let sid = current_user_sid()?;
    let descriptor = Descriptor::parse(&owner_only_sddl(sid, path.is_dir()))?;
    let dacl = descriptor.dacl()?;
    let name = wide(path.as_os_str());
    // SAFETY: `name` is null-terminated, and `dacl` points into `descriptor`, which outlives the
    // call. Owner, group and SACL are not named in the flags, so their null pointers are unused.
    let status = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            dacl,
            ptr::null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(format!(
            "Unable to restrict permissions for {}: {}",
            path.display(),
            std::io::Error::from_raw_os_error(status as i32)
        ));
    }
    Ok(())
}

/// The access list as a security descriptor string: `P` protects it from inheritance, `FA` is full
/// control, `OICI` hands the entry on to files and folders created inside.
fn owner_only_sddl(sid: &str, is_dir: bool) -> String {
    let inheritance = if is_dir { "OICI" } else { "" };
    format!("D:P(A;{inheritance};FA;;;{sid})")
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// The current user's SID as a string, looked up once per process.
fn current_user_sid() -> Result<&'static str, String> {
    static SID: OnceLock<String> = OnceLock::new();
    if let Some(sid) = SID.get() {
        return Ok(sid);
    }
    let sid = read_current_user_sid().map_err(|error| {
        format!("Unable to determine the current user for file permissions: {error}")
    })?;
    Ok(SID.get_or_init(|| sid))
}

fn read_current_user_sid() -> std::io::Result<String> {
    let token = Token::of_this_process()?;
    let mut size = 0u32;
    // SAFETY: a null buffer of size 0 only asks how many bytes are needed, so this fails and sets
    // `size`.
    unsafe { GetTokenInformation(token.0, TokenUser, ptr::null_mut(), 0, &mut size) };
    if (size as usize) < size_of::<TOKEN_USER>() {
        return Err(std::io::Error::last_os_error());
    }
    // `u64` elements keep the buffer aligned for `TOKEN_USER`, whose SID follows it.
    let mut buffer = vec![0u64; (size as usize).div_ceil(size_of::<u64>())];
    // SAFETY: the buffer is writable and at least `size` bytes long.
    let read = unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size,
            &mut size,
        )
    };
    if read == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mut text: *mut u16 = ptr::null_mut();
    // SAFETY: the call above filled in a `TOKEN_USER` whose SID points into `buffer`.
    let converted = unsafe {
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        ConvertSidToStringSidW(user.User.Sid, &mut text)
    };
    if converted == 0 || text.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `text` is a null-terminated string this process owns; it is copied, then freed once.
    unsafe {
        let length = (0..).take_while(|&index| *text.add(index) != 0).count();
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        LocalFree(text.cast());
        Ok(sid)
    }
}

/// This process's access token, closed when dropped.
struct Token(HANDLE);

impl Token {
    fn of_this_process() -> std::io::Result<Self> {
        let mut token: HANDLE = ptr::null_mut();
        // SAFETY: `GetCurrentProcess` returns a pseudo handle that needs no closing, and `token`
        // is a valid place for the new handle.
        let opened = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
        if opened == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Self(token))
    }
}

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by `of_this_process` and is closed only here.
        unsafe { CloseHandle(self.0) };
    }
}

/// A security descriptor Windows allocated, freed when dropped.
struct Descriptor(PSECURITY_DESCRIPTOR);

impl Descriptor {
    fn parse(sddl: &str) -> Result<Self, String> {
        let text = wide(OsStr::new(sddl));
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: `text` is null-terminated, and the size is not asked for (null is allowed).
        let parsed = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                ptr::null_mut(),
            )
        };
        if parsed == 0 || descriptor.is_null() {
            return Err(format!(
                "Unable to prepare owner-only permissions: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(Self(descriptor))
    }

    /// The access list inside the descriptor. Never null: a missing list would let everyone in.
    fn dacl(&self) -> Result<*const ACL, String> {
        let (mut present, mut defaulted) = (0, 0);
        let mut dacl: *mut ACL = ptr::null_mut();
        // SAFETY: the descriptor is valid until `self` is dropped, and the rest are places for
        // the results.
        let read =
            unsafe { GetSecurityDescriptorDacl(self.0, &mut present, &mut dacl, &mut defaulted) };
        if read == 0 || present == 0 || dacl.is_null() {
            return Err("Unable to prepare owner-only permissions.".into());
        }
        Ok(dacl)
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by `ConvertStringSecurityDescriptorToSecurityDescriptorW`, which says
        // to free it with `LocalFree`; freed only here.
        unsafe { LocalFree(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW,
    };

    /// The access list of `path` as Windows reports it.
    fn dacl_of(path: &Path) -> String {
        let name = wide(path.as_os_str());
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        let mut text: *mut u16 = ptr::null_mut();
        // SAFETY: valid null-terminated path and result places; both allocations are freed below.
        unsafe {
            let status = GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut descriptor,
            );
            assert_eq!(status, ERROR_SUCCESS);
            let descriptor = Descriptor(descriptor);
            let converted = ConvertSecurityDescriptorToStringSecurityDescriptorW(
                descriptor.0,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &mut text,
                ptr::null_mut(),
            );
            assert_ne!(converted, 0);
            let length = (0..).take_while(|&index| *text.add(index) != 0).count();
            let dacl = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
            LocalFree(text.cast());
            dacl
        }
    }

    fn entries(dacl: &str) -> usize {
        dacl.matches('(').count()
    }

    #[test]
    fn the_sid_is_the_one_whoami_reports() {
        let sid = current_user_sid().unwrap();
        assert!(sid.starts_with("S-1-"), "{sid}");
        let whoami = std::process::Command::new("whoami")
            .args(["/user", "/fo", "csv", "/nh"])
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&whoami.stdout).contains(sid));
    }

    #[test]
    fn a_file_and_a_folder_end_up_with_the_current_user_only() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("données secret.json");
        std::fs::write(&file, b"x").unwrap();
        // Someone else's entry, as a file copied from elsewhere may have, must not survive.
        let granted = std::process::Command::new("icacls")
            .arg(&file)
            .args(["/grant", "*S-1-1-0:R"])
            .status()
            .unwrap();
        assert!(granted.success());
        assert!(dacl_of(&file).contains(";WD)"), "{}", dacl_of(&file));

        restrict_to_current_user(&file).unwrap();
        let dacl = dacl_of(&file);
        assert!(dacl.starts_with("D:P"), "not inherited from: {dacl}");
        assert_eq!(entries(&dacl), 1, "{dacl}");
        assert!(!dacl.contains(";WD)"), "{dacl}");
        assert_eq!(std::fs::read(&file).unwrap(), b"x", "still readable");

        let folder = root.path().join("folder");
        std::fs::create_dir(&folder).unwrap();
        restrict_to_current_user(&folder).unwrap();
        let dacl = dacl_of(&folder);
        assert!(dacl.starts_with("D:P"), "{dacl}");
        assert_eq!(entries(&dacl), 1, "{dacl}");
        assert!(dacl.contains("OICI"), "{dacl}");
        // What is created inside gets the same single entry.
        let inside = folder.join("inside.json");
        std::fs::write(&inside, b"x").unwrap();
        assert_eq!(entries(&dacl_of(&inside)), 1);
    }

    #[test]
    fn a_missing_path_or_a_bad_sid_fails() {
        let root = tempfile::tempdir().unwrap();
        assert!(restrict_to_current_user(&root.path().join("missing")).is_err());
        assert!(Descriptor::parse(&owner_only_sddl("not-a-sid", false)).is_err());
    }
}
