//! Where the main app window may navigate on Android and iOS.
//!
//! In-app sign-in (`mobile_auth`) loads a provider's sign-in page into the
//! main window, which only checks the first URL. From there a link or an open
//! redirect could load any page inside the app's own window, which is a place
//! users trust. This plugin's navigation hook runs before each navigation of
//! the main window loads, and decides:
//!
//! - the app's own pages and `about:blank` are always allowed;
//! - while a sign-in is in progress, HTTPS pages on [`SIGN_IN_HOSTS`] (the
//!   providers and the single-sign-on, account, and challenge pages their
//!   flows pass through) and that sign-in's own loopback OAuth callback (its
//!   exact host, port, and path) are allowed too;
//! - the dev server counts as the app only when the app runs from it
//!   (`tauri dev`), never in a packaged build (L-96);
//! - everything else is blocked, and its host is logged so that a sign-in
//!   host missing from the list shows up in the diagnostics report.

use std::sync::Arc;
use tauri::{
    plugin::{Builder, TauriPlugin},
    webview::PageLoadEvent,
    Manager, Runtime, Url,
};

/// Hosts (and their subdomains) a sign-in may pass through in the main window.
const SIGN_IN_HOSTS: &[&str] = &[
    // Providers.
    "openai.com",
    "chatgpt.com",
    "claude.ai",
    "anthropic.com",
    "google.com",
    "x.ai",
    "xai.com",
    "grok.com",
    "opencode.ai",
    // Single sign-on and account pages the providers hand off to.
    "apple.com",
    "github.com",
    "microsoftonline.com",
    "live.com",
    "microsoft.com",
    "x.com",
    "twitter.com",
    "t.co",
    "auth0.com",
    "okta.com",
    // Google signs the account in to YouTube on its way back from a sign-in;
    // blocking this hop makes the provider report a failed login. Only the
    // accounts host, not the rest of YouTube.
    "accounts.youtube.com",
    // Bot checks and assets those pages load.
    "cloudflare.com",
    "hcaptcha.com",
    "recaptcha.net",
    "arkoselabs.com",
    "gstatic.com",
    "twimg.com",
    "grokusercontent.com",
];

/// The sign-in hosts, for Android to delete each one's site data after a
/// sign-in (WebView deletes per site, so a host stands for its whole site).
#[cfg_attr(not(any(test, target_os = "android")), allow(dead_code))]
pub(crate) fn sign_in_sites() -> &'static [&'static str] {
    SIGN_IN_HOSTS
}

/// True when `host` (lowercase) is one of `sites` or a subdomain of one.
pub(crate) fn is_within(host: &str, sites: &[&str]) -> bool {
    sites.iter().any(|site| {
        host.strip_suffix(site)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    })
}

/// True when `host` is one of [`SIGN_IN_HOSTS`] or a subdomain of one.
/// Look-alikes (`google.com.evil.test`, `notgoogle.com`) do not match.
pub(crate) fn host_is_sign_in(host: &str) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    is_within(&host, SIGN_IN_HOSTS)
}

/// True when `url` is a page a sign-in may show, in the main window or in a popup: HTTPS on a
/// sign-in host, with no port and no user name. The Android popup has the same rule in Kotlin
/// (`SignInPages.isSignInPage`); both are tested against `sign_in_address_cases.txt`.
pub(crate) fn is_sign_in_page(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(host_is_sign_in)
}

/// True when a WebView cookie domain, or the site name WebKit gives a record of
/// stored data, belongs to a sign-in host. A leading dot (`.google.com`) covers
/// subdomains. So does the site a sign-in host is part of: `accounts.youtube.com`
/// leaves cookies for all of `.youtube.com`, and WebKit files its data under
/// `youtube.com`. That widens only what is deleted, never where a sign-in may
/// navigate ([`host_is_sign_in`]). The app origin and loopback addresses are
/// never sign-in cookies.
#[cfg_attr(not(any(test, mobile)), allow(dead_code))]
pub(crate) fn cookie_domain_is_sign_in(domain: &str) -> bool {
    let host = domain
        .trim()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty()
        || host == "localhost"
        || host == "tauri.localhost"
        || host.parse::<std::net::IpAddr>().is_ok()
    {
        return false;
    }
    let is_site_of_sign_in_host = host.contains('.')
        && SIGN_IN_HOSTS
            .iter()
            .any(|sign_in| sign_in.ends_with(&format!(".{host}")));
    host_is_sign_in(&host) || is_site_of_sign_in_host
}

