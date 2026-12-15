//! Camera and microphone only for the app's own page in the Android WebView.
//!
//! The generated `RustWebChromeClient.onPermissionRequest` asks Rust about each resource; with no
//! handler registered, wry answers "default" and the template grants the known ones (camera,
//! microphone) to whatever page asked. Sign-in pages for Grok, OpenCode Go and Google AI Studio run
//! in this same WebView, and so does anything they navigate to, so once the user had allowed the
//! camera for the pairing QR scanner, any of those pages could open it without a prompt (N-04).
//! The scanner and the app's camera permission are gone; the patch stays so that adding either
//! back cannot hand them to a sign-in page.
//!
//! This patch refuses every request whose origin is not the app's own page before the template
//! looks at it. The app's page keeps the behaviour it had, including the Android permission prompt.
//!
//! Shared by `build.rs` (applies the patch to the generated Kotlin) and the unit tests in
//! `src/lib.rs`, so the transformation can be checked without a device.

/// The start of the generated handler, which the gate goes in front of.
const HANDLER_START: &str = "  override fun onPermissionRequest(request: PermissionRequest) {\n";

/// Marks a `RustWebChromeClient.kt` that already has the gate.
const GATE_MARKER: &str = "isAppPermissionOrigin(request.origin)";

/// The origin rules match `MainActivity.isAppShellUrl`: Tauri serves the app from
/// `http(s)://tauri.localhost` (or `tauri://localhost`), and the dev server on port 1420 counts only
/// in debug builds.
const ORIGIN_CHECK: &str = r#"  // Only the app's own page may use the camera or microphone. Sign-in pages, and anything they
  // navigate to, share this WebView, so every other origin is refused (N-04).
  private fun isAppPermissionOrigin(origin: Uri?): Boolean {
    if (origin == null) return false
    val host = origin.host?.lowercase() ?: return false
    val scheme = origin.scheme?.lowercase() ?: return false
    if ((scheme == "http" || scheme == "https") && host == "tauri.localhost") return true
    if (scheme == "tauri" && host == "localhost") return true
    return BuildConfig.DEBUG && scheme == "http" && origin.port == 1420 &&
      (host == "localhost" || host == "127.0.0.1" || host.startsWith("192.168.") || host.startsWith("10."))
  }

"#;

const GATE: &str = r#"    if (!isAppPermissionOrigin(request.origin)) {
      request.deny()
      return
    }
"#;

/// Puts the origin gate at the top of `onPermissionRequest` in `RustWebChromeClient.kt`.
/// Idempotent. Returns the input unchanged when the template does not have the shape this patch
/// expects; `build.rs` then refuses to build for Android, and
/// `webview_permission_patch_applies_to_generated_kotlin` fails.
pub fn patch_permission_request(content: &str) -> String {
    if content.contains(GATE_MARKER) || !content.contains(HANDLER_START) {
        return content.to_string();
    }
    content.replacen(
        HANDLER_START,
        &format!("{ORIGIN_CHECK}{HANDLER_START}{GATE}"),
        1,
    )
}

/// Whether `content` has the gate, for the build-time check in `build.rs`.
pub fn has_permission_gate(content: &str) -> bool {
    content.contains(GATE_MARKER)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The relevant part of wry 0.57's `RustWebChromeClient.kt`.
    const UPSTREAM: &str = "class RustWebChromeClient(private val activity: WryActivity, private val webViewId: String) : WebChromeClient() {\n  override fun onPermissionRequest(request: PermissionRequest) {\n    val requestedResources = request.resources\n    if (requestedResources.isEmpty()) {\n      request.deny()\n      return\n    }\n    grantPermissionRequest(request, resources)\n  }\n}\n";

    fn handler_body(patched: &str) -> &str {
        let start = patched.find(HANDLER_START).expect("handler") + HANDLER_START.len();
        &patched[start..]
    }

    #[test]
    fn other_origins_are_refused_before_anything_is_granted() {
        let patched = patch_permission_request(UPSTREAM);
        let body = handler_body(&patched);
        let gate = body.find(GATE_MARKER).expect("gate in the handler");
        let deny = body.find("request.deny()").expect("deny");
        let first_use = body.find("request.resources").expect("template body");
        assert!(gate < deny && deny < first_use, "{body}");
        assert!(gate < body.find("grantPermissionRequest").unwrap());
    }

    #[test]
    fn only_the_app_page_counts_as_the_app() {
        let patched = patch_permission_request(UPSTREAM);
        assert!(patched.contains("host == \"tauri.localhost\""));
        assert!(patched.contains("scheme == \"tauri\" && host == \"localhost\""));
        // No origin, or one without a host (data:, file:, opaque), is refused.
        assert!(patched.contains("if (origin == null) return false"));
        assert!(patched.contains("origin.host?.lowercase() ?: return false"));
        // Local-network pages count only for the debug dev server, never in a release build.
        let dev = patched
            .find("return BuildConfig.DEBUG && scheme == \"http\" && origin.port == 1420")
            .expect("dev server only in debug");
        assert!(!patched[..dev].contains("192.168."));
        // No suffix or prefix match that a lookalike host could pass.
        assert!(!patched.contains("endsWith(\"tauri.localhost\")"));
        assert!(!patched.contains("contains(\"tauri.localhost\")"));
    }

    #[test]
    fn permission_patch_is_idempotent_and_leaves_unknown_shapes_alone() {
        let once = patch_permission_request(UPSTREAM);
        assert!(has_permission_gate(&once));
        assert_eq!(patch_permission_request(&once), once);
        assert_eq!(once.matches("private fun isAppPermissionOrigin").count(), 1);
        assert_eq!(patch_permission_request("class Other {}"), "class Other {}");
        assert!(!has_permission_gate("class Other {}"));
    }

    /// The generated Kotlin on this machine must be patchable; see the matching test in
    /// `webview_ipc_patch.rs`. Skipped when the gitignored generated folder is absent.
    #[test]
    fn webview_permission_patch_applies_to_generated_kotlin() {
        let Ok(chrome) = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/gen/android/app/src/main/java/com/dubba/ai/usage/tracker/generated/RustWebChromeClient.kt"
        )) else {
            return;
        };
        assert!(
            has_permission_gate(&patch_permission_request(&chrome)),
            "RustWebChromeClient.kt does not match the shape the permission patch expects"
        );
    }
}
