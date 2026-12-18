# Signing — the signed transport (4/4)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| A redirect is never followed, so a sealed request is never re-sent to another origin | ✅ `a_redirect_to_another_origin_is_refused_and_that_origin_receives_nothing` | ✅ `does not follow a redirect: the second origin receives nothing and the call is an unsigned answer` |
| A response body over the bound (8 MiB) is a typed error, whether it declares its length or not | ✅ `an_oversized_answer_is_a_typed_error_declared_or_chunked` | ✅ `refuses a body over the bound, declared or chunked, without reading it` |
| Automatic retry of a failed call (5xx, timeout, backoff) | ⛔ 2026-10-26 — no retry policy exists; a 5xx or a timeout is returned to the caller, and a refusal (`401`) is never retried (row above). Deliberate today, and recorded so the two SDKs stay equal rather than one growing a policy quietly. Owner: SDK maintainers | ⛔ 2026-10-26 — same: `HttpClient.request` makes one attempt. Owner: SDK maintainers |
