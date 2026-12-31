//! The helper process that opens Quick Share with the transfer file already in it
//! (`--quick-share-handoff <path>`), by the handler behind File Explorer's "Send with Quick Share".
//!
//! Runs at the very top of `lib.rs::run()` before Tauri, `AppState`, or any saved sign-ins are
//! loaded, so Google's or Samsung's code can run here without ever sharing memory with them.

use super::{
    quick_share::{
        google_dll_candidates, is_allowed_transfer_file, is_context_menu_dll, is_dll_path,
        is_samsung_package, strip_extended_prefix, QuickShareVendor, EXIT_INVALID_ARGS,
        EXIT_NOT_FOUND, EXIT_PRELOADED, GOOGLE_HANDLER_CLSID,
    },
    windows_trust::{verify_authenticode_signer, verify_package},
};
use std::{
    ffi::c_void,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    ptr,
    time::{Duration, Instant},
};
use windows::{
    core::{Interface, GUID, HRESULT, HSTRING, PCSTR, PCWSTR},
    Management::Deployment::PackageManager,
    Win32::{
        Foundation::FreeLibrary,
        System::{
            Com::{
                CLSIDFromString, CoAllowSetForegroundWindow, CoCreateInstance, CoInitializeEx,
                CoUninitialize, IClassFactory, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
            },
            LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH},
        },
        UI::{
            Shell::{
                IExplorerCommand, IShellItem, IShellItemArray, SHCreateItemFromParsingName,
                SHCreateShellItemArrayFromShellItem,
            },
            WindowsAndMessaging::{
                DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
            },
        },
    },
};
use winreg::{
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
    RegKey,
};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

/// How long the handler is kept alive after it accepted the file, for work it goes on doing on its
/// own (starting Quick Share, passing it the path), which would end with this process.
const POST_INVOKE_PUMP: Duration = Duration::from_secs(1);

struct HandlerCandidate {
    vendor: QuickShareVendor,
    /// Found in a verified package, so Windows may start it by its class id. Otherwise only its
    /// DLL, once its signature is checked, is trusted.
    registered: bool,
    clsid: GUID,
    dll_path: PathBuf,
}

/// Entry point for `--quick-share-handoff <path>`. Returns one of `quick_share::EXIT_*`, or the
/// Windows error (always negative) that stopped a handler that was found.
pub fn run(raw_path: &Path) -> i32 {
    let Some(clean_path) = validate_transfer_file(raw_path) else {
        return EXIT_INVALID_ARGS;
    };

    // SAFETY: STA initialization for shell COM calls on this dedicated helper process's main thread.
    let com_hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if com_hr.is_err() {
        return com_hr.0;
    }

    let code = run_with_com(&clean_path);
    // SAFETY: balanced with `CoInitializeEx` above.
    unsafe { CoUninitialize() };
    code
}

/// Validates that `raw_path` is a real regular file (not a symlink or reparse point) matching this
/// app's outgoing transfer file inside `%LOCALAPPDATA%`.
fn validate_transfer_file(raw_path: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(raw_path).ok()?;
    if meta.file_type().is_symlink()
        || !meta.is_file()
        || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    {
        return None;
    }
    let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    let canon_local = std::fs::canonicalize(&local_app_data).ok()?;
    let canon_file = std::fs::canonicalize(raw_path).ok()?;
    if !is_allowed_transfer_file(&canon_file, &canon_local) {
        return None;
    }
    Some(strip_extended_prefix(&canon_file))
}

fn run_with_com(file_path: &str) -> i32 {
    let candidates = find_handlers();
    let mut code = EXIT_NOT_FOUND;
    for candidate in candidates {
        match invoke_candidate(&candidate, file_path) {
            Ok(()) => return EXIT_PRELOADED,
            Err(error) => code = error.code().0,
        }
    }
    code
}

