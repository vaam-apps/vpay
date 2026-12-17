package dev.vpay.tauri.checkout

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The sheet draws what the core sends; these pin what it reads out of each view. */
class SheetModelTest {
  @Test
  fun every_page_the_core_emits_for_the_design_parses() {
    assertTrue(Fixtures.names.size >= 17)
    for (name in Fixtures.names) assertNotNull("$name does not parse", parseScreen(Fixtures.json(name)))
  }

  @Test
  fun the_main_page_has_a_tile_and_a_line_for_each_method() {
    val v = Fixtures.view("Main") as Screen.ChooseMethod
    assertEquals("Demo Shop", v.chrome.merchant)
    assertEquals("D", v.chrome.initial)
    assertEquals("1 000 credits", v.chrome.item)
    assertEquals("XAF 1\u00a0000", v.chrome.amountText)
    assertEquals(listOf("mtn_momo", "orange_money", "card"), v.methods.map { it.code })
    assertEquals("MTN", v.methods[0].tile.text)
    assertEquals("#ffcb05", v.methods[0].tile.background)
    assertEquals("Pay from your MoMo number", v.methods[0].subtitle)
    assertEquals("card", v.methods[2].tile.glyph)
    assertEquals("Visa or Mastercard", v.methods[2].subtitle)
  }

  @Test
  fun the_number_page_is_one_field_with_a_country_button_and_its_helper() {
    val v = Fixtures.view("Number") as Screen.Field
    assertEquals("Your MTN MoMo number", v.title)
    assertTrue(v.back)
    assertEquals("6 70 12 34 00", v.field.value)
    val input = v.field.input as InputView.Phone
    assertEquals("+237", input.dial)
    assertTrue("six countries are on offer", input.canChoose)
    assertTrue(input.flag.star)
    assertEquals("An MTN number", v.field.helper!!.text)
    assertTrue(v.field.helper!!.ok)
    val single = (Fixtures.view("NumberOneCountry") as Screen.Field).field.input as InputView.Phone
    assertFalse("one country: the button opens nothing", single.canChoose)
  }

  @Test
  fun the_country_page_marks_the_current_country() {
    val v = Fixtures.view("Country") as Screen.Country
    assertEquals(6, v.countries.size)
    assertEquals(listOf("CM"), v.countries.filter { it.selected }.map { it.region })
    assertEquals(Layout.Diagonal, v.countries.first { it.region == "CG" }.flag.layout)
  }

  @Test
  fun the_card_pages_carry_the_brand_and_the_cells_the_core_decided() {
    val number = Fixtures.view("CardNumber") as Screen.Field
    assertEquals("4242 4242 4242 4242", number.field.value)
    assertEquals("VISA", (number.field.input as InputView.Card).brand?.mark)
    assertEquals("Step 1 of 3. The digits on the front.", number.support)
    val amex = Fixtures.view("CardNumberAmex") as Screen.Field
    assertEquals("3782 822463 10005", amex.field.value)
    assertEquals("AMEX", (amex.field.input as InputView.Card).brand?.mark)
    val expiry = (Fixtures.view("CardExpiry") as Screen.Field).field.input as InputView.Cells
    assertEquals(listOf("08", "28"), expiry.cells.map { it.text })
    assertEquals("/", expiry.separator)
    val code = (Fixtures.view("CardCode") as Screen.Field).field.input as InputView.Cells
    assertEquals(3, code.cells.size)
    assertTrue(code.masked)
    assertEquals("a security code is never sent back", "", (Fixtures.view("CardCode") as Screen.Field).field.value)
    val amexCode = (Fixtures.view("CardCodeAmex") as Screen.Field).field.input as InputView.Cells
    assertEquals(4, amexCode.cells.size)
  }

  @Test
  fun the_review_rows_end_in_change_or_a_switch() {
    val v = Fixtures.view("Review") as Screen.Review
    assertEquals("Pay XAF 1\u00a0000", v.payLabel)
    assertEquals("method", (v.rows[0].trailing as Trailing.Change).target)
    assertEquals("+237 6 70 12 34 00", v.rows[1].value)
    assertTrue((v.rows[2].trailing as Trailing.Switch).checked)
    val card = Fixtures.view("CardReview") as Screen.Review
    assertEquals("Visa ···· 4242", card.rows[0].value)
    assertEquals("08 / 28", card.rows[1].value)
  }

  @Test
  fun the_wait_carries_its_time_left_and_the_stop_question() {
    val v = Fixtures.view("Approve") as Screen.Waiting
    assertEquals("2:41", v.rows[0].value)
    assertEquals(161u, v.secondsLeft)
    assertNull(v.stop)
    val asking = Fixtures.view("StopWaiting") as Screen.Waiting
    assertEquals("Stop waiting?", asking.stop!!.title)
    assertEquals("Keep waiting", asking.stop!!.keepLabel)
    // The same page: the question does not slide the page away.
    assertEquals(v.key, asking.key)
  }

