# Diagnostics and redaction (1/2)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| The signing key never reaches diagnostic output | ✅ `credentials_debug_shows_the_client_id_and_the_public_key_but_no_key_material`, `client_and_builder_debug_carry_no_key_material` | ✅ `never includes the seed, a PEM or a KeyObject's material in util.inspect or JSON.stringify output` |
| A rejected key is not echoed into the error that rejects it | ✅ `a_rejected_seed_does_not_echo_the_seed_into_the_error` | ✅ `refuses a missing, doubled or malformed key at construction, without quoting it` |
| `client_secret` decodes on `create`/`retrieve` and is absent on a list item | ✅ `create_surfaces_client_secret_when_the_server_sends_it`, `retrieve_surfaces_client_secret_when_the_server_sends_it`, `a_list_items_client_secret_is_none`, `a_create_or_retrieve_response_carrying_client_secret_decodes_it` | ✅ `payment_intents.create surfaces client_secret typed, when the server sends it`, `payment_intents.retrieve surfaces client_secret typed, when the server sends it` |
| `client_secret` is redacted from the payment intent's own diagnostic output | ✅ `a_payment_intents_debug_output_never_contains_its_client_secret`, `client_secret_never_appears_in_debug_output_but_its_absence_or_length_does` | ⛔ 2026-09-03 — `PaymentIntent` is a plain interface, so `console.log(intent)` and `JSON.stringify(intent)` print a live payer credential verbatim. `@vaam-apps/vpay-stripe-js` redacts its own. Owner: SDK maintainers |
