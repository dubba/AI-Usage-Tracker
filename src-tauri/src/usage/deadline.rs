//! One deadline for a whole account refresh.
//!
//! A refresh is never cut off in the middle of a request: dropping a request whose answer
//! carries a rotated refresh token would lose the token the provider just issued. Instead the
//! refresh runs inside a deadline, and providers that make many requests in a row (Google's
//! listings and metric queries) check it before starting the next one and stop with a transient
//! failure, so the last good usage stays. Each request is still bounded by the HTTP client's
//! own timeout.

use crate::providers::ProviderError;
use std::{future::Future, time::Instant};

tokio::task_local! {
    static REFRESH_DEADLINE: Instant;
}

/// Runs `future` (one account's provider calls) with `deadline` as its refresh deadline.
pub(crate) async fn with_refresh_deadline<F: Future>(deadline: Instant, future: F) -> F::Output {
    REFRESH_DEADLINE.scope(deadline, future).await
}

/// The deadline of the refresh running on this task, if any.
pub(crate) fn refresh_deadline() -> Option<Instant> {
    REFRESH_DEADLINE.try_with(|deadline| *deadline).ok()
}

/// A transient failure once the refresh deadline has passed, before starting another request.
pub(crate) fn check_refresh_deadline(what: &str) -> Result<(), ProviderError> {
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
        with_refresh_deadline(later, async {
            assert_eq!(refresh_deadline(), Some(later));
            assert!(check_refresh_deadline("Google").is_ok());
        })
        .await;

        let passed = Instant::now();
        with_refresh_deadline(passed, async {
            let error = check_refresh_deadline("Google").unwrap_err();
            assert!(error.to_string().contains("took too long"));
        })
        .await;
    }
}
