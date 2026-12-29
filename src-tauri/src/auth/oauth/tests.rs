use super::*;
use crate::model::now_rfc3339;
use crate::model::LoginState;
use crate::test_support::TestApp;
use tokio::sync::oneshot;

#[test]
fn extracts_openai_claims() {
    let payload = serde_json::json!({
        "email": "person@example.com",
        "exp": 2000000000,
        "https://api.openai.com/auth": {
            "chatgpt_account_id": "acct_123",
            "chatgpt_plan_type": "plus"
        }
    });
    let token = format!("x.{}.y", URL_SAFE_NO_PAD.encode(payload.to_string()));
    let claims = decode_claims(&token).unwrap();
    assert_eq!(claims.email.as_deref(), Some("person@example.com"));
    assert_eq!(claims.account_id.as_deref(), Some("acct_123"));
    assert_eq!(claims.plan.as_deref(), Some("plus"));
}

fn reconnect_context(app: Arc<AppState>, target: Option<&str>) -> LoginContext {
    LoginContext {
        app,
        attempt_id: "attempt".into(),
        label: "Work".into(),
        reconnect_account_id: target.map(str::to_string),
        provider: Provider::Openai,
        verifier: "v".into(),
        expected_state: "s".into(),
        redirect_uri: "http://localhost:1455/auth/callback".into(),
        callback_claimed: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    }
}

fn stored_openai(app: &AppState, email: Option<&str>, account_id: Option<&str>) -> Account {
    let now = now_rfc3339();
    app.store
        .upsert(Account {
            id: "existing".into(),
            label: "Work".into(),
            provider: Provider::Openai,
            email: email.map(str::to_string),
            provider_account_id: account_id.map(str::to_string),
            chatgpt_account_id: account_id.map(str::to_string),
            created_at: now.clone(),
            updated_at: now,
            last_error: Some("expired".into()),
            auth_required: true,
            ..Account::for_test()
        })
        .unwrap()
}

#[test]
fn a_reconnect_updates_the_account_only_when_the_same_person_signs_in() {
    let me = Some("me@example.com");
    for (stored_email, email, account_id, updates) in [
        // The provider may report another id for the same address, or no identity at all.
        (me, Some("ME@example.com"), Some("user-sub"), true),
        (me, None, None, true),
        (me, Some("other@example.com"), Some("acct_other"), false),
        // Without a stored address, a conflicting account id is refused.
        (None, Some("other@example.com"), Some("acct_other"), false),
    ] {
        let app = TestApp::new();
        stored_openai(&app, stored_email, Some("acct_old"));
        let context = reconnect_context(app.clone(), Some("existing"));
        let identity = ProviderIdentity {
            email: email.map(str::to_string),
            account_id: account_id.map(str::to_string),
            plan: None,
        };
        let found = find_account_to_update(&context, &identity).map(|account| account.id);
        assert_eq!(
            found,
            updates.then(|| "existing".to_string()),
            "{identity:?}"
        );
    }
}

#[test]
fn id_token_claims_fill_identity_gaps() {
    let payload = serde_json::json!({
        "email": "person@example.com",
        "https://api.openai.com/auth": { "chatgpt_account_id": "acct_123" }
    });
    let token = format!("x.{}.y", URL_SAFE_NO_PAD.encode(payload.to_string()));
    let claims = decode_claims(&token).unwrap();
    assert_eq!(claims.account_id.as_deref(), Some("acct_123"));
}

#[test]
fn openai_identity_comes_from_userinfo() {
    let userinfo = serde_json::json!({
        "email": "person@example.com",
        "https://api.openai.com/auth": {
            "chatgpt_account_id": "acct_123",
            "chatgpt_plan_type": "plus"
        }
    });
    let identity = identity_from_userinfo(&userinfo);
    assert_eq!(identity.email.as_deref(), Some("person@example.com"));
    assert_eq!(identity.account_id.as_deref(), Some("acct_123"));
    assert_eq!(identity.plan.as_deref(), Some("plus"));
}

