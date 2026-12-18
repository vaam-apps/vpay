# `/v1` resource operations (13/21)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| The address's **GPS half** — `address[latitude_microdeg]` / `address[longitude_microdeg]`, whole microdegrees, both or neither, and `null` on an erased customer where the formal components are `[redacted]`. A deliberate divergence from Stripe, whose address has no coordinate (the maintainer, 2026-09-11: "address in our system means both formal as well as GPS"). Both SDKs type the value as an integer (`Option<i64>` / `number`) so a decimal degree is unspellable, and both assert **no decimal point reaches the wire** | ✅ `create_customer_sends_the_documented_body_and_decodes_the_object`, `an_erased_customer_decodes_with_deleted_true_and_no_identifier` | ✅ `customers.create: exact path, method, Idempotency-Key, and body`, `an erased customer decodes with deleted true and no identifier` |
| An **erased** customer decodes: `deleted: true`, every identifier `[redacted]`, `metadata` untouched ([vpay #68](https://github.com/vaam-apps/vpay/issues/68), 2026-09-10) | ✅ `an_erased_customer_decodes_with_deleted_true_and_no_identifier` | ✅ `an erased customer decodes with deleted true and no identifier` |
| `customers.list`, with cursors | ✅ `list_customers_encodes_its_pagination_into_the_query_string` | ✅ `customers.list: exact query string` |
