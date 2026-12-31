use super::error::CommandResult;
use crate::{limits, pairing, pairing::sync_log, state::AppState};
use std::sync::Arc;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn pairing_start_host(
    state: State<'_, Arc<AppState>>,
    role: String,
) -> CommandResult<crate::pairing::PairingHostInit> {
    let role = pairing::PairingRole::parse(&role)?;
    crate::platform::lan_binding::prepare_pairing_network().await;
    state
        .pairing
        .start_host(state.inner().clone(), role)
        .await
        .map_err(Into::into)
}

/// Whether the phone is on Wi-Fi, for the Sync Devices log only: nothing waits on the answer.
#[tauri::command]
pub async fn pairing_wifi_enabled() -> CommandResult<bool> {
    let on_wifi = tauri::async_runtime::spawn_blocking(crate::platform::wifi::is_enabled)
        .await
        .map_err(|e| {
            format!(
                "Wi-Fi check failed: {}",
                crate::diagnostics::command_error(e)
            )
        })??;
    sync_log::wifi_check(on_wifi);
    Ok(on_wifi)
}

/// Records a Try Again click in the Sync Devices log only.
#[tauri::command]
pub fn pairing_log_retry(role: String, screen: String, method: String) -> CommandResult<()> {
    sync_log::retry(&role, &screen, &method);
    Ok(())
}

#[tauri::command]
pub async fn pairing_start_client_by_code(
    state: State<'_, Arc<AppState>>,
    code: String,
) -> CommandResult<()> {
    crate::platform::lan_binding::prepare_pairing_network().await;
    state
        .pairing
        .start_client_by_code(state.inner().clone(), code)
        .await
        .map_err(join_error)
}

/// A failed join as the page gets it: a search that found no one is `not_found`, for which the
/// page offers AirDrop or Quick Share, and one the system did not allow is `network_access_off`, for
/// which it asks to turn that on; anything else is shown as it is.
fn join_error(error: String) -> super::error::CommandError {
    use super::error::{CommandError, ErrorCode};
    match error.as_str() {
        pairing::discovery::NOT_FOUND => CommandError::new(ErrorCode::NotFound, error),
        pairing::discovery::NETWORK_ACCESS_OFF => {
            CommandError::new(ErrorCode::NetworkAccessOff, error)
        }
        _ => error.into(),
    }
}

#[tauri::command]
pub async fn pairing_select_role(
    state: State<'_, Arc<AppState>>,
    role: String,
) -> CommandResult<()> {
    state.pairing.select_role(&role).await.map_err(Into::into)
}