#[test]
fn oauth_redirects_use_the_loopback_address() {
    for (provider, address, expected) in [
        (
            Provider::Openai,
            "127.0.0.1:1455",
            "http://localhost:1455/auth/callback",
        ),
        (
            Provider::Openai,
            "127.0.0.1:1457",
            "http://localhost:1457/auth/callback",
        ),
        (
            Provider::Openai,
            "[::1]:1455",
            "http://localhost:1455/auth/callback",
        ),
        (
            Provider::Anthropic,
            "127.0.0.1:53692",
            "http://localhost:53692/callback",
        ),
        (
            Provider::Antigravity,
            "127.0.0.1:11451",
            "http://127.0.0.1:11451",
        ),
        // IPv6 addresses are bracketed.
        (Provider::Antigravity, "[::1]:11451", "http://[::1]:11451"),
    ] {
        assert_eq!(redirect_uri(&provider, address.parse().unwrap()), expected);
    }
    for (address, origin) in [
        ("127.0.0.1:11451", "http://127.0.0.1:11451"),
        ("[::1]:11451", "http://[::1]:11451"),
    ] {
        assert_eq!(loopback_http_origin(address.parse().unwrap()), origin);
    }
}

#[tokio::test]
async fn ephemeral_loopback_advertises_the_bound_address() {
    let (listener, addr) = bind_ephemeral_loopback().await.unwrap();
    assert!(addr.ip().is_loopback());
    let origin = loopback_http_origin(addr);
    if addr.is_ipv6() {
        assert!(
            origin.starts_with("http://[") && origin.contains("]:"),
            "IPv6 loopback origin must bracket the host: {origin}"
        );
    } else {
        assert!(
            origin.starts_with("http://127.0.0.1:"),
            "IPv4 loopback origin should use 127.0.0.1: {origin}"
        );
    }
    drop(listener);
}

/// The parameters of the page that `provider`'s sign-in opens.
fn authorize_query(
    provider: Provider,
    redirect_uri: &str,
    login_hint: Option<&str>,
) -> std::collections::HashMap<String, String> {
    let url = build_authorization_url(&provider, redirect_uri, "challenge", "state", login_hint);
    let url = Url::parse(&url.unwrap()).unwrap();
    url.query_pairs().into_owned().collect()
}

#[test]
fn anthropic_authorize_url_omits_unused_scopes() {
    let query = authorize_query(Provider::Anthropic, "http://localhost:53692/callback", None);
    assert_eq!(query["client_id"], ANTHROPIC_CLIENT_ID);
    assert_eq!(query["redirect_uri"], "http://localhost:53692/callback");
    // `prompt=login` asks claude.ai to show its sign-in page even when a
    // session exists, so connecting a second account does not skip
    // straight to the consent screen for the first one.
    assert_eq!(query["prompt"], "login");
    assert_eq!(query["code"], "true");
    assert_eq!(query["response_type"], "code");
    assert_eq!(query["code_challenge_method"], "S256");
    let scopes = &query["scope"];
    assert_eq!(scopes, ANTHROPIC_SCOPES);
    for unused in [
        "org:create_api_key",
        "user:sessions:claude_code",
        "user:mcp_servers",
        "user:file_upload",
    ] {
        assert!(!scopes.split_whitespace().any(|scope| scope == unused));
    }
}

#[test]
fn antigravity_authorize_url_uses_cloud_platform_scope() {
    let query = authorize_query(Provider::Antigravity, "http://127.0.0.1:11451", None);
    // `select_account` forces Google's account chooser so a second account
    // can be added while one session is active; `consent` keeps the
    // refresh token coming for that second account.
    assert_eq!(query["prompt"], "select_account consent");
    assert_eq!(query["access_type"], "offline");
    let scopes = &query["scope"];
    assert_eq!(scopes, ANTIGRAVITY_SCOPES);
    assert!(!query.contains_key("include_granted_scopes"));
    for unused in [
        "https://www.googleapis.com/auth/cclog",
        "https://www.googleapis.com/auth/experimentsandconfigs",
    ] {
        assert!(!scopes.split_whitespace().any(|scope| scope == unused));
    }
    assert!(scopes
        .split_whitespace()
        .any(|scope| scope == "https://www.googleapis.com/auth/cloud-platform"));
}

