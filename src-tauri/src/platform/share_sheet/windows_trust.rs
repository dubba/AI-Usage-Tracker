//! Authenticode signature verification for Windows binaries and DLLs invoked by Quick Share
//! handoff (`windows.rs` and `windows_handoff.rs`).
//!
//! Confirms both that Windows trusts the file's Authenticode signature chain (`WinVerifyTrust`)
//! AND that the signing certificate's subject matches the expected vendor (`Google LLC` or
//! `Samsung Electronics Co., Ltd.`).

use super::quick_share::{
    is_google_publisher, is_samsung_package, matches_vendor_publisher, QuickShareVendor,
};
use std::{ffi::c_void, path::Path, ptr};
use windows::{
    core::{HSTRING, PCWSTR},
    ApplicationModel::{Package, PackageSignatureKind},
    Win32::{
        Foundation::HWND,
        Security::{
            Cryptography::{
                CertCloseStore, CertFindCertificateInStore, CertFreeCertificateContext,
                CertNameToStrW, CryptMsgClose, CryptMsgGetParam, CryptQueryObject, CERT_CONTEXT,
                CERT_FIND_SUBJECT_CERT, CERT_INFO, CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED,
                CERT_QUERY_FORMAT_FLAG_BINARY, CERT_QUERY_OBJECT_FILE, CERT_X500_NAME_STR,
                CMSG_SIGNER_INFO, CMSG_SIGNER_INFO_PARAM, HCERTSTORE, PKCS_7_ASN_ENCODING,
                X509_ASN_ENCODING,
            },
            WinTrust::{
                WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0,
                WINTRUST_FILE_INFO, WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE, WTD_REVOKE_NONE,
                WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
            },
        },
    },
};

/// Whether an installed `package` is `vendor`'s. Google signs its own package, with its name in
/// the certificate. Samsung's comes from the Microsoft Store, which signs it for a subject that is
/// only a number (`CN=14C847C8-…`), so the Store's signature and Samsung's package name decide.
pub(super) fn verify_package(package: &Package, vendor: QuickShareVendor) -> bool {
    let verify = || -> windows::core::Result<bool> {
        let signature = package.SignatureKind()?;
        let id = package.Id()?;
        Ok(match vendor {
            QuickShareVendor::Google => {
                signature != PackageSignatureKind::None
                    && is_google_publisher(&id.Publisher()?.to_string())
            }
            QuickShareVendor::Samsung => {
                signature == PackageSignatureKind::Store
                    && is_samsung_package(&id.FamilyName()?.to_string())
            }
        })
    };
    verify().unwrap_or(false)
}

/// Returns `true` iff `path` has a valid Authenticode signature trusted by Windows AND its signer
/// certificate subject matches `vendor`.
pub(super) fn verify_authenticode_signer(path: &Path, vendor: QuickShareVendor) -> bool {
    if !path.is_absolute() || !path.is_file() {
        return false;
    }
    let wide_path = HSTRING::from(path.as_os_str());
    if !verify_win_trust(&wide_path) {
        return false;
    }
    let Some(subject) = signer_subject_x500(&wide_path) else {
        return false;
    };
    matches_vendor_publisher(vendor, &subject)
}

