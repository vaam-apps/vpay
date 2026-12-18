# `/v1` resource operations (14/21)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| `customers.del` — the API's only `DELETE`, with an `Idempotency-Key` and **no** body. Since 2026-09-10 it always succeeds or is a `404`: a customer with payment history is anonymised rather than refused, and both SDKs' doc comments say so ([vpay #68](https://github.com/vaam-apps/vpay/issues/68), [#96](https://github.com/vaam-apps/vpay/issues/96)) | ✅ `del_customer_is_a_delete_that_still_carries_an_idempotency_key` | ✅ `customers.del: a DELETE with an Idempotency-Key and no body`, `customers.del generates an Idempotency-Key when the caller supplies none` |
| A `payment_intent`'s `customer` decodes, and a server that omits the key still decodes | ✅ `a_payment_intents_customer_decodes_and_survives_a_server_that_omits_it` | ✅ `a payment intent's customer decodes, and survives a server that omits it` |
| A `payment_intent`'s `payment_method_details` (2026-10-24) decodes typed and untyped, and a server that omits the key still decodes | ✅ `a_payment_intents_payment_method_details_decodes_and_survives_a_server_that_omits_it` | ✅ `payment_intents.retrieve decodes payment_method_details in both shapes, and its absence` |
| `customer` is sent on `payment_intents.create` when given and omitted when not | ✅ `create_payment_intent_sends_the_documented_body_and_decodes_the_object`, `create_omits_absent_optional_fields_rather_than_sending_them_empty` | ✅ `paymentIntents.create sends a customer when given one, and omits it otherwise` |