#[test]
fn detects_loopback_oauth_callback_urls() {
    for (url, is_callback) in [
        ("http://127.0.0.1:11451/?code=abc&state=xyz", true),
        (
            "http://127.0.0.1:1455/auth/callback?error=access_denied",
            true,
        ),
        (
            "http://localhost:1455/auth/callback?code=abc&state=xyz",
            true,
        ),
        ("http://localhost:53692/callback?code=abc&state=xyz", true),
        ("http://[::1]:11451/?code=abc&state=xyz", true),
        ("http://[::1]:1455/auth/callback?error=access_denied", true),
        ("https://accounts.google.com/o/oauth2/auth?code=abc", false),
        ("http://127.0.0.1:11451/", false),
    ] {
        let parsed = Url::parse(url).unwrap();
        assert_eq!(looks_like_oauth_callback(&parsed), is_callback, "{url}");
    }
    let query =
        callback_query_from_url(&Url::parse("http://127.0.0.1:11451/?code=abc&state=xyz").unwrap());
    assert_eq!(query.code.as_deref(), Some("abc"));
    assert_eq!(query.state.as_deref(), Some("xyz"));
}

#[test]
fn openai_authorize_url_identifies_this_app() {
    let query = authorize_query(
        Provider::Openai,
        "http://localhost:1455/auth/callback",
        None,
    );
    assert_eq!(query["response_type"], "code");
    assert_eq!(query["client_id"], OPENAI_CLIENT_ID);
    assert_eq!(query["redirect_uri"], "http://localhost:1455/auth/callback");
    assert_eq!(query["scope"], "openid profile email offline_access");
    assert_eq!(query["code_challenge_method"], "S256");
    assert_eq!(query["id_token_add_organizations"], "true");
    assert_eq!(query["codex_cli_simplified_flow"], "true");
    assert_eq!(query["originator"], OPENAI_ORIGINATOR);
    assert!(!query.contains_key("audience"));
    // `prompt=login` makes Auth0 show the login page even when an SSO
    // session exists, so a different address can be entered for a second
    // account instead of silently reusing the first.
    assert_eq!(query["prompt"], "login");
}

#[test]
fn authorize_urls_carry_login_hint_for_the_intended_account() {
    for provider in [Provider::Openai, Provider::Anthropic, Provider::Antigravity] {
        let hint = |email: Option<&str>| {
            authorize_query(
                provider.clone(),
                "http://localhost:1455/auth/callback",
                email,
            )
            .remove("login_hint")
        };
        assert_eq!(hint(None), None, "{provider:?}");
        // Blank or whitespace-only hints are dropped, never sent empty.
        assert_eq!(hint(Some("   ")), None, "{provider:?}");
        assert_eq!(
            hint(Some("  second@example.com  ")).as_deref(),
            Some("second@example.com"),
            "{provider:?} must hint the intended account, trimmed"
        );
    }
}

#[test]
fn back_button_stays_out_of_sign_in_popups() {
    // Popups share the sign-in window's scripts; only the window itself gets Back.
    assert!(LOGIN_BACK_BUTTON_SCRIPT.contains("if (window.opener) return;"));
    assert!(PROVIDER_LOGIN_POPUP_PREFIX.starts_with(PROVIDER_LOGIN_WINDOW));
    assert_ne!(PROVIDER_LOGIN_POPUP_PREFIX, PROVIDER_LOGIN_WINDOW);
}

