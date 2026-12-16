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
      override fun selectMethod(code: String) = send("selectMethod") { put("code", code) }
      override fun setField(value: String) = send("setField") { put("value", value) }
      override fun setRemember(remember: Boolean) = send("setRemember") { put("remember", remember) }
      override fun next() = send("next")
      override fun back() = send("back")
      override fun pay() = send("pay")
      override fun cancel() = send("cancel")
      override fun dismiss() = dismissNow()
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
    val parsed = parseView(view) ?: return
    if (parsed is SheetView.Done) {
      finished = true
      if (parsed.autoClose) {
        dismissNow()
        return
      }
    }
    ui.view = parsed
  }

  private fun send(kind: String, build: JSObject.() -> Unit = {}) {
    // After the result page nothing is listening.
    if (finished) return
    onInput.send(JSObject().apply { put("kind", kind); build() })
  }

  private companion object {
    const val EXIT_MS = 320L
  }
}
