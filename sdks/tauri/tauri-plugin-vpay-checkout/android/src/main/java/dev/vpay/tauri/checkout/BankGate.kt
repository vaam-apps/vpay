package dev.vpay.tauri.checkout

import java.net.URI

/** What a navigation is: the page itself, or a frame inside it. */
internal enum class BankFrame { Main, Sub }

/** The answer to one navigation. */
internal enum class BankVerdict { Allow, Done, Refuse }

/**
 * Which navigations the bank's page may make. The rules are the Rust core's
 * (`core/src/bank.rs`); a web view asks synchronously, in the middle of a
 * navigation, so the core's event channel cannot answer and these few rules are
 * written again here. `BankGateTest` runs the core's own table of cases
 * (`core/tests/bank_gate.json`), so the two cannot drift apart unseen.
 *
 *  - the bank's origin, and each origin a redirect leads to, load;
 *  - the return URL (same origin and path, any query) ends the page;
 *  - anything else is refused: it never opens, and never reaches the system browser.
 */
internal class BankGate private constructor(
  private val scheme: String,
  private val returnOrigin: String,
  private val returnPath: String,
  challengeOrigin: String,
  val challengeUrl: String,
) {
  /** Origins the page may navigate to: the challenge's, then each one a redirect led to. */
  private val origins = mutableListOf(challengeOrigin)

  /** [redirect] is true when the server sent the payer there (a 3xx), false for a tap, a script or a form. */
  @Synchronized
  fun decide(url: String, frame: BankFrame, redirect: Boolean): BankVerdict {
    val at = Parsed.of(url) ?: return BankVerdict.Refuse
    if (frame == BankFrame.Sub && url == "about:blank") return BankVerdict.Allow
    val isReturn = at.origin == returnOrigin && at.path == returnPath
    // The challenge's scheme: a page given `https` never falls to `http`, and
    // `javascript:`, `data:`, `file:` and the rest never load.
    if (at.scheme != scheme && !(frame == BankFrame.Main && isReturn)) return BankVerdict.Refuse
    if (at.host == null || at.hasCredentials) return BankVerdict.Refuse
    if (frame == BankFrame.Main && isReturn) return BankVerdict.Done
    if (at.origin in origins) return BankVerdict.Allow
    return when {
      // A frame is the bank's own device check or logo: it cannot take the payer anywhere.
      frame == BankFrame.Sub -> BankVerdict.Allow
      redirect -> {
        origins.add(at.origin)
        BankVerdict.Allow
      }
      else -> BankVerdict.Refuse
    }
  }

  fun reachesReturn(url: String): Boolean =
    Parsed.of(url)?.let { it.origin == returnOrigin && it.path == returnPath } ?: false

  private class Parsed(val scheme: String, val host: String?, port: Int, val path: String, val hasCredentials: Boolean) {
    val origin: String = "$scheme://$host:$port"

    companion object {
      fun of(url: String): Parsed? {
        val uri = try { URI(url) } catch (_: Exception) { return null }
        val scheme = uri.scheme?.lowercase() ?: return null
        val port = if (uri.port != -1) uri.port else when (scheme) { "https" -> 443; "http" -> 80; else -> -1 }
        return Parsed(
          scheme = scheme,
          host = uri.host?.lowercase(),
          port = port,
          path = uri.rawPath.orEmpty().ifEmpty { "/" },
          hasCredentials = uri.rawUserInfo != null,
        )
      }
    }
  }

  companion object {
    /** Null when either URL cannot be trusted; the core checks the same, so this does not happen. */
    fun of(challenge: String, returnUrl: String, allowInsecure: Boolean): BankGate? {
      val c = Parsed.of(challenge) ?: return null
      val r = Parsed.of(returnUrl) ?: return null
      val schemeOk = c.scheme == "https" || (allowInsecure && c.scheme == "http")
      if (!schemeOk || c.host == null || c.hasCredentials) return null
      if (r.scheme !in setOf("http", "https") || r.host == null || r.hasCredentials) return null
      return BankGate(c.scheme, r.origin, r.path, c.origin, challenge)
    }
  }
}
