# The Tauri checkout plugin — `sdks/tauri/tauri-plugin-vpay-checkout` (8/19)

| Capability | `sdks/tauri/tauri-plugin-vpay-checkout` |
| --- | --- |
| The Rust wire — camelCase keys, the two fixed outcome strings, a channel rendered as its string, an error serialised as its message | ✅ `the_outcome_serialises_to_the_two_fixed_wire_strings`, `the_event_serialises_with_the_camel_case_wire_keys`, `the_show_payload_serialises_with_the_camel_case_wire_keys_and_a_channel_string`, `an_error_serialises_to_its_message_string`, `the_refusal_codes_are_the_fixed_tokens_the_brief_names` |
| The Rust `Debug` never renders the session URL, in either format, and no Rust error message mentions one (D6) | ✅ `the_debug_rendering_of_a_show_request_never_contains_the_url`, `the_pretty_debug_rendering_of_a_show_request_never_contains_the_url`, `no_error_message_mentions_a_url` |
| **Native sheet (Android and iOS):** the Rust core validates the number, confirms with the chosen push rail using only the publishable key and the client secret, and sends the canonical `2376XXXXXXXX` | ✅ `a_payment_that_settles_succeeds_and_confirms_with_the_canonical_number`, `an_invalid_number_never_reaches_the_api`, `accepts_the_three_shapes_a_payer_types`, `refuses_what_is_not_a_cameroon_mobile_number`. Owner: SDK maintainers |
