//! Refreshing accounts while the app is closed (Android and iOS).
//!
//! The operating system starts the app's process: on Android WorkManager runs
//! `BackgroundRefreshWorker.kt` once per refresh interval, on iOS
//! `platform/ios_background.rs` handles a `BGAppRefreshTask`. How often follows the accounts
//! and Settings (`refresh_loop::background_period_minutes`). Either way the run
//! uses the same `AppState` as the UI (see `backend::background_state`), so
//! tokens are refreshed, usage is normalized and history readings are written by
//! the same Rust code, and the page never sees more than it does today.

use crate::{
    backend, diagnostics, refresh_loop,
    state::AppState,
    usage::{self, StopSignal},
};
use chrono::{TimeDelta, Utc};
use std::{path::Path, sync::Arc, time::Duration};

/// How long a run that is out of time waits for refreshes already asking their provider, so a
/// sign-in token renewed by one of them is saved.
const GRACE: Duration = Duration::from_secs(3);

/// Refreshes the accounts that are due (a refresh interval old, give or take
/// `BACKGROUND_DUE_SLACK`) and not backing off.
/// Returns false only when the run could not start (the saved data would not
/// load); a run that had nothing to do, or ran out of time, still counts as done.
/// `timeout` (plus [`GRACE`]) bounds the whole run, however many accounts there are, and `stop`
/// ends it at once.
pub(crate) fn refresh_in_background(data_dir: &Path, timeout: Duration, stop: &StopSignal) -> bool {
    // `run()` installs this for the UI process; a run that starts without it would
    // panic the first time a provider client is built.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let state = match backend::background_state(data_dir) {
        Ok(state) => state,
        Err(issue) => {
            diagnostics::warn(&format!(
                "Background refresh could not load saved data: {}",
                issue.message
            ));
            return false;
        }
    };
    // The next run was asked for at the shortest delay before the settings were loaded.
    #[cfg(target_os = "ios")]
    crate::platform::ios_background::schedule(refresh_loop::background_period_minutes(&state));
    refresh_state(state, timeout, stop);
    true
}

fn refresh_state(state: Arc<AppState>, timeout: Duration, stop: &StopSignal) {
    let slack = TimeDelta::from_std(refresh_loop::BACKGROUND_DUE_SLACK).unwrap_or_default();
    let due_at = Utc::now() + slack;
    let ids = usage::accounts_due(&state, due_at);
    if ids.is_empty() {
        return;
    }
    if !refresh_loop::credentials_look_readable(&ids, |id| {
        crate::store::load_provider_secret(id).is_ok()
    }) {
        diagnostics::warn("Background refresh skipped: saved sign-ins could not be read.");
        return;
    }
    let refresh = usage::refresh_due_until(state, due_at, stop.clone());
    if !refresh_loop::block_on_refresh(timeout, GRACE, stop, refresh) {
        diagnostics::warn("Background refresh stopped before every due account was refreshed.");
    }
}

#[cfg(target_os = "android")]
pub(crate) use android::{queue_alert, update_schedule};

/// The Android entry point, called by `BackgroundRefreshWorker.kt` over JNI.
///
/// With no window there is no app handle, so alerts that fire during the run are
/// queued here and returned to the worker, which posts the notifications.
#[cfg(target_os = "android")]
mod android {
    use super::refresh_in_background;
    use crate::{diagnostics, refresh_loop, state::AppState, usage::StopSignal};
    use jni::{
        objects::{JClass, JObject, JObjectArray, JString, JValue},
        JNIEnv,
    };
    use parking_lot::Mutex;
    use std::{
        panic::{catch_unwind, AssertUnwindSafe},
        path::PathBuf,
        sync::Arc,
        time::Duration,
    };

    /// The schedule WorkManager was last given in this process: minutes between runs, or `None`
    /// for no runs. The outer `None` means it has not been told yet.
    static SCHEDULED: Mutex<Option<Option<u64>>> = Mutex::new(None);

