# `/v1` resource operations (11/21)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| Checkout Sessions exercised against a running vpay | ⛔ 2026-09-04 — every server in these cases is `wiremock`. `/v1/checkout/sessions` is built by lane 1 of the same step and `backends/tests/integration/tests/checkout_sessions.rs` is its proof; until that is green, "the stub answers the way this SDK expects" is the whole of the evidence. Recorded ⛔/⛔ because both SDKs are equally short of the server, which is a different statement from "done". Owner: SDK maintainers | ⛔ 2026-09-04 — same: every server in these cases is `src/testing/test-server.ts`. Owner: SDK maintainers |
| `customers.create` — path, body, and every unset field omitted rather than sent empty (S4a) | ✅ `create_customer_sends_the_documented_body_and_decodes_the_object`, `a_phone_number_alone_is_a_complete_customer_and_the_rest_is_omitted` | ✅ `customers.create: exact path, method, Idempotency-Key, and body`, `a phone number alone is a complete customer, and every other field is omitted` |
| A **phone-only** customer is legal, and neither SDK refuses one locally (the maintainer's decision of 2026-09-05) | ✅ `a_phone_number_alone_is_a_complete_customer_and_the_rest_is_omitted` | ✅ `a phone number alone is a complete customer, and every other field is omitted` |
| `customers.retrieve` — `GET /v1/customers/{id}`, no body, no `Idempotency-Key` | ✅ `retrieve_customer_is_a_get_with_no_body` | ✅ `customers.retrieve: exact GET path, no body, no Idempotency-Key` |