/// Finds Google's and Samsung's `IExplorerCommand` handlers in the PackagedCom registry keys, then
/// Google's DLL where its installer puts it, for a PC where its package was never registered.
fn find_handlers() -> Vec<HandlerCandidate> {
    let mut found = Vec::new();
    if let Ok(manager) = PackageManager::new() {
        for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            let Ok(packages) =
                RegKey::predef(hive).open_subkey("SOFTWARE\\Classes\\PackagedCom\\Package")
            else {
                continue;
            };
            for package in packages.enum_keys().flatten() {
                collect_packaged_candidates(&manager, &packages, &package, &mut found);
            }
        }
    }
    collect_unregistered_google_handler(&mut found);
    found
}

fn collect_packaged_candidates(
    manager: &PackageManager,
    packages: &RegKey,
    package_full_name: &str,
    out: &mut Vec<HandlerCandidate>,
) {
    let Ok(classes) = packages.open_subkey(format!("{package_full_name}\\Class")) else {
        return;
    };
    let samsung_pkg = is_samsung_package(package_full_name);

    let matching: Vec<(String, String, QuickShareVendor)> = classes
        .enum_keys()
        .flatten()
        .filter_map(|clsid| {
            let dll: String = classes
                .open_subkey(&clsid)
                .ok()?
                .get_value("DllPath")
                .ok()?;
            if is_context_menu_dll(&dll) {
                Some((clsid, dll, QuickShareVendor::Google))
            } else if samsung_pkg && is_dll_path(&dll) {
                Some((clsid, dll, QuickShareVendor::Samsung))
            } else {
                None
            }
        })
        .collect();
    if matching.is_empty() {
        return;
    }

    let vendor = matching[0].2;
    let Some(install_dir) = verified_package_location(manager, package_full_name, vendor) else {
        return;
    };

    for (clsid_str, dll_raw, entry_vendor) in matching {
        if entry_vendor != vendor {
            continue;
        }
        let Some(clsid) = parse_guid(&clsid_str) else {
            continue;
        };
        let dll_path = resolve_dll_path(&dll_raw, &install_dir);
        if out.iter().any(|existing| existing.clsid == clsid) {
            continue;
        }
        out.push(HandlerCandidate {
            vendor,
            registered: true,
            clsid,
            dll_path,
        });
    }
}

/// Google's handler by its known class id and the DLL its installer leaves on disk. Skipped when the
/// registry already named it.
fn collect_unregistered_google_handler(out: &mut Vec<HandlerCandidate>) {
    let (Some(dll_path), Some(clsid)) = (installed_google_dll(), parse_guid(GOOGLE_HANDLER_CLSID))
    else {
        return;
    };
    if out.iter().any(|existing| existing.clsid == clsid) {
        return;
    }
    out.push(HandlerCandidate {
        vendor: QuickShareVendor::Google,
        registered: false,
        clsid,
        dll_path,
    });
}

/// Google's context-menu DLL in one of its standard install folders. Its signature is not checked
/// here.
fn installed_google_dll() -> Option<PathBuf> {
    let folder = |name: &str| std::env::var_os(name).map(PathBuf::from);
    google_dll_candidates(
        folder("ProgramFiles").as_deref(),
        folder("ProgramFiles(x86)").as_deref(),
        folder("LOCALAPPDATA").as_deref(),
    )
    .into_iter()
    .find(|dll| dll.is_file())
}

/// The install directory of the package `full_name`, if Windows itself has it installed for this
/// user and it is `vendor`'s. The registry keys prove none of that: any program running as this
/// user can write them.
fn verified_package_location(
    manager: &PackageManager,
    full_name: &str,
    vendor: QuickShareVendor,
) -> Option<PathBuf> {
    let package = manager
        .FindPackageByUserSecurityIdPackageFullName(&HSTRING::new(), &HSTRING::from(full_name))
        .ok()?;
    if !verify_package(&package, vendor) {
        return None;
    }
    let location = package
        .EffectivePath()
        .or_else(|_| package.InstalledPath())
        .ok()
        .map(|p| PathBuf::from(p.to_string()))
        .unwrap_or_default();
    Some(location)
}

fn resolve_dll_path(dll_raw: &str, install_dir: &Path) -> PathBuf {
    let trimmed = dll_raw.trim().trim_matches('"');
    let direct = PathBuf::from(trimmed);
    if direct.is_absolute() && direct.is_file() {
        return direct;
    }
    if !install_dir.as_os_str().is_empty() {
        let joined = install_dir.join(trimmed);
        if joined.is_file() {
            return joined;
        }
    }
    // Sparse MSIX packages sometimes store relative DLL paths while the actual DLL sits in
    // Google's standard Program Files install directory.
    if is_context_menu_dll(trimmed) {
        if let Some(installed) = installed_google_dll() {
            return installed;
        }
    }
    direct
}

