# Request validation (2/2)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| A path `id` that is empty or only dots is refused before anything is signed or sent on every one of the twenty-one methods that take one | ✅ `an_empty_or_all_dots_id_is_refused_before_any_request` | ✅ `an empty or all-dots id is refused on every method that takes one, before any request` |
| That refusal names `id` and is one fixed message whatever the input, so it never quotes the id | ✅ `the_dot_id_refusal_is_one_fixed_message_naming_id` | ✅ `the dot-id refusal is one fixed message naming id` |
| An id with dots that is not only dots is still sent, as exactly one segment, and a `%` in it is escaped rather than read as `%2E` | ✅ `an_id_with_dots_that_is_not_only_dots_is_still_sent_as_one_segment` | ✅ `an id with dots that is not only dots is still sent, as one segment` |
| The URL parser each SDK sends through resolves a dot-segment id, escaped or not — the premise the refusal rests on | ✅ `the_url_parser_resolves_a_dot_segment_id_before_the_request_leaves` | ✅ `the URL parser resolves a dot-segment id before the request leaves` |