#[tauri::command]
pub async fn pairing_confirm_transfer(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    confirmed: bool,
    accept_settings: bool,
) -> CommandResult<()> {
    state
        .pairing
        .confirm_transfer(
            &session_id,
            confirmed,
            accept_settings,
            &state.pairing_options,
        )
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn pairing_cancel(state: State<'_, Arc<AppState>>) -> CommandResult<()> {
    state.pairing.cancel().await;
    state.pairing_options.write().reset();
    // A transfer file that opened but was not added: its accounts go too.
    *state.pairing_file_received.lock() = None;
    crate::platform::lan_binding::configure_pairing_network(false);
    // Not already when the file opens: its user may only then press Open in Quick Share.
    #[cfg(target_os = "android")]
    let _ = tauri::async_runtime::spawn_blocking(|| {
        crate::platform::android_files::offer_for_any_file(false)
    })
    .await;
    Ok(())
}

#[tauri::command]
pub async fn pairing_status(
    state: State<'_, Arc<AppState>>,
) -> CommandResult<crate::pairing::PairingStatus> {
    Ok(state.pairing.get_status().await)
}

#[tauri::command]
pub fn pairing_set_include_settings(
    state: State<'_, Arc<AppState>>,
    include: bool,
) -> CommandResult<()> {
    state.pairing_options.write().include_settings = include;
    Ok(())
}

#[tauri::command]
pub fn pairing_set_pending_ui_state(
    state: State<'_, Arc<AppState>>,
    ui_state: serde_json::Value,
) -> CommandResult<()> {
    // Validate that it's an object with expected optional fields
    if !ui_state.is_object() && !ui_state.is_null() {
        return Err("UI state must be an object".into());
    }
    limits::check_ui_state_size(&ui_state)?;
    state.pairing_options.write().pending_ui_state = Some(ui_state);
    Ok(())
}

// ---- Transfer by file (pairing::file_transfer) ----------------------------------------------
// The page never names a path: Rust shows the native open and save dialogs and reads and writes
// the files itself, so the page only ever sees counts and a ticket.

/// The transfer file's extension.
const TRANSFER_FILE_EXTENSION: &str = "aiutpair";
use pairing::outgoing_file::FILE_NAME as TRANSFER_FILE_NAME;
const FILE_READ_FAILED: &str = "Couldn't read that file. Choose it again.";
const FILE_SAVE_FAILED: &str = "Couldn't save the file. Choose another place and try again.";
const NOTHING_TO_SEND: &str = "There's no transfer file to send. Start again.";

fn file_error(message: impl Into<String>) -> super::error::CommandError {
    super::error::CommandError::new(super::error::ErrorCode::Pairing, message.into())
}

/// The open and save dialogs, filtered to transfer files where the system knows file types by
/// extension. Android filters by MIME type and iOS may receive `.aiutpair 2` duplicates or generic
/// binary types from Android Quick Share, so mobile leaves the picker unfiltered and validates the
/// header on read.
fn transfer_dialog(
    app: &AppHandle,
    title: &str,
) -> tauri_plugin_dialog::FileDialogBuilder<tauri::Wry> {
    use tauri_plugin_dialog::DialogExt;
    let dialog = app.dialog().file().set_title(title);
    if cfg!(any(target_os = "android", target_os = "ios")) {
        dialog
    } else {
        dialog.add_filter("AI Usage Tracker transfer", &[TRANSFER_FILE_EXTENSION])
    }
}

/// Shows the native open dialog and reads the chosen file, refusing one larger than `max_len`
/// before reading it. `None` when the user cancels.
async fn pick_transfer_file(
    app: &AppHandle,
    title: &str,
    max_len: usize,
) -> CommandResult<Option<Vec<u8>>> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    transfer_dialog(app, title).pick_file(move |path| {
        let _ = sender.send(path);
    });
    let Some(path) = receiver.await.ok().flatten() else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || read_picked(path, max_len))
        .await
        .map_err(|_| file_error(FILE_READ_FAILED))?
        .map(Some)
}

/// Reads a picked file, at most `max_len` bytes: a path, or on Android a `content://` address.
fn read_picked(path: tauri_plugin_dialog::FilePath, max_len: usize) -> CommandResult<Vec<u8>> {
    match path {
        tauri_plugin_dialog::FilePath::Path(path) => read_capped(&path, max_len),
        #[cfg(target_os = "android")]
        tauri_plugin_dialog::FilePath::Url(url) => {
            let bytes =
                crate::platform::android_files::read(url.as_str(), max_len).map_err(file_error)?;
            if bytes.len() > max_len {
                return Err(file_error(pairing::file_transfer::NOT_A_PAIRING_FILE));
            }
            Ok(bytes)
        }
        // iOS hands back a copy of the picked file (`asCopy: true`) as a `file://` address in the
        // app's temporary inbox. It is deleted once read so it is never re-offered as a tapped file.
        #[cfg(not(target_os = "android"))]
        tauri_plugin_dialog::FilePath::Url(url) => match url.to_file_path() {
            Ok(path) => {
                let read = read_capped(&path, max_len);
                #[cfg(target_os = "ios")]
                let _ = std::fs::remove_file(&path);
                read
            }
            Err(()) => Err(file_error(FILE_READ_FAILED)),
        },
    }
}

/// Shows the native save dialog; `None` when the user cancels. A path on desktop, a
/// `content://` address on Android.
async fn choose_save_path(
    app: &AppHandle,
    title: &str,
    file_name: &str,
) -> Option<tauri_plugin_dialog::FilePath> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    transfer_dialog(app, title)
        .set_file_name(file_name)
        .save_file(move |path| {
            let _ = sender.send(path);
        });
    receiver.await.ok().flatten()
}

/// Copies the file at `source` to where the save dialog pointed.
fn write_saved(
    source: &std::path::Path,
    target: tauri_plugin_dialog::FilePath,
) -> std::io::Result<()> {
    match target {
        tauri_plugin_dialog::FilePath::Path(target) => std::fs::copy(source, target).map(|_| ()),
        #[cfg(target_os = "android")]
        tauri_plugin_dialog::FilePath::Url(url) => {
            let bytes = std::fs::read(source)?;
            crate::platform::android_files::write(url.as_str(), &bytes)
                .map_err(std::io::Error::other)
        }
        #[cfg(not(target_os = "android"))]
        tauri_plugin_dialog::FilePath::Url(_) => Err(std::io::Error::other("not a file path")),
    }
}