#[cfg(desktop)]
#[test]
fn sign_in_popups_use_the_same_private_profile_as_their_window() {
    // WebView2 attaches a popup to its opener only when both have the same profile. The popup
    // was not InPrivate, so Claude's "Continue with Google" window stayed black on Windows.
    const _: () = assert!(login_window::SIGN_IN_INCOGNITO);
    let source = include_str!("desktop_window.rs");
    let popup = &source[source
        .find("pub(super) fn open_provider_login_popup")
        .expect("popup builder")..];
    let builder = &popup[..popup.find(".build()?").expect("popup build")];
    assert!(builder.contains(".window_features(features)"));
    assert!(builder.contains(".incognito(login_window::SIGN_IN_INCOGNITO)"));
    let window = include_str!("../login_window.rs");
    assert!(window.contains(".incognito(SIGN_IN_INCOGNITO)"));
    assert!(!window.contains(".incognito(true)"));
}

#[test]
fn the_google_popup_is_as_tall_as_the_sign_in_window_and_level_with_it() {
    // Claude's window: outer top-left (350, 80), 1440 wide, 830 tall inside.
    let (width, height, (x, y)) = popup_geometry_over((350.0, 80.0), 1440.0, 830.0);
    assert_eq!(height, 830.0);
    assert_eq!(y, 80.0);
    assert_eq!(width, 640.0);
    // Centered across the sign-in window.
    assert_eq!(x + width / 2.0, 350.0 + 1440.0 / 2.0);
    // A short sign-in window gives a short popup, not the old fixed 1040.
    assert_eq!(popup_geometry_over((0.0, 0.0), 820.0, 620.0).1, 620.0);
}

#[test]
fn provider_login_window_stays_on_sign_in_pages() {
    for url in [
        "https://accounts.google.com/o/oauth2/auth",
        "https://claude.ai/oauth/authorize",
        "https://auth.openai.com/oauth/authorize",
        "https://appleid.apple.com/auth/authorize",
        "https://login.microsoftonline.com/common/oauth2",
        "about:blank",
    ] {
        assert!(
            is_allowed_provider_login_navigation(&Url::parse(url).unwrap()),
            "{url}"
        );
    }
    for url in [
        "https://evil.example/login",
        "https://claude.ai.evil.example/",
        "https://notgoogle.com/",
        "http://claude.ai/oauth/authorize",
        "https://accounts.google.com:8443/",
        "https://user@accounts.google.com/",
        "javascript:alert(1)",
        "file:///tmp/secret",
        "http://127.0.0.1:1455/",
        // A callback loads only when it is the running sign-in's own (`is_own_callback`).
        "http://127.0.0.1:1455/auth/callback?code=abc&state=xyz",
        "http://localhost:53692/callback?code=abc",
        "http://[::1]:11451/?code=abc",
        "https://accounts.google.com/o/oauth2/auth?ai-usage-tracker-back=1",
        "https://accounts.google.com/o/oauth2/auth?ai-usage-tracker-popup-close=1",
    ] {
        assert!(
            !is_allowed_provider_login_navigation(&Url::parse(url).unwrap()),
            "{url}"
        );
    }
}

#[test]
fn popup_close_request_is_detected_and_blocks_navigation() {
    let close_url =
        Url::parse("https://accounts.google.com/o/oauth2/auth?ai-usage-tracker-popup-close=1")
            .unwrap();
    let other_url = Url::parse("https://accounts.google.com/o/oauth2/auth").unwrap();
    assert!(is_provider_login_popup_close_request(&close_url));
    assert!(!is_provider_login_popup_close_request(&other_url));
    assert!(!is_allowed_provider_login_navigation(&close_url));
    assert!(POPUP_AUTO_CLOSE_SCRIPT.contains("window.close = closeHandler"));
    assert!(POPUP_AUTO_CLOSE_SCRIPT.contains(POPUP_CLOSE_QUERY_FLAG));
    assert!(!POPUP_AUTO_CLOSE_SCRIPT.contains("postMessage"));
}

