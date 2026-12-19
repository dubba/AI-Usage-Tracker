use super::json_values::value_as_f64;
use super::{
    body_too_large, classify_status,
    oauth_refresh::{IdToken, Lifetime},
    read_capped_bytes, read_capped_text, with_fresh_secret, CappedBodyError, Forbidden,
    ProviderError, ProviderUsage, StatusPolicy, MAX_PROVIDER_BODY_BYTES,
};
use crate::auth::google_client::refresh_google_secret;
use crate::{
    diagnostics,
    model::{Account, OAuthSecret, ProviderSecret, UsageWindow},
    state::AppState,
};
use parking_lot::RwLock;
use reqwest::StatusCode;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

const USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v2/userinfo";
const CLOUD_CODE_BASE: &str = "https://daily-cloudcode-pa.googleapis.com";
/// Google decides which quota groups to return from the client version in the
/// User-Agent: 1.x only receives the Claude and GPT group, 2.23.1 and newer
/// also receive the Gemini group, and a newer release can be required for new
/// groups (Gemini 4 Argon). The newest release is read from the public
/// changelog feed below once a day; this floor is the lowest version ever
/// reported and the fallback when the feed cannot be read. Raise it whenever a
/// known-good release is newer.
const MIN_IDE_VERSION: &str = "2.24.0";
/// Antigravity's public docs changelog as markdown. The first release link
/// with `tab=hub` is the newest Antigravity App release; the CLI, IDE, and SDK
/// sections link other tabs.
const CHANGELOG_URL: &str = "https://antigravity.google/docs/changelog.md";
/// How long a successfully parsed release stays fresh before it is read again.
const VERSION_CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
/// A failed feed read is retried at most hourly, so an unreachable docs site
/// cannot slow every account refresh with a request timeout.
const VERSION_FAILURE_RETRY: Duration = Duration::from_secs(60 * 60);
/// The changelog page is far smaller than this; anything bigger is rejected
/// without parsing.
const MAX_CHANGELOG_BYTES: usize = 2 * 1024 * 1024;

struct CachedIdeVersion {
    version: String,
    parsed: bool,
    fetched_at: Instant,
}

static IDE_VERSION_CACHE: RwLock<Option<CachedIdeVersion>> = RwLock::new(None);

pub async fn refresh(
    app: &AppState,
    account: &Account,
    secret: OAuthSecret,
) -> Result<(ProviderUsage, OAuthSecret), ProviderError> {
    let (result, secret) = with_fresh_secret(
        account,
        secret,
        ProviderSecret::Antigravity,
        |secret| Box::pin(async move { refresh_secret(app, &secret).await }),
        |secret| Box::pin(async move { fetch_usage(app, account, &secret).await }),
    )
    .await?;
    Ok((result, secret))
}

/// The Antigravity App version this client reports to Google: the newest
/// release from the public changelog feed, or the pinned floor when the feed
/// is unreachable, unreadable, or older than the floor.
async fn resolve_ide_version(app: &AppState) -> String {
    if let Some(version) = cached_ide_version() {
        return version;
    }
    // Accounts refreshed together at launch all miss the cache at once: one reads the feed and
    // the others wait for its answer instead of each fetching it.
    static FETCHING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _fetching = FETCHING.lock().await;
    if let Some(version) = cached_ide_version() {
        return version;
    }
    let fetched = fetch_latest_hub_version(app).await;
    let (version, parsed) = match fetched.as_deref() {
        Some(version) if version_at_least(version, MIN_IDE_VERSION) => (version.to_string(), true),
        _ => {
            diagnostics::warn(
                "Unable to read the Antigravity release feed. Reporting the pinned version.",
            );
            (MIN_IDE_VERSION.to_string(), false)
        }
    };
    *IDE_VERSION_CACHE.write() = Some(CachedIdeVersion {
        version: version.clone(),
        parsed,
        fetched_at: Instant::now(),
    });
    version
}

fn cached_ide_version() -> Option<String> {
    let cache = IDE_VERSION_CACHE.read();
    let entry = cache.as_ref()?;
    let ttl = if entry.parsed {
        VERSION_CACHE_TTL
    } else {
        VERSION_FAILURE_RETRY
    };
    (entry.fetched_at.elapsed() < ttl).then(|| entry.version.clone())
}

