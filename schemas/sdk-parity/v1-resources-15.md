# `/v1` resource operations (15/21)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| The `customer.deleted` event type, and its payload decoding as a customer | ✅ `the_customer_deleted_event_type_is_known_and_its_payload_decodes` | ✅ `customer.deleted is a known event type and its payload is a customer` |
| The `customer.created` and `customer.updated` event types, and their payloads decoding as a customer (closed 2026-09-10, [vpay #66](https://github.com/vaam-apps/vpay/issues/66) — the row was ⛔/⛔ from 2026-09-06 because the server emitted neither) | ✅ `the_customer_created_and_updated_event_types_are_known_and_their_payloads_decode` | ✅ `customer.created and customer.updated are known event types and their payloads are customers` |
