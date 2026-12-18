# Signing — the signed transport (1/4)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| Every call is one COSE_Sign1 message that the server's own layer opens, and its sealed answer decodes | ✅ `a_signed_read_is_opened_by_the_real_layer_and_its_sealed_answer_decodes` | ✅ `seals a read: the server verifies it and sees the path and the canonical query` |
| What the handler receives is a plain form request: no signature, no `Authorization` | ✅ `the_upstream_receives_the_plain_form_request_and_no_authorization_header` | ✅ `sends the signature as the request body, with no Authorization header` |
| A write seals its form body and binds the `Idempotency-Key` it is sent with | ✅ `the_upstream_receives_the_plain_form_request_and_no_authorization_header` | ✅ `seals a write: the form body arrives as sent and the Idempotency-Key is bound` |
| Every call is its own message (a fresh `cti`), so repeating a call is never a replay | ✅ `every_call_spends_a_fresh_cti_so_repeating_a_call_is_never_a_replay` | ✅ `makes every call its own message: the same call twice is two accepted requests` |
| A path no operation serves is refused before anything is signed | ✅ `what_is_not_an_operation_is_refused_before_signing`, `retrieve_balance_is_refused_before_anything_is_signed_because_no_route_serves_it` | ✅ `refuses an operation no table row serves, before anything is signed`, `balance.retrieve: refused before anything is signed, because no route serves it` |
