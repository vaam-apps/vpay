# `/v1` resource operations (9/21)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| `account_holders.retrieve` exercised against a running vpay | ⛔ 2026-09-05 — every server in these cases is `wiremock`. The route is real and `backends/tests/integration/tests/account_holders.rs` drives it over a socket against the shipping adapter, but **not through this SDK**, so "the stub answers the way this SDK expects" is the whole of the evidence here. Recorded ⛔/⛔ because both SDKs are equally short of the server. Owner: SDK maintainers | ⛔ 2026-09-05 — same: every server in these cases is `src/testing/test-server.ts`. Owner: SDK maintainers |
| `checkout.sessions.create` — path, body, and every unset field omitted rather than sent empty | ✅ `create_checkout_session_sends_the_documented_body_and_decodes_the_object`, `create_checkout_session_omits_absent_optional_fields_rather_than_sending_them_empty` | ✅ `checkout.sessions.create: exact path, method, Idempotency-Key, and body`, `checkout.sessions.create omits every field the caller left unset`, `checkout.sessions.create generates an Idempotency-Key when the caller supplies none` |
| `checkout.sessions.create` puts byte-identical bodies on the wire from both SDKs | ✅ `create_checkout_session_body_matches_the_node_sdk_byte_for_byte` | ✅ `checkout.sessions.create sends an embedded session's return_url` |
