#[cfg(desktop)]
use crate::auth::login_window::{self, LoginWindowSpec, LOGIN_USER_AGENT};
use crate::{
    auth::google_client::{client_secret, CLIENT_ID, TOKEN_URL as GOOGLE_TOKEN_URL},
    auth::login_window::{is_back_request, BACK_QUERY_FLAG},
    auth::{
        oauth_common::{
            login_expires_at, merge_into_existing, wait_for_callback, CallbackQuery,
            ConnectedFields,
        },
        pkce::{pkce_challenge, random_base64},
        result_pages::{
            account_connected_html, account_connected_in_tab_html, auth_failure_html, callback_html,
        },
    },
    model::{Account, LoginStart, LoginStatus, OAuthSecret, Provider, ProviderSecret},
    providers::{
        anthropic::{CLIENT_ID as ANTHROPIC_CLIENT_ID, TOKEN_URL as ANTHROPIC_TOKEN_URL},
        oauth_refresh::{Lifetime, RefreshBody, TokenResponse},
        openai::{CLIENT_ID as OPENAI_CLIENT_ID, TOKEN_URL as OPENAI_TOKEN_URL},
    },
    state::AppState,
};
use axum::{
    extract::{Query, State},
    response::IntoResponse,
    routing::get,
    Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::{json, Value};
#[cfg(desktop)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
};
#[cfg(desktop)]
use tauri::{
    webview::{NewWindowResponse, PageLoadEvent},
    Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tokio::net::TcpListener;
use url::Url;
use uuid::Uuid;

/// Returned when the page asks about a sign-in while none is pending (the app restarted, or it
/// already ended). The page stops watching on it (`ErrorCode::LoginAttemptGone`).
pub(crate) const LOGIN_ATTEMPT_GONE: &str = "No login attempt is available.";

const OPENAI_ISSUER: &str = "https://auth.openai.com";
const OPENAI_ORIGINATOR: &str = "ai_usage_tracker";
/// Codex CLI Hydra allow-list: 1455 preferred, 1457 fallback.
const OPENAI_CALLBACK_PORTS: &[u16] = &[1455, 1457];
/// Profile identity plus subscription usage. Intentionally omits API-key creation,
/// Claude Code sessions, MCP servers, and file upload.
const ANTHROPIC_SCOPES: &str = "user:profile user:inference";
/// Identity plus Cloud access for quota APIs.
const ANTIGRAVITY_SCOPES: &str = "openid https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/userinfo.profile https://www.googleapis.com/auth/cloud-platform";

#[derive(Clone)]
struct LoginContext {
    app: Arc<AppState>,
    attempt_id: String,
    label: String,
    reconnect_account_id: Option<String>,
    provider: Provider,
    verifier: String,
    expected_state: String,
    redirect_uri: String,
    /// The callback can arrive twice (the loopback server and the mobile WebView URL poll both
    /// see it), and an authorization code works once.
    callback_claimed: Arc<std::sync::atomic::AtomicBool>,
}

pub async fn start_login(
    app: Arc<AppState>,
    label: String,
    provider: Provider,
    email: Option<String>,
    reconnect_account_id: Option<String>,
) -> Result<LoginStart, String> {
    if matches!(provider, Provider::OpencodeGo | Provider::Grok) {
        return Err(format!(
            "{} uses its dedicated login flow instead of browser OAuth.",
            provider.display_name()
        ));
    }

    let attempt_id = Uuid::new_v4().to_string();
    let pending = app.begin_login_guarded(&attempt_id, None)?;

    let (listener, addr) = bind_callback_port(&provider).await?;
    let verifier = random_base64(32);
    let challenge = pkce_challenge(&verifier);
    let expected_state = random_base64(24);
    let redirect_uri = redirect_uri(&provider, addr);
    app.set_login_callback(&attempt_id, &redirect_uri);
    let authorization_url = build_authorization_url(
        &provider,
        &redirect_uri,
        &challenge,
        &expected_state,
        email.as_deref(),
    )?;
    // From here a failure is shown as a failed attempt instead of being forgotten.
    pending.keep();
    let expires_at = login_expires_at();

    let context = Arc::new(LoginContext {
        app: app.clone(),
        attempt_id: attempt_id.clone(),
        label,
        reconnect_account_id,
        provider,
        verifier,
        expected_state,
        redirect_uri,
        callback_claimed: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    });
    let router = Router::new()
        .route("/", get(callback))
        .route("/callback", get(callback))
        .route("/auth/callback", get(callback))
        .with_state(context.clone());

    wait_for_callback(
        &app,
        &attempt_id,
        listener,
        router,
        "Callback server failed",
        format!(
            "{} login timed out. Start the login again.",
            context.provider.display_name()
        ),
    );

    #[cfg(mobile)]
    {
        if let Err(error) = open_mobile_oauth(&app, context.clone(), &authorization_url) {
            app.fail_login_if_waiting(&attempt_id, error.clone());
            stop_callback(&context).await;
            return Err(error);
        }
        return Ok(LoginStart {
            attempt_id,
            authorization_url: String::new(),
            expires_at,
        });
    }

    #[cfg(desktop)]
    open_desktop_login(
        &app,
        attempt_id,
        &authorization_url,
        &format!("Sign in to {}", context.provider.display_name()),
        expires_at,
    )
}

/// Opens a started sign-in's page in this app's own window, not the system browser, so the
/// top-left Back button can sit on the provider page (the Google account chooser included) and a
/// fresh profile can ask for the account. If that fails, so does the attempt.
#[cfg(desktop)]
pub(crate) fn open_desktop_login(
    app: &Arc<AppState>,
    attempt_id: String,
    authorization_url: &str,
    title: &str,
    expires_at: String,
) -> Result<LoginStart, String> {
    if let Err(error) = open_provider_login_window(app, &attempt_id, authorization_url, title) {
        app.fail_login_if_waiting(&attempt_id, error.clone());
        app.abort_login_resources(&attempt_id);
        return Err(error);
    }
    Ok(LoginStart {
        attempt_id,
        authorization_url: String::new(),
        expires_at,
    })
}

pub async fn login_status(app: &Arc<AppState>, attempt_id: &str) -> Result<LoginStatus, String> {
    let _poll_guard = app.login_status_lock.lock().await;
    let pending_exchange = {
        let mut guard = app.pending_auth_exchange.lock();
        if guard.as_ref().is_some_and(|p| p.attempt_id == attempt_id) {
            guard.take()
        } else {
            None
        }
    };

    if let Some(exchange) = pending_exchange {
        if app.login_is_waiting(attempt_id) {
            let context = LoginContext {
                app: app.clone(),
                attempt_id: exchange.attempt_id.clone(),
                label: exchange.label.clone(),
                reconnect_account_id: exchange.reconnect_account_id.clone(),
                provider: exchange.provider.clone(),
                verifier: exchange.verifier.clone(),
                expected_state: exchange.expected_state.clone(),
                redirect_uri: exchange.redirect_uri.clone(),
                callback_claimed: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            };
            match complete_exchange(&context, &exchange.code).await {
                Ok(account) => {
                    return Ok(LoginStatus::complete(attempt_id, account));
                }
                Err(error) => {
                    // Authorization codes are single-use. Never restore or
                    // retry the same code on a later poll.
                    let error = error.into_message();
                    app.fail_login_if_waiting(attempt_id, error.clone());
                    app.abort_login_resources(attempt_id);
                    return Ok(LoginStatus::failed(attempt_id, error));
                }
            }
        }
    }

    let pending = app.pending_login.read();
    let status = pending
        .as_ref()
        .ok_or_else(|| LOGIN_ATTEMPT_GONE.to_string())?;
    if status.attempt_id != attempt_id {
        return Err("The login attempt is no longer active.".into());
    }
    Ok(status.clone())
}

fn build_authorization_url(
    provider: &Provider,
    redirect_uri: &str,
    challenge: &str,
    state: &str,
    email: Option<&str>,
) -> Result<String, String> {
    // A second (or third) account must be addable while another session is
    // active, so every URL below nudges the provider toward its account
    // chooser instead of silently reusing the signed-in session. `login_hint`
    // is honored by all three endpoints and only pre-selects an address.
    let login_hint = email.map(str::trim).filter(|hint| !hint.is_empty());
    match provider {
        Provider::Openai => authorization_url(
            &format!("{OPENAI_ISSUER}/oauth/authorize"),
            &[
                ("response_type", "code"),
                ("client_id", OPENAI_CLIENT_ID),
                ("redirect_uri", redirect_uri),
                ("scope", "openid profile email offline_access"),
                ("code_challenge", challenge),
                ("code_challenge_method", "S256"),
                ("id_token_add_organizations", "true"),
                ("codex_cli_simplified_flow", "true"),
                ("state", state),
                ("originator", OPENAI_ORIGINATOR),
                // Auth0 shows the login page even when an SSO session
                // exists, so a different address can be entered.
                ("prompt", "login"),
            ],
            login_hint,
        ),
        Provider::Anthropic => authorization_url(
            "https://claude.ai/oauth/authorize",
            &[
                ("code", "true"),
                ("client_id", ANTHROPIC_CLIENT_ID),
                ("response_type", "code"),
                ("redirect_uri", redirect_uri),
                ("scope", ANTHROPIC_SCOPES),
                ("code_challenge", challenge),
                ("code_challenge_method", "S256"),
                // Always show the sign-in page instead of jumping straight
                // to consent with the active session, so a second account
                // starts at the login screen. Safe per RFC 6749 section
                // 3.1: an authorization server must ignore parameters it
                // does not know, so this degrades to the old behavior if
                // claude.ai does not honor it.
                ("prompt", "login"),
                ("state", state),
            ],
            login_hint,
        ),
        Provider::Antigravity => google_authorization_url(
            redirect_uri,
            state,
            ANTIGRAVITY_SCOPES,
            challenge,
            login_hint,
        ),
        Provider::GoogleAiStudio => {
            Err("Google AI Studio usage uses its dedicated Google Cloud authorization flow.".into())
        }
        Provider::Grok => Err("Grok uses the official Grok Build CLI login flow.".into()),
        Provider::OpencodeGo => Err("OpenCode Go does not use OAuth.".into()),
    }
}

/// Google's sign-in page, for Antigravity and for Google AI Studio's Cloud usage.
pub(crate) fn google_authorization_url(
    redirect_uri: &str,
    state: &str,
    scopes: &str,
    challenge: &str,
    login_hint: Option<&str>,
) -> Result<String, String> {
    authorization_url(
        "https://accounts.google.com/o/oauth2/auth",
        &[
            ("client_id", CLIENT_ID),
            ("redirect_uri", redirect_uri),
            ("response_type", "code"),
            ("scope", scopes),
            ("state", state),
            ("code_challenge", challenge),
            ("code_challenge_method", "S256"),
            ("access_type", "offline"),
            // `select_account` always shows Google's account chooser, so a second account can be
            // connected while one session is active; `consent` keeps the refresh token coming for
            // that second account.
            ("prompt", "select_account consent"),
        ],
        login_hint,
    )
}

fn authorization_url(
    endpoint: &str,
    params: &[(&str, &str)],
    login_hint: Option<&str>,
) -> Result<String, String> {
    let mut url = Url::parse(endpoint).map_err(|error| error.to_string())?;
    url.query_pairs_mut()
        .extend_pairs(params)
        .extend_pairs(login_hint.map(|hint| ("login_hint", hint)));
    Ok(url.to_string())
}

fn redirect_uri(provider: &Provider, addr: SocketAddr) -> String {
    match provider {
        // OpenAI's Codex client allow-list is `http://localhost:<port>/auth/callback`
        // on 1455/1457. `127.0.0.1` is not an exact match and OpenAI returns a generic
        // Authentication Error page before the callback.
        Provider::Openai => format!("http://localhost:{}/auth/callback", addr.port()),
        // Claude Code advertises `http://localhost:<port>/callback`. Anthropic
        // matches that string; `127.0.0.1` is not an exact match.
        Provider::Anthropic => format!("http://localhost:{}/callback", addr.port()),
        Provider::Antigravity => loopback_http_origin(addr),
        Provider::GoogleAiStudio | Provider::Grok | Provider::OpencodeGo => String::new(),
    }
}

use crate::model::TokenClaims;

mod callback_server;
mod desktop_window;
mod exchange;
mod identity;
#[cfg(mobile)]
mod mobile;

pub(crate) use callback_server::*;
pub(crate) use desktop_window::*;
use exchange::*;
use identity::*;
#[cfg(mobile)]
use mobile::*;

#[cfg(test)]
mod tests;
