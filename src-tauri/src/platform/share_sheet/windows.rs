//! Windows file sharing for transfer files (main app process):
//! - **Preloaded:** a short-lived copy of this executable with no sign-ins in it
//!   (`--quick-share-handoff`, `windows_handoff.rs`) runs Quick Share's own shell handler, so Quick
//!   Share opens with the encrypted `.aiutpair` file in it. Third-party DLLs are never loaded into
//!   this process.
//! - **Quick Share installed, but its handler didn't work:** opens the Quick Share app, for the
//!   user to drag the file in from our window (`start_file_drag`) or from File Explorer
//!   (`reveal_in_explorer`).
//! - **Not installed:** the page offers **Save to a File** and **Open Windows Share** (`show`).
//!
//! Kept free of Tauri types so it can be type-checked for Windows on its own.

use super::{
    quick_share::{
        describe_exit, google_exe_candidates, QuickShareVendor, EXIT_PRELOADED, HANDOFF_FLAG,
    },
    windows_trust::{verify_authenticode_signer, verify_package},
};
use std::{
    cell::RefCell,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use windows::{
    core::{
        factory, implement, AgileReference, Interface, Ref, Result, BOOL, HRESULT, HSTRING, PCWSTR,
    },
    ApplicationModel::DataTransfer::{
        DataRequestedEventArgs, DataTransferManager, TargetApplicationChosenEventArgs,
    },
    Foundation::TypedEventHandler,
    Management::Deployment::PackageManager,
    Storage::{IStorageItem, StorageFile},
    Win32::{
        Foundation::{
            DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HWND, POINT, S_OK,
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoUninitialize, IDataObject, CLSCTX_LOCAL_SERVER,
                COINIT_APARTMENTTHREADED,
            },
            Ole::{
                DoDragDrop, IDropSource, IDropSource_Impl, DROPEFFECT, DROPEFFECT_COPY,
                DROPEFFECT_NONE,
            },
            SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS},
        },
        UI::{
            Shell::{
                ApplicationActivationManager, BHID_DataObject, IApplicationActivationManager,
                IDataTransferManagerInterop, ILCreateFromPathW, ILFree, IShellItem,
                SHCreateItemFromParsingName, SHOpenFolderAndSelectItems, AO_NONE,
            },
            WindowsAndMessaging::{
                AllowSetForegroundWindow, GetAncestor, GetCursorPos, WindowFromPoint, GA_ROOT,
            },
        },
    },
};
use windows_collections::IIterable;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const HELPER_TIMEOUT: Duration = Duration::from_secs(6);

/// How far sending by Quick Share got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickShareResult {
    /// Quick Share opened with the transfer file already preloaded.
    Preloaded,
    /// Quick Share is installed, but couldn't be given the file; it was opened so the user can drag the file in.
    OpenedForDrag,
    /// Neither Google nor Samsung Quick Share is installed.
    NotInstalled,
}

/// Opens Quick Share with the file at `path`, or, failing that, without it. Blocks for up to
/// [`HELPER_TIMEOUT`] and more, so call it off the window's thread.
pub fn handoff_to_quick_share(path: &str) -> QuickShareResult {
    match run_handoff_helper(path) {
        Ok(Some(EXIT_PRELOADED)) => return QuickShareResult::Preloaded,
        // Said in Diagnostics: which step failed can't be told apart from the outside.
        Ok(code) => {
            crate::diagnostics::warn(&format!(
                "Quick Share could not be given the file: {}",
                describe_exit(code)
            ));
        }
        Err(error) => {
            crate::diagnostics::warn(&format!("Quick Share helper failed: {error}"));
        }
    }
    if open_quick_share_app().is_some() {
        QuickShareResult::OpenedForDrag
    } else {
        QuickShareResult::NotInstalled
    }
}

/// Runs a clean copy of this executable with `--quick-share-handoff <path>` and returns its exit
/// code, waiting up to [`HELPER_TIMEOUT`].
fn run_handoff_helper(path: &str) -> std::result::Result<Option<i32>, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = Command::new(exe)
        .arg(HANDOFF_FLAG)
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| e.to_string())?;

    // Best effort: allows the helper (and Quick Share) to bring its window to the foreground.
    unsafe {
        let _ = AllowSetForegroundWindow(child.id());
    }

    let deadline = Instant::now() + HELPER_TIMEOUT;
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => return Ok(status.code()),
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Quick Share handoff helper timed out".into());
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// The Quick Share app on this PC, checked to be the vendor's own.
enum QuickShareApp {
    /// Google's, by its `nearby_share.exe`.
    Google(PathBuf),
    /// Samsung's, by the id Windows starts its Store app with; `None` when Windows gives none.
    Samsung(Option<HSTRING>),
}

fn find_quick_share_app() -> Option<QuickShareApp> {
    find_verified_google_exe()
        .map(QuickShareApp::Google)
        .or_else(|| find_verified_samsung_app().map(QuickShareApp::Samsung))
}

/// Whether Google's or Samsung's Quick Share is installed. Checks signatures, so call it off the
/// window's thread.
pub fn quick_share_installed() -> bool {
    find_quick_share_app().is_some()
}

/// Opens the Quick Share app, without a file. `None` when neither is installed, `Some(false)` when
/// one is but won't open: the user can open it by hand, and "not installed" would be wrong.
pub fn open_quick_share_app() -> Option<bool> {
    let opened = match find_quick_share_app()? {
        QuickShareApp::Google(exe) => start_google_app(&exe),
        QuickShareApp::Samsung(Some(id)) => start_store_app(&id),
        QuickShareApp::Samsung(None) => Err("Windows lists no app to start".into()),
    };
    if let Err(error) = &opened {
        crate::diagnostics::warn(&format!("Quick Share would not open: {error}"));
    }
    Some(opened.is_ok())
}

