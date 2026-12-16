package dev.vpay.tauri.checkout

import androidx.compose.ui.graphics.Color
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The sheet draws what the core sends; these pin what it reads out of each view. */
class SheetModelTest {
  private fun json(text: String) = JSONObject(text)

  @Test
  fun a_choose_page_carries_each_method_with_its_icon_and_kind() {
    val view =
      parseView(
        json(
          """{"kind":"chooseMethod","title":"Pay Acme","amountText":"XAF 12,000","legend":"How?",
          "methods":[{"code":"mtn_momo","label":"MTN Mobile Money","iconUrl":"https://api.example/i/mtn.png","kind":"mobile_money"},
                     {"code":"card","label":"Card","iconUrl":null,"kind":"card"}],
          "unsupported":[{"code":"x","label":"X","reason":"needsBrowser","text":"X cannot be paid here."}],
          "noneText":null,"closeLabel":"Close","accent":"#112233"}""",
        ),
      ) as SheetView.Choose
    assertEquals(2, view.methods.size)
    assertEquals("https://api.example/i/mtn.png", view.methods[0].iconUrl)
    assertNull(view.methods[1].iconUrl)
    assertEquals("card", view.methods[1].kind)
    assertEquals(listOf("X cannot be paid here."), view.unsupported)
    assertEquals("#112233", view.chrome.accent)
    assertNull(view.noneText)
  }

  @Test
  fun a_field_page_reads_its_one_field_and_where_it_sits() {
    val view =
      parseView(
        json(
          """{"kind":"field","title":"Pay Acme","amountText":"XAF 1","method":{"code":"mtn_momo","label":"MTN","iconUrl":null,"kind":"mobile_money"},
          "index":1,"total":2,"stepText":"Step 1 of 2",
          "field":{"name":"msisdn","kind":"phone","label":"Mobile money number","hint":"6 71 23 45 67","prefix":"+237","value":"","error":null},
          "remember":{"label":"Remember","warning":"Careful","checked":true},
          "nextLabel":"Next","backLabel":"Back","cancelLabel":"Cancel"}""",
        ),
      ) as SheetView.FieldPage
    assertEquals("phone", view.kind)
    assertEquals("+237", view.prefix)
    assertEquals("", view.value)
    assertNull(view.error)
    assertTrue(view.remember!!.checked)
    assertEquals("field:mtn_momo:1", view.key)
  }

  @Test
  fun the_same_page_redrawn_keeps_its_key_and_a_new_page_changes_it() {
    fun field(index: Int, error: String?) =
      parseView(
        json(
          """{"kind":"field","title":"t","amountText":"a","method":{"code":"card","label":"Card","kind":"card"},
          "index":$index,"total":3,"stepText":"","field":{"name":"n","kind":"cvc","label":"l","hint":"","value":"",
          "error":${if (error == null) "null" else "\"$error\""}},"nextLabel":"","backLabel":"","cancelLabel":""}""",
        ),
      )!!
    assertEquals(field(2, null).key, field(2, "bad").key)
    assertNotEquals(field(2, null).key, field(3, null).key)
    assertTrue(field(3, null).order > field(2, null).order)
  }

  @Test
  fun a_done_page_says_whether_to_close_at_once() {
    fun done(autoClose: Boolean) =
      parseView(
        json(
          """{"kind":"done","status":"dismissed","title":"t","body":"b","providerSaidLabel":null,"providerReason":null,
          "supportText":null,"accent":null,"doneLabel":"Done","autoClose":$autoClose}""",
        ),
      ) as SheetView.Done
    assertTrue(done(true).autoClose)
    assertFalse(done(false).autoClose)
    assertNull(done(false).providerReason)
  }

  @Test
  fun a_view_this_sheet_does_not_know_is_not_drawn() {
    assertNull(parseView(json("""{"kind":"hologram"}""")))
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
}