async fn fetch_latest_hub_version(app: &AppState) -> Option<String> {
    // The docs CDN can serve a stale edge copy; a daily cache-buster keeps the
    // feed at most a day behind without defeating the cache for everyone.
    let day = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs() / 86_400)
        .unwrap_or(0);
    let response = app
        .client
        .get(format!("{CHANGELOG_URL}?fresh={day}"))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body = read_capped_bytes(response, MAX_CHANGELOG_BYTES)
        .await
        .ok()?;
    parse_latest_hub_version(std::str::from_utf8(&body).ok()?)
}

/// The changelog lists each release newest-first as
/// `### [v2.24.0](/releases?tab=hub&version=2.24.0 "View release 2.24.0")`.
/// Only Antigravity App releases link `tab=hub`, so the first such link is
/// the newest App release. The link's closing bracket is the one the marker
/// search finds, so the version is whatever sits between `[v` and it.
fn parse_latest_hub_version(body: &str) -> Option<String> {
    let start = body.find("](/releases?tab=hub")?;
    let head = body.get(..start)?;
    let open = head.rfind("[v")?;
    let version = head.get(open + 2..)?;
    version_tuple(version)?;
    Some(version.to_string())
}

/// `(major, minor, patch)` for a plain numeric version like "2.24.0".
fn version_tuple(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.split('.');
    let tuple = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    parts.next().is_none().then_some(tuple)
}

fn version_at_least(version: &str, floor: &str) -> bool {
    match (version_tuple(version), version_tuple(floor)) {
        (Some(version), Some(floor)) => version >= floor,
        _ => false,
    }
}

async fn fetch_usage(
    app: &AppState,
    account: &Account,
    secret: &OAuthSecret,
) -> Result<ProviderUsage, ProviderError> {
    let ide_version = resolve_ide_version(app).await;

    let load = cloud_code_post(
        app,
        "/v1internal:loadCodeAssist",
        &json!({
            "metadata": metadata(None, &ide_version),
            "mode": "FULL_ELIGIBILITY_CHECK"
        }),
        &secret.access_token,
        &ide_version,
    )
    .await?;

    let project_id = extract_project_id(load.get("cloudaicompanionProject"))
        // Legacy fallback: older builds cached the Cloud project id in the
        // identity field. It always contains at least one letter or hyphen;
        // Google numeric user ids are never valid project ids, so don't
        // mistake an all-digit identity value for a project.
        .or_else(|| {
            account
                .provider_account_id
                .clone()
                .filter(|value| !value.bytes().all(|b| b.is_ascii_digit()))
        })
        .ok_or_else(|| {
            ProviderError::Transient(
                "Antigravity did not return a Cloud AI Companion project for this account.".into(),
            )
        })?;
    let plan = extract_plan(&load).or_else(|| account.plan.clone());

    let summary = cloud_code_post(
        app,
        "/v1internal:retrieveUserQuotaSummary",
        &json!({ "project": project_id }),
        &secret.access_token,
        &ide_version,
    )
    .await;

    let mut windows = summary_windows(summary)?;
    let mut source = "antigravity_quota_summary".to_string();

    if windows.is_empty() {
        let models = cloud_code_post(
            app,
            "/v1internal:fetchAvailableModels",
            &json!({ "project": project_id }),
            &secret.access_token,
            &ide_version,
        )
        .await?;
        windows = parse_available_models(&models);
        source = "antigravity_available_models".into();
    }

    if windows.is_empty() {
        return Err(ProviderError::Transient(
            "Antigravity returned no usable quota buckets or model limits.".into(),
        ));
    }

    let email = if account.email.is_some() {
        account.email.clone()
    } else {
        fetch_email(app, &secret.access_token).await.ok()
    };

    Ok(ProviderUsage {
        plan,
        email,
        provider_account_id: Some(project_id),
        windows,
        credits_usd: None,
        unlimited_credits: false,
        source,
        limit_resets: Vec::new(),
    })
}

