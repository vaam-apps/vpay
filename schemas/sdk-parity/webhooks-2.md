# Webhook verification (2/2)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| `t` must be a bare run of decimal digits | ✅ `a_t_that_is_not_a_run_of_decimal_digits_is_malformed`, `a_t_too_wide_for_an_i64_is_a_tolerance_failure_not_a_malformed_header` | ✅ `rejects a fractional t as malformed, even when signed over that literal`, `rejects an empty t as malformed rather than as a 1970 timestamp`, `rejects a hexadecimal t as malformed`, `rejects other Number()-friendly t forms as malformed` |
| An unknown header element is ignored and an empty `v1=` never matches | ✅ `an_unparseable_part_and_an_unknown_key_are_both_ignored`, `an_empty_v1_is_never_treated_as_a_match` | ✅ `rejects a malformed header with no t=`, `rejects a malformed header with no v1=`, `rejects a completely garbled header`, `tolerates surrounding whitespace in t, which is header formatting and not part of the signed bytes` |
| A verified-but-undecodable body is a **distinct** failure from a bad signature | ✅ `a_verified_but_undecodable_body_is_a_distinct_error_from_a_bad_signature` | ⛔ 2026-09-03 — both cases throw `WebhookSignatureError`, so a caller cannot tell "somebody forged this" from "we changed the event shape", and no test covers the second. Rust has `WebhookError::InvalidBody`. Owner: SDK maintainers |
| Raw bytes verify identically to the string form | ✅ `a_validly_signed_payload_is_accepted` | ✅ `verifies a Buffer body identically to its string form` |
