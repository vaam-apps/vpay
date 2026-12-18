# Signing — the signed transport (3/4)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| An answer sealed under a key that was not pinned is refused as unverified | ✅ `an_answer_sealed_by_a_key_that_was_not_pinned_is_refused_as_unverified`, `a_client_that_pinned_only_the_current_key_refuses_an_answer_under_next` | ✅ `is VpayUnverifiedResponseError when the answer is sealed under another key` |
| A key held outside the process seals the same calls, and a signature that does not verify under the registered public key is refused before anything is sent | ✅ `a_key_held_outside_the_process_seals_the_same_calls`, `an_external_signer_whose_signature_does_not_verify_is_refused_before_sending` | ✅ `signs through a callback for a key it cannot read, and checks the signature first` |
| A key the SDK cannot use is refused at construction, and is never quoted in the error | ✅ `build_fails_without_credentials`, `a_rejected_seed_does_not_echo_the_seed_into_the_error` | ✅ `refuses a missing, doubled or malformed key at construction, without quoting it`, `refuses an RSA key, which the signed transport has no path for` |
| The server keys a client trusts are required, and each must be a point | ✅ `build_fails_without_pinned_server_keys`, `build_refuses_a_pinned_key_that_is_not_a_point` | ✅ `refuses to run without a server key to trust` |
