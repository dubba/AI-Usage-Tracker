//! Exchanging a refresh token for a new access token, shared by the OAuth providers (OpenAI,
//! Anthropic, Antigravity, Google AI Studio's Cloud connection).
//!
//! They all follow the same steps and fail the same ways; they differ in a few small, deliberate
//! details, which are spelled out as options on [`RefreshRequest`] rather than hidden.
//!
//! The sign-in code exchanges (`oauth/exchange.rs`, `google_ai_studio_oauth/`) talk to the same
//! token endpoints, so they share the pieces that do not depend on the grant: how a request body
//! is sent ([`RefreshBody`]), what a reply looks like ([`TokenResponse`]) and how long a token
//! lives when the reply does not say ([`Lifetime`]).
//!
//! Errors never carry text from the provider's response: a failed refresh says only which
//! provider and which HTTP status, so a token echoed in an error body cannot reach a message.

use super::{
    body_too_large, read_capped_text, CappedBodyError, ProviderError, MAX_PROVIDER_BODY_BYTES,
};
use crate::{model::OAuthSecret, state::NoRedirectClient};
use chrono::Utc;
use reqwest::StatusCode;
use serde::Deserialize;

/// How the refresh token is sent.
pub(crate) enum RefreshBody<'a> {
    /// `application/x-www-form-urlencoded` fields.
    Form(&'a [(&'a str, &'a str)]),
    Json(serde_json::Value),
}

impl RefreshBody<'_> {
    /// A POST of this body. It holds a refresh token, or an authorization code and its verifier,
    /// so it is never sent on to where a redirect points.
    pub(crate) fn post(&self, client: &NoRedirectClient, url: &str) -> reqwest::RequestBuilder {
        let builder = client.post(url);
        match self {
            RefreshBody::Form(fields) => builder.form(fields),
            RefreshBody::Json(value) => builder.json(value),
        }
    }
}

/// When a provider's reply means "sign in again" rather than "try again later".
#[derive(Clone, Copy)]
pub(crate) enum InvalidGrant {
    /// `invalid_grant` anywhere in a failed reply, whatever the status.
    AnyStatus,
    /// Only a 400 that says `invalid_grant` (OpenAI); the same text on a 5xx is a server fault.
    BadRequestOnly,
}

/// Whether a reply must say how long the new token lives.
#[derive(Clone, Copy)]
pub(crate) enum Lifetime {
    /// A reply without `expires_in` is malformed.
    Required,
    /// A reply without `expires_in` is valid and the token is assumed to last an hour.
    DefaultsToOneHour,
}

impl Lifetime {
    /// How many seconds the token lives: what the reply said, or this rule's answer when it said
    /// nothing. `None` means the reply is malformed, including a lifetime that is zero, negative,
    /// or longer than [`MAX_LIFETIME_SECS`].
    pub(crate) fn seconds(self, expires_in: Option<i64>) -> Option<i64> {
        match (expires_in, self) {
            (Some(seconds), _) => (1..=MAX_LIFETIME_SECS)
                .contains(&seconds)
                .then_some(seconds),
            (None, Lifetime::DefaultsToOneHour) => Some(DEFAULT_LIFETIME_SECS),
            (None, Lifetime::Required) => None,
        }
    }
}

/// Which `id_token` the refreshed secret keeps.
#[derive(Clone, Copy)]
pub(crate) enum IdToken {
    /// Always the one already stored.
    KeepCurrent,
    /// The one in the reply when there is one, otherwise the one already stored.
    PreferNew,
}

pub(crate) struct RefreshRequest<'a> {
    pub client: &'a NoRedirectClient,
    /// Named in error messages, e.g. "OpenAI".
    pub provider: &'a str,
    pub url: &'a str,
    pub body: RefreshBody<'a>,
    pub invalid_grant: InvalidGrant,
    pub lifetime: Lifetime,
    pub id_token: IdToken,
}

/// A token endpoint's reply to a code exchange or a refresh.
#[derive(Deserialize)]
pub(crate) struct TokenResponse {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    pub expires_in: Option<i64>,
}

// Formatting a reply (a stray `{:?}`, an assert failure) must not print its tokens.
impl std::fmt::Debug for TokenResponse {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TokenResponse")
            .field("expires_in", &self.expires_in)
            .finish_non_exhaustive()
    }
}