fn start_google_app(exe: &Path) -> std::result::Result<(), String> {
    let child = Command::new(exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| error.to_string())?;
    // Best effort: lets it bring its window to the front.
    unsafe {
        let _ = AllowSetForegroundWindow(child.id());
    }
    Ok(())
}

/// Finds an Authenticode-verified `nearby_share.exe` in standard Google install directories or via
/// a verified Google MSIX/sparse package's install location.
fn find_verified_google_exe() -> Option<PathBuf> {
    let program_files = std::env::var_os("ProgramFiles").map(PathBuf::from);
    let program_files_x86 = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from);
    let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);

    for candidate in google_exe_candidates(
        program_files.as_deref(),
        program_files_x86.as_deref(),
        local_app_data.as_deref(),
    ) {
        if verify_authenticode_signer(&candidate, QuickShareVendor::Google) {
            return Some(candidate);
        }
    }

    let manager = PackageManager::new().ok()?;
    let packages = manager.FindPackagesByUserSecurityId(&HSTRING::new()).ok()?;
    for package in packages {
        if !verify_package(&package, QuickShareVendor::Google) {
            continue;
        }
        let Ok(loc) = package.EffectivePath().or_else(|_| package.InstalledPath()) else {
            continue;
        };
        let exe = Path::new(&loc.to_string()).join("nearby_share.exe");
        if verify_authenticode_signer(&exe, QuickShareVendor::Google) {
            return Some(exe);
        }
    }
    None
}

/// Samsung Quick Share's app id, if its verified Microsoft Store package is installed for this user.
fn find_verified_samsung_app() -> Option<Option<HSTRING>> {
    let manager = PackageManager::new().ok()?;
    let packages = manager.FindPackagesByUserSecurityId(&HSTRING::new()).ok()?;
    let package = packages
        .into_iter()
        .find(|package| verify_package(package, QuickShareVendor::Samsung))?;
    let entries = package.GetAppListEntriesAsync().and_then(|op| op.join());
    Some(entries.ok().and_then(|entries| {
        entries
            .into_iter()
            .find_map(|entry| entry.AppUserModelId().ok())
    }))
}

fn start_store_app(id: &HSTRING) -> std::result::Result<(), String> {
    // SAFETY: `ApplicationActivationManager` is a system out-of-proc COM server (`CLSCTX_LOCAL_SERVER`).
    unsafe {
        let manager = CoCreateInstance::<_, IApplicationActivationManager>(
            &ApplicationActivationManager,
            None,
            CLSCTX_LOCAL_SERVER,
        )
        .map_err(|error| error.to_string())?;
        let pid = manager
            .ActivateApplication(id, PCWSTR::null(), AO_NONE)
            .map_err(|error| error.to_string())?;
        let _ = AllowSetForegroundWindow(pid);
    }
    Ok(())
}

/// Minimal OLE drop source for dragging the transfer file out of our app onto Quick Share.
#[implement(IDropSource)]
struct FileDropSource;

impl IDropSource_Impl for FileDropSource_Impl {
    fn QueryContinueDrag(&self, escape_pressed: BOOL, key_state: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape_pressed.as_bool() {
            return DRAGDROP_S_CANCEL;
        }
        if (key_state & MK_LBUTTON) == MODIFIERKEYS_FLAGS(0) {
            return DRAGDROP_S_DROP;
        }
        S_OK
    }

    fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// On the window's STA thread: starts a native Windows OLE file drag (`DoDragDrop`) for `path`
/// using the shell's own `IDataObject` (`BHID_DataObject`), which Quick Share accepts as a file
/// drop. Returns `Ok(true)` if the user dropped the file onto something other than `own_window`.
pub fn start_file_drag(own_window: HWND, path: &str) -> Result<bool> {
    // SAFETY: runs on the main STA thread; `BHID_DataObject` yields a standard Shell `IDataObject`.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let data_object: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
        let drop_source: IDropSource = FileDropSource.into();
        let mut effect = DROPEFFECT_NONE;
        let hr = DoDragDrop(&data_object, &drop_source, DROPEFFECT_COPY, &mut effect);
        if hr.is_err() {
            return Err(windows::core::Error::from(hr));
        }
        // Our own page takes any dropped file too, so letting go too early would look sent.
        Ok(hr == DRAGDROP_S_DROP && effect != DROPEFFECT_NONE && !cursor_is_over(own_window))
    }
}

/// Whether the pointer is over `window` or anything inside it (the page is a window of its own).
fn cursor_is_over(window: HWND) -> bool {
    let mut point = POINT::default();
    // SAFETY: plain queries; a window that is gone gives a null handle.
    unsafe {
        GetCursorPos(&mut point).is_ok() && GetAncestor(WindowFromPoint(point), GA_ROOT) == window
    }
}

/// Opens File Explorer to `path`'s parent folder with the transfer file already selected. Waits for
/// Explorer, so call it off the window's thread.
pub fn reveal_in_explorer(path: &str) -> Result<()> {
    // Opening the folder needs COM set up on this thread, which a worker thread does not have.
    // SAFETY: balanced by `CoUninitialize` below, when it succeeded.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let result = open_folder_with_file(path);
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    result
}

fn open_folder_with_file(path: &str) -> Result<()> {
    let wide = HSTRING::from(path);
    // SAFETY: `pidl` is checked non-null and always freed with `ILFree`.
    unsafe {
        let pidl = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
        if pidl.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        let result = SHOpenFolderAndSelectItems(pidl, None, 0);
        ILFree(Some(pidl));
        result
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

/// On the window's thread: shows the Windows Share panel for `file` over `hwnd`. `on_chosen` runs
/// when an app is chosen in it.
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
