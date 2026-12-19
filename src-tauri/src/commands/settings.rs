use super::error::CommandResult;
use crate::{state::AppState, store::settings::AppSettings};
use std::sync::Arc;
use tauri::{AppHandle, State};

#[tauri::command]
pub fn get_app_settings(state: State<'_, Arc<AppState>>) -> CommandResult<AppSettings> {
    Ok(state.settings.get())
}

#[tauri::command]
pub async fn set_account_refresh_minutes(
    state: State<'_, Arc<AppState>>,
    minutes: u64,
) -> CommandResult<AppSettings> {
    let state = state.inner().clone();
    super::on_blocking_thread(move || {
        state
            .settings
            .set_account_refresh_minutes(minutes)
            .map_err(crate::diagnostics::command_error)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
pub async fn set_automatic_updates_enabled(
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> CommandResult<AppSettings> {
    let state = state.inner().clone();
    super::on_blocking_thread(move || {
        state
            .settings
            .set_automatic_updates_enabled(enabled)
            .map_err(crate::diagnostics::command_error)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
pub async fn set_include_beta_updates(
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> CommandResult<AppSettings> {
    let state = state.inner().clone();
    super::on_blocking_thread(move || {
        state
            .settings
            .set_include_beta_updates(enabled)
            .map_err(crate::diagnostics::command_error)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
pub async fn get_autostart(app: AppHandle, state: State<'_, Arc<AppState>>) -> CommandResult<bool> {
    let state = state.inner().clone();
    super::on_blocking_thread(move || {
        #[cfg(desktop)]
        {
            use tauri_plugin_autostart::ManagerExt;
            let enabled = app
                .autolaunch()
                .is_enabled()
                .map_err(crate::diagnostics::command_error)?;
            let _ = state.settings.set_autostart_enabled(enabled);
            Ok(enabled)
        }
        #[cfg(not(desktop))]
        {
            let _ = app;
            Ok(state.settings.autostart_enabled())
        }
    })
    .await
}

#[tauri::command]
pub async fn set_autostart(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> CommandResult<bool> {
    let state = state.inner().clone();
    super::on_blocking_thread(move || {
        #[cfg(desktop)]
        crate::platform::autostart::set_enabled(&app, enabled)
            .map_err(crate::diagnostics::command_error)?;
        #[cfg(not(desktop))]
        let _ = app;

        state
            .settings
            .set_autostart_enabled(enabled)
            .map_err(crate::diagnostics::command_error)?;
        Ok(enabled)
    })
    .await
}

/// Paints the desktop native title bar with the user's chosen `#rrggbb` accent color, and remembers
/// it (every platform) for the Back and Close buttons the app adds to sign-in pages.
#[tauri::command]
pub fn set_title_bar_color(
    #[allow(unused_variables)] app: AppHandle,
    hex: String,
) -> CommandResult<()> {
    let rgb = crate::platform::tray::parse_hex_rgb(&hex).ok_or_else(|| {
        super::error::CommandError::new(super::error::ErrorCode::Invalid, "Invalid accent color.")
    })?;
    #[cfg(desktop)]
    crate::platform::tray::set_title_bar_rgb(&app, rgb);
    #[cfg(not(desktop))]
    crate::platform::tray::remember_accent_rgb(rgb);
    Ok(())
}

/// Drops every account's saved usage snapshot. Accounts, sign-ins and settings are untouched; the
/// page refreshes usage afterwards.
#[tauri::command]
pub async fn clear_cached_usage(state: State<'_, Arc<AppState>>) -> CommandResult<()> {
    let state = state.inner().clone();
    super::on_blocking_thread(move || {
        state
            .store
            .clear_cached_usage()
            .map_err(crate::diagnostics::command_error)?;
        Ok(())
    })
    .await
}

/// Deletes everything the app keeps on this device: accounts, saved sign-ins, usage snapshots,
/// groups, alert settings, and settings. The local API token is replaced and launch at startup is
/// turned off. The page asks for the user's confirmation first; nothing here is recoverable.
#[tauri::command]
pub async fn delete_all_local_data(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<()> {
    #[cfg(desktop)]
    {
        use tauri_plugin_autostart::ManagerExt;
        let autolaunch = app.autolaunch();
        if autolaunch.is_enabled().unwrap_or(false) {
            if let Err(error) = autolaunch.disable() {
                crate::diagnostics::warn(&format!(
                    "Could not turn off launch at startup while deleting local data: {}",
                    crate::diagnostics::command_error(error)
                ));
            }
        }
    }
    #[cfg(not(desktop))]
    let _ = app;

    state.delete_all_local_data().await?;
    Ok(())
}