async fn cloud_code_post(
    app: &AppState,
    path: &str,
    payload: &Value,
    access_token: &str,
    ide_version: &str,
) -> Result<Value, ProviderError> {
    let response = app
        .client
        .post(format!("{CLOUD_CODE_BASE}{path}"))
        .bearer_auth(access_token)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .header("User-Agent", user_agent(ide_version))
        .header("x-activity-request-id", Uuid::new_v4().to_string())
        .json(payload)
        .send()
        .await
        .map_err(|_| ProviderError::Transient("Antigravity quota request failed.".into()))?;
    let status = response.status();
    let retry_after = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let body = match read_capped_text(response, MAX_PROVIDER_BODY_BYTES).await {
        Ok(body) => body,
        Err(CappedBodyError::TooLarge) => return Err(body_too_large("Antigravity")),
        Err(CappedBodyError::Unreadable(_)) => {
            return Err(ProviderError::Transient(
                "Unable to read the Antigravity response.".into(),
            ))
        }
    };
    if let Some(error) = quota_status_error(status, retry_after.as_deref(), path) {
        return Err(error);
    }
    serde_json::from_str(&body).map_err(|_| {
        ProviderError::Transient("Antigravity returned incompatible quota data.".into())
    })
}

fn quota_status_error(
    status: StatusCode,
    retry_after: Option<&str>,
    path: &str,
) -> Option<ProviderError> {
    classify_status(
        "Antigravity",
        status,
        retry_after,
        &StatusPolicy {
            forbidden: Forbidden::Auth,
            rate_limits: true,
            other: Box::new(move |status| {
                format!("Antigravity endpoint {path} returned {status}.")
            }),
        },
    )
}

async fn refresh_secret(
    app: &AppState,
    secret: &OAuthSecret,
) -> Result<OAuthSecret, ProviderError> {
    refresh_google_secret(app, secret, Lifetime::Required, IdToken::KeepCurrent).await
}

async fn fetch_email(app: &AppState, access_token: &str) -> Result<String, ProviderError> {
    let response = app
        .client
        .get(USERINFO_URL)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|_| ProviderError::Transient("Google user-info request failed.".into()))?;
    if let Some(error) = classify_status(
        "Google",
        response.status(),
        None,
        &StatusPolicy {
            forbidden: Forbidden::Auth,
            rate_limits: false,
            other: Box::new(|status| format!("Google user-info request returned {status}.")),
        },
    ) {
        return Err(error);
    }
    let body = match read_capped_text(response, MAX_PROVIDER_BODY_BYTES).await {
        Ok(body) => body,
        Err(CappedBodyError::TooLarge) => return Err(body_too_large("Google")),
        Err(CappedBodyError::Unreadable(_)) => {
            return Err(ProviderError::Transient(
                "Invalid Google user-info response.".into(),
            ))
        }
    };
    let value: Value = serde_json::from_str(&body)
        .map_err(|_| ProviderError::Transient("Invalid Google user-info response.".into()))?;
    value
        .get("email")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            ProviderError::Transient("Google user info did not contain an email address.".into())
        })
}

fn metadata(duet_project: Option<&str>, ide_version: &str) -> Value {
    let mut value = Map::new();
    value.insert("ideName".into(), Value::String("antigravity".into()));
    value.insert("ideType".into(), Value::String("ANTIGRAVITY".into()));
    value.insert("ideVersion".into(), Value::String(ide_version.into()));
    value.insert(
        "pluginVersion".into(),
        Value::String(env!("CARGO_PKG_VERSION").into()),
    );
    value.insert("platform".into(), Value::String(platform().into()));
    value.insert("updateChannel".into(), Value::String("stable".into()));
    value.insert("pluginType".into(), Value::String("GEMINI".into()));
    if let Some(project) = duet_project {
        value.insert("duetProject".into(), Value::String(project.into()));
    }
    Value::Object(value)
}

fn platform() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "x86_64") => "DARWIN_AMD64",
        ("macos", "aarch64") => "DARWIN_ARM64",
        ("windows", "x86_64") => "WINDOWS_AMD64",
        ("linux", "x86_64") => "LINUX_AMD64",
        ("linux", "aarch64") => "LINUX_ARM64",
        _ => "PLATFORM_UNSPECIFIED",
    }
}

