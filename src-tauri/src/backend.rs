use crate::{
    commands::pairing::GLOBAL_APP_HANDLE,
    migrations::{migrate_google_ai_studio_accounts, normalize_legacy_text},
    refresh_loop::run_account_refresh_loop,
};
use crate::{diagnostics, startup, state::AppState};
use std::{sync::Arc, time::Duration};
use tauri::AppHandle;
use tauri::Manager;

/// Serializes startup and retries so the backend is never built twice.
pub(crate) static BACKEND_INIT: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// The shared state, kept here as well as in Tauri's managed state so a
/// background refresh that starts before any window (Android's WorkManager job)
/// and the UI that opens later use one `AppState`, never two writers on the
/// same files. Only read or written while holding `BACKEND_INIT`.
static SHARED_STATE: parking_lot::Mutex<Option<Arc<AppState>>> = parking_lot::Mutex::new(None);

/// How long after the backend is ready the clean-ups of earlier runs start, so the window and its
/// first snapshot come first.
const HOUSEKEEPING_DELAY: Duration = Duration::from_secs(1);

/// Loads saved data, manages the shared state, and starts the background
/// tasks. Safe to call again after a failure, and a no-op once it succeeded.
pub(crate) fn initialize_backend(app: &AppHandle) -> Result<(), startup::StartupIssue> {
    let _guard = BACKEND_INIT.lock();
    if app.try_state::<Arc<AppState>>().is_some() {
        return Ok(());
    }

    let data_dir = app.path().app_data_dir().map_err(|error| {
        startup::StartupIssue::new("Couldn't find the app data folder", error, None)
    })?;
    let state = shared_state(&data_dir)?;
    // A transfer file from an earlier run: its code is gone, so nothing can open it any more.
    state.discard_outgoing_file(crate::pairing::outgoing_file::dir(app).as_deref());
    state.set_app_handle(app.clone());
    *GLOBAL_APP_HANDLE.lock() = Some(app.clone());
    app.manage(state.clone());
    tauri::async_runtime::spawn(run_account_refresh_loop(state.clone()));
    tauri::async_runtime::spawn(crate::page_events::run(state.clone()));
    std::thread::spawn(move || {
        std::thread::sleep(HOUSEKEEPING_DELAY);
        housekeeping(&state, &data_dir);
    });
    Ok(())
}

/// Removes what earlier runs and versions left behind. Runs once per launch on its own thread,
/// while the app is already in use, so everything here must be safe next to a sign-in, an import
/// or a refresh. Not part of a phone's background refresh, which has seconds to run.
fn housekeeping(state: &AppState, data_dir: &std::path::Path) {
    let mut phases = crate::perf::Phases::new();
    // Grok, OpenCode and provider OAuth login profiles a crash or kill left in the temp folder. A
    // sign-in already open keeps its own.
    #[cfg(desktop)]
    crate::auth::login_profile::sweep_all_stale_profiles();
    phases.mark("sign-in profiles");

    if crate::store::owns_shared_credentials(data_dir) {
        // The Paseo Bridge (local API) is gone; its access token must not stay behind in the
        // Keychain, Credential Manager or credentials folder.
        crate::store::forget_bridge_token();
    } else {
        // A copy built with another identifier shares the credential service names but not the
        // account list, so it leaves the real app's token and saved sign-ins alone.
        diagnostics::info(
            "Not the shipped app's data folder: saved sign-ins of other copies are left alone",
        );
    }
    // Saved sign-ins whose account is gone still hold refresh tokens (N-05). One being saved right
    // now is not deleted (see `orphan_sweep`).
    #[cfg(all(
        any(target_os = "macos", target_os = "ios", windows),
        not(debug_assertions)
    ))]
    crate::store::sweep_orphaned_credentials(
        data_dir,
        &state
            .store
            .list()
            .into_iter()
            .map(|account| account.id)
            .collect::<Vec<_>>(),
    );
    #[cfg(not(all(
        any(target_os = "macos", target_os = "ios", windows),
        not(debug_assertions)
    )))]
    let _ = state;
    phases.mark("saved sign-ins");
    // Sign-ins saved before the background refresh existed are readable only while
    // the phone is unlocked. Converting them needs an unlocked phone, which the
    // app has whenever the user opens it.
    #[cfg(all(target_os = "ios", not(debug_assertions)))]
    crate::store::allow_background_credential_access();
    diagnostics::info(&format!(
        "Housekeeping done in {} ({})",
        crate::perf::format_duration(phases.total()),
        phases.describe(),
    ));
}

