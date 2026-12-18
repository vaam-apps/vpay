# Signing — the signed transport (2/4)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| The operation table the signature binds is `vpay-wire`'s, and a concrete path finds exactly one row | ✅ `the_derivation_is_frozen_at_the_values_vpay_wire_freezes`, `every_operation_matches_itself_with_one_parameter_per_placeholder`, `a_path_is_never_ambiguous_across_rows_of_one_method` | ✅ `refuses an operation no table row serves, before anything is signed` — and by construction: the wasm crate includes the Rust SDK's own contracts.rs by path, so there is no second table to drift |
| A request addressed to another audience is refused by the server, and the audience is settable apart from where requests go | ✅ `a_request_addressed_to_another_audience_is_refused`, `an_explicit_audience_does_not_move_where_requests_go` | ✅ `reaches the server by its public audience when told to, and by nothing else` |
| A key the server has not registered gets the bare unsigned `401`, and it is never retried | ✅ `a_key_the_server_has_not_registered_gets_the_bare_unsigned_401_and_is_never_retried` | ✅ `is VpayUnsignedResponseError when the server does not know the key`, `is never retried` |
| An answer sealed under the next pinned key verifies, so a rotation is not a flag day | ✅ `an_answer_sealed_by_the_next_pinned_key_verifies` | ✅ `accepts an answer sealed under the pinned next key, so a rotation is not a flag day` |