/// Runs `WinVerifyTrust` with `WINTRUST_ACTION_GENERIC_VERIFY_V2`, no UI, and cache-only CRL/OCSP
/// checks so handoff never stalls on offline networks.
fn verify_win_trust(wide_path: &HSTRING) -> bool {
    let mut file_info = WINTRUST_FILE_INFO {
        cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(wide_path.as_ptr()),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 {
            pFile: &mut file_info,
        },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: `file_info` and `data` live across both WinVerifyTrust calls; state is always closed.
    let status = unsafe {
        WinVerifyTrust(
            HWND(ptr::null_mut()),
            &mut action,
            (&mut data as *mut WINTRUST_DATA).cast::<c_void>(),
        )
    };
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    unsafe {
        let _ = WinVerifyTrust(
            HWND(ptr::null_mut()),
            &mut action,
            (&mut data as *mut WINTRUST_DATA).cast::<c_void>(),
        );
    }
    status == 0
}

/// Extracts the X.500 subject string (e.g. `CN=Google LLC, O=Google LLC, ...`) from the file's
/// embedded Authenticode PKCS#7 signer certificate.
fn signer_subject_x500(wide_path: &HSTRING) -> Option<String> {
    let mut store = HCERTSTORE::default();
    let mut msg: *mut c_void = ptr::null_mut();
    // SAFETY: standard CryptoAPI query on a valid null-terminated wide file path.
    let queried = unsafe {
        CryptQueryObject(
            CERT_QUERY_OBJECT_FILE,
            wide_path.as_ptr().cast::<c_void>(),
            CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED,
            CERT_QUERY_FORMAT_FLAG_BINARY,
            0,
            None,
            None,
            None,
            Some(&mut store),
            Some(&mut msg),
            None,
        )
    };
    if queried.is_err() || store.is_invalid() || msg.is_null() {
        cleanup_crypto(store, msg, ptr::null());
        return None;
    }

    let mut signer_len = 0u32;
    // SAFETY: size query for CMSG_SIGNER_INFO on valid `msg`.
    let got_size =
        unsafe { CryptMsgGetParam(msg, CMSG_SIGNER_INFO_PARAM, 0, None, &mut signer_len) };
    if got_size.is_err() || signer_len < std::mem::size_of::<CMSG_SIGNER_INFO>() as u32 {
        cleanup_crypto(store, msg, ptr::null());
        return None;
    }

    let mut signer_buf = vec![0u8; signer_len as usize];
    // SAFETY: `signer_buf` has at least `signer_len` bytes.
    let got_signer = unsafe {
        CryptMsgGetParam(
            msg,
            CMSG_SIGNER_INFO_PARAM,
            0,
            Some(signer_buf.as_mut_ptr().cast::<c_void>()),
            &mut signer_len,
        )
    };
    if got_signer.is_err() {
        cleanup_crypto(store, msg, ptr::null());
        return None;
    }

    // SAFETY: `signer_buf` holds a valid `CMSG_SIGNER_INFO` written by `CryptMsgGetParam`.
    let signer_info = unsafe { &*(signer_buf.as_ptr().cast::<CMSG_SIGNER_INFO>()) };
    let mut cert_info = CERT_INFO {
        Issuer: signer_info.Issuer,
        SerialNumber: signer_info.SerialNumber,
        ..Default::default()
    };
    let encoding = X509_ASN_ENCODING | PKCS_7_ASN_ENCODING;
    // SAFETY: finds the signer certificate in the embedded PKCS#7 store.
    let cert_ctx = unsafe {
        CertFindCertificateInStore(
            store,
            encoding,
            0,
            CERT_FIND_SUBJECT_CERT,
            Some((&mut cert_info as *mut CERT_INFO).cast::<c_void>()),
            None,
        )
    };
    if cert_ctx.is_null() {
        cleanup_crypto(store, msg, ptr::null());
        return None;
    }

    // SAFETY: `cert_ctx` is a valid non-null `CERT_CONTEXT` returned by CertFindCertificateInStore.
    let subject = unsafe {
        let cert_info_ref = (*cert_ctx).pCertInfo;
        if cert_info_ref.is_null() {
            None
        } else {
            let needed = CertNameToStrW(
                X509_ASN_ENCODING,
                &(*cert_info_ref).Subject,
                CERT_X500_NAME_STR,
                None,
            );
            if needed <= 1 {
                None
            } else {
                let mut buf = vec![0u16; needed as usize];
                let written = CertNameToStrW(
                    X509_ASN_ENCODING,
                    &(*cert_info_ref).Subject,
                    CERT_X500_NAME_STR,
                    Some(&mut buf),
                );
                if written <= 1 {
                    None
                } else {
                    Some(String::from_utf16_lossy(&buf[..(written as usize - 1)]))
                }
            }
        }
    };
    cleanup_crypto(store, msg, cert_ctx);
    subject
}

fn cleanup_crypto(store: HCERTSTORE, msg: *mut c_void, cert_ctx: *const CERT_CONTEXT) {
    // SAFETY: each handle is checked before release.
    unsafe {
        if !cert_ctx.is_null() {
            let _ = CertFreeCertificateContext(Some(cert_ctx));
        }
        if !msg.is_null() {
            let _ = CryptMsgClose(Some(msg));
        }
        if !store.is_invalid() {
            let _ = CertCloseStore(Some(store), 0);
        }
    }
}
