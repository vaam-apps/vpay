# `/v1` resource operations (7/21)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| The `checkout.session.expired` event type is in this SDK's vocabulary, and its payload decodes as a session | ✅ `a_checkout_session_expired_event_is_a_known_type_and_decodes_as_a_session`, `an_unknown_event_type_is_none_rather_than_a_failure_and_the_wrong_accessor_errs` | ✅ `is a member of KnownEventType and narrows with isCheckoutSessionEvent`, `is not narrowed by the payment-intent or refund guards`, `leaves an unknown checkout.session.* type deliverable rather than a failure` |
| A delivered `checkout.session.expired` carries no `client_secret` and a null `url`, and a null `url` is still distinguishable from an embedded session | ✅ `a_checkout_session_expired_event_is_a_known_type_and_decodes_as_a_session` | ✅ `carries no client_secret and a null url, so a webhook body holds no payer credential` |
| `events.list`, with cursors and the `type` filter | ✅ `list_events_filters_by_type_and_keeps_data_object_as_raw_json` | ✅ `events.list: exact query string including type` |
| `events.retrieve` — `GET /v1/events/{id}` | ⛔ 2026-09-03 — the route is mounted and served (`vpay_api::v1::V1_ROUTES`, `events::retrieve`) and this SDK has no method for it. A merchant who missed a webhook is told to re-read the event, and cannot. Owner: SDK maintainers | ⛔ 2026-09-03 — same: `EventsResource` exposes `list` only. Owner: SDK maintainers |