fn parse_guid(raw: &str) -> Option<GUID> {
    let braced = format!("{{{}}}", raw.trim().trim_matches(['{', '}']));
    // SAFETY: plain GUID string parse.
    unsafe { CLSIDFromString(&HSTRING::from(braced)) }.ok()
}

/// Starts `candidate`'s `IExplorerCommand` and hands it `file_path`: in a process of its own, as
/// File Explorer runs it, or, where Windows can't start it that way, from its DLL, loaded here
/// once its signature is checked.
fn invoke_candidate(candidate: &HandlerCandidate, file_path: &str) -> windows::core::Result<()> {
    if candidate.registered {
        // SAFETY: standard COM activation on this STA thread.
        let started = unsafe {
            CoCreateInstance::<_, IExplorerCommand>(&candidate.clsid, None, CLSCTX_LOCAL_SERVER)
        };
        if let Ok(command) = started {
            return invoke_command(&command, file_path);
        }
    }
    if !verify_authenticode_signer(&candidate.dll_path, candidate.vendor) {
        return Err(windows::Win32::Foundation::TRUST_E_SUBJECT_NOT_TRUSTED.into());
    }
    // By path, not by class id, so the DLL that runs is the one just checked.
    invoke_via_dll_factory(&candidate.dll_path, &candidate.clsid, file_path)
}

fn invoke_command(command: &IExplorerCommand, file_path: &str) -> windows::core::Result<()> {
    // SAFETY: standard Shell COM calls on an STA thread with a validated path.
    unsafe {
        let _ = CoAllowSetForegroundWindow(command, None);
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(file_path), None)?;
        let items: IShellItemArray = SHCreateShellItemArrayFromShellItem(&item)?;
        command.Invoke(&items, None)?;
    }
    pump_messages(POST_INVOKE_PUMP);
    Ok(())
}

type DllGetClassObjectFn =
    unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;

fn invoke_via_dll_factory(
    dll_path: &Path,
    clsid: &GUID,
    file_path: &str,
) -> windows::core::Result<()> {
    let wide = HSTRING::from(dll_path.as_os_str());
    // SAFETY: `dll_path` passed `verify_authenticode_signer` before this call.
    let module =
        unsafe { LoadLibraryExW(PCWSTR(wide.as_ptr()), None, LOAD_WITH_ALTERED_SEARCH_PATH)? };
    let result = (|| -> windows::core::Result<()> {
        let proc =
            unsafe { GetProcAddress(module, PCSTR(c"DllGetClassObject".as_ptr().cast::<u8>())) }
                .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
        // SAFETY: standard COM DLL export signature (`DllGetClassObject`).
        let get_class_object: DllGetClassObjectFn = unsafe { std::mem::transmute(proc) };
        let mut raw_factory: *mut c_void = ptr::null_mut();
        let hr = unsafe { get_class_object(clsid, &IClassFactory::IID, &mut raw_factory) };
        hr.ok()?;
        if raw_factory.is_null() {
            return Err(windows::core::Error::from(
                windows::Win32::Foundation::E_POINTER,
            ));
        }
        // SAFETY: `DllGetClassObject` returned `S_OK` with an owning `IClassFactory` reference.
        let factory = unsafe { IClassFactory::from_raw(raw_factory) };
        let command: IExplorerCommand = unsafe { factory.CreateInstance(None)? };
        invoke_command(&command, file_path)
    })();
    // On success it stays loaded: this process is about to end, and its threads may still run.
    if result.is_err() {
        unsafe {
            let _ = FreeLibrary(module);
        }
    }
    result
}

fn pump_messages(duration: Duration) {
    let deadline = Instant::now() + duration;
    let mut msg = MSG::default();
    while Instant::now() < deadline {
        // SAFETY: drains pending STA window/COM messages on this thread.
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() } {
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}
