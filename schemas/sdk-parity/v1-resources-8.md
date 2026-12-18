# `/v1` resource operations (8/21)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| `balance.retrieve` — declared in the wire contract and mounted nowhere, so refused before it is signed | ✅ `retrieve_balance_is_refused_before_anything_is_signed_because_no_route_serves_it` | ✅ `balance.retrieve: refused before anything is signed, because no route serves it` |
| `account_holders.retrieve` — path, query string, response object (issue #47) | ✅ `retrieve_account_holder_sends_the_documented_query_and_decodes_the_name` | ✅ `accountHolders.retrieve: sends the documented query and decodes the name` |
| An account holder the rail has no record of decodes as a **present null** `name`, not as an absence and not as an error | ✅ `a_holder_the_rail_does_not_know_decodes_as_a_present_null_name` | ✅ `accountHolders.retrieve: a holder the rail does not know decodes as a present null name` |
| A rail that could not be _asked_ raises this SDK's API error rather than answering a null `name` — the distinction the resource exists for | ✅ `a_rail_that_could_not_be_asked_is_an_error_and_not_a_null_name` | ✅ `accountHolders.retrieve: a rail that could not be asked throws rather than answering a null name` |
| A `payment_method_type` whose rail has no account-holder API is surfaced as the server's `400` naming the parameter, and is **not** pre-empted locally | ✅ `a_rail_with_no_account_holder_api_surfaces_the_servers_named_parameter` | ✅ `accountHolders.retrieve: a rail with no such API surfaces the server's named parameter` |