/// The shape the Antigravity App itself sends (`antigravity/hub/2.25.0
/// (aidev_client; os_type=darwin; arch=arm64; cl=...)`), captured from its
/// language server. The `cl` build number changes every release and cannot be
/// read from the changelog, so it is left out.
fn user_agent(ide_version: &str) -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => other,
    };
    format!("antigravity/hub/{ide_version} (aidev_client; os_type={os}; arch={arch})")
}

fn extract_project_id(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(value) if !value.trim().is_empty() => Some(value.clone()),
        Value::Object(object) => object
            .get("id")
            .or_else(|| object.get("projectId"))
            .and_then(Value::as_str)
            .map(str::to_string),
        _ => None,
    }
}

fn extract_plan(value: &Value) -> Option<String> {
    value
        .pointer("/planInfo/planType")
        .or_else(|| value.pointer("/paidTier/id"))
        .or_else(|| value.pointer("/currentTier/id"))
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
}

/// The quota summary's windows, or why the refresh stops here. Only a failure
/// that the models endpoint can stand in for falls through to it as "no
/// windows": a rejected sign-in or a rate limit ends the refresh, so a 429 is
/// not followed straight away by a second request and its `Retry-After` is
/// kept for the backoff (L-89).
fn summary_windows(
    summary: Result<Value, ProviderError>,
) -> Result<Vec<UsageWindow>, ProviderError> {
    match summary {
        Ok(value) => Ok(parse_quota_value(&value)),
        Err(error @ (ProviderError::Auth | ProviderError::RateLimited { .. })) => Err(error),
        Err(_) => Ok(Vec::new()),
    }
}

fn parse_quota_value(value: &Value) -> Vec<UsageWindow> {
    let mut windows = Vec::new();
    let mut ids = HashSet::new();
    walk_quota(value, None, &mut windows, &mut ids);
    sort_quota_windows(&mut windows);
    windows
}

/// Groups in the order they first appear, and within a group the shortest window first. Each
/// group's place is looked up in a map, not searched for, so a long reply sorts in O(n log n).
fn sort_quota_windows(windows: &mut [UsageWindow]) {
    fn group(window: &UsageWindow) -> &str {
        window.label.split(" · ").next().unwrap_or(&window.label)
    }
    let mut group_order: HashMap<String, usize> = HashMap::new();
    for window in windows.iter() {
        let next = group_order.len();
        group_order.entry(group(window).to_string()).or_insert(next);
    }
    windows.sort_by_key(|window| {
        (
            group_order
                .get(group(window))
                .copied()
                .unwrap_or(usize::MAX),
            window.window_seconds.unwrap_or(u64::MAX),
        )
    });
}

fn walk_quota(
    value: &Value,
    parent_label: Option<&str>,
    windows: &mut Vec<UsageWindow>,
    ids: &mut HashSet<String>,
) {
    // One window past what a refresh may store is enough for the refresh to refuse the reply
    // (`usage::save_success`); walking the rest would only build windows to throw away.
    if windows.len() > crate::usage::MAX_REFRESH_USAGE_WINDOWS {
        return;
    }
    match value {
        Value::Object(object) => {
            let own_label = object
                .get("displayName")
                .or_else(|| object.get("name"))
                .or_else(|| object.get("bucketId"))
                .or_else(|| object.get("window"))
                .and_then(Value::as_str)
                .filter(|value| !value.trim().is_empty());
            let label = match (parent_label, own_label) {
                (Some(parent), Some(own)) if !own.eq_ignore_ascii_case(parent) => {
                    Some(format!("{parent} · {}", without_group_prefix(own, parent)))
                }
                (Some(parent), _) => Some(parent.to_string()),
                (None, Some(own)) => Some(split_group_from_window(own)),
                _ => None,
            };

            if let Some(remaining_percent) = object
                .get("remainingFraction")
                .and_then(value_as_f64)
                .and_then(fraction_to_percent)
            {
                let display = label.clone().unwrap_or_else(|| "Antigravity quota".into());
                let base_id = classify_id(&display);
                let id = unique_id(&base_id, ids);
                windows.push(UsageWindow {
                    id,
                    label: display.clone(),
                    used_percent: Some((100.0 - remaining_percent).max(0.0)),
                    remaining_percent: Some(remaining_percent),
                    resets_at: object
                        .get("resetTime")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    window_seconds: infer_window_seconds(&display),
                    kind: None,
                });
            }

            let next_parent = own_label.or(parent_label);
            for child in object.values() {
                walk_quota(child, next_parent, windows, ids);
            }
        }
        Value::Array(values) => {
            for child in values {
                walk_quota(child, parent_label, windows, ids);
            }
        }
        _ => {}
    }
}

