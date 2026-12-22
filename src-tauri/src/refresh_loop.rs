#[cfg(any(target_os = "android", target_os = "ios", test))]
use crate::usage::StopSignal;
use crate::{state::AppState, usage};
use chrono::Utc;
use std::{sync::Arc, time::Duration};

/// How early a scheduled background run may start and still count as due.
/// Android runs periodic work somewhere in the last `FLEX_MINUTES` (5) of each period
/// (`BackgroundRefreshWorker.kt`), so two runs can be that much closer than the refresh
/// interval, and a run skipped for being early would wait a whole period.
/// The background run asks which accounts are due this much later than now.
#[cfg(any(target_os = "android", target_os = "ios", test))]
pub(crate) const BACKGROUND_DUE_SLACK: Duration = Duration::from_secs(6 * 60);

/// Neither phone system runs background work more often than this.
#[cfg(any(target_os = "android", target_os = "ios", test))]
const MIN_BACKGROUND_MINUTES: u64 = 15;

/// How many minutes apart the phone's background runs should be: the refresh interval in
/// Settings, or `None` when no account would be refreshed (there is none, or every one must sign
/// in again), so the phone is not woken for nothing.
#[cfg(any(target_os = "android", target_os = "ios", test))]
pub(crate) fn background_period_minutes(state: &AppState) -> Option<u64> {
    let refreshes = crate::health::refreshes_on_schedule;
    state.store.list().iter().any(refreshes).then(|| {
        state
            .settings
            .account_refresh_minutes()
            .max(MIN_BACKGROUND_MINUTES)
    })
}

/// Runs `refresh` from a thread that is not part of the async runtime (the Android worker
/// thread, the iOS task thread). Returns true when it finished.
///
/// When `stop` is sent this returns at once: the phone wants the run over. After `timeout` it
/// sends `stop` itself, so `refresh` starts nothing more, and waits up to `grace` for what is
/// running to finish and save.
#[cfg(any(target_os = "android", target_os = "ios", test))]
pub(crate) fn block_on_refresh<F: std::future::Future>(
    timeout: Duration,
    grace: Duration,
    stop: &StopSignal,
    refresh: F,
) -> bool {
    tauri::async_runtime::block_on(async {
        tokio::pin!(refresh);
        tokio::select! {
            _ = &mut refresh => return true,
            () = stop.stopped() => return false,
            () = tokio::time::sleep(timeout) => {}
        }
        stop.stop();
        let _ = tokio::time::timeout(grace, refresh).await;
        false
    })
}

/// Whether a background run can read the saved sign-ins at all. A phone that is
/// locked, or whose secure storage is not ready, fails every read; refreshing
/// then would mark each account as failed for a reason the user cannot fix, so
/// the run is skipped. With no accounts there is nothing to read.
#[cfg(any(target_os = "android", target_os = "ios", test))]
pub(crate) fn credentials_look_readable(
    account_ids: &[String],
    can_read: impl Fn(&str) -> bool,
) -> bool {
    account_ids.is_empty() || account_ids.iter().any(|id| can_read(id))
}

/// How often the refresh loop re-checks the wall clock. `tokio::time::sleep`
/// runs on a monotonic clock that stops while the device is suspended, so a
/// single long sleep can overshoot the configured interval by however long the
/// machine slept. Short ticks bound that lateness.
pub(crate) const REFRESH_POLL_TICK: Duration = Duration::from_secs(30);

/// How long after launch the first check waits, so the first snapshot paints before any provider
/// is asked.
const LAUNCH_DELAY: Duration = Duration::from_secs(2);

/// The app's one refresh schedule. Launch, the timer, a resumed or focused window, a new interval
/// and a Sync Devices import all only ask it to check; each check refreshes just the accounts that
/// are due and not backing off (`usage::refresh_due`). Only "Refresh all" refreshes everything.
pub(crate) async fn run_account_refresh_loop(state: Arc<AppState>) {
    tokio::time::sleep(LAUNCH_DELAY).await;
    loop {
        // Returns at once unless a sign-in is still stored unencrypted.
        crate::commands::accounts::retry_credential_sealing(&state).await;
        #[cfg(target_os = "android")]
        crate::background_refresh::update_schedule(&state);
        usage::refresh_due(state.clone(), Utc::now()).await;
        tokio::select! {
            _ = tokio::time::sleep(REFRESH_POLL_TICK) => {}
            _ = state.wait_for_refresh_check() => {}
            // A new interval changes which accounts are due.
            _ = state.settings.wait_for_refresh_schedule_change() => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(30);

    #[test]
    fn a_background_run_works_from_a_plain_thread() {
        let stop = StopSignal::default();
        assert!(block_on_refresh(LONG, LONG, &stop, async {}));
        assert!(!stop.is_stopped());
    }

    #[test]
    fn a_background_run_past_its_time_stops_and_lets_running_refreshes_save() {
        let stop = StopSignal::default();
        let saved = std::sync::atomic::AtomicBool::new(false);
        let refresh = async {
            stop.stopped().await;
            tokio::time::sleep(Duration::from_millis(20)).await;
            saved.store(true, std::sync::atomic::Ordering::SeqCst);
        };
        let short = Duration::from_millis(20);
        assert!(!block_on_refresh(short, LONG, &stop, refresh));
        assert!(saved.load(std::sync::atomic::Ordering::SeqCst));
        // One that never finishes only gets the grace period.
        let stuck = std::future::pending::<()>();
        assert!(!block_on_refresh(
            short,
            short,
            &StopSignal::default(),
            stuck
        ));
    }

    /// iOS gives a few seconds' notice before it kills an app that is still working.
    #[test]
    fn a_background_run_the_phone_ends_returns_at_once() {
        let stop = StopSignal::default();
        std::thread::scope(|scope| {
            let run = scope.spawn(|| {
                block_on_refresh(LONG, LONG, &stop, std::future::pending::<()>());
                std::time::Instant::now()
            });
            std::thread::sleep(Duration::from_millis(50));
            let asked = std::time::Instant::now();
            stop.stop();
            let ended = run.join().unwrap();
            assert!(ended.duration_since(asked) < Duration::from_millis(200));
        });
    }

    #[test]
    fn background_runs_follow_the_accounts_and_the_refresh_interval() {
        let temp = tempfile::tempdir().unwrap();
        let state = AppState::new(temp.path().to_path_buf()).unwrap();
        assert_eq!(background_period_minutes(&state), None, "no accounts");

        let mut account = crate::model::Account {
            id: "schedule".into(),
            ..crate::model::Account::for_test()
        };
        state.store.upsert(account.clone()).unwrap();
        for (setting, period) in [(5, 15), (15, 15), (60, 60)] {
            state.settings.set_account_refresh_minutes(setting).unwrap();
            assert_eq!(background_period_minutes(&state), Some(period));
        }

        account.auth_required = true;
        state.store.upsert(account).unwrap();
        assert_eq!(background_period_minutes(&state), None, "signed out");
        state.store.remove("schedule").unwrap();
        assert_eq!(background_period_minutes(&state), None);
    }

    #[test]
    fn credentials_look_readable_when_any_account_loads() {
        let ids = ["a".to_string(), "b".to_string()];
        assert!(credentials_look_readable(&ids, |id| id == "b"));
        assert!(!credentials_look_readable(&ids, |_| false));
        assert!(credentials_look_readable(&[], |_| false));
    }
}