#[test]
fn provider_login_window_only_starts_on_provider_authorize_hosts() {
    for url in [
        "https://accounts.google.com/o/oauth2/auth",
        "https://claude.ai/oauth/authorize",
        "https://auth.openai.com/oauth/authorize",
    ] {
        assert!(
            is_allowed_provider_login_start(&Url::parse(url).unwrap()),
            "{url}"
        );
    }
    // SSO hosts may appear later in the flow. They are not a start URL,
    // and neither is an arbitrary site or a Back request.
    for url in [
        "https://appleid.apple.com/auth/authorize",
        "https://evil.example/",
        "http://accounts.google.com/o/oauth2/auth",
        "https://accounts.google.com/o/oauth2/auth?ai-usage-tracker-back=1",
    ] {
        assert!(
            !is_allowed_provider_login_start(&Url::parse(url).unwrap()),
            "{url}"
        );
    }
}

#[test]
fn anthropic_identity_prefers_nested_account_email() {
    let profile = serde_json::json!({
        "account": { "uuid": "acct-22", "email": "claude.user@example.com" },
        "organization": { "uuid": "org-1", "name": "Personal" }
    });
    let token = serde_json::json!({
        "access_token": "tok",
        "account": { "email_address": "from-token@example.com" }
    });
    let identity = anthropic_identity(&profile, &token);
    assert_eq!(identity.email.as_deref(), Some("claude.user@example.com"));
    assert_eq!(identity.account_id.as_deref(), Some("acct-22"));
    let from_token = anthropic_identity(&Value::Null, &token);
    assert_eq!(from_token.email.as_deref(), Some("from-token@example.com"));
}

#[test]
fn unverified_id_token_claims_are_informational_only() {
    let payload = serde_json::json!({
        "email": "injected@example.com",
        "sub": "attacker-sub"
    });
    let token = format!("x.{}.y", URL_SAFE_NO_PAD.encode(payload.to_string()));
    let claims = decode_jwt_payload(&token).unwrap();
    assert_eq!(
        claims.get("email").and_then(Value::as_str),
        Some("injected@example.com")
    );
    assert_eq!(
        claims.get("sub").and_then(Value::as_str),
        Some("attacker-sub")
    );
    let empty = identity_from_google_userinfo(&Value::Null);
    assert!(empty.email.is_none());
    assert!(empty.account_id.is_none());
    let identity = identity_from_google_userinfo(&serde_json::json!({
        "email": "real@example.com",
        "id": "google-user-id"
    }));
    assert_eq!(identity.email.as_deref(), Some("real@example.com"));
    assert_eq!(identity.account_id.as_deref(), Some("google-user-id"));
}

fn queued_exchange(provider: Provider) -> crate::state::PendingAuthExchange {
    crate::state::PendingAuthExchange {
        attempt_id: "attempt".into(),
        provider,
        label: "Test".into(),
        reconnect_account_id: None,
        code: "single-use-code".into(),
        verifier: "verifier".into(),
        expected_state: "state".into(),
        redirect_uri: "http://localhost:1455/auth/callback".into(),
    }
}

#[tokio::test]
async fn login_status_does_not_restore_authorization_code_after_poll() {
    let app = TestApp::new();
    *app.pending_login.write() = Some(LoginStatus::waiting("attempt", None));
    *app.pending_auth_exchange.lock() = Some(queued_exchange(Provider::GoogleAiStudio));

    let status = login_status(&app, "attempt").await.unwrap();
    assert_eq!(status.status, LoginState::Failed);
    assert!(app.pending_auth_exchange.lock().is_none());
}

#[tokio::test]
async fn abort_login_resources_stops_server_and_drops_queued_code() {
    let app = TestApp::new();
    let (tx, rx) = oneshot::channel();
    app.register_login_shutdown("attempt".into(), tx);
    *app.pending_auth_exchange.lock() = Some(queued_exchange(Provider::Openai));

    app.abort_login_resources("attempt");
    assert!(app.pending_auth_exchange.lock().is_none());
    assert!(rx.await.is_ok());
}