/// True when `url` is one of the app's own pages (not a sign-in or external host).
pub(crate) fn is_app_page(url: &Url, dev_url: Option<&Url>) -> bool {
    let Some(host) = url
        .host_str()
        .map(|host| host.trim_end_matches('.').to_ascii_lowercase())
    else {
        return false;
    };
    // The app's own pages: Tauri serves them from http(s)://tauri.localhost on
    // Android and from tauri://localhost on iOS.
    let app_page = match url.scheme() {
        "http" | "https" => host == "tauri.localhost",
        "tauri" => host == "localhost",
        _ => false,
    };
    if app_page && url.port().is_none() {
        return true;
    }
    if dev_url.is_some_and(|dev| dev.origin() == url.origin()) {
        return true;
    }
    false
}

/// Whether a sign-in is running in the main window, and the loopback callback
/// it is waiting for (none for sign-ins without one, such as Grok).
#[derive(Clone, Copy)]
pub(crate) enum SignIn<'a> {
    None,
    InProgress { callback: Option<&'a Url> },
}

/// True when `url` is the sign-in's own callback: plain HTTP on the same
/// loopback host, port, and path. The query (code and state) may differ.
pub(crate) fn is_active_callback(url: &Url, callback: &Url) -> bool {
    url.scheme() == "http"
        && callback.scheme() == "http"
        && url.username().is_empty()
        && url.host_str().is_some()
        && url.host_str() == callback.host_str()
        && url.port_or_known_default() == callback.port_or_known_default()
        && url.path() == callback.path()
}

/// The dev server, only when the app is running from it. Pass
/// `tauri::is_dev()`: the Tauri CLI enables `tauri/custom-protocol` for every
/// packaged build (`tauri build`, release or `--debug`), which makes it false,
/// and leaves it off for `tauri dev`. A packaged build therefore ignores
/// `build.devUrl` (L-96).
pub(crate) fn active_dev_url(
    configured: Option<&Url>,
    running_from_dev_server: bool,
) -> Option<&Url> {
    configured.filter(|_| running_from_dev_server)
}

/// Whether the main window may navigate to `url`. `dev_url` is the dev server,
/// whose pages are the app's own while the app runs from it.
pub(crate) fn is_allowed_main_navigation(
    url: &Url,
    dev_url: Option<&Url>,
    sign_in: SignIn,
) -> bool {
    // The "Account connected" page the app shows when a sign-in has finished
    // (mobile_auth): only the exact page it made, never `data:` in general.
    if url.as_str() == "about:blank" || crate::auth::result_pages::is_connected_page(url) {
        return true;
    }
    if is_app_page(url, dev_url) {
        return true;
    }
    let SignIn::InProgress { callback } = sign_in else {
        return false;
    };
    // This sign-in's loopback OAuth callback, which mobile_auth intercepts.
    // Any other loopback port or path is refused.
    if callback.is_some_and(|callback| is_active_callback(url, callback)) {
        return true;
    }
    is_sign_in_page(url)
}

