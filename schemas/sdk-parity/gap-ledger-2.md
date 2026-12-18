# Gap ledger (2/6)

| Gap | Where | Found | Owner |
| --- | --- | --- | --- |
| Customers have never run against a live stack | both | 2026-09-06 | SDK maintainers |
| ~~A checkout session's `customer` is in neither SDK, in either direction, though the server sends and accepts it~~ **— closed 2026-09-11: `CreateCheckoutSessionParams` sends it in both SDKs now, and each has a body-asserting test plus a decode test with a non-null value** | both | 2026-09-07 | closed |
| ~~Invoices and invoice items are in neither SDK, while the whole `/v1` surface is mounted~~ **— closed 2026-09-08: thirteen methods in each, fifteen rows above** | both | 2026-09-07 | closed |
| ~~The four `invoice.*` event types are in neither event union, though the server emits all four~~ **— closed 2026-09-08** | both | 2026-09-07 | closed |
| ~~Invoices have never run against a live stack~~ **— closed 2026-09-08 by the exp33 review: `cargo xtask sdk-live` and CI's `e2e` job drive both SDKs against a real `vpay-server`, and the run found the `currency` claim wrong** | both | 2026-09-07 | closed |
| `install-flutter`/`analyze-flutter`/`test-flutter` are not in `cargo xtask ci` (D-M3) — every count is a human running `cargo xtask test-flutter` by hand | `sdks/flutter/vpay_checkout_flutter` | 2026-09-13 | SDK maintainers |
