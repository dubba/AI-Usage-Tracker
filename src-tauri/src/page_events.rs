//! Tells the page that something it shows has changed, so it asks then instead of polling.
//!
//! The dashboard and sign-in events say only *that* something changed: the page reads the news
//! through its usual commands. On a phone the main WebView can be on a provider's sign-in page
//! when an event is sent, so neither event carries account details or sign-in messages. (No
//! pairing runs during a sign-in, so `pairing-status` carries the status.)

use crate::state::AppState;
use serde::Serialize;
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{sync::Notify, time::Instant};

/// Accounts, their order, groups or credential protection changed ([`SnapshotChanged`]).
pub(crate) const SNAPSHOT_CHANGED: &str = "snapshot-changed";
/// The sign-in under way has another status, or can go on once the page asks for it. No payload.
pub(crate) const LOGIN_STATUS_CHANGED: &str = "login-status-changed";
/// Sync Devices has another status (`PairingStatus`).
pub(crate) const PAIRING_STATUS: &str = "pairing-status";

/// A change is reported once no other has come for this long, so accounts whose refreshes finish
/// together are one event.
const QUIET: Duration = Duration::from_millis(300);
/// A long refresh wave still shows its results this often while it runs.
const MAX_DELAY: Duration = Duration::from_secs(3);

/// The payload of [`SNAPSHOT_CHANGED`]. A page whose snapshot has this version or a later one
/// already shows the change.
#[derive(Clone, Copy, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct SnapshotChanged {
    version: u64,
}

/// Counts the changes to what the dashboard snapshot is made of. Shared by the stores it is read
/// from; each records a change once it is in memory.
#[derive(Default)]
pub(crate) struct SnapshotChanges {
    version: AtomicU64,
    changed: Notify,
}

impl SnapshotChanges {
    pub(crate) fn record(&self) {
        self.version.fetch_add(1, Ordering::SeqCst);
        self.changed.notify_one();
    }

    /// The number of changes so far. Read it before reading the stores: what they then return has
    /// at least these changes.
    pub(crate) fn version(&self) -> u64 {
        self.version.load(Ordering::SeqCst)
    }

    /// Waits for a change, then until no other has come for `quiet` (but no longer than
    /// `max_delay`), and returns the version reached.
    async fn next(&self, quiet: Duration, max_delay: Duration) -> u64 {
        self.changed.notified().await;
        let latest = Instant::now() + max_delay;
        while Instant::now() < latest {
            let quiet = (Instant::now() + quiet).min(latest);
            if tokio::time::timeout_at(quiet, self.changed.notified())
                .await
                .is_err()
            {
                break;
            }
        }
        self.version()
    }
}

/// Sends the page its events for as long as the app runs.
pub(crate) async fn run(state: Arc<AppState>) {
    let snapshot = async {
        loop {
            let version = state.snapshot_changes.next(QUIET, MAX_DELAY).await;
            // Adding the first account or removing the last one starts or ends the background
            // refresh, and the person may leave the app right after.
            #[cfg(target_os = "android")]
            crate::background_refresh::update_schedule(&state);
            state.emit_to_page(SNAPSHOT_CHANGED, SnapshotChanged { version });
        }
    };
    let login = async {
        loop {
            state.pending_login.changed().await;
            state.emit_to_page(LOGIN_STATUS_CHANGED, ());
        }
    };
    let mut status = state.pairing.watch_status();
    let pairing = async {
        // Ends only with the sender, which `state` keeps.
        while status.changed().await.is_ok() {
            let now = status.borrow_and_update().clone();
            state.emit_to_page(PAIRING_STATUS, now);
        }
    };
    tokio::join!(snapshot, login, pairing);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORT: Duration = Duration::from_millis(50);
    const LONG: Duration = Duration::from_secs(30);

    #[tokio::test]
    async fn changes_that_come_together_are_one_event() {
        let changes = SnapshotChanges::default();
        for _ in 0..3 {
            changes.record();
        }
        assert_eq!(changes.next(SHORT, LONG).await, 3);
        // Nothing left over: the next event waits for the next change.
        let more = tokio::time::timeout(SHORT * 4, changes.next(SHORT, LONG)).await;
        assert!(more.is_err());
        changes.record();
        assert_eq!(changes.next(SHORT, LONG).await, 4);
    }

    #[tokio::test]
    async fn a_long_wave_still_reports_while_it_runs() {
        let changes = Arc::new(SnapshotChanges::default());
        let wave = tokio::spawn({
            let changes = changes.clone();
            async move {
                loop {
                    changes.record();
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
        });
        // Never quiet for this long, so only the longest delay ends the wait.
        let next = changes.next(LONG, SHORT * 4);
        let version = tokio::time::timeout(LONG, next).await.expect("reported");
        assert!(version > 1);
        wave.abort();
    }
}
