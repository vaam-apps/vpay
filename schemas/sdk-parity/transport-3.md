# Transport, headers and URLs (3/3)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| A rate-limited request (`429`) exposes the `Retry-After` header and maps to a typed rate limit error | ⛔ 2026-10-30 — `ApiError::AccountHolderLookupRateLimited` returns HTTP 429 with `Retry-After`, but `sdks/rust` decodes it as generic `Error::Api` and drops response headers. Owner: SDK maintainers | ⛔ 2026-10-30 — `sdks/nodejs` maps HTTP 429 to generic `VpayApiError` without extracting `Retry-After`. Owner: SDK maintainers |
