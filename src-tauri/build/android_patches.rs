use super::*;

pub(super) fn patch_android_webview_templates(manifest_dir: &Path) {
    let generated =
        manifest_dir.join("gen/android/app/src/main/java/com/dubba/ai/usage/tracker/generated");
    patch_file(&generated.join("RustWebView.kt"), |content| {
        webview_ipc_patch::patch_rust_webview_ipc(&patch_rust_webview(content))
    });
    patch_file(&generated.join("Ipc.kt"), webview_ipc_patch::patch_ipc);
    patch_file(&generated.join("RustWebChromeClient.kt"), |content| {
        webview_permission_patch::patch_permission_request(&patch_chrome_client(content))
    });
    patch_file(
        &generated.join("RustWebViewClient.kt"),
        patch_webview_client,
    );

    // The patches above do nothing when the Tauri CLI regenerates templates in a shape they do not
    // recognize. A silent miss would ship the origin-blind IPC interface, so an Android build (the
    // one that compiles this Kotlin) stops here; other targets only warn, because their copy of the
    // generated folder may be stale or absent.
    let still_legacy = fs::read_to_string(generated.join("Ipc.kt"))
        .is_ok_and(|content| content.contains("webViewClient.currentUrl"));
    let listener_missing = fs::read_to_string(generated.join("RustWebView.kt"))
        .is_ok_and(|content| !content.contains("installIpcListener()"));
    // Same for the camera gate: without it any page in the WebView could use the camera (N-04).
    let permission_gate_missing = fs::read_to_string(generated.join("RustWebChromeClient.kt"))
        .is_ok_and(|content| !webview_permission_patch::has_permission_gate(&content));
    if permission_gate_missing {
        let message = "The Android camera permission patch did not apply to the generated \
                       Kotlin; any page could use the camera. Update src-tauri/webview_permission_patch.rs.";
        if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
            panic!("{message}");
        }
        println!("cargo:warning={message}");
    }
    if still_legacy || listener_missing {
        let message = "The Android IPC origin patch did not apply to the generated Kotlin; IPC \
                       would trust the last navigation URL. Update src-tauri/webview_ipc_patch.rs.";
        if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
            panic!("{message}");
        }
        println!("cargo:warning={message}");
    }
    settle_modified_times(&generated);
}

/// Gives the generated files an old modified time, so Cargo does not take them for changed inputs of
/// wry and Tauri, whose build scripts write them and watch them.
///
/// An Android build runs Cargo twice (the Tauri CLI, then Gradle). Without this the second run
/// compiled everything from wry up again, and wry first put its own text back over the patches
/// above; Cargo does not promise that this script then runs after wry's.
///
/// The time depends on the content, because Gradle takes a file whose size and time are the same as
/// before for unchanged.
fn settle_modified_times(generated: &Path) {
    use std::time::{Duration, SystemTime};
    let Ok(files) = fs::read_dir(generated) else {
        return;
    };
    for path in files.flatten().map(|file| file.path()) {
        let Ok(content) = fs::read(&path) else {
            continue;
        };
        // From 2001 on, spread over about three years.
        let time = SystemTime::UNIX_EPOCH
            + Duration::from_secs(1_000_000_000 + content_hash(&content) % 100_000_000);
        let settled = fs::metadata(&path)
            .and_then(|file| file.modified())
            .is_ok_and(|modified| modified == time);
        if !settled {
            let _ = fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .and_then(|file| file.set_modified(time));
        }
    }
}

pub(super) fn patch_file(path: &PathBuf, patch: impl Fn(&str) -> String) {
    let Ok(content) = fs::read_to_string(path) else {
        return;
    };
    let patched = patch(&content);
    if patched != content {
        let _ = fs::write(path, patched);
    }
}

