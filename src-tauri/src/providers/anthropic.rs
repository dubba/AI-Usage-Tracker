use super::limit_resets::{self, RedeemOutcome};
use super::{
    body_too_large, classify_status,
    oauth_refresh::{
        refresh_oauth_secret, IdToken, InvalidGrant, Lifetime, RefreshBody, RefreshRequest,
    },
    read_capped_text, with_fresh_secret, CappedBodyError, Forbidden, ProviderError, ProviderUsage,
    StatusPolicy, MAX_PROVIDER_BODY_BYTES,
};
use crate::{
    model::{Account, OAuthSecret, ProviderSecret, UsageWindow},
    state::AppState,
};
use reqwest::{header::RETRY_AFTER, StatusCode};
use serde::Deserialize;
use serde_json::Value;

/// `cedar_ember=1` asks for saved limit resets. The spend-skip flag stays off:
/// it clears `extra_usage`, which the card already shows.
pub(crate) const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage?cedar_ember=1";
/// Grants are only returned when the usage request identifies as Claude Code.
pub(crate) const CLAUDE_CLI_USER_AGENT: &str = "claude-cli/2.1.304 (external, cli)";
const RESET_URL_PREFIX: &str = "https://api.anthropic.com/api/organizations/";
const PROFILE_URL: &str = "https://api.anthropic.com/api/oauth/profile";
const LEGACY_PROFILE_URL: &str = "https://api.anthropic.com/api/auth/oauth/profile";
/// The OAuth client and token endpoint, shared with sign-in (`oauth.rs`) so a login and a
/// later refresh always talk to the same one.
pub(crate) const TOKEN_URL: &str = "https://platform.claude.com/v1/oauth/token";
pub(crate) const CLIENT_ID: &str = "9d1c250a-e61b-44d9-88ed-5944d1962f5e";
const OAUTH_BETA: &str = "oauth-2025-04-20";

