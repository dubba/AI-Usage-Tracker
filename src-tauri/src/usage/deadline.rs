//! One deadline for a whole account refresh.
//!
//! A refresh is never cut off in the middle of a request: dropping a request whose answer
//! carries a rotated refresh token would lose the token the provider just issued. Instead the
//! refresh runs inside a deadline, and providers that make many requests in a row (Google's
//! listings and metric queries) check it before starting the next one and stop with a transient
//! failure, so the last good usage stays. Each request is still bounded by the HTTP client's
//! own timeout.
//!
//! A phone's background refresh can also be told to stop early ([`StopSignal`]), with the same
//! rule: nothing new starts, and a request already sent is left to finish.

use crate::providers::ProviderError;
use std::{future::Future, sync::Arc, time::Instant};

tokio::task_local! {
    static REFRESH_DEADLINE: Instant;
    static REFRESH_STOP: StopSignal;
}

/// Tells a wave of refreshes to start nothing more. Clones share the signal; the default one is
/// never sent.
#[derive(Clone, Debug, Default)]
pub(crate) struct StopSignal(Arc<tokio::sync::watch::Sender<bool>>);

impl StopSignal {
    #[cfg(any(target_os = "android", target_os = "ios", test))]
    pub(crate) fn stop(&self) {
        self.0.send_replace(true);
    }

    pub(crate) fn is_stopped(&self) -> bool {
        *self.0.borrow()
    }

    /// Returns once [`stop`](Self::stop) has been called, before or after this call.
    pub(crate) async fn stopped(&self) {
        // The sender lives in `self`, so this cannot end any other way.
        let _ = self.0.subscribe().wait_for(|stopped| *stopped).await;
    }
}

/// Runs `future` (one account's provider calls) with `deadline` as its refresh deadline and
/// `stop` as the signal that may end it sooner.
pub(crate) async fn with_refresh_deadline<F: Future>(
    deadline: Instant,
    stop: StopSignal,
    future: F,
) -> F::Output {
    REFRESH_DEADLINE
        .scope(deadline, REFRESH_STOP.scope(stop, future))
        .await
}

/// The deadline of the refresh running on this task, if any.
pub(crate) fn refresh_deadline() -> Option<Instant> {
    REFRESH_DEADLINE.try_with(|deadline| *deadline).ok()
}

/// A transient failure once the refresh deadline has passed or the refresh was told to stop,
/// before starting another request.
pub(crate) fn check_refresh_deadline(what: &str) -> Result<(), ProviderError> {
    if REFRESH_STOP.try_with(StopSignal::is_stopped) == Ok(true) {
        return Err(ProviderError::Transient(format!(
            "{what} was still answering when the background refresh ended. Cached usage is being kept."
        )));
    }
    match refresh_deadline() {
        Some(deadline) if Instant::now() >= deadline => Err(ProviderError::Transient(format!(
            "{what} took too long to answer. Cached usage is being kept."
        ))),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn the_deadline_is_seen_only_inside_its_refresh() {
        assert!(refresh_deadline().is_none());
        assert!(check_refresh_deadline("Google").is_ok());

        let later = Instant::now() + Duration::from_secs(60);
        with_refresh_deadline(later, StopSignal::default(), async {
            assert_eq!(refresh_deadline(), Some(later));
            assert!(check_refresh_deadline("Google").is_ok());
        })
        .await;

        let passed = Instant::now();
        with_refresh_deadline(passed, StopSignal::default(), async {
            let error = check_refresh_deadline("Google").unwrap_err();
            assert!(error.to_string().contains("took too long"));
        })
        .await;
    }

    #[tokio::test]
    async fn a_stopped_refresh_starts_no_further_request() {
        let stop = StopSignal::default();
        let later = Instant::now() + Duration::from_secs(60);
        with_refresh_deadline(later, stop.clone(), async {
            assert!(check_refresh_deadline("Google").is_ok());
            stop.stop();
            assert!(check_refresh_deadline("Google").is_err());
        })
        .await;
        // Asked for after the fact, it returns at once.
        stop.stopped().await;
        assert!(!StopSignal::default().is_stopped());
    }
}
