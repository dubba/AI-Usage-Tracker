package com.dubba.ai.usage.tracker

import java.net.URI
import java.net.URLDecoder

/**
 * Which pages belong to a sign-in: [isSignInPage] for where a sign-in popup may go, and
 * [isResultPage] for the page a sign-in ends on.
 *
 * [isResultPage] recognizes the sign-in's "Account connected" page, so the back gesture on it returns to the
 * dashboard instead of stepping back through the login pages. The same rule as `is_result_page`
 * in src-tauri/src/auth/result_pages.rs, and both are tested against
 * src-tauri/src/auth/result_page_cases.txt: the `data:` page the app makes for Grok and OpenCode,
 * or the loopback redirect the OAuth callback server answers. That redirect is `/callback`,
 * `/auth/callback` or the bare origin (Google), so the path cannot identify it; the `code` or
 * `error` query parameter does.
 */
object SignInPages {
  /**
   * `SIGN_IN_HOSTS` in src-tauri/src/auth/signin_navigation.rs, which says what each is for. A
   * Rust test (`the_android_popup_has_the_same_sign_in_hosts`) fails when the two lists differ.
   */
  private val SIGN_IN_HOSTS = listOf(
    "openai.com",
    "chatgpt.com",
    "claude.ai",
    "anthropic.com",
    "google.com",
    "x.ai",
    "xai.com",
    "grok.com",
    "opencode.ai",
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
    "accounts.youtube.com",
    "cloudflare.com",
    "hcaptcha.com",
    "recaptcha.net",
    "arkoselabs.com",
    "gstatic.com",
    "twimg.com",
    "grokusercontent.com",
  )

  /**
   * True for HTTPS on a sign-in host or its subdomains, with no port and no user name: the same
   * rule as `is_sign_in_page` in Rust, tested against the same src/auth/sign_in_address_cases.txt.
   * The host is read by hand because `java.net.URI` refuses characters providers send in a query.
   */
  fun isSignInPage(url: String?): Boolean {
    val scheme = "https://"
    if (url == null || !url.startsWith(scheme, ignoreCase = true)) return false
    val authority = url.substring(scheme.length).takeWhile { it !in "/?#\\" }
    val host = authority.lowercase().trimEnd('.')
    // Refuses a port (`:`), a user name (`@`) and anything else that is not a plain host name.
    if (host.isEmpty() || !host.all { it in 'a'..'z' || it in '0'..'9' || it == '.' || it == '-' }) return false
    return SIGN_IN_HOSTS.any { host == it || host.endsWith(".$it") }
  }

  fun isResultPage(url: String?): Boolean {
    if (url.isNullOrBlank()) return false
    // Rust compares this with the exact page it made; the WebView shows no other `data:` page.
    if (url.startsWith("data:text/html")) return true
    val uri = try {
      URI(url)
    } catch (_: Exception) {
      return false
    }
    if (uri.scheme?.lowercase() != "http" || uri.rawUserInfo != null) return false
    if (!isLoopbackHost(uri.host)) return false
    return uri.rawQuery.orEmpty().split('&').any {
      val key = try {
        URLDecoder.decode(it.substringBefore('='), "UTF-8")
      } catch (_: IllegalArgumentException) {
        return@any false
      }
      key == "code" || key == "error"
    }
  }

  /** `localhost`, any 127.x.x.x address, or `::1`. */
  private fun isLoopbackHost(host: String?): Boolean {
    val name = host?.lowercase()?.removePrefix("[")?.removeSuffix("]") ?: return false
    if (name == "localhost" || name == "::1" || name == "0:0:0:0:0:0:0:1") return true
    val parts = name.split('.')
    return parts.size == 4 && parts[0] == "127" &&
      parts.all { part -> part.toIntOrNull()?.let { it in 0..255 && part == it.toString() } == true }
  }
}