  @Test
  fun a_payment_that_was_not_paid_can_be_tried_again() {
    val v = Fixtures.view("NotPaid") as Screen.Done
    assertEquals("failed", v.status)
    assertFalse(v.isFinal)
    assertEquals("tryAgain", v.primary.action)
    assertEquals("otherMethod", v.secondary!!.action)
    val paid = Fixtures.view("Paid") as Screen.Done
    assertTrue(paid.isFinal)
    assertEquals("You paid XAF 1\u00a0000 to Demo Shop.", paid.body)
    assertEquals(
      "1 000 credits are now in your wallet.",
      (Fixtures.view("PaidHostMessage") as Screen.Done).body,
    )
    assertEquals("There was not enough money on this number. Nothing was charged.", v.body)
    assertEquals("done", paid.primary.action)
  }

  @Test
  fun the_same_page_redrawn_keeps_its_key_and_a_new_page_changes_it() {
    val number = Fixtures.view("CardNumber")
    val expiry = Fixtures.view("CardExpiry")
    assertNotEquals(number.key, expiry.key)
    assertTrue(expiry.order > number.order)
    assertEquals(number.key, Fixtures.view("CardNumberAmex").key)
    assertTrue((Fixtures.view("Review")).order > expiry.order)
  }

  @Test
  fun a_done_page_says_whether_to_close_at_once() {
    fun done(autoClose: Boolean) =
      parseScreen(
        """{"kind":"done","status":"dismissed","title":"t","body":"b","rows":[],"providerSaidLabel":null,
          "providerReason":null,"supportText":null,"accent":null,"primary":{"label":"Done","action":"done"},
          "secondary":null,"autoClose":$autoClose,"isFinal":true}""",
      ) as Screen.Done
    assertTrue(done(true).autoClose)
    assertFalse(done(false).autoClose)
    assertNull(done(false).providerReason)
    assertNull(done(false).chrome)
  }

  @Test
  fun a_view_this_sheet_does_not_know_is_not_drawn() {
    assertNull(parseScreen("""{"kind":"hologram"}"""))
    assertNull(parseScreen("not json"))
  }

  @Test
  fun a_key_a_newer_core_adds_does_not_stop_a_page_drawing() {
    assertNotNull(parseScreen("""{"kind":"loading","text":"Wait","fromTheFuture":1}"""))
  }

  @Test
  fun the_taps_go_back_as_the_core_reads_them() {
    assertEquals("""{"kind":"selectMethod","code":"mtn_momo"}""", encodeInput(Input.SelectMethod("mtn_momo")))
    assertEquals("""{"kind":"setRemember","remember":true}""", encodeInput(Input.SetRemember(true)))
    assertEquals("""{"kind":"close"}""", encodeInput(Input.Close))
    assertEquals("""{"kind":"stopWaiting"}""", encodeInput(Input.StopWaiting))
  }

  @Test
  fun the_seed_is_the_apps_then_the_deployments_then_a_default() {
    val app = ThemeSpec("#FF0000", null)
    assertEquals(Color(0xFFFF0000), seedFor(app, "#00FF00"))
    assertEquals(Color(0xFF00FF00), seedFor(ThemeSpec(null, null), "#00FF00"))
    assertEquals(Color(0xFF3B5BDB), seedFor(null, null))
    // A malformed colour is ignored, never fatal.
    assertEquals(Color(0xFF00FF00), seedFor(ThemeSpec("red", null), "#00FF00"))
  }

  @Test
  fun the_scheme_grows_from_the_seed_in_both_modes() {
    val seed = Color(0xFF1F6FEB)
    assertEquals(seed, schemeFor(seed, dark = false).primary)
    assertNotEquals(schemeFor(seed, false).surface, schemeFor(seed, true).surface)
  }

  private fun assertColor(expected: Long, actual: Color, what: String) {
    val e = expected.toInt()
    val a = actual.toArgb()
    for (shift in listOf(16, 8, 0)) {
      val d = ((e shr shift) and 0xFF) - ((a shr shift) and 0xFF)
      assertTrue("$what: expected #${Integer.toHexString(e)}, got #${Integer.toHexString(a)}", d in -1..1)
    }
  }

  @Test
  fun the_design_seed_grows_into_the_colours_of_the_approved_mockups() {
    val s = schemeFor(DESIGN_SEED, dark = true)
    assertColor(0xFF171C15, s.surface, "sheet")
    assertColor(0xFF1E241B, s.surfaceContainer, "container")
    assertColor(0xFF2E362A, s.surfaceContainerHigh, "high")
    assertColor(0xFF3D4738, s.surfaceContainerHighest, "highest")
    assertColor(0xFFE1E4DA, s.onSurface, "on surface")
    assertColor(0xFFB9C1B1, s.onSurfaceVariant, "on variant")
    assertColor(0xFFA5D395, s.primary, "accent")
    assertColor(0xFF11380B, s.onPrimary, "on accent")
    assertColor(0xFF4A1C19, s.errorContainer, "error tile")
    assertColor(0xFFFFDAD6, s.onErrorContainer, "error glyph")
    // The order strip: the accent at 26% over the sheet.
    assertColor(0xFF3C4B36, s.orderStrip(), "order strip")
  }

  @Test
  fun another_seed_keeps_the_same_shape_in_its_own_hue() {
    val blue = schemeFor(Color(0xFF1F6FEB), dark = true)
    assertNotEquals(schemeFor(DESIGN_SEED, true).surface, blue.surface)
    assertTrue("the sheet stays dark", blue.surface.toArgb() and 0xFF < 0x40)
    assertTrue(blue.onPrimary != blue.primary)
  }
}
