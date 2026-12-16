package dev.vpay.tauri.checkout

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.github.takahirom.roborazzi.RoborazziOptions
import com.github.takahirom.roborazzi.captureRoboImage
import java.io.File
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Every page of the sheet drawn on a 390 x 844 dp phone, in the dark scheme the
 * host passes for the design's accent, from the JSON the Rust core emits for it
 * (`core/tests/screens`). The PNGs in `src/test/screenshots` are the goldens:
 * a build compares against them, and `-Proborazzi.record=true` rewrites them.
 *
 * Robolectric has no keyboard, so the four field pages (and the number page)
 * get the mockups' own keypad stand-in below the sheet: 296 dp tall, so the
 * sheet is the height it has when the real keyboard is open.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w390dp-h844dp-night-xhdpi")
class SheetScreenshotTest {
  @get:Rule val rule = createComposeRule()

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
    override fun leave() = Unit
  }

  /** The mockups' stand-in for the system keypad. */
  @Composable
  private fun Keypad(modifier: Modifier) {
    val keys = listOf("1", "2", "3", "4", "5", "6", "7", "8", "9", "", "0", "⌫")
    Column(
      modifier.fillMaxWidth().height(296.dp).background(HOST).padding(start = 10.dp, end = 10.dp, top = 12.dp, bottom = 28.dp),
      verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
      keys.chunked(3).forEach { row ->
        Row(Modifier.weight(1f).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
          row.forEach { k ->
            Box(
              Modifier.weight(1f).fillMaxSize().clip(RoundedCornerShape(12.dp)).background(Color(0xFF1E241B)),
              contentAlignment = Alignment.Center,
            ) {
              Text(k, style = TextStyle(fontSize = 22.sp), color = Color(0xFFB9C1B1))
            }
          }
        }
      }
    }
  }

  private fun shot(fixture: String, name: String = fixture, keypad: Boolean = false) {
    val ui = SheetUiState().apply {
      view = Fixtures.view(fixture)
      visible = true
    }
    // The host app behind the sheet is #0a0d09 in the mockups; the sheet's own
    // 40% scrim is real, so the backdrop is what that scrim turns into #0a0d09.
    val backdrop = Color(0xFF11160F)
    // The design's host passes its accent; the scheme the sheet derives is what is checked.
    val theme = ThemeSpec("#A5D395", true)
    rule.mainClock.autoAdvance = false
    rule.setContent {
      Box(Modifier.fillMaxSize().background(backdrop)) {
        Box(Modifier.fillMaxSize().padding(bottom = if (keypad) 296.dp else 0.dp)) {
          CheckoutOverlay(ui, theme, fullScreen = false, allowInsecure = false, systemDark = true, actions = NoActions)
        }
        if (keypad) Keypad(Modifier.align(Alignment.BottomCenter))
      }
    }
    rule.mainClock.advanceTimeBy(600)
    val golden = File("src/test/screenshots/$name.png")
    rule.onRoot().captureRoboImage(
      golden.path,
      roborazziOptions = RoborazziOptions(compareOptions = RoborazziOptions.CompareOptions(changeThreshold = 0.01f)),
    )
    // For a person to look at: the same PNG, where the run was told to put it.
    val out = System.getProperty("vpay.shots.dir").orEmpty()
    if (out.isNotEmpty() && golden.exists()) {
      File(out).mkdirs()
      golden.copyTo(File(out, "$name.png"), overwrite = true)
    }
  }

  @Test fun main() = shot("Main")
  @Test fun number() = shot("Number", keypad = true)
  @Test fun number_one_country() = shot("NumberOneCountry", keypad = true)
  @Test fun country() = shot("Country")
  @Test fun review() = shot("Review")
  @Test fun approve() = shot("Approve")
  @Test fun stop_waiting() = shot("StopWaiting")
  @Test fun paid() = shot("Paid")
  @Test fun paid_host_message() = shot("PaidHostMessage")
  @Test fun not_paid() = shot("NotPaid")
  @Test fun card_number() = shot("CardNumber", keypad = true)
  @Test fun card_expiry() = shot("CardExpiry", keypad = true)
  @Test fun card_code() = shot("CardCode", keypad = true)
  @Test fun card_review() = shot("CardReview")
  @Test fun bank_check() = shot("BankCheck")
  @Test fun card_number_amex() = shot("CardNumberAmex", keypad = true)
  @Test fun card_code_amex() = shot("CardCodeAmex", keypad = true)
  @Test fun main_french() = shot("MainFr")

  private companion object {
    val HOST = Color(0xFF0A0D09)
  }
}
