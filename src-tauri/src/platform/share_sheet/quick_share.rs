//! Pure rules for Windows Quick Share handoff (`share_sheet/windows*.rs`), kept platform-free so
//! every rule and security invariant is tested on every OS.

use std::{
    ffi::OsString,
    path::{Component, Path, PathBuf},
};

/// Early-exit CLI flag used to invoke Quick Share's shell extension in a clean, credential-free
/// child process (`lib.rs::run` handles this before Tauri, `AppState`, or credentials initialize).
pub const HANDOFF_FLAG: &str = "--quick-share-handoff";

/// Helper exit code: Quick Share opened with the transfer file preloaded.
#[cfg_attr(not(windows), allow(dead_code))]
pub const EXIT_PRELOADED: i32 = 0;
/// Helper exit code: no verified Quick Share shell handler was found.
#[cfg_attr(not(windows), allow(dead_code))]
pub const EXIT_NOT_FOUND: i32 = 2;
/// Helper exit code: the requested path is not this app's outgoing transfer file.
#[cfg_attr(not(windows), allow(dead_code))]
pub const EXIT_INVALID_ARGS: i32 = 4;

/// The DLL implementing Google Quick Share for Windows' "Send with Quick Share" context menu.
const GOOGLE_CONTEXT_MENU_DLL: &str = "nearby_share_context_menu.dll";
/// Google Quick Share for Windows' main executable.
const GOOGLE_QUICK_SHARE_EXE: &str = "nearby_share.exe";
/// The class id of Google's "Send with Quick Share" handler, for when its package was never
/// registered with Windows (a common fault of its installer) and the registry does not name it.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) const GOOGLE_HANDLER_CLSID: &str = "AD54D7CA-052D-4730-B0F2-2BA34D3438DC";
/// Samsung Quick Share's package name in the Microsoft Store.
const SAMSUNG_PACKAGE_NAME: &str = "SAMSUNGELECTRONICSCoLtd.SamsungQuickShare";
/// Samsung's publisher id, which ends every one of its packages' names. Windows works it out from
/// the package's certificate subject, and only the Store signs for that subject.
const SAMSUNG_PUBLISHER_ID: &str = "wyx1vj98g3asy";

/// What the helper's exit code says, for Diagnostics. `None` is a helper stopped from outside.
/// Any other code is the Windows error the handler gave, or the crash that ended the helper.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn describe_exit(code: Option<i32>) -> String {
    match code {
        Some(EXIT_PRELOADED) => "opened with the file".into(),
        Some(EXIT_NOT_FOUND) => "no Quick Share handler found".into(),
        Some(EXIT_INVALID_ARGS) => "the transfer file was refused".into(),
        Some(code) => format!("Windows error {code:#010x}"),
        None => "stopped".into(),
    }
}

/// Parses `args` for `[program, "--quick-share-handoff", "<transfer-file-path>"]`.
/// Rejects extra arguments or empty paths so no unexpected flag combination enters the helper.
pub fn handoff_requested(mut args: impl Iterator<Item = OsString>) -> Option<PathBuf> {
    let _program = args.next();
    match (args.next(), args.next(), args.next()) {
        (Some(flag), Some(path), None) if flag == HANDOFF_FLAG && !path.is_empty() => {
            Some(PathBuf::from(path))
        }
        _ => None,
    }
}

/// Which Quick Share vendor a verified package or binary belongs to.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickShareVendor {
    Google,
    Samsung,
}

/// Whether `path` points to this app's outgoing transfer file inside `local_app_data`
/// (`<LOCALAPPDATA>\com.dubba.ai.usage.tracker\transfer-files\AI Usage Tracker accounts.aiutpair`),
/// with no traversal components (`..`). Both paths should already be canonicalized by the caller
/// on Windows (or normalized in unit tests).
pub fn is_allowed_transfer_file(path: &Path, local_app_data: &Path) -> bool {
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return false;
    }
    let expected = local_app_data
        .join(crate::uninstall::BUNDLE_ID)
        .join(crate::pairing::outgoing_file::DIR)
        .join(crate::pairing::outgoing_file::FILE_NAME);
    paths_equal_case_insensitive(path, &expected)
}

