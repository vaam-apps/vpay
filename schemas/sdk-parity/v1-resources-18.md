# `/v1` resource operations (18/21)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| `invoices.void` — cancels an issued document, **keeping its number** | ✅ `the_three_parameterless_transitions_post_an_empty_body_to_their_own_paths`, `a_refused_transition_is_a_conflict_this_sdk_hands_back_whole` | ✅ `the three parameterless transitions post an empty body to their own paths`, `a refused transition is a VpayApiError carrying the server's 409 whole` |
| `invoices.mark_uncollectible` — written off: still owed, never expected, and **no event** | ✅ `the_three_parameterless_transitions_post_an_empty_body_to_their_own_paths` | ✅ `the three parameterless transitions post an empty body to their own paths` |
| `invoices.pay` — mints an intent and a hosted checkout for `amount_remaining`; charges nobody | ✅ `pay_sends_both_urls_and_decodes_the_intent_and_hosted_url` | ✅ `invoices.pay sends both urls and decodes the intent and hosted url` |
