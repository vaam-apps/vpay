# `/v1` resource operations (20/21)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| `invoice_items.retrieve` — readable whatever the parent invoice's status | ✅ `retrieve_invoice_item_is_a_get_with_no_body` | ✅ `invoiceItems.retrieve: exact GET path, no body, no Idempotency-Key` |
| `invoice_items.update` — draft parent only, `amount` recomputed and never sent | ✅ `update_invoice_item_sends_only_what_it_was_given_and_never_an_amount` | ✅ `invoiceItems.update sends only what it was given, and never an amount` |
| `invoice_items.del` — draft parent only, decoding the **`line_item`** deleted shape | ✅ `del_invoice_item_is_a_delete_that_decodes_the_line_item_shape` | ✅ `invoiceItems.del: a DELETE that decodes the line_item shape` |
| A line's `unit_amount` is held to the same `0..=2^53-1` bound as every other amount, refused before any request | ✅ `an_invoice_lines_unit_amount_is_refused_before_any_request` | ✅ `an invoice line's unit_amount is refused before any request` |
| The four `invoice.*` event types in the event union, and their payloads decoding as an invoice with **empty** lines | ✅ `the_four_invoice_event_types_are_known_and_their_payloads_decode` | ✅ `the four invoice event types are known and their payloads narrow` |
