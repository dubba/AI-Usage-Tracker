use crate::{state::AppState, usage};
use chrono::Utc;
use std::{sync::Arc, time::Duration};

/// How early a scheduled background run may start and still count as due.
/// Android runs periodic work at its own pace, a little before or after the
/// period, and a run skipped for being a minute early would wait a whole period.
/// The background run asks which accounts are due this much later than now.
#[cfg(any(target_os = "android", target_os = "ios", test))]
pub(crate) const BACKGROUND_DUE_SLACK: Duration = Duration::from_secs(2 * 60);

/// Runs `future` to completion from a thread that is not part of the async runtime
/// (the Android worker thread, the iOS task thread), giving up after `timeout`.
/// Returns false when it gave up. The timer is created inside the runtime: building
/// `tokio::time::timeout` out here panics, because a timer needs a running runtime.
#[cfg(any(target_os = "android", target_os = "ios", test))]
pub(crate) fn block_on_with_timeout<F: std::future::Future>(timeout: Duration, future: F) -> bool {
    tauri::async_runtime::block_on(async { tokio::time::timeout(timeout, future).await.is_ok() })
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

    #[test]
    fn block_on_with_timeout_works_from_a_plain_thread() {
        assert!(block_on_with_timeout(Duration::from_secs(5), async {}));
        assert!(!block_on_with_timeout(
            Duration::from_millis(20),
            std::future::pending::<()>()
        ));
    }

    #[test]
    fn credentials_look_readable_when_any_account_loads() {
        let ids = ["a".to_string(), "b".to_string()];
        assert!(credentials_look_readable(&ids, |id| id == "b"));
        assert!(!credentials_look_readable(&ids, |_| false));
        assert!(credentials_look_readable(&[], |_| false));
    }
}