/// Reads at most `max_len` bytes; a longer file is not a transfer file.
fn read_capped(path: &std::path::Path, max_len: usize) -> CommandResult<Vec<u8>> {
    use std::io::Read;
    let read_failed = |error: std::io::Error| {
        crate::diagnostics::warn(&format!(
            "Reading a transfer file failed: {}",
            crate::diagnostics::command_error(error)
        ));
        file_error(FILE_READ_FAILED)
    };
    let file = std::fs::File::open(path).map_err(read_failed)?;
    let mut bytes = Vec::new();
    file.take(max_len as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(read_failed)?;
    if bytes.len() > max_len {
        return Err(file_error(pairing::file_transfer::NOT_A_PAIRING_FILE));
    }
    Ok(bytes)
}

/// Puts `bytes` in the app's cache folder as the file to share or save next, replacing the last
/// one. Returns whether this platform has a share menu (otherwise the page offers Save only).
async fn keep_outgoing(
    app: &AppHandle,
    state: &Arc<AppState>,
    bytes: Vec<u8>,
) -> CommandResult<bool> {
    use pairing::outgoing_file;
    let dir = outgoing_file::dir(app).ok_or_else(|| file_error(FILE_SAVE_FAILED))?;
    let fingerprint = sync_log::file_fingerprint(&bytes);
    let number = outgoing_file::next_number();
    let write_dir = dir.clone();
    let written = tauri::async_runtime::spawn_blocking(move || {
        // Only the newest file is kept.
        outgoing_file::write(&write_dir, &bytes)
    })
    .await
    .map_err(|_| file_error(FILE_SAVE_FAILED))?
    .map_err(|error| {
        crate::diagnostics::warn(&format!(
            "Keeping a transfer file failed: {}",
            crate::diagnostics::command_error(error)
        ));
        file_error(FILE_SAVE_FAILED)
    })?;
    *state.pairing_file_outgoing.lock() = Some(written);
    let shared = state.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(outgoing_file::KEPT_FOR).await;
        if outgoing_file::is_latest(number) {
            shared.discard_outgoing_file(Some(&dir));
        }
    });
    sync_log::note(&format!(
        "file: made the transfer file ({fingerprint}), ready to share or save"
    ));
    Ok(crate::platform::share_sheet::AVAILABLE)
}

/// Sender: makes the transfer file for the device showing `code`, ready to share or save, and
/// stops looking for that device on the network (one way per code). `include_settings` and
/// `ui_state` are this transfer's extras, as for a Wi-Fi transfer. Returns whether a share menu is
/// available.
#[tauri::command]
pub async fn pairing_file_send(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    code: String,
    include_settings: bool,
    ui_state: Option<serde_json::Value>,
) -> CommandResult<bool> {
    if let Some(ui) = ui_state.as_ref() {
        limits::check_ui_state_size(ui)?;
    }
    state.pairing.cancel().await;
    {
        let mut options = state.pairing_options.write();
        options.reset();
        options.include_settings = include_settings;
        options.pending_ui_state = if include_settings { ui_state } else { None };
    }
    let file = pairing::file_transfer::seal(state.inner(), &code)
        .await
        .map_err(|error| {
            sync_log::failed_text("file: making the transfer file", &error);
            file_error(error)
        })?;
    keep_outgoing(&app, state.inner(), file).await
}

