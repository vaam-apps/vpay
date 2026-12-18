# `/v1` resource operations (17/21)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| `invoices.retrieve` — `GET /v1/invoices/{id}`, **with its lines expanded** | ✅ `retrieve_invoice_is_a_get_that_carries_its_lines` | ✅ `invoices.retrieve: a GET whose response carries the lines` |
| `invoices.update`, and the three states of a patch field: leave alone, set, **clear** | ✅ `an_invoice_update_tells_leave_alone_set_and_clear_apart_on_the_wire` | ✅ `invoices.update tells leave-alone, set and clear apart on the wire`, `an invoice patch that mentions nothing clears nothing` |
| `invoices.list`, with both cursors and both filters (`customer`, `status`) | ✅ `list_invoices_encodes_its_filters_and_cursors_into_the_query_string` | ✅ `invoices.list: exact query string, both cursors and both filters` |
| `invoices.del` — draft only, a `DELETE` with an `Idempotency-Key` and **no** body | ✅ `del_invoice_is_a_delete_that_still_carries_an_idempotency_key` | ✅ `invoices.del: a DELETE with an Idempotency-Key and no body` |
| `invoices.finalize` — the money transition: number assigned, lines frozen, amounts final | ✅ `the_three_parameterless_transitions_post_an_empty_body_to_their_own_paths` | ✅ `the three parameterless transitions post an empty body to their own paths` |
