use super::{
    body_too_large, classify_status, read_capped_text, CappedBodyError, Forbidden, ProviderError,
    ProviderUsage, StatusPolicy, MAX_PROVIDER_BODY_BYTES,
};
use crate::{
    model::{Account, OpenCodeGoSecret, UsageWindow},
    state::AppState,
};
use chrono::{Duration, Utc};
use reqwest::{header::COOKIE, StatusCode};

const DASHBOARD_PREFIX: &str = "https://opencode.ai/workspace/";

#[derive(Clone, Copy, Debug)]
struct ParsedWindow {
    usage_percent: f64,
    reset_in_seconds: f64,
}

pub fn is_valid_workspace_id(workspace_id: &str) -> bool {
    let trimmed = workspace_id.trim();
    if trimmed.is_empty() || trimmed.len() > 160 {
        return false;
    }
    trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub async fn refresh(
    app: &AppState,
    account: &Account,
    secret: &OpenCodeGoSecret,
) -> Result<ProviderUsage, ProviderError> {
    let workspace_id = secret.workspace_id.trim();
    let auth_cookie = normalize_cookie(&secret.auth_cookie).map_err(ProviderError::Transient)?;
    if !is_valid_workspace_id(workspace_id) || auth_cookie.is_empty() {
        return Err(ProviderError::Auth);
    }

    let expected_path = format!("/workspace/{workspace_id}/go");
    let response = app
        .client
        .get(format!("{DASHBOARD_PREFIX}{workspace_id}/go"))
        .header("Accept", "text/html,application/xhtml+xml")
        .header(COOKIE, format!("auth={auth_cookie}"))
        .send()
        .await
        .map_err(|_| ProviderError::Transient("OpenCode Go dashboard request failed.".into()))?;
    let status = response.status();
    let final_path = response.url().path().to_string();
    let retry_after = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let body = match read_capped_text(response, MAX_PROVIDER_BODY_BYTES).await {
        Ok(body) => body,
        Err(CappedBodyError::TooLarge) => return Err(body_too_large("OpenCode Go")),
        Err(CappedBodyError::Unreadable(_)) => {
            return Err(ProviderError::Transient(
                "Unable to read the OpenCode Go dashboard.".into(),
            ))
        }
    };

    if let Some(error) = opencode_status_error(status, retry_after.as_deref()) {
        return Err(error);
    }
    if !final_path.starts_with(&expected_path) || looks_like_login(&body) {
        return Err(ProviderError::Auth);
    }

    let mut rolling = parse_ssr_window(&body, "rollingUsage");
    let mut weekly = parse_ssr_window(&body, "weeklyUsage");
    let mut monthly = parse_ssr_window(&body, "monthlyUsage");
    if rolling.is_none() && weekly.is_none() && monthly.is_none() {
        let parsed = parse_data_slots(&body);
        rolling = parsed.0;
        weekly = parsed.1;
        monthly = parsed.2;
    }

    let mut windows = Vec::new();
    if let Some(window) = rolling {
        windows.push(normalize_window(
            "five_hour",
            "5 hour",
            window,
            Some(crate::model::FIVE_HOUR_WINDOW_SECONDS),
        ));
    }
    if let Some(window) = weekly {
        windows.push(normalize_window(
            "weekly",
            "Weekly",
            window,
            Some(crate::model::WEEKLY_WINDOW_SECONDS),
        ));
    }
    if let Some(window) = monthly {
        windows.push(normalize_window("monthly", "Monthly", window, None));
    }
    if windows.is_empty() {
        return Err(ProviderError::Transient(
            "The OpenCode Go dashboard did not contain recognizable quota windows.".into(),
        ));
    }

    let email = account.email.clone().or_else(|| {
        crate::providers::identity::extract_identity_from_jwt(&auth_cookie)
            .or_else(|| crate::providers::identity::extract_identity_from_cookies(&auth_cookie))
            .or_else(|| parse_email_from_dashboard(&body))
    });

    Ok(ProviderUsage {
        plan: Some("OpenCode Go".into()),
        email,
        provider_account_id: Some(workspace_id.to_string()),
        windows,
        credits_usd: None,
        unlimited_credits: false,
        source: "opencode_go_dashboard".into(),
        limit_resets: Vec::new(),
    })
}

/// Normalize a captured or pasted OpenCode `auth` cookie. Rejects header
/// control characters (CR/LF and friends) so a cookie can never split into
/// additional HTTP headers.
pub fn normalize_cookie(value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    let trimmed = trimmed.strip_prefix("auth=").unwrap_or(trimmed);
    let cookie = trimmed.split(';').next().unwrap_or_default().trim();
    if cookie.chars().any(|c| c.is_ascii_control()) {
        return Err("The OpenCode console cookie contains invalid characters.".into());
    }
    Ok(cookie.to_string())
}

fn opencode_status_error(status: StatusCode, retry_after: Option<&str>) -> Option<ProviderError> {
    classify_status(
        "OpenCode Go",
        status,
        retry_after,
        &StatusPolicy {
            forbidden: Forbidden::Auth,
            rate_limits: true,
            other: Box::new(|status| format!("OpenCode Go dashboard returned {status}.")),
        },
    )
}

fn looks_like_login(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.contains("nav.login")
        || lower.contains(">login<")
        || lower.contains("sign in to opencode")
        || lower.contains("authorization required")
}

fn parse_ssr_window(body: &str, key: &str) -> Option<ParsedWindow> {
    let marker = format!("{key}:");
    let start = body.find(&marker)?;
    // Byte windows end on a character boundary: the page is user-visible
    // text, and slicing inside a multi-byte character panics.
    let segment = &body[start..body.floor_char_boundary(start + 700)];
    let usage_percent = number_after(segment, "usagePercent:")?;
    let reset_in_seconds = number_after(segment, "resetInSec:")?;
    Some(ParsedWindow {
        usage_percent,
        reset_in_seconds,
    })
}

fn number_after(value: &str, marker: &str) -> Option<f64> {
    let start = value.find(marker)? + marker.len();
    let tail = value[start..].trim_start();
    let number = tail
        .chars()
        .take_while(|character| {
            character.is_ascii_digit() || matches!(character, '-' | '+' | '.' | 'e' | 'E')
        })
        .collect::<String>();
    if number.is_empty() {
        None
    } else {
        number.parse().ok()
    }
}

fn parse_data_slots(
    body: &str,
) -> (
    Option<ParsedWindow>,
    Option<ParsedWindow>,
    Option<ParsedWindow>,
) {
    let mut rolling = None;
    let mut weekly = None;
    let mut monthly = None;
    for segment in body.split("data-slot=\"usage-item\"").skip(1) {
        let block = &segment[..segment.floor_char_boundary(1400)];
        let Some(label) = text_after(block, "data-slot=\"usage-label\">") else {
            continue;
        };
        let Some(usage_text) = text_after(block, "data-slot=\"usage-value\">") else {
            continue;
        };
        let Some(usage_percent) = first_number(&usage_text) else {
            continue;
        };
        let reset_text = text_after(block, "data-slot=\"reset-time\">")
            .or_else(|| text_after(block, "data-slot=\"reset-now\">"))
            .unwrap_or_default();
        let reset_in_seconds = parse_human_duration(&strip_markup(&reset_text)).unwrap_or_default();
        let parsed = ParsedWindow {
            usage_percent,
            reset_in_seconds,
        };
        let lower = label.to_ascii_lowercase();
        if lower.contains("rolling") || lower.contains("5 hour") {
            rolling = Some(parsed);
        } else if lower.contains("weekly") {
            weekly = Some(parsed);
        } else if lower.contains("monthly") {
            monthly = Some(parsed);
        }
    }
    (rolling, weekly, monthly)
}

fn text_after(value: &str, marker: &str) -> Option<String> {
    let start = value.find(marker)? + marker.len();
    let tail = &value[start..];
    let end = tail.find('<').unwrap_or(tail.len());
    Some(tail[..end].to_string())
}

fn first_number(value: &str) -> Option<f64> {
    let start = value.find(|character: char| character.is_ascii_digit() || character == '-')?;
    let number = value[start..]
        .chars()
        .take_while(|character| character.is_ascii_digit() || matches!(character, '-' | '.'))
        .collect::<String>();
    number.parse().ok()
}

fn strip_markup(value: &str) -> String {
    let mut result = String::new();
    let mut in_tag = false;
    for character in value.chars() {
        match character {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => result.push(character),
            _ => {}
        }
    }
    result
        .replace("Resets in", "")
        .replace("resets in", "")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

fn parse_human_duration(value: &str) -> Option<f64> {
    let lower = value.to_ascii_lowercase();
    if lower.trim().is_empty() || lower.contains("now") {
        return Some(0.0);
    }
    let mut total = 0.0;
    let mut found = false;
    let words = lower.split_whitespace().collect::<Vec<_>>();
    for pair in words.windows(2) {
        let Ok(amount) = pair[0]
            .trim_matches(|character: char| !character.is_ascii_digit() && character != '.')
            .parse::<f64>()
        else {
            continue;
        };
        let unit = pair[1].trim_matches(|character: char| !character.is_ascii_alphabetic());
        let multiplier = if unit.starts_with("day") {
            86_400.0
        } else if unit.starts_with("hour") || unit == "hr" || unit == "hrs" {
            3_600.0
        } else if unit.starts_with("minute") || unit == "min" || unit == "mins" {
            60.0
        } else if unit.starts_with("second") || unit == "sec" || unit == "secs" {
            1.0
        } else {
            continue;
        };
        total += amount * multiplier;
        found = true;
    }
    found.then_some(total)
}

/// The longest reset the page can honestly mean: the monthly window with
/// plenty of slack. A longer value, or one that is not a number, is junk.
const MAX_RESET_SECONDS: f64 = 400.0 * 86_400.0;

/// When a window resets, from the page's seconds-until-reset. `None` for no
/// reset, junk, or a value too large to add to the clock (which used to
/// panic and leave the account unrefreshable).
fn reset_time(reset_in_seconds: f64) -> Option<String> {
    let seconds = reset_in_seconds.round();
    if !seconds.is_finite() || seconds <= 0.0 || seconds > MAX_RESET_SECONDS {
        return None;
    }
    let offset = Duration::try_seconds(seconds as i64)?;
    Utc::now()
        .checked_add_signed(offset)
        .map(|resets_at| resets_at.to_rfc3339())
}

fn normalize_window(
    id: &str,
    label: &str,
    raw: ParsedWindow,
    window_seconds: Option<u64>,
) -> UsageWindow {
    let used = raw.usage_percent.clamp(0.0, 100.0);
    let resets_at = if used > 0.0 {
        reset_time(raw.reset_in_seconds)
    } else {
        None
    };
    UsageWindow {
        id: id.into(),
        label: label.into(),
        used_percent: Some(used),
        remaining_percent: Some((100.0 - used).max(0.0)),
        resets_at,
        window_seconds,
        kind: None,
    }
}

fn is_generic_service_email(email: &str) -> bool {
    let lower = email.to_ascii_lowercase();
    let generic_prefixes = [
        "support@",
        "help@",
        "contact@",
        "info@",
        "team@",
        "press@",
        "privacy@",
        "security@",
        "legal@",
        "billing@",
        "sales@",
        "noreply@",
        "no-reply@",
    ];
    generic_prefixes
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

fn is_plausible_email(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.len() < 5 || trimmed.len() > 254 {
        return false;
    }
    if trimmed.contains(' ')
        || trimmed.contains('\\')
        || trimmed.contains('"')
        || trimmed.contains('\'')
    {
        return false;
    }
    let Some((local, domain)) = trimmed.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.is_empty() {
        return false;
    }
    if !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.') {
        return false;
    }
    !is_generic_service_email(trimmed)
}

pub fn parse_email_from_dashboard(body: &str) -> Option<String> {
    let markers = [
        "email",
        "user_email",
        "useremail",
        "emailaddress",
        "email_address",
        "mail",
    ];

    let lower = body.to_ascii_lowercase();
    for marker in markers {
        let mut search_from = 0;
        while let Some(pos) = lower[search_from..].find(marker) {
            let match_idx = search_from + pos;
            if match_idx > 0 {
                let prev = lower.as_bytes()[match_idx - 1];
                if prev.is_ascii_alphanumeric() || prev == b'_' {
                    search_from = match_idx + marker.len();
                    continue;
                }
            }
            let start = match_idx + marker.len();
            let tail = &body[start..body.floor_char_boundary(start + 250)];
            if let Some(colon_pos) = tail.find(':') {
                if colon_pos <= 10 {
                    let after_colon = tail[colon_pos + 1..].trim_start();
                    let trimmed = after_colon.trim_start_matches(['"', '\'', '\\']);
                    let candidate = trimmed
                        .chars()
                        .take_while(|&c| {
                            c != '"'
                                && c != '\''
                                && c != '\\'
                                && c != ','
                                && c != '}'
                                && c != ']'
                                && c != '<'
                                && c != '>'
                                && !c.is_whitespace()
                        })
                        .collect::<String>();
                    if is_plausible_email(&candidate) {
                        return Some(candidate);
                    }
                }
            }
            search_from = start;
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `prefix`, then ASCII filler, so that a three-byte "€" starts at byte
    /// `at` and straddles a limit that ends one or two bytes later.
    fn euro_at(prefix: &str, at: usize) -> String {
        assert!(prefix.len() <= at);
        format!("{prefix}{}€ tail", "x".repeat(at - prefix.len()))
    }

    #[test]
    fn a_multi_byte_character_at_the_window_limit_does_not_panic() {
        let body = euro_at("rollingUsage:{usagePercent:25,resetInSec:1800,", 699);
        assert!(!body.is_char_boundary(700));
        let parsed = parse_ssr_window(&body, "rollingUsage").unwrap();
        assert_eq!(parsed.usage_percent, 25.0);
        assert_eq!(parsed.reset_in_seconds, 1800.0);
    }

    #[test]
    fn a_multi_byte_character_at_the_usage_item_limit_does_not_panic() {
        let item = r#"><span data-slot="usage-label">Weekly</span><span data-slot="usage-value">40%</span>"#;
        let segment = euro_at(item, 1399);
        assert!(!segment.is_char_boundary(1400));
        let body = format!(r#"<div data-slot="usage-item"{segment}"#);
        let (_, weekly, _) = parse_data_slots(&body);
        assert_eq!(weekly.unwrap().usage_percent, 40.0);
    }

    #[test]
    fn a_multi_byte_character_at_the_email_limit_does_not_panic() {
        let tail = euro_at(r#"":"#, 249);
        assert!(!tail.is_char_boundary(250));
        let body = format!(r#"{{"email{tail}"#);
        assert_eq!(parse_email_from_dashboard(&body), None);
    }

    #[test]
    fn a_huge_or_junk_reset_value_shows_no_reset_time_instead_of_panicking() {
        let parsed = parse_ssr_window(
            "rollingUsage:{usagePercent:25,resetInSec:1e999}",
            "rollingUsage",
        )
        .unwrap();
        assert!(parsed.reset_in_seconds.is_infinite());
        for reset_in_seconds in [
            parsed.reset_in_seconds,
            f64::NAN,
            9.3e18,
            MAX_RESET_SECONDS + 1.0,
            -5.0,
            0.2,
        ] {
            let window = normalize_window(
                "rolling",
                "Rolling",
                ParsedWindow {
                    usage_percent: 25.0,
                    reset_in_seconds,
                },
                None,
            );
            assert_eq!(window.resets_at, None, "{reset_in_seconds}");
        }
        let window = normalize_window(
            "rolling",
            "Rolling",
            ParsedWindow {
                usage_percent: 25.0,
                reset_in_seconds: 1800.0,
            },
            None,
        );
        assert!(window.resets_at.is_some());
        let human = parse_human_duration(&format!("{} days", "9".repeat(400))).unwrap();
        assert_eq!(reset_time(human), None);
    }

    #[test]
    fn parses_email_from_dashboard_json_script() {
        let html = r#"<script id="__NEXT_DATA__">{"props":{"pageProps":{"user":{"email":"dev@opencode.ai"}}}}</script>"#;
        assert_eq!(
            parse_email_from_dashboard(html),
            Some("dev@opencode.ai".into())
        );
    }

    #[test]
    fn parses_email_from_escaped_next_f_stream() {
        let html = r#"self.__next_f.push([1,"7:[\"$\",\"div\",null,{\"user\":{\"email\":\"user.name@company.org\"}}]"])"#;
        assert_eq!(
            parse_email_from_dashboard(html),
            Some("user.name@company.org".into())
        );
    }

    #[test]
    fn ignores_generic_service_emails() {
        let html = r#"<footer><script>{"email":"support@opencode.ai"}</script></footer>"#;
        assert_eq!(parse_email_from_dashboard(html), None);
    }

    #[test]
    fn returns_none_when_no_email_present() {
        let html = r#"<div><h1>Welcome to OpenCode Go</h1></div>"#;
        assert_eq!(parse_email_from_dashboard(html), None);
    }

    #[test]
    fn parses_ssr_usage_in_either_field_order() {
        let html = r#"rollingUsage:$R[1]={resetInSec:1800,usagePercent:25}"#;
        let parsed = parse_ssr_window(html, "rollingUsage").unwrap();
        assert_eq!(parsed.usage_percent, 25.0);
        assert_eq!(parsed.reset_in_seconds, 1800.0);
    }

    #[test]
    fn normalizes_pasted_cookie_header() {
        assert_eq!(normalize_cookie("auth=abc123; Path=/").unwrap(), "abc123");
        assert_eq!(normalize_cookie("abc123").unwrap(), "abc123");
        assert_eq!(normalize_cookie("  auth=abc123  ").unwrap(), "abc123");

        // Header injection attempts must be rejected, not normalized.
        assert!(normalize_cookie("abc123\r\nX-Injected: 1").is_err());
        assert!(normalize_cookie("auth=abc123\nSet-Cookie: x=1").is_err());
        assert!(normalize_cookie("abc\u{7f}123").is_err());
        assert!(normalize_cookie("abc\u{0000}123").is_err());
    }

    #[test]
    fn parses_human_reset_duration() {
        assert_eq!(parse_human_duration("1 hour 30 minutes"), Some(5400.0));
    }

    #[test]
    fn validates_opencode_workspace_ids() {
        assert!(is_valid_workspace_id("mystic-patrol-3ls3t"));
        assert!(is_valid_workspace_id("workspace_123"));
        assert!(is_valid_workspace_id("ABC-123_xyz"));

        assert!(!is_valid_workspace_id(""));
        assert!(!is_valid_workspace_id("   "));
        assert!(!is_valid_workspace_id("../admin"));
        assert!(!is_valid_workspace_id("foo/bar"));
        assert!(!is_valid_workspace_id("foo\\bar"));
        assert!(!is_valid_workspace_id("foo?bar"));
        assert!(!is_valid_workspace_id("foo#bar"));
        assert!(!is_valid_workspace_id("foo bar"));
        assert!(!is_valid_workspace_id(&"a".repeat(161)));
    }

    #[test]
    fn normalize_window_skips_resets_at_when_unused() {
        let raw = ParsedWindow {
            usage_percent: 0.0,
            reset_in_seconds: 1800.0,
        };
        let window = normalize_window("rolling", "Rolling", raw, Some(1800));
        assert_eq!(window.used_percent, Some(0.0));
        assert!(window.resets_at.is_none());
    }

    #[test]
    fn normalize_window_synthesizes_resets_at_when_used() {
        let raw = ParsedWindow {
            usage_percent: 25.0,
            reset_in_seconds: 1800.0,
        };
        let window = normalize_window("rolling", "Rolling", raw, Some(1800));
        assert_eq!(window.used_percent, Some(25.0));
        assert!(window.resets_at.is_some());
    }

    #[test]
    fn opencode_status_error_mapping() {
        assert!(matches!(
            opencode_status_error(StatusCode::UNAUTHORIZED, None),
            Some(ProviderError::Auth)
        ));
        assert!(matches!(
            opencode_status_error(StatusCode::FORBIDDEN, None),
            Some(ProviderError::Auth)
        ));
        assert!(matches!(
            opencode_status_error(StatusCode::TOO_MANY_REQUESTS, Some("120")),
            Some(ProviderError::RateLimited { message, retry_after })
                if message.contains("Retry after 120")
                    && retry_after == Some(std::time::Duration::from_secs(120))
        ));
        assert!(matches!(
            opencode_status_error(StatusCode::INTERNAL_SERVER_ERROR, None),
            Some(ProviderError::Transient(_))
        ));
        assert!(opencode_status_error(StatusCode::OK, None).is_none());
    }
}