/// Strips Windows' `\\?\` extended-length path prefix before handing a path to Shell APIs
/// (`SHCreateItemFromParsingName`), which expect normal Win32 paths.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn strip_extended_prefix(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{share}");
    }
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
}

/// Case-insensitive path equality matching Windows NTFS semantics, normalizing `/` and `\` so
/// tests run identically on Unix hosts.
fn paths_equal_case_insensitive(left: &Path, right: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.to_string_lossy();
        let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
        s.replace('/', "\\").to_ascii_lowercase()
    };
    norm(left) == norm(right)
}

/// Whether a registered handler's DLL is Google Quick Share's context-menu DLL. This finds
/// candidates only: any program can register a DLL with this name, so publisher and Authenticode
/// verification decide.
pub(super) fn is_context_menu_dll(dll_path: &str) -> bool {
    file_name_eq(dll_path, GOOGLE_CONTEXT_MENU_DLL)
}

/// Whether a registered DLL path ends in `.dll` (used when inspecting verified Samsung Quick Share
/// packages, whose context-menu DLL name can vary across Store updates).
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn is_dll_path(dll_path: &str) -> bool {
    dll_path
        .trim()
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|name| name.len() > 4 && name[name.len() - 4..].eq_ignore_ascii_case(".dll"))
}

/// Whether `name` (a package's full or family name) is Samsung Quick Share's.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn is_samsung_package(name: &str) -> bool {
    let mut parts = name.trim().split('_');
    parts
        .next()
        .is_some_and(|part| part.eq_ignore_ascii_case(SAMSUNG_PACKAGE_NAME))
        && parts
            .next_back()
            .is_some_and(|part| part.eq_ignore_ascii_case(SAMSUNG_PUBLISHER_ID))
}

fn file_name_eq(path: &str, expected: &str) -> bool {
    path.trim()
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case(expected))
}

/// Whether a certificate/package subject has exactly one Organization (`O=`) matching `expected`.
fn has_single_organization(subject: &str, expected: &str) -> bool {
    let mut organizations = fields(subject).into_iter().filter_map(|field| {
        let (key, value) = field.split_once('=')?;
        key.trim()
            .eq_ignore_ascii_case("O")
            .then(|| value.trim().trim_matches('"').to_string())
    });
    organizations.next().as_deref() == Some(expected) && organizations.next().is_none()
}

/// Whether a package's or Authenticode certificate's subject is Google LLC.
pub(super) fn is_google_publisher(publisher: &str) -> bool {
    has_single_organization(publisher, "Google LLC")
}

/// Whether an Authenticode certificate's subject is Samsung Electronics Co., Ltd.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn is_samsung_publisher(publisher: &str) -> bool {
    has_single_organization(publisher, "Samsung Electronics Co., Ltd.")
        || has_single_organization(publisher, "SAMSUNG ELECTRONICS CO., LTD.")
}

/// Whether `publisher` matches `vendor`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn matches_vendor_publisher(vendor: QuickShareVendor, publisher: &str) -> bool {
    match vendor {
        QuickShareVendor::Google => is_google_publisher(publisher),
        QuickShareVendor::Samsung => is_samsung_publisher(publisher),
    }
}

/// Standard install directories where Google Quick Share for Windows places `nearby_share.exe` and
/// `nearby_share_context_menu.dll`. Callers still verify Authenticode signatures before use.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn google_install_dirs(
    program_files: Option<&Path>,
    program_files_x86: Option<&Path>,
    local_app_data: Option<&Path>,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for root in [program_files, program_files_x86, local_app_data]
        .into_iter()
        .flatten()
    {
        dirs.push(root.join("Google").join("NearbyShare"));
        dirs.push(root.join("Google").join("Quick Share"));
    }
    dirs
}

