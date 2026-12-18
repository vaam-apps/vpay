# `/v1` resource operations (5/21)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| `refunds.cancel` — empty-bodied POST, still idempotency-keyed, `pending` only | ✅ `cancel_refund_is_an_empty_bodied_post_that_is_still_idempotency_keyed`, `a_hostile_refund_id_is_percent_encoded_on_update_and_cancel_too`, `live_refund_lifecycle` | ✅ `refunds.cancel: empty-bodied POST that still carries an Idempotency-Key`, `refunds percent-encodes a hostile id on update and cancel too`, `creates a refund with a registered payee, reads, patches, lists it, and cannot cancel it` |
| The `charge.refunded` and `charge.refund.updated` event types are in this SDK's vocabulary, and their payload decodes as a refund | ✅ `the_two_refund_event_types_are_known_and_their_payload_decodes_as_a_refund`, `an_unknown_event_type_is_none_rather_than_a_failure_and_the_wrong_accessor_errs` | ✅ `are narrowed by isRefundEvent and not by the other two guards`, `carry no payee in the delivered body` |
| The payee's number is on no refund object and no event body | ✅ `a_create_refund_params_debug_output_never_contains_the_payees_number`, `the_two_refund_event_types_are_known_and_their_payload_decodes_as_a_refund`, `live_refund_lifecycle` | ✅ `carry no payee in the delivered body`, `creates a refund with a registered payee, reads, patches, lists it, and cannot cancel it` |
