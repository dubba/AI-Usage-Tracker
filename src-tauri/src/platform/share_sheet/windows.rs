//! Windows file sharing for transfer files:
//! 1. If Google Quick Share for Windows is installed, and Windows confirms its package is signed by
//!    Google, invokes its registered `IExplorerCommand` handler on the file, in a process of its
//!    own — the same handoff
//!    Windows 11 File Explorer uses for "Send with Quick Share" — because Microsoft's built-in
//!    Nearby Sharing panel only sees other Windows PCs and cannot discover Android devices.
//! 2. Otherwise (or if Quick Share handoff fails), falls back to Windows' share panel
//!    (`DataTransferManager`), which lists Windows Nearby Sharing, Mail, and other UWP targets.
//!
//! Kept free of Tauri types so it can be type-checked for Windows on its own.

use super::quick_share::{is_context_menu_dll, is_google_publisher};
use std::cell::RefCell;
use windows::{
    core::{factory, AgileReference, Interface, Ref, Result, GUID, HSTRING},
    ApplicationModel::{
        DataTransfer::{
            DataRequestedEventArgs, DataTransferManager, TargetApplicationChosenEventArgs,
        },
        PackageSignatureKind,
    },
    Foundation::TypedEventHandler,
    Management::Deployment::PackageManager,
    Storage::{IStorageItem, StorageFile},
    Win32::{
        Foundation::HWND,
        System::Com::{
            CLSIDFromString, CoAllowSetForegroundWindow, CoCreateInstance, CLSCTX_LOCAL_SERVER,
        },
        UI::Shell::{
            IDataTransferManagerInterop, IExplorerCommand, IShellItem, IShellItemArray,
            SHCreateItemFromParsingName, SHCreateShellItemArrayFromShellItem,
        },
    },
};
use windows_collections::IIterable;
use winreg::{
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
    RegKey,
};

/// Quick Share's verified "Send with Quick Share" handler.
#[derive(Clone, Copy)]
pub struct QuickShare(GUID);

/// Whether Windows itself knows `full_name` as a package installed for this user, signed, and
/// published by Google. The registry keys the handler is found in prove none of that: any program
/// running as this user can write them.
fn verified_package(manager: &PackageManager, full_name: &str) -> bool {
    let verify = || -> Result<bool> {
        // An empty user id is the current user, which needs no administrator rights.
        let package = manager.FindPackageByUserSecurityIdPackageFullName(
            &HSTRING::new(),
            &HSTRING::from(full_name),
        )?;
        Ok(package.SignatureKind()? != PackageSignatureKind::None
            && is_google_publisher(&package.Id()?.Publisher()?.to_string()))
    };
    verify().unwrap_or(false)
}

/// Finds Google Quick Share for Windows' `IExplorerCommand` handler, in the PackagedCom registry
/// keys (`HKLM` and `HKCU`) its MSIX package registers it in. Only a handler of a package that is
/// verified to be Google's counts. Asks Windows about packages, so call it off the window's thread.
pub fn find_quick_share() -> Option<QuickShare> {
    let manager = PackageManager::new().ok()?;
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let Ok(packages) =
            RegKey::predef(hive).open_subkey("SOFTWARE\\Classes\\PackagedCom\\Package")
        else {
            continue;
        };
        for package in packages.enum_keys().flatten() {
            let Ok(classes) = packages.open_subkey(format!("{package}\\Class")) else {
                continue;
            };
            let Some(clsid) = classes.enum_keys().flatten().find(|clsid| {
                classes
                    .open_subkey(clsid)
                    .and_then(|class| class.get_value::<String, _>("DllPath"))
                    .is_ok_and(|dll| is_context_menu_dll(&dll))
            }) else {
                continue;
            };
            if !verified_package(&manager, &package) {
                continue;
            }
            let braced = format!("{{{}}}", clsid.trim_matches(['{', '}']));
            // SAFETY: a plain string conversion.
            if let Ok(clsid) = unsafe { CLSIDFromString(&HSTRING::from(braced)) } {
                return Some(QuickShare(clsid));
            }
        }
    }
    None
}

/// On the window's thread: hands `path` to Quick Share. Its handler runs in a process of its own,
/// as File Explorer runs it, so its code is never loaded next to this app's decrypted sign-ins.
pub fn send_with_quick_share(handler: QuickShare, path: &str) -> Result<()> {
    // SAFETY: standard COM and shell calls on the window's STA thread with valid strings.
    unsafe {
        let command: IExplorerCommand = CoCreateInstance(&handler.0, None, CLSCTX_LOCAL_SERVER)?;
        // Best effort: lets the other process bring its window to the front.
        let _ = CoAllowSetForegroundWindow(&command, None);
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let items: IShellItemArray = SHCreateShellItemArrayFromShellItem(&item)?;
        command.Invoke(&items, None)
    }
}

/// The title the panel shows above the apps.
const TITLE: &str = "AI Usage Tracker transfer";

/// Opens the file at `path` for sharing. Waits for Windows, so call it off the window's thread.
/// The agile reference carries the file to the window's thread.
pub fn open_file(path: &str) -> Result<AgileReference<StorageFile>> {
    AgileReference::new(&StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?)
}

thread_local! {
    /// The window's data-request and app-chosen handlers' tokens, removed before the next share
    /// adds its own (window thread only).
    static HANDLER: RefCell<Option<(DataTransferManager, i64, i64)>> = const { RefCell::new(None) };
}

/// On the window's thread: shows the share panel for `file` over the window `hwnd`. `on_chosen`
/// runs when an app is chosen in it (Nearby Sharing, Quick Share…); Windows reports nothing after.
pub fn show(
    hwnd: HWND,
    file: &AgileReference<StorageFile>,
    on_chosen: impl Fn() + Send + 'static,
) -> Result<()> {
    let interop = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    // SAFETY: `hwnd` is the app's top-level window, alive while this runs on its thread.
    let manager: DataTransferManager = unsafe { interop.GetForWindow(hwnd)? };
    // The handler must be thread-safe, which the agile reference is.
    let file = file.clone();
    let handler = TypedEventHandler::new(
        move |_: Ref<DataTransferManager>, args: Ref<DataRequestedEventArgs>| {
            if let Some(args) = args.as_ref() {
                let data = args.Request()?.Data()?;
                data.Properties()?.SetTitle(&HSTRING::from(TITLE))?;
                let item: IStorageItem = file.resolve()?.cast()?;
                let items: IIterable<IStorageItem> = vec![Some(item)].into();
                data.SetStorageItemsReadOnly(&items)?;
            }
            Ok(())
        },
    );
    let chosen = TypedEventHandler::new(
        move |_: Ref<DataTransferManager>, _: Ref<TargetApplicationChosenEventArgs>| {
            on_chosen();
            Ok(())
        },
    );
    HANDLER.with(|slot| -> Result<()> {
        if let Some((previous, requested, chose)) = slot.borrow_mut().take() {
            let _ = previous.RemoveDataRequested(requested);
            let _ = previous.RemoveTargetApplicationChosen(chose);
        }
        let requested = manager.DataRequested(&handler)?;
        let chose = manager.TargetApplicationChosen(&chosen)?;
        *slot.borrow_mut() = Some((manager.clone(), requested, chose));
        Ok(())
    })?;
    // SAFETY: as above; the handler that fills the panel is registered for this window.
    unsafe { interop.ShowShareUIForWindow(hwnd) }
}
