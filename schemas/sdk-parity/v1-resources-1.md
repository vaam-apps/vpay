# `/v1` resource operations (1/21)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| `payment_intents.create` — path, body, response object | ✅ `create_payment_intent_sends_the_documented_body_and_decodes_the_object`, `create_omits_absent_optional_fields_rather_than_sending_them_empty` | ✅ `payment_intents.create: exact path, method, Idempotency-Key, and body` |
| `payment_intents.retrieve` | ✅ `retrieve_payment_intent_is_a_get_with_no_body_and_decodes_next_action` | ✅ `payment_intents.retrieve: exact GET path` |
| `payment_intents.confirm`, push rail and redirect rail | ✅ `confirm_sends_the_push_rail_instrument`, `confirm_sends_the_redirect_rail_return_url` | ✅ `payment_intents.confirm on a push rail: exact path and body`, `payment_intents.confirm on a redirect rail: includes return_url` |
| `payment_intents.confirm` on `notchpay`, the second push rail (RFC-0012, 2026-10-20) | ✅ `confirm_sends_the_notchpay_instrument_under_its_own_code` | ✅ `payment_intents.confirm on notchpay: the push-rail body under its own code` |
| `payment_intents.create` with a payment-method type (`mtn_wallet`, `orange_wallet`) beside a rail code (ADR-0029 D6, 2026-10-23) | ✅ `create_sends_payment_method_types_beside_rail_codes_as_written` | ✅ `payment_intents.create sends a payment-method type beside a rail code` |
