package dev.vpay.tauri.checkout

import android.content.res.Configuration
import android.view.ViewGroup
import androidx.activity.ComponentActivity
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.ViewCompositionStrategy
import app.tauri.plugin.Channel
import app.tauri.plugin.JSObject

/**
 * The native checkout sheet: Jetpack Compose, Material 3 Expressive.
 *
 * It draws what the Rust core hands it and forwards taps; it validates nothing,
 * calls no API and owns no wording (every string, the accent colour and the
 * icon URLs arrive in the view). D6: it logs nothing, so no phone number, card
 * detail or secret can reach logcat from here.
 *
 * The sheet is a [ComposeView] laid over the app's own content, not a dialog
 * window, so the system back gesture reaches Compose's `BackHandler` and means
 * "previous page" (or "cancel" on the first one), in the same dispatcher as the
 * rest of the app. Scrim tap, the close icon and a drag on the handle all end
 * in one `cancel` input.
 */
internal class VpayCheckoutSheet(
  private val activity: ComponentActivity,
  private val fullScreen: Boolean,
  private val theme: ThemeSpec?,
  private val allowInsecure: Boolean,
  private val onInput: Channel,
  private val onClosed: () -> Unit,
) {
  private val ui = SheetUiState()
  private var closed = false

  /** True once the core has said its last word: the payer's Done closes the sheet. */
  var finished = false
    private set

  private val actions =
    object : SheetActions {
      override fun selectMethod(code: String) = send(Input.SelectMethod(code))
      override fun setField(value: String) = send(Input.SetField(value))
      override fun setRemember(remember: Boolean) = send(Input.SetRemember(remember))
      override fun openCountries() = send(Input.OpenCountries)
      override fun searchCountries(query: String) = send(Input.SearchCountries(query))
      override fun pickCountry(region: String) = send(Input.PickCountry(region))
      override fun change(target: String) = send(Input.Change(target))
      override fun next() = send(Input.Next)
      override fun back() = send(Input.Back)
      override fun pay() = send(Input.Pay)
      override fun cancel() = send(Input.Cancel)
      override fun keepWaiting() = send(Input.KeepWaiting)
      override fun stopWaiting() = send(Input.StopWaiting)
      override fun tryAgain() = send(Input.TryAgain)
      override fun otherMethod() = send(Input.OtherMethod)
      override fun bankPage(url: String) = send(Input.BankPage(url))
      override fun bankReturned() = send(Input.BankReturned)

      override fun leave() {
        // The core may still be open (a payment that was not paid waits for the
        // payer's choice): tell it, then close. After a final result `send` is a no-op.
        send(Input.Close)
        dismissNow()
      }
    }

  /** One second at a time while the payer waits: a local redraw of the time left, no network. */
  private val ticker =
    object : Runnable {
      override fun run() {
        if (closed || finished) return
        if (ui.view is Screen.Waiting) send(Input.Tick)
        composeView.postDelayed(this, TICK_MS)
      }
    }

  private val composeView =
    ComposeView(activity).apply {
      setViewCompositionStrategy(ViewCompositionStrategy.DisposeOnViewTreeLifecycleDestroyed)
      setContent {
        val dark =
          (activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
            Configuration.UI_MODE_NIGHT_YES
        CheckoutOverlay(ui, theme, fullScreen, allowInsecure, dark, actions)
      }
    }

  fun show() {
    activity.addContentView(
      composeView,
      ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT),
    )
    ui.visible = true
    composeView.postDelayed(ticker, TICK_MS)
  }

  /** Closes the sheet; the slide-out finishes before the view leaves the window. */
  fun dismissNow() {
    if (closed) return
    closed = true
    finished = true
    ui.visible = false
    composeView.postDelayed({
      (composeView.parent as? ViewGroup)?.removeView(composeView)
      onClosed()
    }, EXIT_MS)
  }

  /** Draws one view the Rust core produced. */
  fun render(view: JSObject) {
    if (closed) return
    val parsed = parseScreen(view.toString()) ?: return
    if (parsed is Screen.Done) {
      // A payment that was not paid leaves the core open for Try again.
      finished = parsed.isFinal
      if (parsed.autoClose) {
        dismissNow()
        return
      }
    }
    ui.view = parsed
  }

  private fun send(input: Input) {
    // After the result page nothing is listening.
    if (finished) return
    onInput.send(JSObject(encodeInput(input)))
  }

  private companion object {
    const val EXIT_MS = 320L
    const val TICK_MS = 1_000L
  }
}