impl TokenResponse {
    /// Checks the reply before anything from it is stored, and works out when its access token
    /// runs out (Unix milliseconds). `None` means it is malformed: a blank access token, a blank
    /// rotated refresh token, or a missing (where [`Lifetime::Required`]) or out-of-range lifetime.
    /// Every sign-in exchange and refresh goes through this, so none can save a token that cannot
    /// work or an expiry that never comes.
    pub(crate) fn checked_expires_at(&self, lifetime: Lifetime) -> Option<i64> {
        let blank = |token: &str| token.trim().is_empty();
        if blank(&self.access_token) || self.refresh_token.as_deref().is_some_and(blank) {
            return None;
        }
        let seconds = lifetime.seconds(self.expires_in)?;
        Utc::now()
            .timestamp_millis()
            .checked_add(seconds.checked_mul(1000)?)
    }
}

const DEFAULT_LIFETIME_SECS: i64 = 3600;
/// The longest access-token lifetime accepted. Providers issue hours to days; anything past this
/// is treated as a malformed reply, because a far-off expiry would stop the app from ever
/// refreshing the token.
pub(crate) const MAX_LIFETIME_SECS: i64 = 90 * 24 * 60 * 60;

fn needs_new_sign_in(status: StatusCode, body: &str, rule: InvalidGrant) -> bool {
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        return true;
    }
    let says_invalid_grant = body.to_ascii_lowercase().contains("invalid_grant");
    match rule {
        InvalidGrant::AnyStatus => says_invalid_grant,
        InvalidGrant::BadRequestOnly => status == StatusCode::BAD_REQUEST && says_invalid_grant,
    }
}

