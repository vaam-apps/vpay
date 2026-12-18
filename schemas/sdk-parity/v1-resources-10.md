# `/v1` resource operations (10/21)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| `checkout.sessions.retrieve`, and the `client_secret` it carries | ✅ `retrieve_checkout_session_is_a_get_with_no_body_and_surfaces_client_secret` | ✅ `checkout.sessions.retrieve: exact GET path, and the client_secret it carries` |
| `checkout.sessions.list`, with the `payment_intent` and `customer` filters (`customer` since 2026-09-23, RFC-0004 § 5), and no secret on an item | ✅ `list_checkout_sessions_encodes_its_pagination_and_intent_filter`, `list_checkout_sessions_sends_the_customer_filter` | ✅ `checkout.sessions.list: exact query string including the payment_intent filter`, `checkout.sessions.list: the customer filter is sent after payment_intent` |
| `checkout.sessions.expire` — empty-bodied POST, still idempotency-keyed | ✅ `expire_checkout_session_posts_an_empty_body_and_still_carries_an_idempotency_key` | ✅ `checkout.sessions.expire: exact path, method and empty body` |
| A hostile checkout-session id is percent-encoded and cannot escape `/v1` | ✅ `a_checkout_session_id_with_url_metacharacters_is_percent_encoded_into_the_path` | ✅ `checkout.sessions percent-encodes a hostile id so it cannot escape /v1` |
| The session `404` and the expire `409` map to this SDK's own API error | ✅ `a_404_for_an_unknown_checkout_session_maps_to_an_api_error`, `a_409_on_expiring_a_session_with_a_live_charge_maps_to_an_api_error` | ✅ `checkout.sessions maps the 404 envelope for an unknown session`, `checkout.sessions maps a 409 on expiring a session with a live charge` |
