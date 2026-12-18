# `/v1` resource operations (2/21)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| `payment_intents.confirm` by payment-method type, and its `payment_method_options[<type>][rail]` pin (2026-10-23) | ⛔ 2026-10-23 — `ConfirmPaymentIntentParams` names rail codes only, so neither the type nor the pin can be sent. The server routes such a confirm; a merchant reaches it through the hosted checkout or raw HTTP. Owner: slice 2 of `docs/plans/2026-10-23-method-type-routing.md`. | ⛔ 2026-10-23 — the same gap: `ConfirmPaymentIntentParams` is a union over the three rail codes. And `orange_wallet`'s fields depend on the rail the server ranks first (`return_url` for `orange_money`, `msisdn` for `notchpay`), which neither SDK can learn before confirming. |
| `payment_intents.cancel` | ✅ `cancel_posts_an_empty_body_and_still_carries_an_idempotency_key` | ✅ `payment_intents.cancel: exact path and method` |
| `payment_intents.list`, with `limit`, both cursors and the `customer` filter (RFC-0004 § 5, 2026-09-23) | ✅ `list_payment_intents_encodes_its_pagination_into_the_query_string`, `a_list_call_with_no_parameters_sends_no_query_string_at_all`, `list_payment_intents_sends_the_customer_filter` | ✅ `payment_intents.list: exact query string`, `payment_intents.list: the customer filter is sent after the cursors` |
| `refunds.create`, and a full refund omitting `amount` | ✅ `create_refund_sends_the_documented_body_and_decodes_the_object`, `a_full_refund_omits_the_amount_entirely` | ✅ `refunds.create: exact path and body, amount omitted for a full refund` |
