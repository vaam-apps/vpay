package dev.vpay.tauri.checkout

import android.net.Uri
import android.webkit.WebResourceRequest
import android.webkit.WebView
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** The bank's page as the sheet configures it: what it may do, and what happens to a navigation it makes. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class BankWebViewTest {
  private class Events : BankPageEvents {
    val pages = mutableListOf<String>()
    var returned = 0
    override fun page(url: String) { pages += url }
    override fun returned() { returned++ }
    override fun history(canGoBack: Boolean) = Unit
    override fun loaded() = Unit
  }

  private fun request(url: String, main: Boolean = true, redirect: Boolean = false) =
    object : WebResourceRequest {
      override fun getUrl(): Uri = Uri.parse(url)
      override fun isForMainFrame() = main
      override fun isRedirect() = redirect
      override fun hasGesture() = false
      override fun getMethod() = "GET"
      override fun getRequestHeaders(): Map<String, String> = emptyMap()
    }

  private val gate get() = BankGate.of("https://acs.bank.example/3ds", "https://pay.example/return", false)!!

  private fun web(events: Events): WebView =
    newBankWebView(ApplicationProvider.getApplicationContext(), gate, events)

  @Test fun the_page_has_javascript_and_nothing_else_of_the_device() {
    val s = web(Events()).settings
    assertTrue(s.javaScriptEnabled)
    assertFalse(s.allowFileAccess)
    assertFalse(s.allowContentAccess)
    assertFalse(s.domStorageEnabled)
    assertFalse(s.javaScriptCanOpenWindowsAutomatically)
    assertFalse(s.supportMultipleWindows())
    assertEquals(android.webkit.WebSettings.MIXED_CONTENT_NEVER_ALLOW, s.mixedContentMode)
  }

  @Test fun it_opens_on_the_challenge_and_only_there() {
    val view = web(Events())
    assertEquals("https://acs.bank.example/3ds", shadowOf(view).lastLoadedUrl)
  }

  @Test fun a_navigation_is_allowed_refused_or_ends_the_page_as_the_gate_says() {
    val events = Events()
    val view = web(events)
    val client = BankClient(gate, events)
    assertFalse(client.shouldOverrideUrlLoading(view, request("https://acs.bank.example/otp")))
    // Refused: overridden (so the web view does not load it) and never reported or opened.
    assertTrue(client.shouldOverrideUrlLoading(view, request("https://evil.example/")))
    assertTrue(client.shouldOverrideUrlLoading(view, request("javascript:alert(1)")))
    assertTrue(client.shouldOverrideUrlLoading(view, request("intent://x#Intent;scheme=https;end")))
    assertTrue(client.shouldOverrideUrlLoading(view, request("http://acs.bank.example/otp")))
    assertEquals(0, events.returned)
    // A redirect through another origin goes on; the return URL ends the page.
    assertFalse(client.shouldOverrideUrlLoading(view, request("https://sso.example/hop", redirect = true)))
    assertTrue(client.shouldOverrideUrlLoading(view, request("https://pay.example/return?t=1", redirect = true)))
    assertEquals(1, events.returned)
  }

  @Test fun a_frame_the_gate_refuses_is_answered_with_nothing() {
    val events = Events()
    val client = BankClient(gate, events)
    val view = web(events)
    assertEquals(403, client.shouldInterceptRequest(view, request("http://x.example/f", main = false))!!.statusCode)
    assertNull(client.shouldInterceptRequest(view, request("https://cdn.example/f", main = false)))
    assertNull(client.shouldInterceptRequest(view, request("https://evil.example/", main = true)))
  }

  @Test fun a_page_that_starts_on_the_return_url_ends_and_any_other_is_reported() {
    val events = Events()
    val client = BankClient(gate, events)
    val view = web(events)
    client.onPageStarted(view, "https://acs.bank.example/otp", null)
    assertEquals(listOf("https://acs.bank.example/otp"), events.pages)
    client.onPageStarted(view, "https://pay.example/return?x=1", null)
    assertEquals(1, events.returned)
    assertEquals(1, events.pages.size)
  }

  @Test fun the_chrome_client_opens_no_window() {
    val view = web(Events())
    assertFalse(BankChrome().onCreateWindow(view, true, true, null))
  }
}
