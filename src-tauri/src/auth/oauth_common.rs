//! Pieces shared by the sign-ins: the account a sign-in saves, the loopback callback query and
//! server of the browser-based OAuth logins (`oauth` and `google_ai_studio_oauth`), and their
//! timeout. The pages they end on are in `result_pages`, PKCE in `pkce`.

use crate::{
    model::{Account, Provider},
    state::AppState,
};
use axum::Router;
use serde::Deserialize;
use std::{sync::Arc, time::Duration};
use tokio::{net::TcpListener, sync::oneshot};

/// Why a second sign-in cannot start while one is still in progress.
pub(crate) const LOGIN_IN_PROGRESS_MESSAGE: &str = "Another provider login is already in progress.";

/// What a sign-in settled on for an account: the label and the identity the provider reported,
/// each already combined with the existing account's values where the sign-in found none.
pub(crate) struct ConnectedFields {
    pub label: String,
    pub provider: Provider,
    pub email: Option<String>,
    pub provider_account_id: Option<String>,
    pub chatgpt_account_id: Option<String>,
    pub plan: Option<String>,
}

/// Builds the account a sign-in saves. When it signs in to an account that is already stored
/// (`duplicate`), the result keeps that account's id, creation time and last usage, so the
/// sign-in updates it instead of adding a second one; otherwise it is a new account with a
/// fresh id. The error state is cleared either way: the sign-in just worked.
pub(crate) fn merge_into_existing(duplicate: Option<&Account>, fields: ConnectedFields) -> Account {
    let now = crate::model::now_rfc3339();
    Account {
        id: duplicate
            .map(|account| account.id.clone())
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
        label: fields.label,
        provider: fields.provider,
        email: fields.email,
        provider_account_id: fields.provider_account_id,
        chatgpt_account_id: fields.chatgpt_account_id,
        plan: fields.plan,
        created_at: duplicate
            .map(|account| account.created_at.clone())
            .unwrap_or_else(|| now.clone()),
        updated_at: now,
        last_usage: duplicate.and_then(|account| account.last_usage.clone()),
        last_error: None,
        auth_required: false,
    }
}

/// Ends a sign-in that has its own window (Grok, OpenCode) once its account is saved under
/// `claim`: marks the attempt complete and, on desktop, shows the "Account connected" page and
/// closes the window. On mobile the sign-in poll loop (`mobile_auth`) shows the page instead.
pub(crate) fn finish_window_login(
    claim: crate::state::LoginSaveClaim,
    account: Account,
    window: tauri::WebviewWindow,
) {
    #[cfg(desktop)]
    let connected = account.clone();
    claim.complete(account);
    #[cfg(desktop)]
    crate::auth::result_pages::close_after_connected_page(window, &connected);
    #[cfg(not(desktop))]
    let _ = window;
}

#[derive(Debug, Deserialize)]
pub(crate) struct CallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

/// How long a browser sign-in may stay open before it is given up on. The cookie sign-ins in app
/// windows (Grok, OpenCode) wait `COOKIE_LOGIN_TIMEOUT_MINUTES` (10) on purpose.
pub(crate) const OAUTH_LOGIN_TIMEOUT_MINUTES: i64 = 5;

/// When a sign-in started now is given up on, for the page's countdown.
pub(crate) fn login_expires_at() -> String {
    (chrono::Utc::now() + chrono::Duration::minutes(OAUTH_LOGIN_TIMEOUT_MINUTES)).to_rfc3339()
}

/// Waits for a started sign-in's callback: `router` answers on `listener` until the attempt ends,
/// and the attempt fails with `timed_out` if it is still waiting after
/// [`OAUTH_LOGIN_TIMEOUT_MINUTES`].
pub(crate) fn wait_for_callback(
    app: &Arc<AppState>,
    attempt_id: &str,
    listener: TcpListener,
    router: Router,
    server_failed: &'static str,
    timed_out: String,
) {
    let (stop, stopped) = oneshot::channel();
    app.register_login_shutdown(attempt_id.to_string(), stop);
    spawn_callback_server(
        app.clone(),
        attempt_id.to_string(),
        listener,
        router,
        stopped,
        server_failed,
    );
    spawn_login_timeout(
        app.clone(),
        attempt_id.to_string(),
        Duration::from_secs((OAUTH_LOGIN_TIMEOUT_MINUTES * 60) as u64),
        timed_out,
    );
}