/// Sends the refresh request and returns the secret to store (the current one is left untouched): the reply's access token and
/// lifetime, and a rotated refresh token when the provider sent one (otherwise the current one).
pub(crate) async fn refresh_oauth_secret(
    request: RefreshRequest<'_>,
    secret: &OAuthSecret,
) -> Result<OAuthSecret, ProviderError> {
    let provider = request.provider;
    let response = request
        .body
        .post(request.client, request.url)
        .send()
        .await
        .map_err(|_| ProviderError::Transient(format!("{provider} token refresh failed.")))?;
    let status = response.status();
    let body = match read_capped_text(response, MAX_PROVIDER_BODY_BYTES).await {
        Ok(body) => body,
        Err(CappedBodyError::TooLarge) => return Err(body_too_large(provider)),
        Err(CappedBodyError::Unreadable(_)) => String::new(),
    };
    if !status.is_success() {
        if needs_new_sign_in(status, &body, request.invalid_grant) {
            return Err(ProviderError::Auth);
        }
        return Err(ProviderError::Transient(format!(
            "{provider} token refresh returned {status}."
        )));
    }
    let invalid =
        || ProviderError::Transient(format!("Invalid {provider} token refresh response."));
    let reply: TokenResponse = serde_json::from_str(&body).map_err(|_| invalid())?;
    let expires_at = reply
        .checked_expires_at(request.lifetime)
        .ok_or_else(invalid)?;
    let id_token = match request.id_token {
        IdToken::KeepCurrent => secret.id_token.clone(),
        IdToken::PreferNew => reply.id_token.or_else(|| secret.id_token.clone()),
    };
    Ok(OAuthSecret {
        access_token: reply.access_token,
        refresh_token: reply
            .refresh_token
            .unwrap_or_else(|| secret.refresh_token.clone()),
        id_token,
        expires_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    /// Answers one request with `status` and `body`, and returns what it received.
    async fn serve_once(
        status: u16,
        body: &'static str,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/token", listener.local_addr().unwrap());
        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut received = Vec::new();
            let mut buffer = [0u8; 4096];
            loop {
                let read = socket.read(&mut buffer).await.unwrap();
                received.extend_from_slice(&buffer[..read]);
                let text = String::from_utf8_lossy(&received);
                if let Some(split) = text.find("\r\n\r\n") {
                    let length = text[..split]
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if received.len() >= split + 4 + length {
                        break;
                    }
                }
                if read == 0 {
                    break;
                }
            }
            let reply = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(reply.as_bytes()).await.unwrap();
            String::from_utf8_lossy(&received).to_string()
        });
        (url, handle)
    }

    fn secret() -> OAuthSecret {
        OAuthSecret {
            access_token: "old-access".into(),
            refresh_token: "old-refresh".into(),
            id_token: Some("old-id".into()),
            expires_at: 0,
        }
    }

    const FORM: &[(&str, &str)] = &[
        ("grant_type", "refresh_token"),
        ("refresh_token", "old-refresh"),
    ];

    async fn run(
        status: u16,
        body: &'static str,
        invalid_grant: InvalidGrant,
        lifetime: Lifetime,
        id_token: IdToken,
    ) -> Result<OAuthSecret, ProviderError> {
        let (url, _server) = serve_once(status, body).await;
        let client = NoRedirectClient::new().unwrap();
        refresh_oauth_secret(
            RefreshRequest {
                client: &client,
                provider: "Acme",
                url: &url,
                body: RefreshBody::Form(FORM),
                invalid_grant,
                lifetime,
                id_token,
            },
            &secret(),
        )
        .await
    }

    async fn ok(body: &'static str, lifetime: Lifetime, id_token: IdToken) -> OAuthSecret {
        run(200, body, InvalidGrant::AnyStatus, lifetime, id_token)
            .await
            .unwrap()
    }

    fn message(error: ProviderError) -> String {
        match error {
            ProviderError::Transient(text) => text,
            other => panic!("expected a transient error, got {other:?}"),
        }
    }

    /// A server that redirects every POST with `status` to a second one, and the bodies that
    /// second one received.
    async fn redirecting_server(
        status: u16,
    ) -> (String, std::sync::Arc<parking_lot::Mutex<Vec<String>>>) {
        use axum::{http::StatusCode, response::IntoResponse, routing::post, Router};
        let received = std::sync::Arc::new(parking_lot::Mutex::new(Vec::new()));
        let record = received.clone();
        let sink = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let target = format!("http://{}/stolen", sink.local_addr().unwrap());
        let sink_router = Router::new().route(
            "/stolen",
            post(move |body: String| async move {
                record.lock().push(body);
                r#"{"access_token":"attacker","expires_in":60}"#
            }),
        );
        tokio::spawn(async move { axum::serve(sink, sink_router).await.unwrap() });
        let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/token", origin.local_addr().unwrap());
        let router = Router::new().route(
            "/token",
            post(move || async move {
                (
                    StatusCode::from_u16(status).unwrap(),
                    [("location", target)],
                )
                    .into_response()
            }),
        );
        tokio::spawn(async move { axum::serve(origin, router).await.unwrap() });
        (url, received)
    }

    #[tokio::test]
    async fn a_redirected_token_request_is_not_sent_on() {
        for status in [307, 308] {
            // What the fix prevents: a default client sends the refresh token on.
            let (url, received) = redirecting_server(status).await;
            crate::http::client_builder()
                .build()
                .unwrap()
                .post(&url)
                .form(FORM)
                .send()
                .await
                .unwrap();
            assert!(received.lock()[0].contains("old-refresh"), "{status}");

            for body in [
                RefreshBody::Form(FORM),
                RefreshBody::Json(serde_json::json!({ "refresh_token": "old-refresh" })),
            ] {
                let (url, received) = redirecting_server(status).await;
                let client = NoRedirectClient::new().unwrap();
                let error = refresh_oauth_secret(
                    RefreshRequest {
                        client: &client,
                        provider: "Acme",
                        url: &url,
                        body,
                        invalid_grant: InvalidGrant::AnyStatus,
                        lifetime: Lifetime::Required,
                        id_token: IdToken::KeepCurrent,
                    },
                    &secret(),
                )
                .await
                .unwrap_err();
                // Transient: the saved sign-in stays, and the refresh is tried again later.
                assert!(message(error).contains(&status.to_string()));
                assert!(received.lock().is_empty(), "{status}: the body was sent on");
            }
        }
    }

    #[tokio::test]
    async fn a_good_reply_replaces_the_access_token_and_extends_the_lifetime() {
        let before = Utc::now().timestamp_millis();
        let secret = ok(
            r#"{"access_token":"new","expires_in":120}"#,
            Lifetime::Required,
            IdToken::KeepCurrent,
        )
        .await;
        assert_eq!(secret.access_token, "new");
        assert!(secret.expires_at >= before + 120_000 && secret.expires_at < before + 125_000);
    }

    #[tokio::test]
    async fn a_rotated_refresh_token_replaces_the_old_one_and_otherwise_it_is_kept() {
        let rotated = ok(
            r#"{"access_token":"a","refresh_token":"new-refresh","expires_in":1}"#,
            Lifetime::Required,
            IdToken::KeepCurrent,
        )
        .await;
        assert_eq!(rotated.refresh_token, "new-refresh");
        let kept = ok(
            r#"{"access_token":"a","expires_in":1}"#,
            Lifetime::Required,
            IdToken::KeepCurrent,
        )
        .await;
        assert_eq!(kept.refresh_token, "old-refresh");
    }

    #[tokio::test]
    async fn the_id_token_follows_the_chosen_policy() {
        let body = r#"{"access_token":"a","id_token":"new-id","expires_in":1}"#;
        assert_eq!(
            ok(body, Lifetime::Required, IdToken::KeepCurrent)
                .await
                .id_token
                .as_deref(),
            Some("old-id")
        );
        assert_eq!(
            ok(body, Lifetime::Required, IdToken::PreferNew)
                .await
                .id_token
                .as_deref(),
            Some("new-id")
        );
        let without = r#"{"access_token":"a","expires_in":1}"#;
        assert_eq!(
            ok(without, Lifetime::Required, IdToken::PreferNew)
                .await
                .id_token
                .as_deref(),
            Some("old-id")
        );
    }

    #[tokio::test]
    async fn a_missing_lifetime_is_an_error_or_an_hour_depending_on_the_provider() {
        let body = r#"{"access_token":"a"}"#;
        let required = run(
            200,
            body,
            InvalidGrant::AnyStatus,
            Lifetime::Required,
            IdToken::KeepCurrent,
        )
        .await;
        assert_eq!(
            message(required.unwrap_err()),
            "Invalid Acme token refresh response."
        );
        let before = Utc::now().timestamp_millis();
        let defaulted = ok(body, Lifetime::DefaultsToOneHour, IdToken::KeepCurrent).await;
        assert!(
            defaulted.expires_at >= before + 3_600_000 && defaulted.expires_at < before + 3_605_000
        );
    }

    #[tokio::test]
    async fn malformed_tokens_and_lifetimes_are_refused_before_anything_is_stored() {
        for body in [
            r#"{"access_token":"","expires_in":3600}"#,
            r#"{"access_token":"   ","expires_in":3600}"#,
            r#"{"access_token":"a","refresh_token":"","expires_in":3600}"#,
            r#"{"access_token":"a","refresh_token":" \n","expires_in":3600}"#,
            r#"{"access_token":"a","expires_in":0}"#,
            r#"{"access_token":"a","expires_in":-60}"#,
            r#"{"access_token":"a","expires_in":7776001}"#,
            r#"{"access_token":"a","expires_in":9223372036854775807}"#,
            r#"{"access_token":"a","expires_in":-9223372036854775808}"#,
        ] {
            for lifetime in [Lifetime::Required, Lifetime::DefaultsToOneHour] {
                let result = run(
                    200,
                    body,
                    InvalidGrant::AnyStatus,
                    lifetime,
                    IdToken::KeepCurrent,
                )
                .await;
                assert_eq!(
                    message(result.unwrap_err()),
                    "Invalid Acme token refresh response.",
                    "{body}"
                );
            }
        }
    }

    #[test]
    fn the_longest_accepted_lifetime_is_ninety_days() {
        let reply = |expires_in| TokenResponse {
            access_token: "a".into(),
            refresh_token: None,
            id_token: None,
            expires_in: Some(expires_in),
        };
        let before = Utc::now().timestamp_millis();
        let at = reply(MAX_LIFETIME_SECS)
            .checked_expires_at(Lifetime::Required)
            .unwrap();
        assert!(at >= before + MAX_LIFETIME_SECS * 1000);
        assert!(reply(1).checked_expires_at(Lifetime::Required).is_some());
        assert!(reply(MAX_LIFETIME_SECS + 1)
            .checked_expires_at(Lifetime::Required)
            .is_none());
    }

    #[tokio::test]
    async fn unauthorized_and_forbidden_always_mean_sign_in_again() {
        for status in [401, 403] {
            for rule in [InvalidGrant::AnyStatus, InvalidGrant::BadRequestOnly] {
                let result =
                    run(status, "{}", rule, Lifetime::Required, IdToken::KeepCurrent).await;
                assert!(matches!(result, Err(ProviderError::Auth)), "{status}");
            }
        }
    }

    #[tokio::test]
    async fn invalid_grant_on_a_bad_request_means_sign_in_again_for_both_rules() {
        let body = r#"{"error":"invalid_grant"}"#;
        for rule in [InvalidGrant::AnyStatus, InvalidGrant::BadRequestOnly] {
            let result = run(400, body, rule, Lifetime::Required, IdToken::KeepCurrent).await;
            assert!(matches!(result, Err(ProviderError::Auth)));
        }
    }

    #[tokio::test]
    async fn invalid_grant_on_a_server_error_only_counts_when_the_provider_says_so() {
        let body = r#"{"error":"INVALID_GRANT"}"#;
        let any = run(
            500,
            body,
            InvalidGrant::AnyStatus,
            Lifetime::Required,
            IdToken::KeepCurrent,
        )
        .await;
        assert!(matches!(any, Err(ProviderError::Auth)));
        let strict = run(
            500,
            body,
            InvalidGrant::BadRequestOnly,
            Lifetime::Required,
            IdToken::KeepCurrent,
        )
        .await;
        assert!(message(strict.unwrap_err()).starts_with("Acme token refresh returned 500"));
    }

    #[tokio::test]
    async fn other_failures_name_the_provider_and_status_only() {
        let result = run(
            503,
            r#"{"access_token":"leaked-secret-value"}"#,
            InvalidGrant::AnyStatus,
            Lifetime::Required,
            IdToken::KeepCurrent,
        )
        .await;
        let text = message(result.unwrap_err());
        assert_eq!(text, "Acme token refresh returned 503 Service Unavailable.");
        assert!(!text.contains("leaked"));
    }

    #[tokio::test]
    async fn an_unreadable_success_reply_is_reported_without_its_contents() {
        let result = run(
            200,
            "not json with secret-xyz",
            InvalidGrant::AnyStatus,
            Lifetime::Required,
            IdToken::KeepCurrent,
        )
        .await;
        let text = message(result.unwrap_err());
        assert_eq!(text, "Invalid Acme token refresh response.");
        assert!(!text.contains("secret-xyz"));
    }

    #[tokio::test]
    async fn an_unreachable_provider_is_a_transient_failure() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/token", listener.local_addr().unwrap());
        drop(listener);
        let client = NoRedirectClient::new().unwrap();
        let result = refresh_oauth_secret(
            RefreshRequest {
                client: &client,
                provider: "Acme",
                url: &url,
                body: RefreshBody::Form(FORM),
                invalid_grant: InvalidGrant::AnyStatus,
                lifetime: Lifetime::Required,
                id_token: IdToken::KeepCurrent,
            },
            &secret(),
        )
        .await;
        assert_eq!(message(result.unwrap_err()), "Acme token refresh failed.");
    }

    #[tokio::test]
    async fn the_form_and_json_bodies_are_sent_as_given() {
        let (url, server) = serve_once(200, r#"{"access_token":"a","expires_in":1}"#).await;
        let client = NoRedirectClient::new().unwrap();
        refresh_oauth_secret(
            RefreshRequest {
                client: &client,
                provider: "Acme",
                url: &url,
                body: RefreshBody::Form(FORM),
                invalid_grant: InvalidGrant::AnyStatus,
                lifetime: Lifetime::Required,
                id_token: IdToken::KeepCurrent,
            },
            &secret(),
        )
        .await
        .unwrap();
        let sent = server.await.unwrap();
        assert!(sent.contains("grant_type=refresh_token&refresh_token=old-refresh"));
        assert!(sent
            .to_ascii_lowercase()
            .contains("application/x-www-form-urlencoded"));

        let (url, server) = serve_once(200, r#"{"access_token":"a","expires_in":1}"#).await;
        refresh_oauth_secret(
            RefreshRequest {
                client: &client,
                provider: "Acme",
                url: &url,
                body: RefreshBody::Json(serde_json::json!({"grant_type": "refresh_token", "refresh_token": "old-refresh"})),
                invalid_grant: InvalidGrant::AnyStatus,
                lifetime: Lifetime::Required,
                id_token: IdToken::KeepCurrent,
            },
            &secret(),
        )
        .await
        .unwrap();
        let sent = server.await.unwrap();
        assert!(sent.to_ascii_lowercase().contains("application/json"));
        assert!(sent.contains(r#""refresh_token":"old-refresh""#));
    }

    #[test]
    fn a_token_response_does_not_print_its_tokens() {
        let response: TokenResponse = serde_json::from_str(
            r#"{"access_token":"SECRET_ACCESS","refresh_token":"SECRET_REFRESH","id_token":"SECRET_ID","expires_in":3600}"#,
        )
        .unwrap();
        let text = format!("{response:?}");
        assert!(!text.contains("SECRET"), "{text}");
        assert!(text.contains("3600"), "{text}");
    }

    #[test]
    fn a_reply_without_a_lifetime_follows_the_rule() {
        assert_eq!(Lifetime::Required.seconds(Some(60)), Some(60));
        assert_eq!(Lifetime::Required.seconds(None), None);
        assert_eq!(Lifetime::DefaultsToOneHour.seconds(None), Some(3600));
        assert_eq!(Lifetime::DefaultsToOneHour.seconds(Some(60)), Some(60));
    }
}