    /// Gives WorkManager the schedule the accounts and settings now ask for, if it is not the one
    /// it has. Cheap when nothing changed; the call itself runs on a thread of its own.
    pub(crate) fn update_schedule(state: &Arc<AppState>) {
        // While a call is under way the lock is taken, and this change queues behind it.
        let up_to_date = SCHEDULED.try_lock().is_some_and(|scheduled| {
            *scheduled == Some(refresh_loop::background_period_minutes(state))
        });
        if up_to_date {
            return;
        }
        let state = state.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let mut scheduled = SCHEDULED.lock();
            // Read under the lock, so the last call always carries the latest state.
            let period = refresh_loop::background_period_minutes(&state);
            if *scheduled == Some(period) {
                return;
            }
            match schedule(period) {
                Ok(()) => *scheduled = Some(period),
                Err(error) => diagnostics::warn(&error),
            }
        });
    }

    fn schedule(period: Option<u64>) -> Result<(), String> {
        const PREFIX: &str = "The background refresh could not be scheduled";
        let minutes = period.map_or(0, |minutes| i32::try_from(minutes).unwrap_or(i32::MAX));
        crate::platform::android_context::with_activity(PREFIX, |env, activity| {
            let result = env.call_method(
                activity,
                "scheduleBackgroundRefresh",
                "(I)V",
                &[JValue::Int(minutes)],
            );
            crate::platform::lan_binding::check_call(env, result, PREFIX)
        })
    }

    /// One run never works longer than this, however many accounts there are. The
    /// per-account timeouts normally end it much sooner.
    const RUN_TIMEOUT: Duration = Duration::from_secs(3 * 60);

    /// More alerts than this in one run means something is wrong; the rest are dropped.
    const MAX_QUEUED_ALERTS: usize = 32;

    static QUEUED_ALERTS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

    /// Called from `usage::emit_alerts_for_account` when no window can show the alert.
    pub(crate) fn queue_alert(title: String, body: String) {
        let mut queue = QUEUED_ALERTS.lock();
        if queue.len() < MAX_QUEUED_ALERTS {
            queue.push((title, body));
        }
    }

    fn take_alerts() -> Vec<(String, String)> {
        std::mem::take(&mut *QUEUED_ALERTS.lock())
    }

    fn refresh_once(vault: &JObject, env: &JNIEnv, data_dir: PathBuf) -> Vec<(String, String)> {
        if let Err(error) = crate::platform::android_context::register_vault(env, vault) {
            diagnostics::warn(&format!("Background refresh could not start: {error}"));
            return Vec::new();
        }
        refresh_in_background(&data_dir, RUN_TIMEOUT, &StopSignal::default());
        take_alerts()
    }

    /// `BackgroundRefreshWorker.nativeRefresh(vault, dataDir)`: returns the alerts
    /// as a flat `[title, body, title, body, ...]` array. A run that cannot start
    /// returns an empty array and logs why; the next scheduled run tries again.
    #[no_mangle]
    pub extern "C" fn Java_com_dubba_ai_usage_tracker_BackgroundRefreshWorker_nativeRefresh<
        'local,
    >(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        vault: JObject<'local>,
        data_dir: JString<'local>,
    ) -> JObjectArray<'local> {
        let data_dir = env
            .get_string(&data_dir)
            .map(|path| PathBuf::from(String::from(path)))
            .ok()
            .filter(|path| path.is_absolute());
        let alerts = match data_dir {
            Some(data_dir) => {
                catch_unwind(AssertUnwindSafe(|| refresh_once(&vault, &env, data_dir)))
                    .unwrap_or_else(|_| {
                        diagnostics::warn("Background refresh stopped unexpectedly.");
                        Vec::new()
                    })
            }
            None => Vec::new(),
        };
        to_java_array(&mut env, &alerts)
    }

    fn to_java_array<'local>(
        env: &mut JNIEnv<'local>,
        alerts: &[(String, String)],
    ) -> JObjectArray<'local> {
        let strings: Vec<&str> = alerts
            .iter()
            .flat_map(|(title, body)| [title.as_str(), body.as_str()])
            .collect();
        let array = env
            .find_class("java/lang/String")
            .and_then(|class| env.new_object_array(strings.len() as i32, class, JObject::null()));
        let Ok(array) = array else {
            return JObjectArray::from(JObject::null());
        };
        for (index, text) in strings.into_iter().enumerate() {
            let Ok(text) = env.new_string(text) else {
                break;
            };
            if env
                .set_object_array_element(&array, index as i32, text)
                .is_err()
            {
                break;
            }
        }
        array
    }
}