#[tokio::test]
async fn rejects_start_login_when_another_login_in_progress() {
    let app = TestApp::new();

    for status in [
        LoginState::Waiting,
        LoginState::ChooseProject,
        LoginState::MonitoringDisabled,
    ] {
        *app.pending_login.write() = Some(LoginStatus {
            status,
            ..LoginStatus::waiting("active-attempt", None)
        });

        let result = start_login(app.clone(), "Test".into(), Provider::Openai, None, None).await;
        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err(),
            crate::auth::oauth_common::LOGIN_IN_PROGRESS_MESSAGE
        );
    }
}

#[test]
fn only_timeouts_among_http_statuses_are_worth_retrying() {
    use reqwest::StatusCode;
    for status in [StatusCode::REQUEST_TIMEOUT, StatusCode::GATEWAY_TIMEOUT] {
        let error = ExchangeError::from_status("late".into(), status);
        assert!(error.is_retryable(), "{status}");
    }
    for status in [
        StatusCode::BAD_REQUEST,
        StatusCode::UNAUTHORIZED,
        StatusCode::TOO_MANY_REQUESTS,
        StatusCode::INTERNAL_SERVER_ERROR,
        StatusCode::BAD_GATEWAY,
        StatusCode::SERVICE_UNAVAILABLE,
    ] {
        let error = ExchangeError::from_status("no".into(), status);
        assert_eq!(error, ExchangeError::Failed("no".into()), "{status}");
    }
}

#[test]
fn plain_messages_are_failures_that_are_not_retried() {
    let error: ExchangeError = "Invalid OpenAI token response".into();
    assert!(!error.is_retryable());
    assert_eq!(error.message(), "Invalid OpenAI token response");
    assert_eq!(ExchangeError::from("x".to_string()).into_message(), "x");
}

#[test]
fn wording_that_means_the_network_got_in_the_way_is_recognized() {
    for text in [
        "error sending request: dns error: failed to lookup address",
        "No address associated with hostname",
        "tcp connect error: Connection refused (os error 111)",
        "connection reset by peer while connecting",
        "Network is unreachable",
        "operation timed out",
        "request timeout",
    ] {
        assert!(looks_unreachable(text), "{text}");
    }
    for text in [
        "invalid_grant",
        "Invalid OpenAI token response: expected value",
        "Account label is required.",
    ] {
        assert!(!looks_unreachable(text), "{text}");
    }
}

#[tokio::test]
async fn a_refused_connection_is_unreachable_and_a_malformed_request_is_not() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/token", listener.local_addr().unwrap());
    drop(listener);
    let refused = crate::http::client_builder()
        .build()
        .unwrap()
        .post(&url)
        .send()
        .await
        .unwrap_err();
    let error = ExchangeError::from_send("Acme token exchange failed", &refused);
    assert!(error.is_retryable());
    assert_eq!(
        error.message(),
        "Acme token exchange failed: the connection could not be made. Check your internet connection and try again."
    );

    let malformed = crate::http::client_builder()
        .build()
        .unwrap()
        .post("not a url")
        .send()
        .await
        .unwrap_err();
    assert!(!ExchangeError::from_send("Acme token exchange failed", &malformed).is_retryable());
}

#[tokio::test]
async fn a_request_that_times_out_is_unreachable() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/token", listener.local_addr().unwrap());
    // Accepts the connection but never answers.
    let _hold = tokio::spawn(async move {
        let _socket = listener.accept().await;
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    });
    let client = crate::http::client_builder()
        .timeout(std::time::Duration::from_millis(100))
        .build()
        .unwrap();
    let timed_out = client.post(&url).send().await.unwrap_err();
    assert!(ExchangeError::from_send("Acme token exchange failed", &timed_out).is_retryable());
}

