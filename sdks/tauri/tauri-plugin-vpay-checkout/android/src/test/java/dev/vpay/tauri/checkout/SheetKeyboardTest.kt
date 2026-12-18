package dev.vpay.tauri.checkout

import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.unit.dp
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import com.github.takahirom.roborazzi.RoborazziOptions
import com.github.takahirom.roborazzi.captureRoboImage
import java.io.File
import kotlin.math.roundToInt
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The number page with the system keyboard open, in the two hosts a sheet can
 * land in. The sheet is a view laid over the host activity's content, and the
 * keyboard reaches it as an IME inset in either case; what differs is whether
 * the host has already moved its own content above the keyboard:
 *
 *  - a host that does (a window that resizes, or a view that pads itself by the
 *    keyboard): the sheet's bounds already end where the keyboard begins, so
 *    the inset must not be taken off a second time;
 *  - a host that does not: the sheet's bounds run under the keyboard, so it
 *    must lift itself by the whole inset.
 *
 * Either way the field and Continue end above the keyboard and the sheet keeps
 * a usable height. Robolectric has no keyboard, so the keypad is the mockups'
 * stand-in and the inset is dispatched by hand.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w390dp-h844dp-night-xhdpi")
class SheetKeyboardTest {
  @get:Rule val rule = createAndroidComposeRule<ComponentActivity>()

  private object NoActions : SheetActions {
    override fun selectMethod(code: String) = Unit
    override fun setField(value: String) = Unit
    override fun setRemember(remember: Boolean) = Unit
    override fun openCountries() = Unit
    override fun searchCountries(query: String) = Unit
    override fun pickCountry(region: String) = Unit
    override fun change(target: String) = Unit
    override fun next() = Unit
    override fun back() = Unit
    override fun pay() = Unit
    override fun cancel() = Unit
    override fun keepWaiting() = Unit
    override fun stopWaiting() = Unit
    override fun tryAgain() = Unit
    override fun otherMethod() = Unit
    override fun bankPage(url: String) = Unit
    override fun bankReturned() = Unit
    override fun leave() = Unit
  }

  private val keyboard = 296.dp

  /** Opens the sheet on [fixture], the keyboard up: [hostResized] says whether the host already sits above it. */
  private fun open(fixture: String, hostResized: Boolean) {
    val ui = SheetUiState().apply {
      view = Fixtures.view(fixture)
      visible = true
    }
    // Tauri's generated activity calls `enableEdgeToEdge()`: the window does not
    // fit its content to the system bars, so the keyboard's inset reaches the views.
    rule.runOnUiThread { WindowCompat.setDecorFitsSystemWindows(rule.activity.window, false) }
    rule.mainClock.autoAdvance = false
    rule.setContent {
      Box(Modifier.fillMaxSize().background(BACKDROP)) {
        Box(Modifier.fillMaxSize().padding(bottom = if (hostResized) keyboard else 0.dp)) {
          CheckoutOverlay(ui, ThemeSpec("#A5D395", true), false, false, true, NoActions)
        }
        Keypad(Modifier.align(Alignment.BottomCenter), keyboard)
      }
    }
    rule.mainClock.advanceTimeBy(600)
    // The keyboard's inset, as the system hands it to the window.
    val px = with(rule.density) { keyboard.toPx() }.roundToInt()
    rule.runOnUiThread {
      val insets =
        WindowInsetsCompat.Builder()
          .setInsets(WindowInsetsCompat.Type.ime(), Insets.of(0, 0, 0, px))
          .setVisible(WindowInsetsCompat.Type.ime(), true)
          .build()
      ViewCompat.dispatchApplyWindowInsets(rule.activity.window.decorView, insets)
    }
    rule.mainClock.advanceTimeBy(600)
    rule.waitForIdle()
  }

  private fun bounds(matcher: SemanticsMatcher): Rect =
    rule.onNode(matcher).fetchSemanticsNode().boundsInWindow

  private fun check(name: String, hostResized: Boolean) {
    open("Number", hostResized)
    val window = rule.activity.window.decorView.height.toFloat()
    val density = rule.density.density
    val keyboardTop = window - keyboard.value * density
    val input = bounds(hasSetTextAction())
    val next = bounds(hasText("Continue"))
    val close = bounds(hasContentDescription("Close"))

    assertTrue("the field is above the keyboard: $input, keyboard at $keyboardTop", input.bottom <= keyboardTop)
    assertTrue("the field is on screen: $input", input.top >= close.bottom)
    assertTrue("Continue is above the keyboard: $next, keyboard at $keyboardTop", next.bottom <= keyboardTop)
    // Continue sits on the keyboard with the page's own 24 dp margin, not floating over a gap.
    assertTrue("no gap under Continue: $next, keyboard at $keyboardTop", keyboardTop - next.bottom <= 40 * density)
    // The sheet keeps a usable height: top bar, order strip, field and Continue all fit.
    val height = keyboardTop - close.top
    assertTrue("the sheet is ${height / density} dp tall with the keyboard open", height >= 400 * density)

    val golden = File("src/test/screenshots/$name.png")
    rule.onRoot().captureRoboImage(
      golden.path,
      roborazziOptions = RoborazziOptions(compareOptions = RoborazziOptions.CompareOptions(changeThreshold = 0.01f)),
    )
    val out = System.getProperty("vpay.shots.dir").orEmpty()
    if (out.isNotEmpty() && golden.exists()) {
      File(out).mkdirs()
      golden.copyTo(File(out, "$name.png"), overwrite = true)
    }
  }

  @Test fun number_keyboard_host_already_above_the_keyboard() = check("NumberKeyboardHostResized", hostResized = true)

  @Test fun number_keyboard_host_full_window() = check("NumberKeyboardFullWindow", hostResized = false)

  /** A short phone: the order strip scrolls away so the field and Continue keep the room. */
  @Config(qualifiers = "w360dp-h640dp-night-xhdpi")
  @Test
  fun a_short_phone_keeps_its_field_above_the_keyboard() {
    open("Number", hostResized = true)
    val window = rule.activity.window.decorView.height.toFloat()
    val keyboardTop = window - keyboard.value * rule.density.density
    val input = bounds(hasSetTextAction())
    val next = bounds(hasText("Continue"))
    assertTrue("the field is on screen: $input", input.height > 0f && input.bottom <= keyboardTop)
    assertTrue("Continue is above the keyboard: $next", next.bottom <= keyboardTop && next.height > 0f)
    rule.onNode(hasSetTextAction()).assertIsDisplayed()
  }
}