/// The navigation guard for the main window. Registered on mobile only, where
/// sign-in uses the main window; other windows are not affected.
#[cfg_attr(desktop, allow(dead_code))]
pub(crate) fn plugin<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("signin-navigation")
        .on_navigation(|webview, url| {
            if webview.label() != "main" {
                return true;
            }
            let state = webview.try_state::<Arc<crate::state::AppState>>();
            let signing_in = state.as_ref().is_some_and(|state| {
                state
                    .pending_login
                    .read()
                    .as_ref()
                    .is_some_and(|login| login.status.is_in_progress())
            });
            let callback = state
                .as_ref()
                .and_then(|state| state.active_login_callback());
            let sign_in = if signing_in {
                SignIn::InProgress {
                    callback: callback.as_ref(),
                }
            } else {
                SignIn::None
            };
            let allowed = is_allowed_main_navigation(
                url,
                active_dev_url(webview.config().build.dev_url.as_ref(), tauri::is_dev()),
                sign_in,
            );
            if allowed {
                crate::auth::mobile_auth::note_main_navigation(url);
            } else {
                crate::diagnostics::warn(&format!(
                    "Blocked the app window from navigating to {}",
                    url.host_str().unwrap_or("(no host)")
                ));
            }
            allowed
        })
        .on_page_load(|webview, payload| {
            if webview.label() == "main" && matches!(payload.event(), PageLoadEvent::Finished) {
                crate::auth::mobile_auth::note_main_page_loaded(
                    payload.url(),
                    active_dev_url(webview.config().build.dev_url.as_ref(), tauri::is_dev()),
                );
            }
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALLBACK: &str = "http://localhost:1455/auth/callback";

    #[test]
    fn sign_in_pages_match_the_shared_cases() {
        let mut count = 0;
        for line in include_str!("sign_in_address_cases.txt").lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (expected, address) = line.split_once(' ').unwrap();
            let url = Url::parse(address).unwrap();
            assert_eq!(is_sign_in_page(&url), expected == "true", "{address}");
            count += 1;
        }
        assert!(count >= 25);
    }

    /// `signing_in` runs an OAuth sign-in waiting for `CALLBACK`. The dev
    /// server is passed as `tauri dev` would pass it.
    fn allowed(url: &str, signing_in: bool) -> bool {
        let dev: Url = "http://192.168.1.20:1420".parse().unwrap();
        let callback: Url = CALLBACK.parse().unwrap();
        let sign_in = if signing_in {
            SignIn::InProgress {
                callback: Some(&callback),
            }
        } else {
            SignIn::None
        };
        is_allowed_main_navigation(&url.parse().unwrap(), Some(&dev), sign_in)
    }

    fn allowed_with(url: &str, callback: Option<&str>) -> bool {
        let callback: Option<Url> = callback.map(|value| value.parse().unwrap());
        is_allowed_main_navigation(
            &url.parse().unwrap(),
            None,
            SignIn::InProgress {
                callback: callback.as_ref(),
            },
        )
    }

    #[test]
    fn only_the_active_sign_ins_own_callback_loads() {
        // L-96: the exact host, port, and path, with any query.
        assert!(allowed_with(
            "http://localhost:1455/auth/callback?code=x&state=y",
            Some(CALLBACK)
        ));
        assert!(allowed_with(
            "http://127.0.0.1:53692/?code=x&state=y",
            Some("http://127.0.0.1:53692")
        ));
        for url in [
            "http://localhost:1456/auth/callback?code=x",
            "http://localhost:1455/callback?code=x",
            "http://localhost:1455/auth/callback/extra",
            "http://127.0.0.1:1455/auth/callback?code=x",
            "https://localhost:1455/auth/callback?code=x",
            "http://user@localhost:1455/auth/callback",
            "http://localhost:8080/",
            "http://127.0.0.1:53692/admin",
        ] {
            assert!(!allowed_with(url, Some(CALLBACK)), "{url}");
        }
        // A sign-in without a loopback callback (Grok, OpenCode) loads none.
        assert!(!allowed_with(
            "http://localhost:1455/auth/callback?code=x",
            None
        ));
        assert!(!allowed_with("http://127.0.0.1:53692/?code=x", None));
    }

    #[test]
    fn packaged_builds_never_treat_the_dev_server_as_the_app() {
        let dev: Url = "http://192.168.1.20:1420".parse().unwrap();
        assert_eq!(active_dev_url(Some(&dev), true), Some(&dev), "tauri dev");
        assert_eq!(active_dev_url(Some(&dev), false), None, "packaged build");
        for signing_in in [false, true] {
            let sign_in = if signing_in {
                SignIn::InProgress { callback: None }
            } else {
                SignIn::None
            };
            for url in ["http://192.168.1.20:1420/", "http://localhost:1420/"] {
                assert!(
                    !is_allowed_main_navigation(
                        &url.parse().unwrap(),
                        active_dev_url(Some(&dev), false),
                        sign_in
                    ),
                    "{url}"
                );
            }
        }
    }

    #[test]
    fn the_app_itself_is_always_allowed() {
        for signing_in in [false, true] {
            assert!(allowed("http://tauri.localhost/", signing_in));
            assert!(allowed("https://tauri.localhost/index.html", signing_in));
            assert!(allowed("tauri://localhost", signing_in), "iOS");
            assert!(allowed("tauri://localhost/index.html", signing_in), "iOS");
            assert!(
                allowed("http://192.168.1.20:1420/", signing_in),
                "dev server"
            );
            assert!(allowed("about:blank", signing_in));
        }
    }

    #[test]
    fn nothing_else_loads_in_the_app_window_outside_sign_in() {
        for url in [
            "https://claude.ai/login",
            "https://accounts.google.com/",
            "http://localhost:1455/auth/callback?code=x",
            "https://evil.example/",
            "tauri://evil.example/",
            "tauri://localhost:8080/",
            "http://localhost/",
            "tauri://tauri.localhost/",
        ] {
            assert!(!allowed(url, false), "{url}");
        }
    }

    #[test]
    fn during_sign_in_only_sign_in_pages_and_the_callback_load() {
        for url in [
            "https://auth.openai.com/oauth/authorize",
            "https://claude.ai/login",
            "https://accounts.google.com/o/oauth2/auth",
            "https://appleid.apple.com/auth/authorize",
            "https://login.microsoftonline.com/common/oauth2",
            "https://accounts.x.ai/sign-in",
            "https://opencode.ai/auth",
            "https://github.com/login/oauth/authorize",
            "https://challenges.cloudflare.com/x",
            "https://accounts.youtube.com/accounts/SetSID?ssdc=1",
            "http://localhost:1455/auth/callback?code=x&state=y",
        ] {
            assert!(allowed(url, true), "{url}");
        }
        for url in [
            "https://evil.example/login",
            "https://www.youtube.com/watch?v=x",
            "https://youtube.com/",
            "https://accounts.youtube.com.evil.example/",
            "https://claude.ai.evil.example/",
            "https://evilclaude.ai/",
            "http://claude.ai/login",
            "https://claude.ai:8443/",
            "https://user@claude.ai/",
            "http://192.168.1.50/",
            "http://127.0.0.1:53692/callback?code=x",
            "http://localhost:9000/auth/callback?code=x",
            "file:///data/data/app/files/credentials",
            "javascript:alert(1)",
            "data:text/html,<p>sign in</p>",
            // Only the exact "Account connected" page the app made is allowed.
            "data:text/html;charset=utf-8;base64,PHNjcmlwdD4xPC9zY3JpcHQ+",
        ] {
            assert!(!allowed(url, true), "{url}");
        }
    }

    #[test]
    fn sign_in_cookie_domains_exclude_the_app_and_lookalikes() {
        for domain in [
            ".google.com",
            "accounts.google.com",
            "claude.ai",
            ".claude.ai",
            "www.grok.com",
            "accounts.x.ai",
            "auth.openai.com",
            "login.microsoftonline.com",
            "opencode.ai",
            // Left by the hop through accounts.youtube.com.
            ".youtube.com",
            "youtube.com",
        ] {
            assert!(cookie_domain_is_sign_in(domain), "{domain}");
        }
        for domain in [
            "",
            ".",
            "localhost",
            "tauri.localhost",
            "127.0.0.1",
            "::1",
            "evil.example",
            "notgoogle.com",
            "google.com.evil.test",
            "claude.ai.evil.example",
            // Parts of a listed host's name that are not its site.
            "com",
            ".com",
            "ube.com",
            "notyoutube.com",
        ] {
            assert!(!cookie_domain_is_sign_in(domain), "{domain}");
        }
        // Clearing youtube.com does not open it to sign-ins.
        assert!(!host_is_sign_in("youtube.com"));
        assert!(!host_is_sign_in("www.youtube.com"));
    }

    #[test]
    fn is_app_page_recognizes_app_origins_and_rejects_lookalikes() {
        let dev: Url = "http://localhost:1420".parse().unwrap();
        for url in [
            "http://tauri.localhost/",
            "http://tauri.localhost/index.html",
            "https://tauri.localhost/",
            "tauri://localhost",
            "tauri://localhost/index.html",
            "http://localhost:1420/",
        ] {
            assert!(
                is_app_page(&url.parse().unwrap(), Some(&dev)),
                "expected app page: {url}"
            );
        }
        for url in [
            "https://evil.tauri.localhost/",
            "https://tauri.localhost.evil.com/",
            "https://accounts.google.com/",
            "https://chatgpt.com/",
            "http://localhost:8080/",
            "http://localhost:1455/auth/callback?code=x",
            "about:blank",
            "data:text/html,test",
        ] {
            assert!(
                !is_app_page(&url.parse().unwrap(), Some(&dev)),
                "expected non-app page: {url}"
            );
        }
    }
}
