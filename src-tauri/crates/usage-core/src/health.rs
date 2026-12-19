//! What the app makes of an account's stored state: its health (the card's status chip, the
//! sidebar alerts, "needs attention"), how far a Google AI Studio account's Cloud usage setup has
//! got, and the status the local API reports.
//!
//! Health and the Google setup are sent with every account (`Account`'s `Serialize` in
//! `model.rs`), so the frontend shows them and never works them out itself.

use crate::model::{Account, Provider, UsageFreshness};
use chrono::{DateTime, TimeDelta, Utc};
use serde::Serialize;

/// The `source` strings of a Google AI Studio usage snapshot (written by the app's
/// `providers/google_ai_studio`).
/// An API key that works but has no quota data.
pub const SOURCE_MODELS_ONLY: &str = "google_ai_studio_model_access";
/// Cloud Monitoring is set up and the first quota data is still on its way.
pub const SOURCE_MONITORING_WAITING: &str = "google_ai_studio_monitoring_waiting";
/// Quota windows read from Cloud Monitoring.
pub const SOURCE_MONITORING: &str = "google_ai_studio_cloud_monitoring";

/// The one state an account's card reports, worst first: the first that applies wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum AccountHealth {
    /// The provider stopped accepting the saved sign-in: only signing in again fixes it.
    SignedOut,
    /// The last refresh failed and older usage is still shown.
    OutOfDate,
    /// A refresh failed before any usage loaded.
    RefreshFailed,
    /// A Google AI Studio key that works but has no quota data. Not refreshed on a schedule.
    KeyOnly,
    /// A Google AI Studio account whose quota windows are not in yet.
    Setup,
    /// No usage yet, or the provider reports none.
    Inactive,
    Live,
}

impl AccountHealth {
    pub fn of(account: &Account) -> Self {
        let freshness = account.last_usage.as_ref().map(|usage| &usage.freshness);
        let google = GoogleSetup::of(account);
        if signed_out(account) {
            Self::SignedOut
        } else if freshness == Some(&UsageFreshness::Stale) {
            Self::OutOfDate
        } else if account.last_error.is_some() {
            Self::RefreshFailed
        } else if google == Some(GoogleSetup::KeyOnly) {
            Self::KeyOnly
        } else if google.is_some_and(|setup| setup != GoogleSetup::Ready) {
            Self::Setup
        } else if matches!(freshness, None | Some(UsageFreshness::Unavailable)) {
            Self::Inactive
        } else {
            Self::Live
        }
    }
}

/// How far a Google AI Studio account's Cloud usage setup has got, from its last usage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum GoogleSetup {
    /// The key works; Cloud usage is not connected.
    KeyOnly,
    /// Cloud usage is connected and its first quota data is on its way.
    Waiting,
    /// Quota windows with a value were read from Cloud Monitoring.
    Ready,
    /// No usage yet, or Cloud Monitoring returned no quota windows.
    Unknown,
}

impl GoogleSetup {
    /// `None` for an account of another provider.
    pub fn of(account: &Account) -> Option<Self> {
        if account.provider != Provider::GoogleAiStudio {
            return None;
        }
        let Some(usage) = account.last_usage.as_ref() else {
            return Some(Self::Unknown);
        };
        Some(match usage.source.as_str() {
            SOURCE_MODELS_ONLY => Self::KeyOnly,
            SOURCE_MONITORING_WAITING => Self::Waiting,
            SOURCE_MONITORING
                if usage
                    .windows
                    .iter()
                    .any(|window| window.remaining_percent.is_some()) =>
            {
                Self::Ready
            }
            _ => Self::Unknown,
        })
    }
}

/// Whether the scheduled refresh includes this account. Not one that must sign in again (the
/// refresh cannot succeed) or a Google AI Studio key without Cloud usage (there is nothing to
/// refresh until it is connected). A refresh the person starts still includes it.
pub fn refreshes_on_schedule(account: &Account) -> bool {
    !account.auth_required && GoogleSetup::of(account) != Some(GoogleSetup::KeyOnly)
}

/// When this account's scheduled refresh falls due: one `interval` after it was last refreshed
/// or last failed to refresh (`last_failed`, kept in memory by the refresh backoff), whichever is
/// later. A failed refresh leaves the stored time alone, so without it a failing account would be
/// due again at once. `None` means due now: never refreshed nor tried, or a stored time that does
/// not parse.
pub fn refresh_due_at(
    account: &Account,
    interval: TimeDelta,
    last_failed: Option<DateTime<Utc>>,
) -> Option<DateTime<Utc>> {
    let fetched = account
        .last_usage
        .as_ref()
        .and_then(|usage| DateTime::parse_from_rfc3339(&usage.fetched_at).ok())
        .map(|fetched| fetched.with_timezone(&Utc));
    let last = fetched.into_iter().chain(last_failed).max()?;
    Some(
        last.checked_add_signed(interval)
            .unwrap_or(DateTime::<Utc>::MAX_UTC),
    )
}

/// How far ahead a scheduled refresh also takes accounts that are nearly due: a quarter of the
/// interval, at most two minutes. Accounts refreshed a few seconds apart then stay in one wave
/// instead of each starting its own a tick later.
pub fn refresh_wave_slack(interval: TimeDelta) -> TimeDelta {
    (interval / 4)
        .min(TimeDelta::minutes(2))
        .max(TimeDelta::zero())
}

/// The accounts a scheduled refresh at `now` refreshes. None when no account the schedule
/// includes is due at `now`; when one is, every included account due within
/// [`refresh_wave_slack`] of `now` joins it. Failure backoff is applied by the caller.
pub fn accounts_due_for_refresh<'a>(
    accounts: impl IntoIterator<Item = &'a Account>,
    interval: TimeDelta,
    now: DateTime<Utc>,
    last_failed: impl Fn(&str) -> Option<DateTime<Utc>>,
) -> Vec<&'a Account> {
    let due: Vec<(&Account, Option<DateTime<Utc>>)> = accounts
        .into_iter()
        .filter(|account| refreshes_on_schedule(account))
        .map(|account| {
            let due_at = refresh_due_at(account, interval, last_failed(&account.id));
            (account, due_at)
        })
        .collect();
    let is_due_by =
        |due_at: Option<DateTime<Utc>>, by: DateTime<Utc>| due_at.is_none_or(|at| at <= by);
    if !due.iter().any(|(_, due_at)| is_due_by(*due_at, now)) {
        return Vec::new();
    }
    let wave_end = now
        .checked_add_signed(refresh_wave_slack(interval))
        .unwrap_or(now);
    due.into_iter()
        .filter(|(_, due_at)| is_due_by(*due_at, wave_end))
        .map(|(account, _)| account)
        .collect()
}

/// The provider stopped accepting this account's saved sign-in.
fn signed_out(account: &Account) -> bool {
    account.auth_required
        || account
            .last_usage
            .as_ref()
            .is_some_and(|usage| usage.freshness == UsageFreshness::AuthRequired)
}

#[cfg(test)]
mod tests;
