package dev.vpay.tauri.checkout

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import android.os.Message
import android.webkit.CookieManager
import android.webkit.GeolocationPermissions
import android.webkit.PermissionRequest
import android.webkit.SslErrorHandler
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.net.http.SslError

/** What the page tells the sheet. */
internal interface BankPageEvents {
  /** A page started loading (the bar follows it). The core is told. */
  fun page(url: String)

  /** The page reached the return URL; loading stopped. The core reads the outcome. */
  fun returned()

  /** The history changed: Back may go back in the page. */
  fun history(canGoBack: Boolean)

  /** The page finished loading: the slot's spinner can go. */
  fun loaded()
}

/**
 * The bank's page: a WebView that can only go where [gate] says. Used nowhere
 * else, and with nothing of the host app's in it (no JavaScript interface).
 *
 * What it turns on, and why:
 *  - JavaScript: banks' pages do not work without it.
 *  - first-party cookies: the bank's own session across its redirects. Third-party
 *    cookies stay off: a 3-D Secure challenge runs on the bank's own origin, and
 *    nothing here has shown a flow that needs more.
 *
 * What it turns off: file and content access, DOM storage, geolocation, form
 * saving, mixed content, new windows, downloads, file choosers and every
 * permission request.
 */
@SuppressLint("SetJavaScriptEnabled")
internal fun configureBankWebView(webView: WebView, gate: BankGate, events: BankPageEvents) {
  webView.settings.apply {
    javaScriptEnabled = true
    javaScriptCanOpenWindowsAutomatically = false
    setSupportMultipleWindows(false)
    allowFileAccess = false
    allowContentAccess = false
    @Suppress("DEPRECATION")
    allowFileAccessFromFileURLs = false
    @Suppress("DEPRECATION")
    allowUniversalAccessFromFileURLs = false
    setGeolocationEnabled(false)
    domStorageEnabled = false
    @Suppress("DEPRECATION")
    saveFormData = false
    mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
    safeBrowsingEnabled = true
    cacheMode = WebSettings.LOAD_NO_CACHE
  }
  CookieManager.getInstance().setAcceptThirdPartyCookies(webView, false)
  // A download is refused, not handed to the system.
  webView.setDownloadListener { _, _, _, _, _ -> }
  webView.webViewClient = BankClient(gate, events)
  webView.webChromeClient = BankChrome()
}

internal class BankClient(private val gate: BankGate, private val events: BankPageEvents) : WebViewClient() {
  override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
    val frame = if (request.isForMainFrame) BankFrame.Main else BankFrame.Sub
    return when (gate.decide(request.url.toString(), frame, request.isRedirect)) {
      BankVerdict.Allow -> false
      BankVerdict.Done -> {
        view.stopLoading()
        events.returned()
        true
      }
      // Never opened, never handed to the system browser.
      BankVerdict.Refuse -> true
    }
  }

  // A frame or a resource the gate refuses is answered with nothing.
  override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
    if (request.isForMainFrame) return null
    val scheme = request.url.scheme?.lowercase()
    if (scheme != "http" && scheme != "https") return null
    return if (gate.decide(request.url.toString(), BankFrame.Sub, false) == BankVerdict.Refuse) {
      WebResourceResponse("text/plain", "utf-8", 403, "Refused", emptyMap(), "".byteInputStream())
    } else {
      null
    }
  }

  override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
    if (gate.reachesReturn(url)) {
      view.stopLoading()
      events.returned()
    } else {
      events.page(url)
    }
  }

  override fun onPageFinished(view: WebView, url: String?) {
    events.loaded()
  }

  override fun doUpdateVisitedHistory(view: WebView, url: String?, isReload: Boolean) {
    events.history(view.canGoBack())
  }

  // A certificate that does not verify ends the load: no "continue anyway".
  override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
    handler.cancel()
  }
}

/** Every request the page could make of the device is refused. */
internal class BankChrome : WebChromeClient() {
  override fun onCreateWindow(view: WebView, isDialog: Boolean, isUserGesture: Boolean, resultMsg: Message?): Boolean = false

  override fun onGeolocationPermissionsShowPrompt(origin: String, callback: GeolocationPermissions.Callback) {
    callback.invoke(origin, false, false)
  }

  override fun onPermissionRequest(request: PermissionRequest) {
    request.deny()
  }

  override fun onShowFileChooser(
    webView: WebView,
    filePathCallback: ValueCallback<Array<Uri>>,
    fileChooserParams: FileChooserParams,
  ): Boolean {
    filePathCallback.onReceiveValue(null)
    return true
  }
}

/** Removes what the bank's page left in the cookie jar, which the host's own web view shares. */
internal fun forgetBankCookies(origins: Collection<String>) {
  val jar = CookieManager.getInstance()
  for (origin in origins) {
    val names = jar.getCookie(origin)?.split(';')?.map { it.substringBefore('=').trim() }.orEmpty()
    for (name in names.filter { it.isNotEmpty() }) {
      jar.setCookie(origin, "$name=; Max-Age=0; Path=/")
    }
  }
  jar.flush()
}

internal fun newBankWebView(context: Context, gate: BankGate, events: BankPageEvents): WebView =
  WebView(context).also {
    configureBankWebView(it, gate, events)
    it.loadUrl(gate.challengeUrl)
  }
