//! Who Google Quick Share for Windows must come from (`share_sheet/windows.rs`). Pure, so it is
//! tested on every platform.

/// The DLL implementing Google Quick Share for Windows' "Send with Quick Share" context menu.
const CONTEXT_MENU_DLL: &str = "nearby_share_context_menu.dll";

/// Whether a registered handler's DLL is called what Quick Share's is. This finds candidates only:
/// any program can register a DLL with this name, so [`is_google_publisher`] decides.
pub(super) fn is_context_menu_dll(dll_path: &str) -> bool {
    dll_path
        .trim()
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case(CONTEXT_MENU_DLL))
}

/// Whether a package's publisher, as Windows reports it for an installed package (the subject of
/// the certificate that signed it, such as `CN=Google LLC, O=Google LLC, L=Mountain View, …`), is
/// Google. Exactly one organization, and that one, so text inside another field does not count.
pub(super) fn is_google_publisher(publisher: &str) -> bool {
    let mut organizations = fields(publisher).into_iter().filter_map(|field| {
        let (key, value) = field.split_once('=')?;
        key.trim()
            .eq_ignore_ascii_case("O")
            .then(|| value.trim().trim_matches('"').to_string())
    });
    organizations.next().as_deref() == Some("Google LLC") && organizations.next().is_none()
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
    fn only_google_is_a_quick_share_publisher() {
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

    /// A handler loaded in this process would run beside the decrypted sign-ins, so it is only
    /// ever started in a process of its own, and only once its package is verified.
    #[test]
    fn the_handler_is_verified_and_never_loaded_into_this_process() {
        let source = include_str!("windows.rs").replace("\r\n", "\n");
        assert!(!source.contains("INPROC"), "no in-process activation");
        assert!(source.contains("CoCreateInstance(&handler.0, None, CLSCTX_LOCAL_SERVER)"));
        let start = source.find("fn verified_package(").expect("the check");
        let body = &source[start..];
        let body = &body[..body.find("\n}\n").unwrap()];
        assert!(body.contains("PackageSignatureKind::None"));
        assert!(body.contains("is_google_publisher("));
        let find = &source[source.find("pub fn find_quick_share(").unwrap()..];
        let find = &find[..find.find("\n}\n").unwrap()];
        assert!(
            find.find("verified_package(").unwrap() < find.find("CLSIDFromString(").unwrap(),
            "the package is verified before its handler is used"
        );
    }
}
