# MTN test numbers: notes

`237670000400` reaches `failed` by a different path: MTN refuses it on the submit, so vpay commits the failure through
`vpay_api::v1::payment_intents::persist_decline`, which writes one `payment_intent.payment_failed` in the same transaction.
The order becomes `failed`, `last_payment_error.code` is `invalid_payer`, and "Try again" is offered by the same rule as
the others (`FailureCode::payer_actionable`). The Cypress spec `shop-embedded.cy.ts` watches it in a real browser, and
`a_payer_the_rail_does_not_know_is_a_decline_the_merchant_can_read` pins the event.

MTN reaches all eleven of the core's failure codes (`vpay_adapter_mtn_momo::PRODUCED_FAILURE_CODES`). These five are the
ones worth a demo; the full table is [failures](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/failures.md).

Back to [MTN](mtn.md).
