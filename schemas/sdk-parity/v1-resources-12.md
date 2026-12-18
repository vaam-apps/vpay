# `/v1` resource operations (12/21)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| `customers.update`, and the three states of a patch field: leave alone, set, **clear** | ✅ `an_update_tells_leave_alone_set_and_clear_apart_on_the_wire` | ✅ `customers.update tells leave-alone, set and clear apart on the wire` |
| The customer **address**, sent as `address[line1]=…` on create and update and decoded off the object as one nested value ([vpay #67](https://github.com/vaam-apps/vpay/issues/67), 2026-09-10 — the row was a gap in `docs/flows/customers.md` from 2026-09-06) | ✅ `create_customer_sends_the_documented_body_and_decodes_the_object`, `an_update_tells_leave_alone_set_and_clear_apart_on_the_wire` | ✅ `customers.create: exact path, method, Idempotency-Key, and body`, `an address is replaced whole on the wire, never merged component-wise` |
| An address is **replaced whole** by an update and cleared by `address=`, never merged component-wise — the third state that is not `name`'s | ✅ `an_update_tells_leave_alone_set_and_clear_apart_on_the_wire` | ✅ `customers.update tells leave-alone, set and clear apart on the wire`, `an address is replaced whole on the wire, never merged component-wise` |
