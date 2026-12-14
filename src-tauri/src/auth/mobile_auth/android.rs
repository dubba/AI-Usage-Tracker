//! The Android side of a sign-in in the app's WebView: calls into `MainActivity` for the
//! cookies and site data, the back history and the result page's back gesture. Android has one WebView and
//! real popups are handled natively, so the popup calls do nothing here.

use tauri::WebviewWindow;
use url::Url;

/// Tells the activity whether the "Account connected" page is on screen.
pub(super) fn result_page_showing(showing: bool) {
    set_android_sign_in_result_showing(showing);
}

/// Drops the WebView's back history, so back does not step through the sign-in pages.
pub(super) fn clear_history() {
    clear_android_web_view_history();
}

/// Drops the WebView's cookies and the sign-in sites' storage and cache.
pub(super) fn clear_sign_in_data(_window: &WebviewWindow) -> Result<(), String> {
    clear_android_sign_in_data()
}

pub(super) fn install_popups(_window: &WebviewWindow) {}

pub(super) fn on_provider_page(_window: &WebviewWindow, _current: &Url) {}

pub(super) fn close_popups(_window: &WebviewWindow) {}

/// What `MainActivity.clearWebViewSignInData` reports.
const CLEARED: i32 = 0;
const COOKIES_ONLY: i32 = 1;

fn clear_android_sign_in_data() -> Result<(), String> {
    const PREFIX: &str = "Unable to reset the sign-in session";
    let sites = crate::auth::signin_navigation::sign_in_sites().join("\n");
    let result = crate::platform::android_context::with_activity(PREFIX, |env, activity| {
        let sites = env.new_string(&sites).map_err(|_| PREFIX.to_string())?;
        let result = env.call_method(
            activity,
            "clearWebViewSignInData",
            "(Ljava/lang/String;)I",
            &[jni::objects::JValue::Object(&sites.into())],
        );
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
            return Err(PREFIX.to_string());
        }
        result
            .and_then(|value| value.i())
            .map_err(|_| PREFIX.to_string())
    })?;
    match result {
        CLEARED => Ok(()),
        // Older WebViews (before the DELETE_BROWSING_DATA feature) can only drop cookies.
        COOKIES_ONLY => {
            crate::diagnostics::info(
                "This Android WebView cannot delete site data; only sign-in cookies were cleared.",
            );
            Ok(())
        }
        _ => Err(PREFIX.to_string()),
    }
}

fn clear_android_web_view_history() {
    let _ =
        crate::platform::android_context::with_activity("clearWebViewHistory", |env, activity| {
            let _ = env.call_method(activity, "clearWebViewHistory", "()V", &[]);
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }
            Ok(())
        });
}

/// Tells the activity whether the sign-in's "Account connected" page is on screen, so the system
/// back gesture there returns to the dashboard instead of stepping back through the login pages.
fn set_android_sign_in_result_showing(showing: bool) {
    let result = crate::platform::android_context::with_activity(
        "setSignInResultShowing",
        |env, activity| {
            let call = env.call_method(
                activity,
                "setSignInResultShowing",
                "(Z)V",
                &[showing.into()],
            );
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
                return Err("The activity rejected the sign-in page state.".to_string());
            }
            call.map(|_| ()).map_err(|error| error.to_string())
        },
    );
    if let Err(error) = result {
        crate::diagnostics::warn(&format!("Sign-in page state was not delivered: {error}"));
    }
}