/// The state for a refresh that runs without a window. It has no app handle, so
/// it cannot emit events to the page.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub(crate) fn background_state(
    data_dir: &std::path::Path,
) -> Result<Arc<AppState>, startup::StartupIssue> {
    let _guard = BACKEND_INIT.lock();
    shared_state(data_dir)
}

/// The existing shared state, or a new one built from the saved data. The
/// caller holds `BACKEND_INIT`.
fn shared_state(data_dir: &std::path::Path) -> Result<Arc<AppState>, startup::StartupIssue> {
    if let Some(state) = SHARED_STATE.lock().clone() {
        return Ok(state);
    }
    let state = build_state(data_dir)?;
    *SHARED_STATE.lock() = Some(state.clone());
    Ok(state)
}

fn build_state(data_dir: &std::path::Path) -> Result<Arc<AppState>, startup::StartupIssue> {
    let data_dir = data_dir.to_path_buf();
    let issue = |what: &str, detail: String| {
        startup::StartupIssue::new(what, detail, Some(data_dir.as_path()))
    };
    crate::store::set_data_dir(data_dir.clone());
    diagnostics::init(&data_dir);
    let mut phases = crate::perf::Phases::new();
    let counters_before = crate::perf::Counters::now();
    // Windows: credentials stay on this PC instead of roaming with the user's profile (N-10).
    #[cfg(windows)]
    {
        crate::store::use_local_machine_credentials();
        if let Some(converted @ 1..) = crate::store::make_roaming_credentials_local() {
            diagnostics::info(&format!(
                "Moved {converted} saved sign-in entries from roaming to this PC only"
            ));
        }
    }
    // Account details, logs and sign-in site data stay out of iCloud and computer backups (N-09).
    #[cfg(target_os = "ios")]
    crate::platform::ios_backup::exclude_app_data_from_backup(&data_dir);
    phases.mark("platform prep");

    // Ensure a fresh install or reinstall starts clean without inheriting stale credentials.
    crate::store::ensure_clean_installation(&data_dir);

    // Seal plaintext credential files from earlier versions (Android only:
    // there is no platform cipher elsewhere, so this does nothing).
    #[cfg(target_os = "android")]
    let credential_upgrade = crate::store::upgrade_plaintext_credentials();
    phases.mark("install checks");
    let state = Arc::new(AppState::new(data_dir.clone()).map_err(|error| {
        issue(
            "AI Usage Tracker couldn't load its saved data. Nothing was deleted",
            error,
        )
    })?);
    phases.mark("load data");
    #[cfg(target_os = "android")]
    state.set_unprotected_credentials(
        credential_upgrade.failed,
        credential_upgrade.failed_accounts,
    );
    migrate_google_ai_studio_accounts(state.as_ref());
    // After the move above, so a moved account's label is compared with its new provider.
    normalize_legacy_text(state.as_ref());
    phases.mark("migrations");
    diagnostics::info(&format!(
        "Startup: saved data ready in {} ({}), {} after launch; {}; {} accounts",
        crate::perf::format_duration(phases.total()),
        phases.describe(),
        crate::perf::format_duration(crate::perf::since_start()),
        crate::perf::Counters::now()
            .since(counters_before)
            .describe(),
        state.store.list().len(),
    ));
    Ok(state)
}
