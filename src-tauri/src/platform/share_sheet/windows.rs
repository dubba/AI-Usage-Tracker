//! Windows file sharing for transfer files:
//! 1. If Google Quick Share for Windows is installed, invokes its registered `IExplorerCommand`
//!    shell extension (`nearby_share_context_menu.dll`) directly on the file — the same handoff
//!    Windows 11 File Explorer uses for "Send with Quick Share" — because Microsoft's built-in
//!    Nearby Sharing panel only sees other Windows PCs and cannot discover Android devices.
//! 2. Otherwise (or if Quick Share handoff fails), falls back to Windows' share panel
//!    (`DataTransferManager`), which lists Windows Nearby Sharing, Mail, and other UWP targets.
//!
//! Kept free of Tauri types so it can be type-checked for Windows on its own.

use std::cell::RefCell;
use windows::{
    core::{factory, AgileReference, Interface, Ref, Result, HSTRING},
    ApplicationModel::DataTransfer::{
        DataRequestedEventArgs, DataTransferManager, TargetApplicationChosenEventArgs,
    },
    Foundation::TypedEventHandler,
    Storage::{IStorageItem, StorageFile},
    Win32::{
        Foundation::HWND,
        System::Com::{CLSIDFromString, CoCreateInstance, CLSCTX_INPROC_SERVER},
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

/// The DLL implementing Google Quick Share for Windows' "Send with Quick Share" context menu.
const QUICK_SHARE_CONTEXT_MENU_DLL: &str = "nearby_share_context_menu.dll";

fn is_quick_share_dll(dll_path: &str) -> bool {
    let lower = dll_path.trim().to_ascii_lowercase();
    lower == QUICK_SHARE_CONTEXT_MENU_DLL
        || lower.ends_with(&format!("\\{QUICK_SHARE_CONTEXT_MENU_DLL}"))
        || lower.ends_with(&format!("/{QUICK_SHARE_CONTEXT_MENU_DLL}"))
}

/// Finds the COM CLSID of Google Quick Share for Windows' `IExplorerCommand` handler in the
/// PackagedCom registry hives (`HKLM` and `HKCU`), where its MSIX package registers it.
fn find_quick_share_clsid() -> Option<String> {
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let Ok(packages) =
            RegKey::predef(hive).open_subkey("SOFTWARE\\Classes\\PackagedCom\\Package")
        else {
            continue;
        };
        for pkg_name in packages.enum_keys().flatten() {
            let Ok(classes) = packages.open_subkey(format!("{pkg_name}\\Class")) else {
                continue;
            };
            for clsid in classes.enum_keys().flatten() {
                let Ok(class_key) = classes.open_subkey(&clsid) else {
                    continue;
                };
                if let Ok(dll_path) = class_key.get_value::<String, _>("DllPath") {
                    if is_quick_share_dll(&dll_path) {
                        return Some(clsid);
                    }
                }
            }
        }
    }
    None
}

/// On the window's STA thread: hands `path` directly to Google Quick Share for Windows via its
/// registered `IExplorerCommand` COM handler ("Send with Quick Share").
/// Returns `Ok(true)` if Quick Share was invoked, `Ok(false)` if Quick Share is not installed, or
/// `Err` if invoking the registered handler failed (caller should fall back to [`show`]).
pub fn try_send_with_quick_share(path: &str) -> Result<bool> {
    let Some(clsid_str) = find_quick_share_clsid() else {
        return Ok(false);
    };
    let clsid_wire = if clsid_str.starts_with('{') {
        clsid_str
    } else {
        format!("{{{clsid_str}}}")
    };
    // SAFETY: Standard Windows COM / Shell calls on the UI STA thread with valid HSTRING paths.
    unsafe {
        let clsid = CLSIDFromString(&HSTRING::from(clsid_wire))?;
        let command: IExplorerCommand = CoCreateInstance(&clsid, None, CLSCTX_INPROC_SERVER)?;
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let items: IShellItemArray = SHCreateShellItemArrayFromShellItem(&item)?;
        command.Invoke(&items, None)?;
    }
    Ok(true)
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

#[cfg(test)]
mod tests {
    use super::is_quick_share_dll;

    #[test]
    fn matches_quick_share_context_menu_dll_paths() {
        assert!(is_quick_share_dll("nearby_share_context_menu.dll"));
        assert!(is_quick_share_dll(
            r"C:\Program Files\Google\NearbyShare\nearby_share_context_menu.dll"
        ));
        assert!(is_quick_share_dll(
            "C:/Program Files/Google/NearbyShare/NEARBY_SHARE_CONTEXT_MENU.DLL"
        ));
        assert!(!is_quick_share_dll("other_context_menu.dll"));
        assert!(!is_quick_share_dll("not_nearby_share_context_menu.dll"));
    }
}
