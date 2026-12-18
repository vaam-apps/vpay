# What each test file covers, continued

- `src/errors.compat.test.ts`: the status to error-class mapping, `err.param`, `err.requestId`, the 409 and its retry advisory, the 405/413 collapse, and parameters that move money elsewhere (`capture_method: "manual"`, `transfer_data`, `application_fee_amount` on confirm) refused rather than ignored.
- `src/idempotency.compat.test.ts`: stripe-node's generated key, replay, and a reused key with a changed body.
- `src/headers.compat.test.ts`: the `request-id`/`x-request-id` mirror, no `apiVersion`, `Stripe-Version` and `Stripe-Account` accepted and ignored.
- `src/invoices.compat.test.ts`: `stripe.invoices` end to end (draft create, retrieve, update with key-wise `metadata` merge, list, `del`, `finalizeInvoice`, `pay` out of band and hosted, `voidInvoice`, `markUncollectible`). `stripe.invoiceItems` is refused unsent, because it addresses `/v1/invoiceitems` and vpay mounts `/v1/invoice_items`; lines go through `rawRequest`. Six of six passed against a natively run `vpay-server`, not yet in the compose job.

Back to [the first half](layout.md).
