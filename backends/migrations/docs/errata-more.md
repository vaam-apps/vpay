# Errata, continued

- **`0042_invoices-amount-refunded.sql`** says no rail can refund (`NotImplemented` on MTN, `Unsupported` on Orange), that `vpay_db::Refunds` has no create, and that `payment_intents.amount_refunded` and `amount_refund_pending` are not maintained by settlement. All false since 2026-09-15: MTN's refund is written, Orange's is a `NotImplemented` token, `Refunds::create` inserts the row, and `vpay_db::settlement::apply_refund_succeeded` and `apply_refund_failed` maintain both counters. `0047` restates it in the deployed `COMMENT`.

**A mounted route is not "everything is built."** A refund can be created, but **no rail has ever returned money** (no real MTN
Disbursements credential exists in this project, the only key is the demo stack's stub pointed at WireMock, and
`orange_money::refund` is a declared token), and **nothing settles a `pending` refund**, because the port has no refund
status read. The current record is [status](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/status.md) and [adapter-mtn-momo](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/adapter-mtn-momo.md).

Back to the [errata](errata.md).