/// Opens the system share menu (AirDrop, Quick Share, Messages, …) for the file made last.
#[tauri::command]
pub async fn pairing_file_share(
    window: tauri::WebviewWindow,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<()> {
    let Some(path) = state.pairing_file_outgoing.lock().clone() else {
        return Err(file_error(NOTHING_TO_SEND));
    };
    let shared = crate::platform::share_sheet::share_file(&window, &path).await;
    match &shared {
        Ok(()) => sync_log::note("file: opened the share menu (Quick Share, AirDrop, …)"),
        Err(error) => sync_log::failed_text("file: opening the share menu", error),
    }
    shared.map_err(file_error)
}

/// Windows, without Quick Share: opens the native Windows Share panel (`DataTransferManager`) for
/// the file made last (e.g., Windows-to-Windows Nearby Sharing or Mail).
#[tauri::command]
pub async fn pairing_file_share_system(
    window: tauri::WebviewWindow,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<()> {
    let Some(path) = state.pairing_file_outgoing.lock().clone() else {
        return Err(file_error(NOTHING_TO_SEND));
    };
    let shared = crate::platform::share_sheet::share_file_system(&window, &path).await;
    match &shared {
        Ok(()) => sync_log::note("file: opened the Windows Share panel"),
        Err(error) => sync_log::failed_text("file: opening the Windows Share panel", error),
    }
    shared.map_err(file_error)
}

/// Windows, when Quick Share opened without the file: starts a native OLE drag of the outgoing transfer file so the user can drop it
/// directly onto the Quick Share window. Returns whether the file was dropped onto a target.
#[tauri::command]
pub async fn pairing_file_drag(
    window: tauri::WebviewWindow,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<bool> {
    let Some(path) = state.pairing_file_outgoing.lock().clone() else {
        return Err(file_error(NOTHING_TO_SEND));
    };
    let dragged = crate::platform::share_sheet::drag_file(&window, &path).await;
    match &dragged {
        Ok(true) => sync_log::note("file: dragged transfer file onto another app"),
        Ok(false) => {}
        Err(error) => sync_log::failed_text("file: dragging the transfer file", error),
    }
    dragged.map_err(file_error)
}

/// Windows, when Quick Share opened without the file: opens File Explorer with the outgoing transfer file selected and highlighted.
#[tauri::command]
pub async fn pairing_file_reveal(state: State<'_, Arc<AppState>>) -> CommandResult<()> {
    let Some(path) = state.pairing_file_outgoing.lock().clone() else {
        return Err(file_error(NOTHING_TO_SEND));
    };
    let revealed = crate::platform::share_sheet::reveal_file(&path).await;
    match &revealed {
        Ok(()) => sync_log::note("file: revealed transfer file in File Explorer"),
        Err(error) => {
            sync_log::failed_text("file: revealing transfer file in File Explorer", error)
        }
    }
    revealed.map_err(file_error)
}

/// Saves a copy of the file made last where the user chooses. False when the dialog was
/// cancelled.
#[tauri::command]
pub async fn pairing_file_save(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<bool> {
    let Some(source) = state.pairing_file_outgoing.lock().clone() else {
        return Err(file_error(NOTHING_TO_SEND));
    };
    let Some(target) = choose_save_path(&app, "Save the file", TRANSFER_FILE_NAME).await else {
        sync_log::note("file: save cancelled");
        return Ok(false);
    };
    tauri::async_runtime::spawn_blocking(move || write_saved(&source, target))
        .await
        .map_err(|_| file_error(FILE_SAVE_FAILED))?
        .map_err(|error| {
            crate::diagnostics::warn(&format!(
                "Saving a transfer file failed: {}",
                crate::diagnostics::command_error(error)
            ));
            file_error(FILE_SAVE_FAILED)
        })?;
    sync_log::note("file: saved a copy");
    Ok(true)
}

/// Receiver: opens a transfer file chosen in the native open dialog (e.g. iOS Files → Downloads
/// when AirDrop from Android Quick Share saves the file to Files) with the code this device shows,
/// and says how many accounts it holds, importing nothing. `None` when the dialog was cancelled.
#[tauri::command]
pub async fn pairing_file_open(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<Option<pairing::file_transfer::FilePreview>> {
    let Some(file) =
        pick_transfer_file(&app, "Open the file", pairing::file_transfer::MAX_FILE_LEN)
            .await
            .inspect_err(|error| sync_log::failed("file: reading the chosen file", error))?
    else {
        sync_log::note("file: choosing a file cancelled");
        return Ok(None);
    };
    open_received(state.inner(), file, CHOSEN).await.map(Some)
}

/// Android, iOS, and macOS: whether a transfer file was opened from another app (Quick Share's
/// notification, AirDrop, Files, Finder) and not opened in Sync Devices yet. Always false elsewhere.
#[tauri::command]
pub async fn pairing_file_tapped_pending() -> CommandResult<bool> {
    #[cfg(target_os = "android")]
    let pending = tauri::async_runtime::spawn_blocking(crate::platform::android_files::has_tapped)
        .await
        .map_err(|_| file_error(FILE_READ_FAILED))?;
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    let pending = tauri::async_runtime::spawn_blocking(crate::platform::ios_files::has_tapped)
        .await
        .map_err(|_| file_error(FILE_READ_FAILED))?;
    #[cfg(not(any(target_os = "android", target_os = "ios", target_os = "macos")))]
    let pending = false;
    Ok(pending)
}

/// Android, iOS, and macOS: opens the file opened from another app with the code this device shows,
/// and says how many accounts it holds, importing nothing. `None` when no file is waiting. Always
/// `None` elsewhere.
#[tauri::command]
pub async fn pairing_file_open_tapped(
    state: State<'_, Arc<AppState>>,
) -> CommandResult<Option<pairing::file_transfer::FilePreview>> {
    #[cfg(target_os = "android")]
    let opened = open_tapped_on_android(state.inner()).await?;
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    let opened = open_tapped_on_ios(state.inner()).await?;
    #[cfg(not(any(target_os = "android", target_os = "ios", target_os = "macos")))]
    let opened = {
        let _ = state;
        None
    };
    Ok(opened)
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
async fn open_tapped_on_ios(
    state: &AppState,
) -> CommandResult<Option<pairing::file_transfer::FilePreview>> {
    use pairing::file_transfer::MAX_FILE_LEN;
    let read = tauri::async_runtime::spawn_blocking(|| {
        crate::platform::ios_files::take_tapped(MAX_FILE_LEN)
    })
    .await
    .map_err(|_| file_error(FILE_READ_FAILED))
    .and_then(|read| {
        read.map_err(|error| {
            crate::diagnostics::warn(&format!(
                "Reading an opened transfer file failed: {}",
                crate::diagnostics::command_error(error)
            ));
            file_error(FILE_READ_FAILED)
        })
    })
    .inspect_err(|error| sync_log::failed("file: reading a file opened from another app", error))?;
    // The page can ask twice at once: the one that finds nothing logs nothing.
    let Some(bytes) = read else {
        return Ok(None);
    };
    if bytes.len() > MAX_FILE_LEN {
        let error = file_error(pairing::file_transfer::NOT_A_PAIRING_FILE);
        sync_log::failed("file: opening a file opened from another app", &error);
        return Err(error);
    }
    open_received(state, bytes, TAPPED).await.map(Some)
}

#[cfg(target_os = "android")]
async fn open_tapped_on_android(
    state: &AppState,
) -> CommandResult<Option<pairing::file_transfer::FilePreview>> {
    use crate::platform::android_files;
    use pairing::file_transfer::MAX_FILE_LEN;
    let read =
        tauri::async_runtime::spawn_blocking(|| -> CommandResult<Option<(String, Vec<u8>)>> {
            let Some(uri) = android_files::take_tapped().map_err(file_error)? else {
                return Ok(None);
            };
            let bytes = android_files::read(&uri, MAX_FILE_LEN).map_err(file_error)?;
            if bytes.len() > MAX_FILE_LEN {
                return Err(file_error(pairing::file_transfer::NOT_A_PAIRING_FILE));
            }
            Ok(Some((uri, bytes)))
        })
        .await
        .map_err(|_| file_error(FILE_READ_FAILED))
        .and_then(|read| read)
        .inspect_err(|error| {
            sync_log::failed("file: reading a file tapped in another app", error)
        })?;
    // The page can ask twice at once (Android's event and the page coming back into view): the
    // one that finds nothing logs nothing.
    let Some((uri, bytes)) = read else {
        return Ok(None);
    };
    let opened = open_received(state, bytes, TAPPED).await?;
    // The accounts are in memory now and the code is used up: the file is spent.
    tauri::async_runtime::spawn_blocking(move || android_files::delete(&uri));
    Ok(Some(opened))
}

/// Where a received file came from, for the sync log.
const CHOSEN: &str = "chosen in the open dialog";
#[cfg(any(target_os = "android", target_os = "ios", target_os = "macos"))]
const TAPPED: &str = "tapped in another app";
const PICKED_UP: &str = "picked up from Downloads";

/// Opens a transfer file, already read, with the code this device shows, logging how it went.
/// `source` is [`CHOSEN`], [`TAPPED`] or [`PICKED_UP`].
async fn open_received(
    state: &AppState,
    bytes: Vec<u8>,
    source: &str,
) -> CommandResult<pairing::file_transfer::FilePreview> {
    let fingerprint = sync_log::file_fingerprint(&bytes);
    let opened = pairing::file_transfer::open(state, bytes)
        .await
        .map_err(|error| {
            sync_log::failed_text(
                &format!("file: opening a file {source} ({fingerprint})"),
                &error,
            );
            file_error(error)
        })?;
    sync_log::note(&format!(
        "file: opened a file {source} ({fingerprint}), holding {}",
        sync_log::accounts(opened.account_count)
    ));
    Ok(opened)
}

/// What the page learns when it starts waiting for a transfer file.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct IncomingWatchInfo {
    /// Files arriving in Downloads are picked up by themselves ([`pairing_file_poll`]).
    pub watching: bool,
    /// Android: picking them up needs the user to allow file access first
    /// ([`pairing_file_request_access`]).
    pub needs_access: bool,
}

/// Receiver: starts (or restarts) looking in Downloads for the transfer file. Files already there
/// are left alone. On Android and iPhone, picking them up automatically needs the user's one-time
/// Downloads folder access ([`pairing_file_request_access`]).
#[tauri::command]
pub async fn pairing_file_watch(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<IncomingWatchInfo> {
    use pairing::incoming_files::IncomingWatch;
    #[cfg(target_os = "android")]
    {
        let allowed = tauri::async_runtime::spawn_blocking(|| {
            // For a user who opens the file from Quick Share, with or without file access.
            crate::platform::android_files::offer_for_any_file(true);
            crate::platform::android_files::downloads_access()
        })
        .await
        .unwrap_or(false);
        if !allowed {
            *state.pairing_incoming.lock() = None;
            return Ok(IncomingWatchInfo {
                watching: false,
                needs_access: true,
            });
        }
    }
    #[cfg(target_os = "ios")]
    {
        use tauri::Manager;
        let data_dir = app.path().app_data_dir().ok();
        let watch = tauri::async_runtime::spawn_blocking(move || {
            let dir = data_dir?;
            let scope = crate::platform::ios_files::open_downloads_dir(&dir)?;
            let watch = IncomingWatch::start(vec![scope.path().to_path_buf()]);
            Some(watch)
        })
        .await
        .map_err(|_| file_error(FILE_READ_FAILED))?;
        let watching = watch.is_some();
        *state.pairing_incoming.lock() = watch;
        if watching {
            sync_log::note("file: watching Downloads for the transfer file");
        }
        return Ok(IncomingWatchInfo {
            watching,
            needs_access: !watching,
        });
    }
    #[cfg(not(target_os = "ios"))]
    {
        use pairing::incoming_files::watched_dirs;
        let (watch, dir_count, denied) = tauri::async_runtime::spawn_blocking(move || {
            let dirs = watched_dirs(&app);
            let dir_count = dirs.len();
            let denied = dirs.iter().any(|dir| {
                matches!(
                    std::fs::read_dir(dir),
                    Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied
                )
            });
            let watch = (!dirs.is_empty()).then(|| IncomingWatch::start(dirs));
            (watch, dir_count, denied)
        })
        .await
        .map_err(|_| file_error(FILE_READ_FAILED))?;
        let watching = watch.is_some();
        *state.pairing_incoming.lock() = watch;
        if denied {
            sync_log::note("file: Downloads folder access was denied by the OS");
        } else if watching {
            sync_log::note(&format!(
                "file: watching {dir_count} Downloads folder(s) for the transfer file"
            ));
        } else {
            sync_log::note("file: couldn't find a Downloads folder to watch");
        }
        Ok(IncomingWatchInfo {
            watching,
            needs_access: false,
        })
    }
}

/// Stops looking in Downloads (the page left the step that waits for a file).
#[tauri::command]
pub fn pairing_file_watch_stop(state: State<'_, Arc<AppState>>) -> CommandResult<()> {
    *state.pairing_incoming.lock() = None;
    Ok(())
}

/// Android / iOS: asks the user for one-time Downloads folder access so transfer files saved by
/// Quick Share or AirDrop are picked up automatically. Does nothing elsewhere.
#[tauri::command]
pub async fn pairing_file_request_access(
    #[allow(unused_variables)] app: AppHandle,
    #[allow(unused_variables)] window: tauri::WebviewWindow,
) -> CommandResult<()> {
    #[cfg(target_os = "android")]
    tauri::async_runtime::spawn_blocking(crate::platform::android_files::request_downloads_access)
        .await
        .map_err(|_| file_error(FILE_READ_FAILED))?
        .map_err(file_error)?;
    #[cfg(target_os = "ios")]
    {
        use tauri::Manager;
        let data_dir = app
            .path()
            .app_data_dir()
            .map_err(|_| file_error(FILE_READ_FAILED))?;
        crate::platform::ios_files::request_downloads_access(&window, data_dir)
            .await
            .map_err(file_error)?;
    }
    Ok(())
}

/// Windows: whether Google's or Samsung's Quick Share is installed, so the receiver is told about
/// the one it has. Always false elsewhere.
#[tauri::command]
pub async fn pairing_quick_share_installed() -> CommandResult<bool> {
    #[cfg(windows)]
    let installed = crate::platform::share_sheet::quick_share_installed().await;
    #[cfg(not(windows))]
    let installed = false;
    Ok(installed)
}

/// Opens the setting that decides who may send this device files by AirDrop or Quick Share, so a
/// device on another Google or Apple account can send here; apps cannot change it themselves.
/// Mac: Finder's AirDrop window (or System Settings). Windows: the Quick Share app, or, without
/// one, Nearby Sharing in Settings, which receives from another Windows PC.
/// Elsewhere there is nothing an app can open: iPhone gets the steps, and Android (where no app
/// reaches Quick Share's settings) is not asked.
#[tauri::command]
pub async fn pairing_open_receive_settings(
    #[allow(unused_variables)] app: AppHandle,
) -> CommandResult<()> {
    #[cfg(target_os = "macos")]
    {
        use tauri_plugin_opener::OpenerExt;
        /// Finder's AirDrop window, with "Allow me to be discovered by" at its foot.
        const AIRDROP_APP: &str =
            "/System/Library/CoreServices/Finder.app/Contents/Applications/AirDrop.app";
        /// System Settings → General → AirDrop & Handoff.
        const AIRDROP_SETTINGS: &str =
            "x-apple.systempreferences:com.apple.AirDrop-Handoff-Settings.extension";
        let opener = app.opener();
        let opened = if opener.open_path(AIRDROP_APP, None::<&str>).is_ok() {
            "the AirDrop window"
        } else if opener.open_url(AIRDROP_SETTINGS, None::<&str>).is_ok() {
            "AirDrop & Handoff settings"
        } else {
            let error = file_error(
                "Couldn't open AirDrop. Open Finder, choose AirDrop, and set who can discover this Mac.",
            );
            sync_log::failed("file: opening AirDrop", &error);
            return Err(error);
        };
        sync_log::note(&format!("file: opened {opened} for AirDrop visibility"));
    }
    #[cfg(windows)]
    {
        use tauri_plugin_opener::OpenerExt;
        match crate::platform::share_sheet::open_quick_share_app().await {
            Some(true) => {
                sync_log::note("file: opened Quick Share for its Receiving setting");
                return Ok(());
            }
            Some(false) => {
                let error = file_error("Couldn't open Quick Share. Open it from the Start menu.");
                sync_log::failed("file: opening Quick Share", &error);
                return Err(error);
            }
            None => {}
        }
        /// Settings → System → Nearby sharing.
        const NEARBY_SHARING: &str = "ms-settings:crossdevice";
        app.opener()
            .open_url(NEARBY_SHARING, None::<&str>)
            .map_err(|_| {
                let error = file_error(
                    "Couldn't open Nearby sharing. Open Settings → System → Nearby sharing.",
                );
                sync_log::failed("file: opening Nearby sharing settings", &error);
                error
            })?;
        sync_log::note("file: opened Nearby sharing settings; Quick Share is not installed");
    }
    Ok(())
}

/// Mac and iPhone: opens the Settings page where the app is allowed to use the local network, which
/// the system asks about only once. Does nothing elsewhere.
#[tauri::command]
pub async fn pairing_open_network_settings(
    #[allow(unused_variables)] app: AppHandle,
) -> CommandResult<()> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        use tauri_plugin_opener::OpenerExt;
        /// System Settings → Privacy & Security → Local Network.
        #[cfg(target_os = "macos")]
        const SETTINGS: &str =
            "x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork";
        /// `UIApplicationOpenSettingsURLString`: the app's page in Settings, with Local Network.
        #[cfg(target_os = "ios")]
        const SETTINGS: &str = "app-settings:";
        app.opener().open_url(SETTINGS, None::<&str>).map_err(|_| {
            let error = file_error(
                "Couldn't open Settings. Open it and allow AI Usage Tracker under Local Network.",
            );
            sync_log::failed("link code: opening the local network settings", &error);
            error
        })?;
        sync_log::note("link code: opened the local network settings");
    }
    Ok(())
}

/// The transfer file that arrived in Downloads since [`pairing_file_watch`], opened as a file
/// tapped in another app is. `None` while nothing new has arrived; a file that is not a transfer
/// file is skipped (and logged), so the watch goes on. One that opened is deleted.
#[tauri::command]
pub async fn pairing_file_poll(
    #[allow(unused_variables)] app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<Option<pairing::file_transfer::FilePreview>> {
    use pairing::file_transfer::{check, MAX_FILE_LEN, NOT_A_PAIRING_FILE};
    let shared = state.inner().clone();
    #[cfg(target_os = "ios")]
    let data_dir = {
        use tauri::Manager;
        app.path().app_data_dir().ok()
    };
    #[cfg(target_os = "ios")]
    let remove_data_dir = data_dir.clone();
    let found = tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "ios")]
        let _scope = data_dir
            .as_deref()
            .and_then(crate::platform::ios_files::open_downloads_dir);
        let path = shared.pairing_incoming.lock().as_mut()?.next_ready()?;
        let bytes = read_capped(&path, MAX_FILE_LEN);
        let will_retry = if bytes.is_err() {
            shared
                .pairing_incoming
                .lock()
                .as_mut()
                .is_some_and(|watch| watch.retry_later(&path))
        } else {
            false
        };
        Some((path, bytes, will_retry))
    })
    .await
    .map_err(|_| file_error(FILE_READ_FAILED))?;
    let Some((path, read, will_retry)) = found else {
        return Ok(None);
    };
    let bytes = match read {
        Ok(bytes) => bytes,
        Err(error) => {
            let step = if will_retry {
                "file: reading a file that arrived in Downloads (will retry)"
            } else {
                "file: reading a file that arrived in Downloads (giving up)"
            };
            sync_log::failed(step, &error);
            return Ok(None);
        }
    };
    match check(&bytes) {
        Ok(()) => {}
        Err(error) if error == NOT_A_PAIRING_FILE => {
            sync_log::failed_text("file: a file that arrived in Downloads", &error);
            return Ok(None);
        }
        // An older or newer version's file: say so, it won't open here.
        Err(error) => {
            sync_log::failed_text("file: a file that arrived in Downloads", &error);
            return Err(file_error(error));
        }
    }
    let opened = open_received(state.inner(), bytes, PICKED_UP).await?;
    // The accounts are in memory now and the code is used up: the file is spent.
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "ios")]
        let _scope = remove_data_dir
            .as_deref()
            .and_then(crate::platform::ios_files::open_downloads_dir);
        let _ = std::fs::remove_file(path);
    });
    Ok(Some(opened))
}