/// Google sometimes repeats the group name inside the bucket name (group
/// "Gemini 4 Argon", bucket "Gemini 4 Argon Weekly Limit"). Drop the repeat so
/// the label reads "Gemini 4 Argon · Weekly Limit".
fn without_group_prefix<'a>(own: &'a str, group: &str) -> &'a str {
    let Some(head) = own.get(..group.len()) else {
        return own;
    };
    if !head.eq_ignore_ascii_case(group) {
        return own;
    }
    let rest = own[group.len()..].trim_start_matches([' ', '-', '–', '—', ':', '·']);
    if rest.is_empty()
        || own
            .as_bytes()
            .get(group.len())
            .is_some_and(|b| b.is_ascii_alphanumeric())
    {
        own
    } else {
        rest
    }
}

/// A bucket delivered outside any group can carry the model name in its own
/// label ("Gemini 4 Argon Weekly Limit"). Turn that into "Gemini 4 Argon ·
/// Weekly Limit" so it groups like the others.
fn split_group_from_window(label: &str) -> String {
    let lower = label.to_ascii_lowercase();
    let cut = [" weekly", " five hour", " 5 hour", " 5-hour"]
        .iter()
        .filter_map(|marker| lower.find(marker))
        .min();
    match cut {
        Some(index) if !label[..index].trim().is_empty() => {
            format!("{} · {}", label[..index].trim(), label[index..].trim())
        }
        _ => label.to_string(),
    }
}

fn parse_available_models(value: &Value) -> Vec<UsageWindow> {
    let mut windows = Vec::new();
    let Some(models) = value.get("models").and_then(Value::as_object) else {
        return windows;
    };
    for (model_id, model) in models {
        let Some(quota) = model.get("quotaInfo") else {
            continue;
        };
        let Some(remaining_percent) = quota
            .get("remainingFraction")
            .and_then(value_as_f64)
            .and_then(fraction_to_percent)
        else {
            continue;
        };
        let label = model
            .get("displayName")
            .and_then(Value::as_str)
            .unwrap_or(model_id);
        windows.push(UsageWindow {
            id: format!("model_{}", slug(model_id)),
            label: label.to_string(),
            used_percent: Some((100.0 - remaining_percent).max(0.0)),
            remaining_percent: Some(remaining_percent),
            resets_at: quota
                .get("resetTime")
                .and_then(Value::as_str)
                .map(str::to_string),
            window_seconds: None,
            kind: None,
        });
    }
    windows
}

fn fraction_to_percent(value: f64) -> Option<f64> {
    if !value.is_finite() {
        return None;
    }
    Some(if value <= 1.0 {
        (value * 100.0).clamp(0.0, 100.0)
    } else {
        value.clamp(0.0, 100.0)
    })
}

fn classify_id(label: &str) -> String {
    let lower = label.to_ascii_lowercase();
    if lower.contains("5h")
        || lower.contains("5 hour")
        || lower.contains("five hour")
        || lower.contains("rolling")
    {
        "five_hour".into()
    } else if lower.contains("week") || lower.contains("7 day") || lower.contains("seven day") {
        "weekly".into()
    } else if lower.contains("month") {
        "monthly".into()
    } else {
        slug(label)
    }
}

fn infer_window_seconds(label: &str) -> Option<u64> {
    match classify_id(label).as_str() {
        "five_hour" => Some(crate::model::FIVE_HOUR_WINDOW_SECONDS),
        "weekly" => Some(crate::model::WEEKLY_WINDOW_SECONDS),
        _ => None,
    }
}