/// Sign-in failure messages are shown to the user, so a provider reply that
/// fails to parse must not be echoed into them: serde's error text can quote
/// the reply. The refresh path already uses fixed sentences; this keeps the
/// login paths the same.
#[test]
fn login_response_parse_errors_do_not_echo_the_reply() {
    for (file, source) in [
        ("oauth/exchange.rs", include_str!("exchange.rs")),
        ("oauth/identity.rs", include_str!("identity.rs")),
        (
            "oauth/callback_server.rs",
            include_str!("callback_server.rs"),
        ),
        ("oauth/desktop_window.rs", include_str!("desktop_window.rs")),
        ("oauth/mobile.rs", include_str!("mobile.rs")),
        ("oauth/mod.rs", include_str!("mod.rs")),
        (
            "google_ai_studio_oauth/mod.rs",
            include_str!("../google_ai_studio_oauth/mod.rs"),
        ),
        (
            "google_ai_studio_oauth/projects.rs",
            include_str!("../google_ai_studio_oauth/projects.rs"),
        ),
        (
            "google_ai_studio_oauth/monitoring.rs",
            include_str!("../google_ai_studio_oauth/monitoring.rs"),
        ),
        (
            "google_ai_studio_oauth/secret.rs",
            include_str!("../google_ai_studio_oauth/secret.rs"),
        ),
    ] {
        for (number, line) in source.lines().enumerate() {
            let parse_message =
                line.contains("format!(\"Invalid ") || line.contains("format!(\"Google returned");
            assert!(
                !(parse_message && line.contains("{error}")),
                "{file}:{}: {}",
                number + 1,
                line.trim()
            );
        }
    }
}

#[tokio::test]
async fn a_callback_without_this_attempts_state_changes_nothing() {
    let app = TestApp::new();
    *app.pending_login.write() = Some(LoginStatus::waiting("attempt", None));
    let context = Arc::new(reconnect_context(app.clone(), None)); // state "s"
    let query = |state: Option<&str>| CallbackQuery {
        code: None,
        state: state.map(str::to_string),
        error: Some("access_denied".into()),
        error_description: Some("Your session expired, sign in at evil.example".into()),
    };

    // Requests without the attempt's state: no claim, no failure, no text.
    for state in [None, Some("wrong")] {
        let _ = handle_callback(context.clone(), query(state)).await;
        assert!(!context
            .callback_claimed
            .load(std::sync::atomic::Ordering::SeqCst));
        assert!(app.login_is_waiting("attempt"));
    }

    // The provider's own error redirect still ends the attempt.
    let _ = handle_callback(context.clone(), query(Some("s"))).await;
    assert!(context
        .callback_claimed
        .load(std::sync::atomic::Ordering::SeqCst));
    let status = app.pending_login.read().clone().unwrap();
    assert_eq!(status.status, LoginState::Failed);
    assert_eq!(
        status.message.as_deref(),
        Some("Your session expired, sign in at evil.example"),
        "only the provider's own redirect may set the message"
    );
}

#[test]
fn the_sign_in_window_loads_only_its_own_callback() {
    let app = TestApp::new();
    let own = Url::parse("http://127.0.0.1:1455/auth/callback?code=abc&state=xyz").unwrap();
    // No sign-in running: nothing is its callback.
    assert!(!is_own_callback(&app, &own));

    *app.pending_login.write() = Some(crate::model::LoginStatus::waiting("attempt-1", None));
    app.set_login_callback("attempt-1", "http://127.0.0.1:1455/auth/callback");
    assert!(is_own_callback(&app, &own));
    for foreign in [
        // Another program's loopback listener, or another path on the same port.
        "http://127.0.0.1:1456/auth/callback?code=abc",
        "http://127.0.0.1:1455/other?code=abc",
        "http://localhost:1455/auth/callback?code=abc",
        "https://127.0.0.1:1455/auth/callback?code=abc",
        "http://user@127.0.0.1:1455/auth/callback?code=abc",
    ] {
        assert!(
            !is_own_callback(&app, &Url::parse(foreign).unwrap()),
            "{foreign}"
        );
    }

    // A finished sign-in has no callback any more.
    *app.pending_login.write() = Some(crate::model::LoginStatus::failed("attempt-1", "x".into()));
    assert!(!is_own_callback(&app, &own));
}
