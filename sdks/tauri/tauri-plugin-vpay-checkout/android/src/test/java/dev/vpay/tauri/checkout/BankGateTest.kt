package dev.vpay.tauri.checkout

import java.io.File
import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The Rust core's own table of cases (`core/tests/bank_gate.json`, run there by
 * `bank::tests`), run against the Kotlin copy of the rules. A rule that changes
 * in Rust fails here until the Kotlin follows.
 */
class BankGateTest {
  private val table =
    File(File(System.getProperty("vpay.screens.dir")!!).parentFile, "bank_gate.json").readText()

  @Test fun every_case_of_the_core_table_gets_the_same_verdict() {
    val cases = JSONArray(table)
    assertTrue("the table is read", cases.length() >= 12)
    for (i in 0 until cases.length()) {
      val case = cases.getJSONObject(i)
      val name = case.getString("name")
      val gate =
        BankGate.of(case.getString("challenge"), case.getString("return"), case.optBoolean("allowInsecure", false))
      assertNotNull("$name: a gate", gate)
      val steps = case.getJSONArray("steps")
      for (j in 0 until steps.length()) {
        val step = steps.getJSONObject(j)
        val frame = if (step.getString("frame") == "main") BankFrame.Main else BankFrame.Sub
        val expect = step.getString("expect").replaceFirstChar { it.uppercase() }
        assertEquals(
          "$name: ${step.getString("url")}",
          BankVerdict.valueOf(expect),
          gate!!.decide(step.getString("url"), frame, step.getBoolean("redirect")),
        )
      }
    }
  }

  @Test fun a_challenge_that_cannot_be_trusted_makes_no_gate() {
    val back = "https://pay.example/return"
    assertNotNull(BankGate.of("https://bank.example/3ds", back, false))
    assertNull(BankGate.of("http://bank.example/3ds", back, false))
    assertNotNull(BankGate.of("http://bank.example/3ds", back, true))
    assertNull(BankGate.of("javascript:alert(1)", back, true))
    assertNull(BankGate.of("https://u:p@bank.example/3ds", back, false))
    assertNull(BankGate.of("not a url", back, false))
    assertNull(BankGate.of("https://bank.example/3ds", "intent://x", false))
  }
}