/// Receiver: imports the file that opened. `ticket` is the one opening it gave;
/// `accept_settings` is this device's own choice.
#[tauri::command]
pub async fn pairing_file_import(
    state: State<'_, Arc<AppState>>,
    ticket: String,
    accept_settings: bool,
) -> CommandResult<pairing::payload::SyncSummary> {
    let summary = pairing::file_transfer::import(state.inner(), &ticket, accept_settings)
        .await
        .map_err(|error| {
            sync_log::failed_text("file: importing the accounts", &error);
            file_error(error)
        })?;
    sync_log::note(&format!(
        "file: imported the accounts, {}",
        sync_log::describe_summary(&summary)
    ));
    Ok(summary)
}

pub static GLOBAL_APP_HANDLE: parking_lot::Mutex<Option<AppHandle>> = parking_lot::Mutex::new(None);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::error::ErrorCode;

    #[test]
    fn only_a_search_that_found_no_one_is_not_found() {
        let found_no_one = join_error(pairing::discovery::NOT_FOUND.to_string());
        assert_eq!(found_no_one.code, ErrorCode::NotFound);
        assert!(found_no_one.message.contains("VPN"));
        let refused = join_error(pairing::discovery::NETWORK_ACCESS_OFF.to_string());
        assert_eq!(refused.code, ErrorCode::NetworkAccessOff);
        for other in [
            pairing::discovery::OLDER_VERSION,
            pairing::discovery::INVALID_CODE,
            "mDNS unavailable: no network interface",
        ] {
            assert_ne!(
                join_error(other.to_string()).code,
                ErrorCode::NotFound,
                "{other}"
            );
        }
    }
}
