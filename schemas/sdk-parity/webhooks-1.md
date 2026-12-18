# Webhook verification (1/2)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| A validly signed payload is accepted and the event decoded | ✅ `a_validly_signed_payload_is_accepted` | ✅ `accepts a validly signed payload and returns the parsed event` |
| The wrong secret, and a body altered by one byte, are both rejected | ✅ `a_signature_from_the_wrong_secret_is_rejected`, `a_body_altered_by_one_byte_is_rejected` | ✅ `rejects a signature computed with the wrong secret`, `rejects when the body changes by even one byte` |
| More than one `v1=` is accepted during a secret rotation | ✅ `a_second_v1_value_matching_is_accepted_during_a_secret_rotation` | ✅ `accepts a payload when the second of two v1 signatures matches (secret rotation)` |
| Tolerance window, including the exact boundary | ✅ `a_timestamp_outside_tolerance_is_rejected`, `a_timestamp_exactly_on_the_tolerance_boundary_is_accepted` | ✅ `rejects a timestamp outside the tolerance window`, `accepts a timestamp exactly at the tolerance boundary`, `respects a custom toleranceSeconds` |
| The HMAC covers the **literal** `t` text, not a re-rendered number | ✅ `the_hmac_covers_the_literal_t_text_not_a_re_rendered_number` | ✅ `signs over the literal t text, not its numeric re-rendering`, `rejects a signature computed over the numeric re-rendering of t` |