/// Serves the loopback OAuth callback until `shutdown` fires. If the server itself fails (as
/// opposed to being shut down), the attempt fails with why, prefixed with `failure_prefix`, and
/// its resources are released so the user can start again.
pub(crate) fn spawn_callback_server(
    app: Arc<AppState>,
    attempt_id: String,
    listener: TcpListener,
    router: Router,
    shutdown: oneshot::Receiver<()>,
    failure_prefix: &'static str,
) {
    let port = listener
        .local_addr()
        .map(|address| address.port())
        .unwrap_or(0);
    // Only requests addressed to this loopback listener by name or number reach the handlers. A
    // page on another site that points its own name at 127.0.0.1 (DNS rebinding) sends its own
    // name as the Host and is refused before the state check.
    let router = router.layer(axum::middleware::from_fn(
        move |request: axum::extract::Request, next: axum::middleware::Next| async move {
            let host = request
                .headers()
                .get(axum::http::header::HOST)
                .and_then(|value| value.to_str().ok());
            if !host.is_some_and(|host| is_loopback_host(host, port)) {
                return axum::response::IntoResponse::into_response(
                    axum::http::StatusCode::MISDIRECTED_REQUEST,
                );
            }
            next.run(request).await
        },
    ));
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, router)
            .with_graceful_shutdown(async {
                let _ = shutdown.await;
            })
            .await
        {
            app.fail_login_if_waiting(&attempt_id, format!("{failure_prefix}: {error}"));
            app.abort_login_resources(&attempt_id);
        }
    });
}

/// Whether a callback request's `Host` names this loopback listener: `127.0.0.1`, `localhost` or
/// `[::1]`, with its port.
pub(crate) fn is_loopback_host(host: &str, port: u16) -> bool {
    let host = host.to_ascii_lowercase();
    ["127.0.0.1", "localhost", "[::1]"]
        .iter()
        .any(|name| host == format!("{name}:{port}"))
}

