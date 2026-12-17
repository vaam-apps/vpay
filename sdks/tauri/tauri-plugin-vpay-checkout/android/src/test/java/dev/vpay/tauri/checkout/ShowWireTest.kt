package dev.vpay.tauri.checkout

import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * The `show` types stay hand-written on Android: they are Jackson `@InvokeArg`
 * classes and Intent extras, which the generated, immutable, kotlinx types are
 * not. What they put on the wire is fixed by the Rust ones
 * (`CheckoutWindowOutcome`, in `core/src/wire.rs`), whose strings are pinned
 * here.
 */
class ShowWireTest {
  @Test
  fun the_window_outcomes_are_the_strings_the_rust_enum_serialises_to() {
    assertEquals("dismissed", CheckoutWindowOutcome.DISMISSED)
    assertEquals("stopUrlReached", CheckoutWindowOutcome.STOP_URL_REACHED)
  }
}