pub(super) fn patch_rust_webview(content: &str) -> String {
    let mut patched = content.replace(
        "return cookieManager.getCookie(url)\n",
        "return cookieManager.getCookie(url) ?: \"\"\n",
    );
    if !patched.contains("setSupportMultipleWindows(true)")
        && patched.contains("settings.javaScriptCanOpenWindowsAutomatically = true")
    {
        patched = patched.replace(
            "settings.javaScriptCanOpenWindowsAutomatically = true",
            "settings.javaScriptCanOpenWindowsAutomatically = true\n        settings.setSupportMultipleWindows(true)\n        CookieManager.getInstance().setAcceptCookie(true)\n        CookieManager.getInstance().setAcceptThirdPartyCookies(this, true)",
        );
    }
    if !patched.contains("replace(\"; wv\"")
        && patched.contains("settings.javaScriptCanOpenWindowsAutomatically = true")
    {
        patched = patched.replace(
            "settings.javaScriptCanOpenWindowsAutomatically = true",
            "settings.javaScriptCanOpenWindowsAutomatically = true\n        val defaultUa = settings.userAgentString ?: \"\"\n        if (defaultUa.contains(\"; wv\")) {\n            settings.userAgentString = defaultUa.replace(\"; wv\", \"\")\n        }",
        );
    }
    patched = patched.replace(
        "WebViewCompat.addDocumentStartJavaScript(this, script, setOf(\"*\"))\n            WebViewCompat.addDocumentStartJavaScript(this, \"try{const c=navigator.credentials;if(c&&c.get){const o=c.get.bind(c);c.get=function(opts){if(opts&&opts.identity){return Promise.reject(new DOMException('FedCM unavailable','NotSupportedError'));}return o(opts);};}}catch(e){}\", setOf(\"*\"))\n            }",
        "WebViewCompat.addDocumentStartJavaScript(this, script, setOf(\"*\"))\n            }\n            WebViewCompat.addDocumentStartJavaScript(this, \"try{const c=navigator.credentials;if(c&&c.get){const o=c.get.bind(c);c.get=function(opts){if(opts&&opts.identity){return Promise.reject(new DOMException('FedCM unavailable','NotSupportedError'));}return o(opts);};}}catch(e){}\", setOf(\"*\"))",
    );
    if !patched.contains("FedCM unavailable") {
        let loop_end = "                WebViewCompat.addDocumentStartJavaScript(this, script, setOf(\"*\"));\n            }";
        if patched.contains(loop_end) {
            patched = patched.replace(
                loop_end,
                "                WebViewCompat.addDocumentStartJavaScript(this, script, setOf(\"*\"));\n            }\n            WebViewCompat.addDocumentStartJavaScript(this, \"try{const c=navigator.credentials;if(c&&c.get){const o=c.get.bind(c);c.get=function(opts){if(opts&&opts.identity){return Promise.reject(new DOMException('FedCM unavailable','NotSupportedError'));}return o(opts);};}}catch(e){}\", setOf(\"*\"))",
            );
        }
    }
    patched
}

/// Accepts a sign-in reply only when the host is exactly localhost or
/// 127.0.0.1. A prefix check treated http://localhost.evil.com as local and
/// loaded it in the main view. The `http://` prefix keeps the same plain-http
/// addresses that already counted as local, including ports and paths, and
/// rejects a userinfo trick such as http://localhost@evil.com.
pub(super) const LOOPBACK_FN: &str = r#"      private fun isLoopback(url: String): Boolean {
        val uri = android.net.Uri.parse(url)
        val host = uri.host ?: return false
        if (host != "localhost" && host != "127.0.0.1") return false
        return url.startsWith("http://$host")
      }"#;

pub(super) const OLD_LOOPBACK_FN: &str = r#"      private fun isLoopback(url: String): Boolean {
        return url.startsWith("http://localhost") || url.startsWith("http://127.0.0.1")
      }"#;