/// Candidate paths for Google Quick Share's main executable (`nearby_share.exe`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn google_exe_candidates(
    program_files: Option<&Path>,
    program_files_x86: Option<&Path>,
    local_app_data: Option<&Path>,
) -> Vec<PathBuf> {
    google_install_dirs(program_files, program_files_x86, local_app_data)
        .into_iter()
        .map(|dir| dir.join(GOOGLE_QUICK_SHARE_EXE))
        .collect()
}

/// Candidate paths for Google Quick Share's context-menu DLL (`nearby_share_context_menu.dll`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn google_dll_candidates(
    program_files: Option<&Path>,
    program_files_x86: Option<&Path>,
    local_app_data: Option<&Path>,
) -> Vec<PathBuf> {
    google_install_dirs(program_files, program_files_x86, local_app_data)
        .into_iter()
        .map(|dir| dir.join(GOOGLE_CONTEXT_MENU_DLL))
        .collect()
}

/// The comma-separated fields of a certificate subject. A comma inside quotes is part of a value.
fn fields(subject: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut quoted = false;
    for ch in subject.chars() {
        match ch {
            '"' => quoted = !quoted,
            ',' if !quoted => {
                fields.push(String::new());
                continue;
            }
            _ => {}
        }
        fields.last_mut().expect("never empty").push(ch);
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_context_menu_dll_by_file_name() {
        for path in [
            "nearby_share_context_menu.dll",
            r"C:\Program Files\Google\NearbyShare\nearby_share_context_menu.dll",
            "C:/Program Files/Google/NearbyShare/NEARBY_SHARE_CONTEXT_MENU.DLL",
        ] {
            assert!(is_context_menu_dll(path), "{path}");
        }
        for path in [
            "",
            "other_context_menu.dll",
            "not_nearby_share_context_menu.dll",
            r"nearby_share_context_menu.dll\evil.dll",
        ] {
            assert!(!is_context_menu_dll(path), "{path}");
        }
    }

    #[test]
    fn only_google_is_a_google_quick_share_publisher() {
        for publisher in [
            "CN=Google LLC, O=Google LLC, L=Mountain View, S=California, C=US",
            r#"CN="Google LLC",O="Google LLC",L=Mountain View,S=California,C=US"#,
            "CN=Google LLC, SERIALNUMBER=3582691, O=Google LLC, C=US",
        ] {
            assert!(is_google_publisher(publisher), "{publisher}");
        }
        for publisher in [
            "",
            "Google LLC",
            "CN=Google LLC",
            "CN=Google LLC, O=Evil Corp, C=US",
            "CN=Evil, O=Google LLC Impersonators, C=US",
            "CN=Evil, OU=Google LLC, O=Evil, C=US",
            r#"CN="Evil, O=Google LLC", O=Evil, C=US"#,
            r#"CN="Evil, O=Google LLC", C=US"#,
            "CN=Evil, O=Evil, O=Google LLC",
            "CN=Evil, O=Google LLC, O=Evil",
            "CN=Evil, O=google llc",
        ] {
            assert!(!is_google_publisher(publisher), "{publisher}");
        }
    }

    #[test]
    fn only_samsung_is_a_samsung_quick_share_publisher() {
        for publisher in [
            r#"CN=Samsung Electronics Co., Ltd., O="Samsung Electronics Co., Ltd.", L=Suwon-si, C=KR"#,
            r#"CN="SAMSUNG ELECTRONICS CO., LTD.", O="SAMSUNG ELECTRONICS CO., LTD.", C=KR"#,
        ] {
            assert!(is_samsung_publisher(publisher), "{publisher}");
        }
        for publisher in [
            "",
            "CN=Samsung Electronics Co., Ltd.",
            r#"CN=Evil, O="Samsung Electronics Co., Ltd. Fake", C=KR"#,
            r#"CN="Evil, O=Samsung Electronics Co., Ltd.", O=Evil, C=KR"#,
            r#"CN=Evil, O=Evil, O="Samsung Electronics Co., Ltd.""#,
        ] {
            assert!(!is_samsung_publisher(publisher), "{publisher}");
        }
    }

    #[test]
    fn parses_the_handoff_flag_strictly() {
        let os = |items: &[&str]| items.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(
            handoff_requested(os(&["app.exe", HANDOFF_FLAG, r"C:\file.aiutpair"]).into_iter()),
            Some(PathBuf::from(r"C:\file.aiutpair"))
        );
        for bad in [
            &["app.exe"][..],
            &["app.exe", HANDOFF_FLAG],
            &["app.exe", HANDOFF_FLAG, ""],
            &["app.exe", HANDOFF_FLAG, "a", "b"],
            &["app.exe", "--other", "a"],
        ] {
            assert_eq!(handoff_requested(os(bad).into_iter()), None, "{bad:?}");
        }
    }

    #[test]
    fn allows_only_this_apps_outgoing_transfer_file() {
        let local = Path::new(r"C:\Users\alice\AppData\Local");
        let good = Path::new(
            r"C:\Users\alice\AppData\Local\com.dubba.ai.usage.tracker\transfer-files\AI Usage Tracker accounts.aiutpair",
        );
        let extended = Path::new(
            r"\\?\C:\Users\alice\AppData\Local\com.dubba.ai.usage.tracker\transfer-files\ai usage tracker accounts.aiutpair",
        );
        assert!(is_allowed_transfer_file(good, local));
        assert!(is_allowed_transfer_file(extended, local));

        for bad in [
            r"C:\Users\alice\Downloads\AI Usage Tracker accounts.aiutpair",
            r"C:\Users\alice\AppData\Local\com.dubba.ai.usage.tracker\transfer-files\other.aiutpair",
            r"C:\Users\alice\AppData\Local\com.dubba.ai.usage.tracker\accounts.json",
            r"C:\Users\alice\AppData\Local\com.dubba.ai.usage.tracker\transfer-files\..\accounts.json",
            r"C:\Windows\System32\calc.exe",
        ] {
            assert!(!is_allowed_transfer_file(Path::new(bad), local), "{bad}");
        }
    }

    #[test]
    fn only_samsungs_own_package_is_samsung_quick_share() {
        for name in [
            "SAMSUNGELECTRONICSCoLtd.SamsungQuickShare_2.4.36.0_x64__wyx1vj98g3asy",
            "SAMSUNGELECTRONICSCoLtd.SamsungQuickShare_wyx1vj98g3asy",
        ] {
            assert!(is_samsung_package(name), "{name}");
        }
        for name in [
            "",
            "SAMSUNGELECTRONICSCoLtd.SamsungQuickShare",
            "SAMSUNGELECTRONICSCoLtd.SamsungQuickShare_2.4.36.0_x64__evilpublisher",
            "SAMSUNGELECTRONICSCoLtd.SamsungQuickShareFake_wyx1vj98g3asy",
            "Evil.SAMSUNGELECTRONICSCoLtd.SamsungQuickShare_wyx1vj98g3asy",
            "SAMSUNGELECTRONICSCoLtd.SamsungNotes_4.3.0.0_x64__wyx1vj98g3asy",
        ] {
            assert!(!is_samsung_package(name), "{name}");
        }
    }

    #[test]
    fn says_why_the_helper_did_not_open_quick_share() {
        assert_eq!(
            describe_exit(Some(EXIT_NOT_FOUND)),
            "no Quick Share handler found"
        );
        assert_eq!(
            describe_exit(Some(0x8004_0154_u32 as i32)),
            "Windows error 0x80040154"
        );
        assert_eq!(describe_exit(None), "stopped");
    }

    #[test]
    fn strips_extended_length_path_prefix() {
        assert_eq!(
            strip_extended_prefix(Path::new(r"\\?\C:\Users\alice\file.aiutpair")),
            r"C:\Users\alice\file.aiutpair"
        );
        assert_eq!(
            strip_extended_prefix(Path::new(r"C:\Users\alice\file.aiutpair")),
            r"C:\Users\alice\file.aiutpair"
        );
        assert_eq!(
            strip_extended_prefix(Path::new(r"\\?\UNC\server\home\file.aiutpair")),
            r"\\server\home\file.aiutpair"
        );
    }

    #[test]
    fn lists_standard_google_quick_share_locations() {
        let exes = google_exe_candidates(
            Some(Path::new(r"C:\Program Files")),
            Some(Path::new(r"C:\Program Files (x86)")),
            Some(Path::new(r"C:\Users\alice\AppData\Local")),
        );
        assert!(exes
            .iter()
            .any(|p| p.ends_with(r"Google\NearbyShare\nearby_share.exe")
                || p.ends_with("Google/NearbyShare/nearby_share.exe")));
        assert!(exes
            .iter()
            .any(|p| p.ends_with(r"Google\Quick Share\nearby_share.exe")
                || p.ends_with("Google/Quick Share/nearby_share.exe")));
    }

    /// A third-party shell handler must NEVER be loaded into the main app process (which holds
    /// decrypted sign-ins). The main process (`windows.rs`) may only launch the isolated helper
    /// subprocess (`windows_handoff.rs`), which runs at the top of `lib.rs::run()` before Tauri or
    /// credentials initialize, validates the transfer-file path, activates only a verified
    /// package's handler, and loads only a DLL whose own signature it checked.
    #[test]
    fn the_handler_is_verified_and_never_loaded_into_this_process() {
        let main_source = include_str!("windows.rs").replace("\r\n", "\n");
        for forbidden in [
            "INPROC",
            "LoadLibrary",
            "DllGetClassObject",
            "IExplorerCommand",
        ] {
            assert!(
                !main_source.contains(forbidden),
                "windows.rs (main process) must not contain {forbidden}"
            );
        }
        assert!(main_source.contains("HANDOFF_FLAG"));
        assert!(main_source.contains("verify_authenticode_signer"));

        let handoff_source = include_str!("windows_handoff.rs").replace("\r\n", "\n");
        assert!(handoff_source.contains("is_allowed_transfer_file("));
        assert!(handoff_source.contains("verify_package("));
        // Only by path: `CLSCTX_INPROC_SERVER` would let the registry pick another DLL than the
        // one whose signature was checked.
        assert!(!handoff_source.contains("CLSCTX_INPROC_SERVER"));
        assert!(
            handoff_source.find("!verify_authenticode_signer(").unwrap()
                < handoff_source.find("LoadLibraryExW(").unwrap(),
            "a DLL's signature must be checked before it is loaded"
        );
        let trust_source = include_str!("windows_trust.rs").replace("\r\n", "\n");
        assert!(trust_source.contains("PackageSignatureKind::None"));
        assert!(trust_source.contains("PackageSignatureKind::Store"));
        // The helper must validate the transfer path before touching COM or any registry key.
        assert!(
            handoff_source.find("validate_transfer_file(").unwrap()
                < handoff_source.find("CoInitializeEx(").unwrap(),
            "transfer file path must be validated before COM initialization"
        );

        let lib_source = include_str!("../../lib.rs").replace("\r\n", "\n");
        let handoff_pos = lib_source
            .find("handoff_requested(")
            .expect("lib.rs must check handoff_requested at startup");
        let backend_pos = lib_source
            .find("initialize_backend(")
            .expect("lib.rs must initialize backend later");
        assert!(
            handoff_pos < backend_pos,
            "Quick Share helper must exit before initialize_backend runs"
        );
    }
}
