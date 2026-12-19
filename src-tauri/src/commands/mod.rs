//! Tauri commands, grouped by what they act on. Each is registered by name in
//! `generate_handler!` (`lib.rs`), listed in `build.rs`, and granted in `capabilities/`;
//! moving one between modules changes none of that.

pub mod accounts;
pub mod alerts;
pub mod auth;
pub mod buckets;
pub mod error;
pub mod history;
pub mod pairing;
pub mod settings;
pub mod system;

use crate::limits;
use error::{CommandError, CommandResult, ErrorCode};

/// Runs a command's file work on the blocking thread pool. A synchronous command runs on the
/// thread that delivers the page's messages (the main thread on macOS), where a file write stalls
/// the window; an async command's own code runs on the async workers, which file work should not
/// hold either.
pub(crate) async fn on_blocking_thread<T: Send + 'static>(
    work: impl FnOnce() -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| CommandError::new(ErrorCode::Internal, "The request stopped unexpectedly."))?
}

pub(crate) fn validate_label(label: &str) -> Result<String, String> {
    let label = label.trim();
    if label.is_empty() {
        return Err("Account label is required.".into());
    }
    if label.chars().count() > limits::MAX_LABEL_CHARS {
        return Err(format!(
            "Account label must be {} characters or fewer.",
            limits::MAX_LABEL_CHARS
        ));
    }
    Ok(label.to_string())
}