pub(super) fn oauth_popup_window_methods() -> String {
    r#"  // Visible popup WebView so provider Google/Apple SSO can finish without
  // destroying the host sign-in page that is waiting for the popup result.
  override fun onCreateWindow(
      view: WebView,
      isDialog: Boolean,
      isUserGesture: Boolean,
      resultMsg: android.os.Message
  ): Boolean {
    // First, so a message without a place for the new window leaves no empty popup on screen.
    val transport = resultMsg.obj as? WebView.WebViewTransport ?: return false
    val popup = WebView(view.context)
    popup.settings.javaScriptEnabled = true
    popup.settings.domStorageEnabled = true
    popup.settings.databaseEnabled = true
    popup.settings.javaScriptCanOpenWindowsAutomatically = true
    popup.settings.setSupportMultipleWindows(false)
    val ua = popup.settings.userAgentString ?: ""
    if (ua.contains("; wv")) {
      popup.settings.userAgentString = ua.replace("; wv", "")
    }
    CookieManager.getInstance().setAcceptCookie(true)
    CookieManager.getInstance().setAcceptThirdPartyCookies(popup, true)

    // The back button from src/auth/mobile_auth/back_button.js, inserted by the build script.
    // Google's account page rejects innerHTML under Trusted Types and drops nodes it did not create.
    val signInBackButtonJs = """
@@BACK_BUTTON_JS@@
    """.trimIndent()
    if (androidx.webkit.WebViewFeature.isFeatureSupported(androidx.webkit.WebViewFeature.DOCUMENT_START_SCRIPT)) {
      androidx.webkit.WebViewCompat.addDocumentStartJavaScript(popup, signInBackButtonJs, setOf("*"))
    }

    val dialog = android.app.Dialog(view.context, android.R.style.Theme_DeviceDefault_NoActionBar)
    popup.webViewClient = object : WebViewClient() {
@@LOOPBACK@@
      /** The same hosts as the main view and the iPhone and desktop popups; false is logged. */
      private fun mayShow(url: String): Boolean {
        if (url.isEmpty() || url == "about:blank" || SignInPages.isSignInPage(url)) return true
        android.util.Log.w("AIUsageSignIn", "Blocked the sign-in popup from ${android.net.Uri.parse(url).host}")
        return false
      }
      /** A popup whose first page is refused has nothing to show. */
      private fun closeIfEmpty(v: WebView) {
        if (v.url.isNullOrEmpty() || v.url == "about:blank") dialog.dismiss()
      }
      private var leavingToApp = false
      private fun isSignInBack(url: String): Boolean {
        val uri = android.net.Uri.parse(url)
        return uri.fragment == "ai-usage-tracker-back"
      }
      private fun leaveSignInToApp() {
        if (leavingToApp) return
        leavingToApp = true
        dialog.dismiss()
        view.post {
          val hostUrl = view.url ?: return@post
          val scheme = android.net.Uri.parse(hostUrl).scheme ?: return@post
          if (scheme == "javascript" || scheme == "file" || scheme == "content") return@post
          if (isSignInBack(hostUrl)) return@post
          view.evaluateJavascript(
            "(function(){try{location.hash='ai-usage-tracker-back';}catch(e){}})();",
            null
          )
        }
      }
      // Also stops what shouldOverrideUrlLoading is never asked about, such as a posted form.
      override fun onPageStarted(v: WebView, url: String, favicon: android.graphics.Bitmap?) {
        if (isSignInBack(url)) {
          v.stopLoading()
          leaveSignInToApp()
          return
        }
        if (isLoopback(url) || mayShow(url)) return
        v.stopLoading()
        dialog.dismiss()
      }
      override fun onPageFinished(v: WebView, url: String) {
        if (isSignInBack(url)) {
          leaveSignInToApp()
          return
        }
        v.evaluateJavascript(signInBackButtonJs, null)
      }
      override fun doUpdateVisitedHistory(v: WebView, url: String, isReload: Boolean) {
        if (isSignInBack(url)) {
          leaveSignInToApp()
        }
      }
      override fun shouldOverrideUrlLoading(v: WebView, request: WebResourceRequest): Boolean {
        val url = request.url.toString()
        val scheme = request.url.scheme ?: ""
        if (scheme == "javascript" || scheme == "file" || scheme == "content") {
          return true
        }
        if (isSignInBack(url)) {
          leaveSignInToApp()
          return true
        }
        if (isLoopback(url)) {
          view.post { view.loadUrl(url) }
          dialog.dismiss()
          return true
        }
        // Frames inside a page (captchas, consent) load what that page allows.
        if (request.isForMainFrame && !mayShow(url)) {
          closeIfEmpty(v)
          return true
        }
        return false
      }
    }
    popup.webChromeClient = object : WebChromeClient() {
      override fun onCloseWindow(window: WebView) {
        dialog.dismiss()
      }
    }
    dialog.setContentView(
      popup,
      android.view.ViewGroup.LayoutParams(
        android.view.ViewGroup.LayoutParams.MATCH_PARENT,
        android.view.ViewGroup.LayoutParams.MATCH_PARENT
      )
    )
    dialog.setCanceledOnTouchOutside(false)
    dialog.setOnKeyListener { _, keyCode, event ->
      if (keyCode == android.view.KeyEvent.KEYCODE_BACK && event.action == android.view.KeyEvent.ACTION_UP) {
        if (popup.canGoBack()) {
          popup.goBack()
        } else {
          dialog.dismiss()
        }
        true
      } else {
        false
      }
    }
    dialog.setOnDismissListener {
      popup.destroy()
    }
    dialog.show()
    dialog.window?.setLayout(
      android.view.ViewGroup.LayoutParams.MATCH_PARENT,
      android.view.ViewGroup.LayoutParams.MATCH_PARENT
    )

    transport.webView = popup
    resultMsg.sendToTarget()
    return true
  }

  // This client belongs to the app's only WebView (popups above have their own). A page in it
  // that calls window.close() must not take the app with it: the sign-in's "Account connected"
  // page does when its countdown ends, and destroying the WebView froze the app on "1".
  // Rust returns the WebView to the dashboard (mobile_auth.rs).
  override fun onCloseWindow(window: WebView) {
    android.util.Log.i("AIUsageSignIn", "Ignored window.close() from the app WebView")
  }
}"#
    .replace("@@LOOPBACK@@", LOOPBACK_FN)
    .replace("@@BACK_BUTTON_JS@@", &kotlin_raw_string_lines(BACK_BUTTON_JS, "      "))
}