fn unique_id(base: &str, ids: &mut HashSet<String>) -> String {
    if ids.insert(base.to_string()) {
        return base.to_string();
    }
    for suffix in 2..1000 {
        let candidate = format!("{base}_{suffix}");
        if ids.insert(candidate.clone()) {
            return candidate;
        }
    }
    format!("{base}_{}", Uuid::new_v4())
}

fn slug(value: &str) -> String {
    let result = value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect::<String>()
        .split('_')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    if result.is_empty() {
        "quota".into()
    } else {
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANGELOG_SNIPPET: &str = "# Changelog\n\n\
        New versions roll out gradually.\n\n\
        ## Antigravity App\n\n\
        ### [v2.24.0](/releases?tab=hub&version=2.24.0 \"View release 2.24.0\")\n\n\
        Latest\n\n\
        October 15, 2026\n\n\
        ### [v2.23.1](/releases?tab=hub&version=2.23.1 \"View release 2.23.1\")\n\n\
        October 13, 2026\n\n\
        ## Antigravity CLI\n\n\
        ### [v1.4.0](/releases?tab=cli&version=1.4.0 \"View release 1.4.0\")\n";

    #[test]
    fn parses_latest_hub_release_from_changelog() {
        assert_eq!(
            parse_latest_hub_version(CHANGELOG_SNIPPET).as_deref(),
            Some("2.24.0")
        );
    }

    #[test]
    fn changelog_without_a_usable_hub_release_is_rejected() {
        // Negative checks: a hostile or restructured page must never yield a
        // version, so the pinned floor is reported instead.
        assert_eq!(parse_latest_hub_version(""), None);
        assert_eq!(
            parse_latest_hub_version("# Changelog\n\nnothing here\n"),
            None
        );
        // CLI and IDE sections use other tabs and must be ignored.
        assert_eq!(
            parse_latest_hub_version(
                "### [v1.4.0](/releases?tab=cli&version=1.4.0 \"View release 1.4.0\")\n"
            ),
            None
        );
        // A hub link whose version is not plain numbers is rejected.
        assert_eq!(
            parse_latest_hub_version("### [vlatest](/releases?tab=hub \"View release\")\n"),
            None
        );
        assert_eq!(
            parse_latest_hub_version("### [v2.24.0.7](/releases?tab=hub \"View release\")\n"),
            None
        );
        assert_eq!(
            parse_latest_hub_version("### [v 2.24.0](/releases?tab=hub \"View release\")\n"),
            None
        );
        // A hub link with no version bracket before it is rejected.
        assert_eq!(
            parse_latest_hub_version("Plain text with a stray ](/releases?tab=hub link\n"),
            None
        );
    }

    #[test]
    fn versions_below_the_floor_are_never_reported() {
        assert!(version_at_least("2.24.0", MIN_IDE_VERSION));
        assert!(version_at_least("3.0.0", MIN_IDE_VERSION));
        assert!(version_at_least("2.25.0", MIN_IDE_VERSION));
        assert!(!version_at_least("2.23.1", MIN_IDE_VERSION));
        assert!(!version_at_least("2.24", MIN_IDE_VERSION));
        assert!(!version_at_least("", MIN_IDE_VERSION));
        assert!(!version_at_least("2.24.0-beta.1", MIN_IDE_VERSION));
    }

    #[test]
    fn user_agent_and_metadata_carry_the_resolved_version() {
        assert!(user_agent("2.24.0").starts_with("antigravity/hub/2.24.0 (aidev_client; os_type="));
        let value = metadata(None, "2.24.0");
        assert_eq!(value["ideVersion"], "2.24.0");
        assert_eq!(value["ideName"], "antigravity");
        let with_project = metadata(Some("my-project"), "2.25.0");
        assert_eq!(with_project["duetProject"], "my-project");
        assert_eq!(with_project["ideVersion"], "2.25.0");
    }

    #[test]
    fn a_reply_with_too_many_windows_stops_being_read_one_past_the_limit() {
        let buckets: Vec<Value> = (0..3000)
            .map(|index| {
                serde_json::json!({
                    "displayName": format!("Model {index}"),
                    "remainingFraction": 0.5,
                })
            })
            .collect();
        let windows = parse_quota_value(&serde_json::json!({ "buckets": buckets }));
        assert_eq!(windows.len(), crate::usage::MAX_REFRESH_USAGE_WINDOWS + 1);
    }

    #[test]
    fn windows_sort_by_first_appearance_of_their_group_then_shortest_first() {
        let window = |label: &str, seconds: u64| UsageWindow {
            id: label.into(),
            label: label.into(),
            used_percent: Some(1.0),
            remaining_percent: Some(99.0),
            resets_at: None,
            window_seconds: Some(seconds),
            kind: None,
        };
        let mut windows = vec![
            window("B · Weekly", 604_800),
            window("A · Daily", 86_400),
            window("B · Hourly", 3_600),
            window("A · Hourly", 3_600),
        ];
        sort_quota_windows(&mut windows);
        let labels: Vec<&str> = windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(
            labels,
            ["B · Hourly", "B · Weekly", "A · Hourly", "A · Daily"]
        );
    }

    #[test]
    fn parses_grouped_quota_summary() {
        let value = json!({
            "groups": [{
                "displayName": "Claude models",
                "buckets": [{
                    "displayName": "5 hour",
                    "remainingFraction": 0.72,
                    "resetTime": "2026-07-13T20:00:00Z"
                }]
            }]
        });
        let windows = parse_quota_value(&value);
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].remaining_percent, Some(72.0));
        assert_eq!(windows[0].window_seconds, Some(18_000));
    }

    #[test]
    fn parses_separate_argon_bucket_alongside_other_groups() {
        let value = json!({
            "groups": [
                {
                    "displayName": "Gemini Models",
                    "buckets": [
                        {"bucketId": "g-weekly", "displayName": "Weekly Limit Remaining",
                         "remainingFraction": 1, "resetTime": "2026-10-23T07:01:37Z", "window": "weekly"},
                        {"bucketId": "g-5h", "displayName": "Five Hour Limit Remaining",
                         "remainingFraction": 1, "resetTime": "2026-10-16T12:01:37Z", "window": "5h"}
                    ]
                },
                {
                    "displayName": "Claude and GPT models",
                    "buckets": [
                        {"displayName": "Weekly Limit Remaining", "remainingFraction": 0.5, "window": "weekly"}
                    ]
                },
                {
                    "displayName": "Gemini 4 Argon",
                    "buckets": [
                        {"displayName": "Gemini 4 Argon Weekly Limit", "remainingFraction": 0.25,
                         "resetTime": "2026-10-23T07:01:37Z", "window": "weekly"}
                    ]
                }
            ]
        });
        let windows = parse_quota_value(&value);
        let argon: Vec<_> = windows
            .iter()
            .filter(|window| window.label.starts_with("Gemini 4 Argon"))
            .collect();
        assert_eq!(windows.len(), 4);
        assert_eq!(argon.len(), 1);
        assert_eq!(argon[0].label, "Gemini 4 Argon · Weekly Limit");
        assert_eq!(argon[0].remaining_percent, Some(25.0));
        assert_eq!(argon[0].window_seconds, Some(604_800));
        let ids: HashSet<_> = windows.iter().map(|window| window.id.as_str()).collect();
        assert_eq!(ids.len(), 4, "window ids must stay unique");
    }

    #[test]
    fn group_prefix_is_only_dropped_at_a_word_boundary() {
        assert_eq!(
            without_group_prefix("Gemini 4 Argon Weekly Limit", "Gemini 4 Argon"),
            "Weekly Limit"
        );
        assert_eq!(
            without_group_prefix("gemini 4 argon - Weekly", "Gemini 4 Argon"),
            "Weekly"
        );
        assert_eq!(
            without_group_prefix("Gemini 4 Argonaut Weekly", "Gemini 4 Argon"),
            "Gemini 4 Argonaut Weekly"
        );
        assert_eq!(
            without_group_prefix("Weekly Limit", "Gemini 4 Argon"),
            "Weekly Limit"
        );
        assert_eq!(without_group_prefix("é", "Gemini"), "é");
    }

    #[test]
    fn ungrouped_argon_bucket_gets_its_model_as_group() {
        let value = json!({
            "buckets": [{
                "bucketId": "argon-weekly",
                "displayName": "Gemini 4 Argon Weekly Limit",
                "remainingFraction": 0.4,
                "window": "weekly"
            }]
        });
        let windows = parse_quota_value(&value);
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].label, "Gemini 4 Argon · Weekly Limit");
        assert_eq!(windows[0].window_seconds, Some(604_800));
        assert_eq!(
            split_group_from_window("Weekly Limit Remaining"),
            "Weekly Limit Remaining"
        );
    }

    #[test]
    fn fraction_to_percent_rejects_non_finite_values() {
        assert!(fraction_to_percent(f64::NAN).is_none());
        assert!(fraction_to_percent(f64::INFINITY).is_none());
        assert!(fraction_to_percent(f64::NEG_INFINITY).is_none());
        assert_eq!(fraction_to_percent(0.4), Some(40.0));
        assert_eq!(fraction_to_percent(1.0), Some(100.0));
        assert_eq!(fraction_to_percent(75.0), Some(75.0));
        assert_eq!(fraction_to_percent(150.0), Some(100.0));
    }

    /// A rate-limited quota summary ends the refresh with its `Retry-After`
    /// instead of reading as "no quota" and calling the models endpoint
    /// straight away (L-89). Other failures still fall back to that endpoint.
    #[test]
    fn a_rate_limited_quota_summary_stops_the_refresh() {
        let limited = summary_windows(Err(ProviderError::RateLimited {
            message: "slow down".into(),
            retry_after: Some(Duration::from_secs(90)),
        }));
        assert!(matches!(
            limited,
            Err(ProviderError::RateLimited { retry_after, .. })
                if retry_after == Some(Duration::from_secs(90))
        ));
        assert!(matches!(
            summary_windows(Err(ProviderError::Auth)),
            Err(ProviderError::Auth)
        ));
        let fallback = summary_windows(Err(ProviderError::Transient("502".into()))).unwrap();
        assert!(
            fallback.is_empty(),
            "a server error falls back to the models list"
        );
    }

    #[test]
    fn parse_quota_value_drops_non_finite_buckets() {
        let value = json!({
            "buckets": [
                {
                    "bucketId": "nan-bucket",
                    "displayName": "Gemini 4 Argon · Weekly Limit",
                    "remainingFraction": "NaN",
                    "window": "weekly"
                },
                {
                    "bucketId": "inf-bucket",
                    "displayName": "Gemini 4 Argon · Session Limit",
                    "remainingFraction": "Infinity",
                    "window": "session"
                },
                {
                    "bucketId": "valid-bucket",
                    "displayName": "Gemini 4 Argon · Valid Limit",
                    "remainingFraction": 0.5,
                    "window": "weekly"
                }
            ]
        });
        let windows = parse_quota_value(&value);
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].label, "Gemini 4 Argon · Valid Limit");
        assert_eq!(windows[0].remaining_percent, Some(50.0));
    }

    #[test]
    fn antigravity_status_error_mapping() {
        assert!(matches!(
            quota_status_error(StatusCode::UNAUTHORIZED, None, "/test"),
            Some(ProviderError::Auth)
        ));
        assert!(matches!(
            quota_status_error(StatusCode::FORBIDDEN, None, "/test"),
            Some(ProviderError::Auth)
        ));
        assert!(matches!(
            quota_status_error(StatusCode::TOO_MANY_REQUESTS, Some("45"), "/test"),
            Some(ProviderError::RateLimited { message, retry_after })
                if message.contains("Retry after 45")
                    && retry_after == Some(std::time::Duration::from_secs(45))
        ));
        assert!(matches!(
            quota_status_error(StatusCode::INTERNAL_SERVER_ERROR, None, "/test"),
            Some(ProviderError::Transient(_))
        ));
        assert!(quota_status_error(StatusCode::OK, None, "/test").is_none());
    }
}