/// After `after`, gives up on the attempt if it is still waiting: it fails with `message` and its
/// resources are released. An attempt that finished or failed in the meantime is left alone.
pub(crate) fn spawn_login_timeout(
    app: Arc<AppState>,
    attempt_id: String,
    after: Duration,
    message: String,
) {
    tokio::spawn(async move {
        tokio::time::sleep(after).await;
        if app.login_is_waiting(&attempt_id) {
            app.fail_login_if_waiting(&attempt_id, message);
            app.abort_login_resources(&attempt_id);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::LoginState;

    fn account(provider: Provider, email: Option<&str>, label: &str) -> Account {
        Account {
            id: String::new(),
            label: label.to_string(),
            provider,
            email: email.map(str::to_string),
            created_at: String::new(),
            updated_at: String::new(),
            ..Account::for_test()
        }
    }

    fn fields(label: &str) -> ConnectedFields {
        ConnectedFields {
            label: label.into(),
            provider: Provider::Grok,
            email: Some("new@example.com".into()),
            provider_account_id: Some("pid".into()),
            chatgpt_account_id: None,
            plan: Some("SuperGrok".into()),
        }
    }

    #[test]
    fn merge_into_existing_makes_a_new_account_when_there_is_no_duplicate() {
        let merged = merge_into_existing(None, fields("Work"));
        assert!(!merged.id.is_empty());
        assert_eq!(merged.label, "Work");
        assert_eq!(merged.email.as_deref(), Some("new@example.com"));
        assert_eq!(merged.created_at, merged.updated_at);
        assert!(merged.last_usage.is_none());
        assert!(merged.last_error.is_none() && !merged.auth_required);
        let other = merge_into_existing(None, fields("Work"));
        assert_ne!(merged.id, other.id);
    }

    #[test]
    fn merge_into_existing_keeps_the_stored_accounts_identity_and_clears_its_error() {
        let mut stored = account(Provider::Grok, Some("old@example.com"), "Old");
        stored.id = "stored-id".into();
        stored.created_at = "2020-01-01T00:00:00Z".into();
        stored.last_error = Some("expired".into());
        stored.auth_required = true;

        let merged = merge_into_existing(Some(&stored), fields("Renamed"));

        assert_eq!(merged.id, "stored-id");
        assert_eq!(merged.created_at, "2020-01-01T00:00:00Z");
        assert_ne!(merged.updated_at, "2020-01-01T00:00:00Z");
        assert_eq!(merged.label, "Renamed");
        // The sign-in's own values win; the caller decides about fallbacks.
        assert_eq!(merged.email.as_deref(), Some("new@example.com"));
        assert!(merged.last_error.is_none());
        assert!(!merged.auth_required);
    }

    fn test_app() -> (Arc<AppState>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let app = Arc::new(AppState::new(dir.path().to_path_buf()).unwrap());
        (app, dir)
    }

    fn waiting(attempt_id: &str, status: LoginState) -> crate::model::LoginStatus {
        crate::model::LoginStatus {
            attempt_id: attempt_id.into(),
            status,
            message: None,
            account: None,
            projects: None,
            selected_project_id: None,
        }
    }

    #[test]
    fn only_a_loopback_host_with_the_listeners_port_is_accepted() {
        for host in [
            "127.0.0.1:4321",
            "localhost:4321",
            "LOCALHOST:4321",
            "[::1]:4321",
        ] {
            assert!(is_loopback_host(host, 4321), "{host}");
        }
        for host in [
            "127.0.0.1:4322",
            "localhost",
            "evil.example:4321",
            "127.0.0.1.evil.example:4321",
            "localhost.:4321",
            "",
        ] {
            assert!(!is_loopback_host(host, 4321), "{host}");
        }
    }

    #[tokio::test]
    async fn the_callback_server_refuses_a_request_addressed_to_another_name() {
        let (app, _dir) = test_app();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (_stop, shutdown) = oneshot::channel();
        let router = Router::new().route("/callback", axum::routing::get(|| async { "hello" }));
        spawn_callback_server(app, "a1".into(), listener, router, shutdown, "failed");

        let client = crate::http::client_builder().build().unwrap();
        let url = format!("http://{addr}/callback");
        let rebound = client
            .get(&url)
            .header("Host", format!("evil.example:{}", addr.port()))
            .send()
            .await
            .unwrap();
        assert_eq!(rebound.status(), reqwest::StatusCode::MISDIRECTED_REQUEST);
        let named = client
            .get(&url)
            .header("Host", format!("localhost:{}", addr.port()))
            .send()
            .await
            .unwrap();
        assert_eq!(named.text().await.unwrap(), "hello");
    }

    #[tokio::test]
    async fn the_callback_server_answers_until_it_is_shut_down() {
        let (app, _dir) = test_app();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop, shutdown) = oneshot::channel();
        let router = Router::new().route("/callback", axum::routing::get(|| async { "hello" }));
        spawn_callback_server(
            app,
            "a1".into(),
            listener,
            router,
            shutdown,
            "Callback server failed",
        );

        let client = crate::http::client_builder().build().unwrap();
        let url = format!("http://{addr}/callback");
        assert_eq!(
            client.get(&url).send().await.unwrap().text().await.unwrap(),
            "hello"
        );
        stop.send(()).unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(
            client.get(&url).send().await.is_err(),
            "the port should be released after shutdown"
        );
    }

    #[tokio::test]
    async fn the_timeout_fails_only_an_attempt_that_is_still_waiting() {
        for (attempt, status, times_out) in [
            ("a1", LoginState::Waiting, true),
            ("a1", LoginState::Complete, false),
            ("someone-else", LoginState::Waiting, false),
        ] {
            let (app, _dir) = test_app();
            *app.pending_login.write() = Some(waiting(attempt, status.clone()));
            spawn_login_timeout(
                app.clone(),
                "a1".into(),
                Duration::from_millis(20),
                "timed out".into(),
            );
            tokio::time::sleep(Duration::from_millis(120)).await;
            let login = app.pending_login.read().clone().unwrap();
            if times_out {
                assert_eq!(login.status, LoginState::Failed);
                assert_eq!(login.message.as_deref(), Some("timed out"));
            } else {
                assert_eq!(login.status, status);
                assert_eq!(login.message, None);
            }
        }
    }
}