/// The back button the sign-in popup shows: the same file `mobile_auth` injects on iOS and in the
/// app's WebView.
pub(super) const BACK_BUTTON_JS: &str = include_str!("../src/auth/mobile_auth/back_button.js");

/// `script` as the body of an indented Kotlin `"""` string (`trimIndent()` removes `indent`). A
/// Kotlin raw string reads `$` as a template, so a script containing one stops the build.
pub(super) fn kotlin_raw_string_lines(script: &str, indent: &str) -> String {
    assert!(
        !script.contains('$') && !script.contains("\"\"\""),
        "a script inserted into a Kotlin raw string must not contain `$` or `\"\"\"`"
    );
    script
        .trim_end_matches('\n')
        .lines()
        .map(|line| {
            if line.is_empty() {
                String::new()
            } else {
                format!("{indent}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn patch_chrome_client(content: &str) -> String {
    // A file patched by an older build still has the prefix check. Replace it
    // even when the popup methods are already present, or the early return
    // below would leave the lookalike host in place.
    let patched = content.replace(OLD_LOOPBACK_FN, LOOPBACK_FN);
    const POPUP_MARKER: &str =
        "  // Visible popup WebView so provider Google/Apple SSO can finish without";
    let methods = oauth_popup_window_methods();
    if let Some(start) = patched.find(POPUP_MARKER) {
        return format!("{}{}", &patched[..start], methods);
    }
    let title_hook = r#"  override fun onReceivedTitle(
      view: WebView,
      title: String
  ) {
    Rust.handleReceivedTitle((view as RustWebView).id, title)
  }
}"#;
    if patched.contains("override fun onCreateWindow") {
        if let Some(start) = patched.find("  override fun onCreateWindow") {
            return format!("{}{}", &patched[..start], methods);
        }
    }
    if patched.contains(title_hook) {
        patched.replace(
            title_hook,
            &format!(
                "  override fun onReceivedTitle(\n      view: WebView,\n      title: String\n  ) {{\n    Rust.handleReceivedTitle((view as RustWebView).id, title)\n  }}\n\n{methods}"
            ),
        )
    } else {
        patched
    }
}

pub(super) fn patch_webview_client(content: &str) -> String {
    let patched = if content.contains("browser_fallback_url") {
        content.to_string()
    } else {
        patch_webview_client_navigation(content)
    };
    patch_webview_client_insets(&patched)
}

/// The inset listener often runs before the document exists, and a navigation
/// drops the CSS variables it wrote. Reapply them once the page has loaded.
fn patch_webview_client_insets(content: &str) -> String {
    if content.contains("reapplyWindowInsetsFrom(view)") {
        return content.to_string();
    }
    let needle = "        Rust.onPageLoaded((view as RustWebView).id, url)\n";
    if !content.contains(needle) {
        return content.to_string();
    }
    content.replacen(
        needle,
        "        Rust.onPageLoaded((view as RustWebView).id, url)\n        reapplyWindowInsetsFrom(view)\n",
        1,
    )
}

fn patch_webview_client_navigation(content: &str) -> String {
    let mut patched = content.to_string();
    if !patched.contains("import android.content.Intent") {
        patched = patched.replace(
            "import android.content.Context",
            "import android.content.Context\nimport android.content.Intent",
        );
    }
    patched = patched.replace(
        r#"    override fun shouldOverrideUrlLoading(
        view: WebView,
        request: WebResourceRequest
    ): Boolean {
        return Rust.shouldOverride((view as RustWebView).id, request.url.toString())
    }"#,
        r#"    override fun shouldOverrideUrlLoading(
        view: WebView,
        request: WebResourceRequest
    ): Boolean {
        val uri = request.url
        val scheme = uri.scheme ?: ""
        if (scheme == "intent" || scheme == "android-app") {
            try {
                val intent = Intent.parseUri(uri.toString(), Intent.URI_INTENT_SCHEME)
                val fallback = intent.getStringExtra("browser_fallback_url")
                // Only load HTTPS fallbacks. A javascript:/file: fallback would run
                // arbitrary script inside the WebView (universal XSS).
                if (!fallback.isNullOrBlank() && fallback.startsWith("https://")) {
                    view.loadUrl(fallback)
                    return true
                }
            } catch (_: Exception) {
            }
            return true
        }
        return Rust.shouldOverride((view as RustWebView).id, uri.toString())
    }"#,
    );
    patched
}
