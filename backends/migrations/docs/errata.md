# Errata: statements in applied migrations that are now false

A migration's header is frozen prose. When the world moves under one, the correction is a dated line here naming the file and
the current record, because a reader of the `.sql` has this README one directory up and nothing else.

A stale `COMMENT ON` is different: it is in every database that applied the migration, and an operator sees it in `\d+`.
Correct one with a new migration, as `0047_refunds-comments-mtn-refund-is-written.sql` corrects `0017`'s
`COMMENT ON TABLE refunds` and `0042`'s `COMMENT ON COLUMN invoices.amount_refunded`, following `0020`'s precedent.

- **`0017_create-refunds.sql`** says "no refunds repository in `vpay-db`, no `/v1/refunds` route, and no adapter `refund` implementation". False since 2026-09-15, wholly false since 2026-09-16. `vpay_db::Refunds` has a `create` (RFC-0003 section 3); `GET /v1/refunds/{id}` is routed (issue #45); `mtn_momo::refund` calls MTN's Disbursements `transfer` (section 5); `POST /v1/refunds` is routed (section 2). `0048` restates the deployed `COMMENT`.
- **`0031_refunds-fee.sql`** says "`mtn_momo::refund` is the one remaining `NotImplemented` token". False since 2026-09-15: that token is retired, but `orange_money::refund` became one the same day, so `cargo xtask verify-status` prints one unimplemented item. The `fee` column is still never written, which is the real point.

Continued: [`0042` and the state of refunds](errata-more.md). Back to the [migrations](../README.md).