#[derive(Clone, Debug, Deserialize)]
struct RawWindow {
    utilization: Option<f64>,
    #[serde(alias = "resetsAt")]
    resets_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawExtraUsage {
    utilization: Option<f64>,
    spent_usd: Option<f64>,
    limit_usd: Option<f64>,
    resets_at: Option<String>,
    is_enabled: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawLimitScopeModel {
    display_name: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawLimitScope {
    model: Option<RawLimitScopeModel>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawLimit {
    kind: Option<String>,
    percent: Option<f64>,
    resets_at: Option<String>,
    scope: Option<RawLimitScope>,
}

#[derive(Debug, Deserialize)]
struct RawUsage {
    five_hour: Option<RawWindow>,
    seven_day: Option<RawWindow>,
    #[serde(
        alias = "seven_day_overage_included",
        alias = "seven_day_fable",
        alias = "fable",
        alias = "fable_only",
        alias = "seven_day_fable_only",
        alias = "fable_weekly",
        alias = "seven_day_fable_weekly",
        alias = "7d_oi"
    )]
    seven_day_fable: Option<RawWindow>,
    extra_usage: Option<RawExtraUsage>,
    #[serde(default)]
    limits: Vec<RawLimit>,
    /// Saved limit resets. A missing or unexpected shape must not fail the usage parse.
    #[serde(default)]
    cedar_ember: Option<Value>,
    #[serde(flatten, default)]
    other_windows: std::collections::HashMap<String, Value>,
}

pub async fn refresh(
    app: &AppState,
    account: &Account,
    secret: OAuthSecret,
) -> Result<(ProviderUsage, OAuthSecret), ProviderError> {
    // The profile is fetched beside the usage, with the same token, instead of after it: one
    // round trip less per refresh. A profile failure falls back to the stored values below.
    let ((raw, profile), secret) = with_fresh_secret(
        account,
        secret,
        ProviderSecret::Anthropic,
        |secret| Box::pin(async move { refresh_secret(app, &secret).await }),
        |secret| {
            Box::pin(async move {
                let (usage, profile) = tokio::join!(
                    call_usage(app, &secret),
                    fetch_profile(app, &secret.access_token)
                );
                usage.map(|usage| (usage, profile.ok()))
            })
        },
    )
    .await?;

    let windows = windows_from_raw(&raw);
    // A reply whose windows carry no percentage at all (empty objects, or
    // reset dates only) is not a reading. Saving it would replace the last
    // good numbers with a "live" snapshot that shows nothing, so it is a
    // transient failure and the last numbers stay, marked stale (L-88).
    if !has_a_reading(&windows) {
        return Err(ProviderError::Transient(
            "Anthropic returned no usable usage windows.".into(),
        ));
    }

    // Fetched every refresh so plan changes (upgrade, downgrade, lapse) are
    // picked up; failures fall back to the stored values below.
    let email = profile
        .as_ref()
        .and_then(email_from_profile)
        .or_else(|| account.email.clone());
    let provider_account_id = profile
        .as_ref()
        .and_then(account_id_from_profile)
        .or_else(|| account.provider_account_id.clone());
    let plan = profile
        .as_ref()
        .and_then(plan_from_profile)
        .or_else(|| account.plan.clone());

    let credits_usd =
        raw.extra_usage
            .as_ref()
            .and_then(|extra| match (extra.limit_usd, extra.spent_usd) {
                (Some(limit), Some(spent)) => Some((limit - spent).max(0.0)),
                _ => None,
            });

    let parsed_resets =
        limit_resets::from_cedar_ember(raw.cedar_ember.as_ref(), chrono::Utc::now());
    if let Some(block) = raw.cedar_ember.as_ref() {
        // Logged when it changes, not on every refresh: it used to fill most of the log.
        crate::diagnostics::info_on_change(
            &format!("anthropic-limit-resets:{}", account.id),
            &limit_reset_summary(block, parsed_resets.len()),
        );
    }

    Ok((
        ProviderUsage {
            plan,
            email,
            provider_account_id,
            windows,
            credits_usd,
            unlimited_credits: false,
            source: "anthropic_oauth_usage".into(),
            limit_resets: parsed_resets,
        },
        secret,
    ))
}

async fn call_usage(app: &AppState, secret: &OAuthSecret) -> Result<RawUsage, ProviderError> {
    let response = app
        .client
        .get(USAGE_URL)
        .bearer_auth(&secret.access_token)
        .header("Accept", "application/json")
        .header("anthropic-beta", OAUTH_BETA)
        .header("User-Agent", CLAUDE_CLI_USER_AGENT)
        .send()
        .await
        .map_err(|error| {
            ProviderError::Transient(format!(
                "Anthropic usage request failed: {}.",
                super::transport_failure(&error)
            ))
        })?;
    let status = response.status();
    let retry_after = response
        .headers()
        .get(RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let body = match read_capped_text(response, MAX_PROVIDER_BODY_BYTES).await {
        Ok(body) => body,
        Err(CappedBodyError::TooLarge) => return Err(body_too_large("Anthropic")),
        Err(CappedBodyError::Unreadable(reason)) => {
            return Err(ProviderError::Transient(format!(
                "Unable to read the Anthropic usage response: {reason}."
            )))
        }
    };

    if let Some(error) = usage_status_error(status, retry_after) {
        return Err(error);
    }
    serde_json::from_str(&body)
        .map_err(|_| ProviderError::Transient("Anthropic returned incompatible usage data.".into()))
}

/// Maps a non-success usage response to a provider error. Only 401 means the
/// credentials are rejected. 403 is also what Anthropic's edge returns for
/// bot challenges and regional blocks, so it must stay transient: treating it
/// as an auth failure suspends the account until the user signs in again.
fn usage_status_error(status: StatusCode, retry_after: Option<String>) -> Option<ProviderError> {
    classify_status(
        "Anthropic",
        status,
        retry_after.as_deref(),
        &StatusPolicy::usage(
            "Anthropic",
            Forbidden::Transient("Anthropic denied the usage request. Cached usage is being kept."),
        ),
    )
}

async fn refresh_secret(
    app: &AppState,
    secret: &OAuthSecret,
) -> Result<OAuthSecret, ProviderError> {
    refresh_oauth_secret(
        RefreshRequest {
            client: &app.no_redirect_client,
            provider: "Anthropic",
            url: TOKEN_URL,
            body: RefreshBody::Json(serde_json::json!({
                "grant_type": "refresh_token",
                "client_id": CLIENT_ID,
                "refresh_token": secret.refresh_token,
            })),
            invalid_grant: InvalidGrant::AnyStatus,
            lifetime: Lifetime::DefaultsToOneHour,
            id_token: IdToken::KeepCurrent,
        },
        secret,
    )
    .await
}

async fn fetch_profile(app: &AppState, access_token: &str) -> Result<Value, ProviderError> {
    match fetch_profile_url(app, access_token, PROFILE_URL).await {
        Ok(profile) => Ok(profile),
        Err(_) => fetch_profile_url(app, access_token, LEGACY_PROFILE_URL).await,
    }
}

async fn fetch_profile_url(
    app: &AppState,
    access_token: &str,
    url: &str,
) -> Result<Value, ProviderError> {
    let response = app
        .client
        .get(url)
        .bearer_auth(access_token)
        .header("Accept", "application/json")
        .header("anthropic-beta", OAUTH_BETA)
        .send()
        .await
        .map_err(|_| ProviderError::Transient("Anthropic profile request failed.".into()))?;
    if !response.status().is_success() {
        return Err(ProviderError::Transient(format!(
            "Anthropic profile request returned {}.",
            response.status()
        )));
    }
    let body = match read_capped_text(response, MAX_PROVIDER_BODY_BYTES).await {
        Ok(body) => body,
        Err(CappedBodyError::TooLarge) => return Err(body_too_large("Anthropic")),
        Err(CappedBodyError::Unreadable(_)) => {
            return Err(ProviderError::Transient(
                "Invalid Anthropic profile response.".into(),
            ))
        }
    };
    serde_json::from_str(&body)
        .map_err(|_| ProviderError::Transient("Invalid Anthropic profile response.".into()))
}

fn windows_from_raw(raw: &RawUsage) -> Vec<UsageWindow> {
    let mut windows = Vec::new();
    push_window(
        &mut windows,
        "five_hour",
        "5 hour",
        raw.five_hour.as_ref(),
        Some(crate::model::FIVE_HOUR_WINDOW_SECONDS),
    );
    push_window(
        &mut windows,
        "weekly",
        "Weekly",
        raw.seven_day.as_ref(),
        Some(crate::model::WEEKLY_WINDOW_SECONDS),
    );
    let fable_window = raw
        .seven_day_fable
        .clone()
        .or_else(|| {
            raw.limits.iter().find_map(|limit| {
                let name = limit
                    .scope
                    .as_ref()
                    .and_then(|s| s.model.as_ref())
                    .and_then(|m| m.display_name.as_deref());
                let is_fable = name.is_some_and(|n| n.eq_ignore_ascii_case("fable"))
                    || limit
                        .kind
                        .as_deref()
                        .is_some_and(|k| k.contains("fable") || k.contains("overage_included"));
                if is_fable {
                    Some(RawWindow {
                        utilization: limit.percent,
                        resets_at: limit.resets_at.clone(),
                    })
                } else {
                    None
                }
            })
        })
        .or_else(|| {
            raw.other_windows.iter().find_map(|(key, val)| {
                let lower = key.to_ascii_lowercase();
                if lower.contains("fable") || lower.contains("overage_included") || lower == "7d_oi"
                {
                    serde_json::from_value::<RawWindow>(val.clone()).ok()
                } else {
                    None
                }
            })
        });
    if let Some(fable) = fable_window.as_ref() {
        if fable.utilization.is_some() || fable.resets_at.is_some() {
            push_window(
                &mut windows,
                "seven_day_fable",
                "Fable · Weekly",
                Some(fable),
                Some(crate::model::WEEKLY_WINDOW_SECONDS),
            );
        }
    }
    if let Some(extra) = raw.extra_usage.as_ref() {
        if extra.is_enabled.unwrap_or(true) && extra.utilization.is_some() {
            let utilization = extra.utilization.unwrap_or_default().clamp(0.0, 100.0);
            windows.push(UsageWindow {
                id: "extra_usage".into(),
                label: "Extra usage".into(),
                used_percent: Some(utilization),
                remaining_percent: Some((100.0 - utilization).max(0.0)),
                resets_at: extra.resets_at.clone(),
                window_seconds: None,
                kind: None,
            });
        }
    }
    windows
}

/// Whether at least one window says how much is used.
fn has_a_reading(windows: &[UsageWindow]) -> bool {
    windows
        .iter()
        .any(|window| window.used_percent.is_some_and(f64::is_finite))
}

fn push_window(
    windows: &mut Vec<UsageWindow>,
    id: &str,
    label: &str,
    raw: Option<&RawWindow>,
    window_seconds: Option<u64>,
) {
    let Some(raw) = raw else { return };
    // An empty object says nothing about this window.
    if raw.utilization.is_none() && raw.resets_at.is_none() {
        return;
    }
    let used = raw.utilization.map(|value| value.clamp(0.0, 100.0));
    windows.push(UsageWindow {
        id: id.into(),
        label: label.into(),
        used_percent: used,
        remaining_percent: used.map(|value| (100.0 - value).max(0.0)),
        resets_at: raw.resets_at.clone(),
        window_seconds,
        kind: None,
    });
}

fn non_empty_str(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn account_object(value: &Value) -> Option<&Value> {
    value.get("account")
}

pub(crate) fn email_from_profile(value: &Value) -> Option<String> {
    let account = account_object(value);
    non_empty_str(account.and_then(|account| account.get("email")))
        .or_else(|| non_empty_str(account.and_then(|account| account.get("email_address"))))
        .or_else(|| non_empty_str(value.get("email")))
        .or_else(|| non_empty_str(value.get("email_address")))
        .or_else(|| non_empty_str(value.get("account_email")))
}

pub(crate) fn account_id_from_profile(value: &Value) -> Option<String> {
    let account = account_object(value);
    non_empty_str(account.and_then(|account| account.get("uuid")))
        .or_else(|| non_empty_str(account.and_then(|account| account.get("account_id"))))
        .or_else(|| non_empty_str(account.and_then(|account| account.get("id"))))
        .or_else(|| non_empty_str(value.get("account_id")))
        .or_else(|| non_empty_str(value.get("account_uuid")))
}

/// Normalizes an Anthropic profile into a plan id (`claude_pro`,
/// `claude_max_5x`, `claude_max_20x`, `claude_team`, `claude_enterprise`,
/// `free`). Returns `None` when the profile carries no recognizable plan
/// signal, so callers keep the last known plan instead of guessing.
///
/// `rate_limit_tier` alone is not a plan: Pro and Free accounts both report
/// `default_claude_ai`, so it is only used to tell Max 5x from Max 20x.
pub(crate) fn plan_from_profile(value: &Value) -> Option<String> {
    let plan = [
        "organization_type",
        "subscription_type",
        "subscription_tier",
        "plan",
    ]
    .iter()
    .flat_map(|key| collect_strings(value, key))
    .find_map(|text| classify_plan(&text))
    .or_else(|| {
        if find_bool(value, "has_claude_max") == Some(true) {
            Some("claude_max")
        } else if find_bool(value, "has_claude_pro") == Some(true) {
            Some("claude_pro")
        } else {
            None
        }
    })
    .or_else(|| {
        let has_max = find_bool(value, "has_claude_max")?;
        let has_pro = find_bool(value, "has_claude_pro")?;
        (!has_max && !has_pro).then_some("free")
    })?;
    if plan == "claude_max" {
        let tier = collect_strings(value, "rate_limit_tier")
            .iter()
            .find_map(|text| classify_plan(text).filter(|plan| plan.starts_with("claude_max_")));
        return Some(tier.unwrap_or(plan).to_string());
    }
    Some(plan.to_string())
}

fn classify_plan(text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("max") {
        if lower.contains("20x") || lower.contains("200") {
            Some("claude_max_20x")
        } else if lower.contains("5x") || lower.contains("100") {
            Some("claude_max_5x")
        } else {
            Some("claude_max")
        }
    } else if lower.contains("enterprise") {
        Some("claude_enterprise")
    } else if lower.contains("team") {
        Some("claude_team")
    } else if lower.contains("pro") {
        Some("claude_pro")
    } else if lower.contains("free") {
        Some("free")
    } else {
        None
    }
}

fn collect_strings(value: &Value, key: &str) -> Vec<String> {
    let mut found = Vec::new();
    collect_strings_into(value, key, &mut found);
    found
}

fn collect_strings_into(value: &Value, key: &str, found: &mut Vec<String>) {
    match value {
        Value::Object(object) => {
            if let Some(text) = object.get(key).and_then(Value::as_str) {
                if !text.trim().is_empty() {
                    found.push(text.to_string());
                }
            }
            object
                .values()
                .for_each(|value| collect_strings_into(value, key, found));
        }
        Value::Array(values) => values
            .iter()
            .for_each(|value| collect_strings_into(value, key, found)),
        _ => {}
    }
}

fn find_bool(value: &Value, key: &str) -> Option<bool> {
    match value {
        Value::Object(object) => object
            .get(key)
            .and_then(Value::as_bool)
            .or_else(|| object.values().find_map(|value| find_bool(value, key))),
        Value::Array(values) => values.iter().find_map(|value| find_bool(value, key)),
        _ => None,
    }
}

pub(crate) async fn redeem_limit_reset(
    app: &AppState,
    secret: &OAuthSecret,
    grant_id: &str,
    request_id: &str,
) -> RedeemOutcome {
    if !limit_resets::is_valid_grant_id(grant_id) {
        return RedeemOutcome::Rejected("That limit reset is no longer available.");
    }
    let profile = match fetch_profile(app, &secret.access_token).await {
        Ok(profile) => profile,
        Err(_) => return RedeemOutcome::Rejected("Couldn't use that limit reset."),
    };
    let Some(org) = organization_uuid(&profile) else {
        return RedeemOutcome::Rejected("Couldn't use that limit reset.");
    };
    let response = match app
        .client
        .post(format!("{RESET_URL_PREFIX}{org}/reset_rate_limits"))
        .bearer_auth(&secret.access_token)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .header("anthropic-beta", OAUTH_BETA)
        .header("User-Agent", CLAUDE_CLI_USER_AGENT)
        .json(&serde_json::json!({
            "program": "cedar_ember",
            "grant_id": grant_id,
            "request_id": request_id,
        }))
        .send()
        .await
    {
        Ok(response) => response,
        Err(_) => return RedeemOutcome::Unconfirmed,
    };
    let status = response.status();
    let body = read_capped_text(response, MAX_PROVIDER_BODY_BYTES)
        .await
        .unwrap_or_default();
    interpret_claude_reset(status, &body)
}

fn organization_uuid(profile: &Value) -> Option<String> {
    let uuid = profile.get("organization")?.get("uuid")?.as_str()?;
    limit_resets::is_org_uuid(uuid).then(|| uuid.to_string())
}

pub(crate) fn interpret_claude_reset(status: StatusCode, body: &str) -> RedeemOutcome {
    if status == StatusCode::TOO_MANY_REQUESTS {
        return RedeemOutcome::Rejected(
            "The provider asked to wait before trying that limit reset again.",
        );
    }
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        return RedeemOutcome::Rejected(
            "Sign in to this account again before using a limit reset.",
        );
    }
    if !status.is_success() {
        return RedeemOutcome::Unconfirmed;
    }
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return RedeemOutcome::Unconfirmed;
    };
    match value.get("result").and_then(Value::as_str) {
        Some("reset" | "already_used") => RedeemOutcome::Spent,
        Some("not_limited") => RedeemOutcome::Rejected("This limit does not need a reset."),
        Some("cooldown") => RedeemOutcome::Rejected("That limit reset is not ready yet."),
        Some("ineligible") => RedeemOutcome::Rejected("This account cannot use that limit reset."),
        Some("unavailable") => RedeemOutcome::Rejected("That limit reset is no longer available."),
        _ => RedeemOutcome::Unconfirmed,
    }
}

/// The diagnostics line for Anthropic's limit-reset block: counts and fixed
/// states only (L-82). Grant ids, reasons, and timestamps are account
/// metadata the provider chose, so they never reach the log or a copied
/// diagnostics report.
fn limit_reset_summary(block: &Value, kept: usize) -> String {
    let flag = |key: &str| match block.get(key) {
        Some(Value::Bool(true)) => "yes",
        Some(Value::Bool(false)) => "no",
        None | Some(Value::Null) => "none",
        Some(_) => "set",
    };
    let grants = block
        .get("grants")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let count = |key: &str| {
        grants
            .iter()
            .filter(|grant| grant.get(key).and_then(Value::as_bool) == Some(true))
            .count()
    };
    let unavailable = grants
        .iter()
        .filter(|grant| {
            grant
                .get("unavailable_reason")
                .is_some_and(|reason| !reason.is_null())
        })
        .count();
    format!(
        "Anthropic limit resets: {} offered, {kept} kept, {} usable now, {} paused, {} unavailable; at_limit={} eligible={} cooldown={}",
        grants.len(),
        count("usable_now"),
        count("paused"),
        unavailable,
        flag("at_limit"),
        flag("eligible"),
        flag("cooldown_until"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_401_marks_anthropic_credentials_as_rejected() {
        assert!(matches!(
            usage_status_error(StatusCode::UNAUTHORIZED, None),
            Some(ProviderError::Auth)
        ));
        // Edge challenges and regional blocks must keep cached usage and keep
        // the account refreshing instead of suspending it.
        assert!(matches!(
            usage_status_error(StatusCode::FORBIDDEN, None),
            Some(ProviderError::Transient(_))
        ));
        assert!(matches!(
            usage_status_error(StatusCode::TOO_MANY_REQUESTS, Some("30".into())),
            Some(ProviderError::RateLimited { message, retry_after })
                if message.contains("Retry after 30")
                    && retry_after == Some(std::time::Duration::from_secs(30))
        ));
        assert!(matches!(
            usage_status_error(StatusCode::BAD_GATEWAY, None),
            Some(ProviderError::Transient(_))
        ));
        assert!(usage_status_error(StatusCode::OK, None).is_none());
    }

    #[test]
    fn normalizes_anthropic_windows() {
        let raw: RawUsage = serde_json::from_value(serde_json::json!({
            "five_hour": { "utilization": 25, "resets_at": "2026-07-13T20:00:00Z" },
            "seven_day": { "utilization": 50, "resets_at": "2026-07-19T00:00:00Z" }
        }))
        .unwrap();
        let windows = windows_from_raw(&raw);
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].remaining_percent, Some(75.0));
        assert_eq!(windows[1].id, "weekly");
    }

    #[test]
    fn ignores_unnamed_anthropic_quota_buckets() {
        let raw: RawUsage = serde_json::from_value(serde_json::json!({
            "five_hour": { "utilization": 0, "resets_at": "2026-09-29T12:00:00Z" },
            "seven_day": { "utilization": 0, "resets_at": "2026-10-04T12:00:00Z" },
            "nimbus_quill": { "utilization": 0 },
            "iguana_necktie": { "utilization": 12 },
            "seven_day_omelette": { "utilization": 7, "resets_at": "2026-10-04T12:00:00Z" },
            "seven_day_sonnet": { "utilization": 3 }
        }))
        .unwrap();
        let windows = windows_from_raw(&raw);
        assert_eq!(
            windows
                .iter()
                .map(|window| window.id.as_str())
                .collect::<Vec<_>>(),
            ["five_hour", "weekly"]
        );
    }

    #[test]
    fn includes_fable_window_when_present() {
        let raw: RawUsage = serde_json::from_value(serde_json::json!({
            "five_hour": { "utilization": 10, "resets_at": "2026-11-10T16:00:00Z" },
            "seven_day": { "utilization": 20, "resets_at": "2026-11-15T12:00:00Z" },
            "seven_day_fable": { "utilization": 0, "resets_at": "2026-11-16T18:30:00Z" }
        }))
        .unwrap();
        let windows = windows_from_raw(&raw);
        assert_eq!(windows.len(), 3);
        assert_eq!(windows[0].id, "five_hour");
        assert_eq!(windows[1].id, "weekly");
        assert_eq!(windows[2].id, "seven_day_fable");
        assert_eq!(windows[2].label, "Fable · Weekly");
        assert_eq!(windows[2].used_percent, Some(0.0));
        assert_eq!(windows[2].remaining_percent, Some(100.0));
        assert_eq!(
            windows[2].resets_at.as_deref(),
            Some("2026-11-16T18:30:00Z")
        );
    }

    #[test]
    fn parses_fable_window_under_alternative_key_names() {
        for key in [
            "seven_day_overage_included",
            "fable_weekly",
            "fable",
            "7d_oi",
        ] {
            let raw: RawUsage = serde_json::from_value(serde_json::json!({
                "five_hour": { "utilization": 10, "resets_at": "2026-11-10T16:00:00Z" },
                "seven_day": { "utilization": 20, "resets_at": "2026-11-15T12:00:00Z" },
                key: { "utilization": 5, "resets_at": "2026-11-16T18:30:00Z" }
            }))
            .unwrap();
            let windows = windows_from_raw(&raw);
            assert_eq!(windows.len(), 3, "failed for key {key}");
            assert_eq!(windows[2].id, "seven_day_fable");
            assert_eq!(windows[2].used_percent, Some(5.0));
            assert_eq!(
                windows[2].resets_at.as_deref(),
                Some("2026-11-16T18:30:00Z")
            );
        }
    }

    #[test]
    fn parses_fable_window_from_limits_array() {
        let raw: RawUsage = serde_json::from_value(serde_json::json!({
            "five_hour": { "utilization": 2, "resets_at": "2026-11-11T11:09:59Z" },
            "seven_day": { "utilization": 3, "resets_at": "2026-11-15T07:59:59Z" },
            "limits": [
                {
                    "group": "session",
                    "kind": "session",
                    "percent": 2,
                    "resets_at": "2026-11-11T11:09:59Z"
                },
                {
                    "group": "weekly",
                    "kind": "weekly_all",
                    "percent": 3,
                    "resets_at": "2026-11-15T07:59:59Z"
                },
                {
                    "group": "weekly",
                    "kind": "weekly_scoped",
                    "percent": 0,
                    "resets_at": "2026-11-15T08:00:00Z",
                    "scope": {
                        "model": {
                            "display_name": "Fable",
                            "id": null
                        },
                        "surface": null
                    }
                }
            ]
        }))
        .unwrap();
        let windows = windows_from_raw(&raw);
        assert_eq!(windows.len(), 3);
        assert_eq!(windows[0].id, "five_hour");
        assert_eq!(windows[1].id, "weekly");
        assert_eq!(windows[2].id, "seven_day_fable");
        assert_eq!(windows[2].label, "Fable · Weekly");
        assert_eq!(windows[2].used_percent, Some(0.0));
        assert_eq!(windows[2].remaining_percent, Some(100.0));
        assert_eq!(
            windows[2].resets_at.as_deref(),
            Some("2026-11-15T08:00:00Z")
        );
    }

    /// Replies that say nothing about usage are not a reading, so they cannot
    /// replace the last good numbers (L-88).
    #[test]
    fn a_reply_without_any_percentage_is_not_a_reading() {
        for body in [
            serde_json::json!({}),
            serde_json::json!({ "five_hour": {}, "seven_day": {} }),
            serde_json::json!({
                "five_hour": { "utilization": null, "resets_at": null },
                "seven_day": { "utilization": null, "resets_at": null }
            }),
            serde_json::json!({
                "five_hour": { "resets_at": "2026-11-10T16:00:00Z" },
                "seven_day": { "resets_at": "2026-11-15T12:00:00Z" }
            }),
        ] {
            let raw: RawUsage = serde_json::from_value(body.clone()).unwrap();
            assert!(!has_a_reading(&windows_from_raw(&raw)), "{body}");
        }
        // Empty objects add no window at all.
        let raw: RawUsage =
            serde_json::from_value(serde_json::json!({ "five_hour": {}, "seven_day": {} }))
                .unwrap();
        assert!(windows_from_raw(&raw).is_empty());
        // One real percentage is enough, and a reset-only window beside it stays.
        let raw: RawUsage = serde_json::from_value(serde_json::json!({
            "five_hour": { "utilization": 0, "resets_at": null },
            "seven_day": { "resets_at": "2026-11-15T12:00:00Z" }
        }))
        .unwrap();
        let windows = windows_from_raw(&raw);
        assert!(has_a_reading(&windows));
        assert_eq!(windows.len(), 2);
    }

    #[test]
    fn omits_fable_window_when_absent_or_null() {
        let raw: RawUsage = serde_json::from_value(serde_json::json!({
            "five_hour": { "utilization": 10, "resets_at": "2026-11-10T16:00:00Z" },
            "seven_day": { "utilization": 20, "resets_at": "2026-11-15T12:00:00Z" },
            "seven_day_fable": null
        }))
        .unwrap();
        let windows = windows_from_raw(&raw);
        assert_eq!(windows.len(), 2);

        let empty_fable: RawUsage = serde_json::from_value(serde_json::json!({
            "five_hour": { "utilization": 10, "resets_at": "2026-11-10T16:00:00Z" },
            "seven_day": { "utilization": 20, "resets_at": "2026-11-15T12:00:00Z" },
            "seven_day_fable": { "utilization": null, "resets_at": null }
        }))
        .unwrap();
        let empty_windows = windows_from_raw(&empty_fable);
        assert_eq!(empty_windows.len(), 2);
    }

    #[test]
    fn reads_nested_anthropic_profile_email() {
        let profile = serde_json::json!({
            "account": {
                "uuid": "acct-1",
                "email": "claude.user@example.com"
            },
            "organization": {
                "uuid": "org-9",
                "name": "Personal"
            }
        });
        assert_eq!(
            email_from_profile(&profile).as_deref(),
            Some("claude.user@example.com")
        );
        assert_eq!(account_id_from_profile(&profile).as_deref(), Some("acct-1"));
    }

    #[test]
    fn detects_pro_plan_despite_generic_rate_limit_tier() {
        let profile = serde_json::json!({
            "account": { "email": "a@example.com", "has_claude_max": false, "has_claude_pro": true },
            "organization": {
                "organization_type": "claude_pro",
                "rate_limit_tier": "default_claude_ai",
                "billing_type": "stripe_subscription"
            }
        });
        assert_eq!(plan_from_profile(&profile).as_deref(), Some("claude_pro"));
    }

    #[test]
    fn detects_pro_plan_from_account_flags_alone() {
        let profile = serde_json::json!({
            "account": { "has_claude_max": false, "has_claude_pro": true },
            "organization": { "rate_limit_tier": "default_claude_ai" }
        });
        assert_eq!(plan_from_profile(&profile).as_deref(), Some("claude_pro"));
    }

    #[test]
    fn detects_max_tiers_from_rate_limit_tier() {
        let five = serde_json::json!({
            "organization": { "organization_type": "claude_max", "rate_limit_tier": "default_claude_max_5x" }
        });
        let twenty = serde_json::json!({
            "account": { "has_claude_max": true },
            "organization": { "rate_limit_tier": "default_claude_max_20x" }
        });
        assert_eq!(plan_from_profile(&five).as_deref(), Some("claude_max_5x"));
        assert_eq!(
            plan_from_profile(&twenty).as_deref(),
            Some("claude_max_20x")
        );
    }

    #[test]
    fn detects_free_plan_only_from_explicit_signals() {
        let free = serde_json::json!({
            "account": { "has_claude_max": false, "has_claude_pro": false },
            "organization": { "rate_limit_tier": "default_claude_ai" }
        });
        assert_eq!(plan_from_profile(&free).as_deref(), Some("free"));
        let unknown =
            serde_json::json!({ "organization": { "rate_limit_tier": "default_claude_ai" } });
        assert_eq!(plan_from_profile(&unknown), None);
    }

    #[test]
    fn usage_request_asks_for_grants_as_claude_cli() {
        assert!(USAGE_URL.contains("cedar_ember=1"));
        // Split so this test's own source is not the match.
        let spend_flag = concat!("skip", "_spend");
        assert!(!USAGE_URL.contains(spend_flag));
        assert!(!include_str!("anthropic.rs").contains(spend_flag));
        let refresh = include_str!("anthropic.rs");
        let call = refresh.find("async fn call_usage").unwrap();
        let call_body = &refresh[call..call + refresh[call..].find("\nasync fn ").unwrap()];
        assert!(call_body.contains("CLAUDE_CLI_USER_AGENT"));
        assert!(call_body.contains("USAGE_URL"));
        let start = refresh.find("async fn refresh_secret").unwrap();
        let body = &refresh[start..start + refresh[start..].find("\nasync fn ").unwrap()];
        assert!(!body.contains("User-Agent"));
        assert!(!body.contains("CLAUDE_CLI_USER_AGENT"));
    }

    /// The profile rides along with the usage request, inside the call `with_fresh_secret` makes
    /// with the fresh token, so it is never asked for with a token about to be replaced and adds no
    /// round trip after the usage.
    #[test]
    fn the_profile_is_fetched_beside_the_usage_with_the_same_token() {
        let source = include_str!("anthropic.rs");
        let start = source.find("pub async fn refresh(").unwrap();
        let body = &source[start..start + source[start..].find("\n}\n").unwrap()];
        let fresh = body.find("with_fresh_secret(").unwrap();
        let fresh_end = fresh + body[fresh..].find(".await?;").unwrap();
        let call = &body[fresh..fresh_end];
        assert!(call.contains("tokio::join!("));
        assert!(call.contains("call_usage(app, &secret)"));
        assert!(call.contains("fetch_profile(app, &secret.access_token)"));
        assert_eq!(body.matches("fetch_profile(").count(), 1, "fetched once");
    }

    #[test]
    fn a_weird_cedar_ember_value_does_not_reject_the_usage_parse() {
        let raw: RawUsage =
            serde_json::from_str(r#"{"five_hour":{"utilization":10},"cedar_ember":"nope"}"#)
                .unwrap();
        assert!(raw.five_hour.is_some());
        assert!(
            limit_resets::from_cedar_ember(raw.cedar_ember.as_ref(), chrono::Utc::now()).is_empty()
        );
    }

    #[test]
    fn reset_results_map_to_fixed_sentences() {
        assert_eq!(
            interpret_claude_reset(StatusCode::OK, r#"{"result":"reset"}"#),
            RedeemOutcome::Spent
        );
        assert_eq!(
            interpret_claude_reset(StatusCode::OK, r#"{"result":"already_used"}"#),
            RedeemOutcome::Spent
        );
        assert_eq!(
            interpret_claude_reset(StatusCode::OK, r#"{"result":"not_limited"}"#),
            RedeemOutcome::Rejected("This limit does not need a reset.")
        );
        assert_eq!(
            interpret_claude_reset(StatusCode::OK, r#"{"result":"surprise"}"#),
            RedeemOutcome::Unconfirmed
        );
        assert_eq!(
            interpret_claude_reset(StatusCode::INTERNAL_SERVER_ERROR, r#"{"result":"reset"}"#),
            RedeemOutcome::Unconfirmed
        );
        assert!(matches!(
            interpret_claude_reset(StatusCode::UNAUTHORIZED, ""),
            RedeemOutcome::Rejected(_)
        ));
        let org = serde_json::json!({"organization": {"uuid": "org-9"}});
        assert!(organization_uuid(&org).is_none());
        let org =
            serde_json::json!({"organization": {"uuid": "550e8400-e29b-41d4-a716-446655440000"}});
        assert!(organization_uuid(&org).is_some());
    }

    #[test]
    fn limit_reset_log_line_carries_only_counts_and_fixed_states() {
        // L-82: every grant field holds a marker; none may reach the log line.
        let block = serde_json::json!({
            "at_limit": false,
            "eligible": true,
            "cooldown_until": "2026-11-20T00:00:00Z-marker-cooldown",
            "grants": [
                {
                    "id": "3f1c2b8e-1d4a-4c55-9a77-0f6c2e1b9d10",
                    "resets_left": 7,
                    "usable_now": true,
                    "paused": false,
                    "use_requires_limit": "marker-requires",
                    "unavailable_reason": null,
                    "blocking": ["marker-blocking"],
                    "starts_at": "2026-11-10T21:30:00+00:00",
                    "ends_at": "2026-12-10T22:00:00+00:00"
                },
                {
                    "id": "full-reset-marker-id",
                    "usable_now": false,
                    "paused": true,
                    "unavailable_reason": "marker-reason",
                    "starts_at": "2026-11-11T09:00:00+00:00"
                }
            ]
        });
        let line = limit_reset_summary(&block, 1);
        assert_eq!(
            line,
            "Anthropic limit resets: 2 offered, 1 kept, 1 usable now, 1 paused, 1 unavailable; at_limit=no eligible=yes cooldown=set"
        );
        for leaked in ["3f1c2b8e", "marker", "2026-", "full-reset", "7"] {
            assert!(!line.contains(leaked), "{leaked} reached the log line");
        }

        let empty = limit_reset_summary(&serde_json::json!({}), 0);
        assert_eq!(
            empty,
            "Anthropic limit resets: 0 offered, 0 kept, 0 usable now, 0 paused, 0 unavailable; at_limit=none eligible=none cooldown=none"
        );
    }
}
