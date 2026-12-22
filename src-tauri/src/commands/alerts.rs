use super::error::CommandResult;
use crate::{state::AppState, store::alerts::UsageAlertSetting, usage};
use std::sync::Arc;
use tauri::State;
#[cfg(target_os = "ios")]
use tauri_plugin_notification::{NotificationExt, PermissionState};

/// Whether the phone shows this app's alerts. False only when the person turned them off in the
/// phone's settings (or, on Android, never allowed them); a check that fails counts as allowed, so
/// nobody is warned for no reason. With `ask`, iOS shows its permission prompt first if it has not
/// yet, and this waits for the answer: iOS prompts only once, so the page asks when an alert is
/// turned on. Computers always answer true: they do not say.
#[tauri::command]
pub async fn alert_notifications_allowed(
    #[cfg_attr(not(target_os = "ios"), allow(unused_variables))] app: tauri::AppHandle,
    #[cfg_attr(not(target_os = "ios"), allow(unused_variables))] ask: bool,
) -> CommandResult<bool> {
    super::on_blocking_thread(move || {
        #[cfg(target_os = "ios")]
        {
            let notification = app.notification();
            let mut state = notification.permission_state();
            let not_asked_yet = matches!(
                state,
                Ok(PermissionState::Prompt | PermissionState::PromptWithRationale)
            );
            if ask && not_asked_yet {
                state = notification.request_permission();
            }
            if let Err(error) = &state {
                crate::diagnostics::warn(&format!(
                    "[Notification] Permission check failed: {error}"
                ));
            }
            Ok(!matches!(state, Ok(PermissionState::Denied)))
        }
        #[cfg(target_os = "android")]
        {
            Ok(
                crate::platform::lan_binding::alerts_allowed().unwrap_or_else(|error| {
                    crate::diagnostics::warn(&error);
                    true
                }),
            )
        }
        #[cfg(desktop)]
        Ok(true)
    })
    .await
}

/// Opens this app's notification settings on the phone. The page cannot choose what opens.
#[tauri::command]
pub async fn open_notification_settings(
    #[cfg_attr(not(target_os = "ios"), allow(unused_variables))] app: tauri::AppHandle,
) -> CommandResult<()> {
    super::on_blocking_thread(move || {
        #[cfg(target_os = "ios")]
        {
            use tauri_plugin_opener::OpenerExt;
            /// `UIApplicationOpenSettingsURLString`: the app's page in Settings.
            const APP_SETTINGS: &str = "app-settings:";
            app.opener()
                .open_url(APP_SETTINGS, None::<&str>)
                .map_err(crate::diagnostics::command_error)?;
        }
        #[cfg(target_os = "android")]
        crate::platform::lan_binding::open_alert_settings()
            .map_err(crate::diagnostics::command_error)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn get_account_alerts(
    state: State<'_, Arc<AppState>>,
    account_id: String,
) -> CommandResult<Vec<UsageAlertSetting>> {
    if state.store.get(&account_id).is_none() {
        return Err("Account not found.".into());
    }
    Ok(state.alerts.get(&account_id))
}

#[tauri::command]
pub async fn save_account_alerts(
    state: State<'_, Arc<AppState>>,
    account_id: String,
    settings: Vec<UsageAlertSetting>,
) -> CommandResult<Vec<UsageAlertSetting>> {
    let account = state
        .store
        .get(&account_id)
        .ok_or_else(|| "Account not found.".to_string())?;

    for setting in &settings {
        if !setting.enabled {
            continue;
        }
        if !usage_core::alerts::is_available(&account, &setting.window_id) {
            return Err(format!(
                "{} is not available for this account's current plan.",
                setting.window_id.replace('_', " ")
            )
            .into());
        }
    }

    let state = state.inner().clone();
    super::on_blocking_thread(move || {
        let saved = state
            .alerts
            .save(&account_id, settings)
            .map_err(crate::diagnostics::command_error)?;
        usage::emit_alerts_for_account(&state, &account);
        Ok(saved)
    })
    .await
}
