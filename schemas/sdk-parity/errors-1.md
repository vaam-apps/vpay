# Error mapping (1/2)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| A Stripe-shaped envelope maps to a typed API error carrying all four fields | ✅ `a_400_error_envelope_maps_to_an_api_error_carrying_all_four_fields`, `an_envelope_without_the_optional_fields_still_maps_to_an_api_error` | ✅ `maps a 400 with the Stripe envelope to VpayApiError with all fields` |
| A sealed answer that is not the error envelope maps to an unexpected-response error with a bounded prefix | ✅ `an_oversized_error_body_is_truncated_to_a_bounded_prefix`, `a_success_body_that_is_not_the_expected_object_is_an_unexpected_response` | ✅ `maps a sealed answer that is not the error envelope to VpayUnexpectedResponseError with a bounded prefix`, `carries the status and the bounded prefix, and names both in its message` |
| The bound is on bytes, and a character straddling the cut is dropped, not mangled | ✅ `an_oversized_multibyte_error_body_is_cut_on_a_character_boundary`, `bounded_prefix_cuts_on_a_character_boundary_and_keeps_real_replacements` | ✅ `bounds a multi-byte body at 500 bytes, not 500 code units`, `drops a character straddling the cut rather than emitting U+FFFD`, `leaves a body of exactly 500 bytes untouched` |
| A transport failure is its own error, distinct from an HTTP one | ✅ `a_refused_connection_is_a_transport_error` | ✅ `maps a connection failure to VpayTransportError` |
