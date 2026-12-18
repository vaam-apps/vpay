# Error mapping (2/2)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| An answer that is not a sealed message — a proxy's page, or the bare `401` — is its own error, never an API error | ✅ `a_proxy_html_502_is_an_unsigned_response_and_its_body_is_never_read`, `a_bare_401_from_the_envelope_layer_is_unsigned_not_an_api_error` | ✅ `is VpayUnsignedResponseError for a proxy's HTML error page, whatever its status`, `refuses an answer that is not a COSE message, whatever its status, as unsigned` |
| The `request-id` header is surfaced on responses and on errors | ⛔ 2026-09-03 — vpay mirrors one request id under `request-id` and `x-request-id` on every response (`vpay_api::STRIPE_REQUEST_ID_HEADER`), and stripe-node reads it. This SDK reads no response header at all, so a merchant cannot quote the id in a support ticket. Owner: SDK maintainers | ⛔ 2026-09-03 — same: `HttpClient.#mapResponse` is handed the status and the body text and never sees the headers. Owner: SDK maintainers |
| `stripe-should-retry` is read and acted on | ⛔ 2026-09-03 — vpay derives the header from `Classify::retry` and sends it on every rendered error. Neither the value nor the header is read here. Owner: SDK maintainers | ⛔ 2026-09-03 — same. Owner: SDK maintainers |
