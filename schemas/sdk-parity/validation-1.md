# Request validation (1/2)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| An amount outside `0..=2^53-1` is refused before anything is sent | ✅ `an_amount_outside_the_cross_sdk_safe_range_is_refused_before_any_request`, `the_largest_safe_amount_is_still_sent`, `refuses_a_negative_amount`, `refuses_an_amount_past_the_safe_integer_ceiling`, `accepts_zero_and_the_maximum_safe_integer` | ✅ `payment_intents.create refuses a negative amount before sending`, `payment_intents.create refuses 1e21, which Number.isInteger accepts`, `refunds.create refuses a negative amount before sending`, `throws VpayInvalidParamsError on an integer past MAX_SAFE_INTEGER`, `accepts zero and the largest safe integer` |
| The refusal names the offending field | ✅ `the_message_names_the_field_it_was_given` | ✅ `names the field it was given` |
| The refusal is one of **this SDK's own** error types, catchable with the rest (closed in `sdks/nodejs` 2026-10-21: every local refusal there was a bare `TypeError` until then) | ✅ `refuses_a_negative_amount`, `the_dot_id_refusal_is_one_fixed_message_naming_id` | ✅ `refuses with a VpayInvalidParamsError carrying the wire name, not a TypeError`, `every local refusal is a VpayInvalidParamsError naming its parameter, caught by instanceof VpayError, before any request` |
