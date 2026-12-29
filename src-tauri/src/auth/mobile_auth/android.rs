//! The Android side of a sign-in in the app's WebView: calls into `MainActivity` for the
//! cookies and site data, the back history and the result page's back gesture. Android has one WebView and
//! real popups are handled natively, so the popup calls do nothing here.

use crate::platform::android_context::{call, call_explained, Arg};
use tauri::WebviewWindow;
use url::Url;

/// Tells the activity whether the sign-in's "Account connected" page is on screen, so the system
/// back gesture there returns to the dashboard instead of stepping back through the login pages.
pub(super) fn result_page_showing(showing: bool) {
    let result: Result<(), String> = call_explained(
        "Sign-in page state was not delivered",
        "setSignInResultShowing",
        "(Z)V",
        &[Arg::Bool(showing)],
    );
    if let Err(error) = result {
        crate::diagnostics::warn(&error);
    }
}

/// Drops the WebView's back history, so back does not step through the sign-in pages.
pub(super) fn clear_history() {
    let _ = call::<()>("clearWebViewHistory", "clearWebViewHistory", "()V", &[]);
}

/// Drops the WebView's cookies and the sign-in sites' storage and cache.
pub(super) fn clear_sign_in_data(_window: &WebviewWindow) -> Result<(), String> {
    /// What `MainActivity.clearWebViewSignInData` reports.
    const CLEARED: i32 = 0;
    const COOKIES_ONLY: i32 = 1;
    const FAILED: &str = "Unable to reset the sign-in session";
    let sites = crate::auth::signin_navigation::sign_in_sites().join("\n");
    let result = call(
        FAILED,
        "clearWebViewSignInData",
        "(Ljava/lang/String;)I",
        &[Arg::Str(&sites)],
    )?;
    match result {
        CLEARED => Ok(()),
        // Older WebViews (before the DELETE_BROWSING_DATA feature) can only drop cookies.
        COOKIES_ONLY => {
            crate::diagnostics::info(
                "This Android WebView cannot delete site data; only sign-in cookies were cleared.",
            );
            Ok(())
        }
        _ => Err(FAILED.to_string()),
    }
}

pub(super) fn install_popups(_window: &WebviewWindow) {}

pub(super) fn on_provider_page(_window: &WebviewWindow, _current: &Url) {}

pub(super) fn close_popups(_window: &WebviewWindow) {}
