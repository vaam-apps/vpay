# Transport, headers and URLs (1/3)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| `User-Agent` names this SDK and its own version | ✅ `the_user_agent_names_this_sdk_and_its_version` | ✅ `matches package.json, so the User-Agent never lies about the version` |
| Documented endpoint defaults derived from one `base_url` | ✅ `derives_the_documented_defaults` | ✅ `strips a trailing slash from baseUrl and from audience` |
| One trailing slash on the base URL is normalised | ✅ `strips_a_trailing_slash_from_base_url_and_audience` | ✅ `strips a trailing slash from baseUrl and from audience` |
| A **repeated** trailing slash is normalised | ⛔ 2026-09-03 — `trim_end_matches` does strip a run, but no test covers it, so the two SDKs' answers to `https://api.vpay.example//` are unproven and known to differ. Owner: SDK maintainers | ⛔ 2026-09-03 — `stripTrailingSlash` removes exactly one, so `https://api.vpay.example//` yields `//v1`. `@vaam-apps/vpay-stripe-js` already fixed this class of bug for the browser surface. Owner: SDK maintainers |
| A merchant-supplied id is percent-encoded and cannot escape `/v1` | ✅ `an_id_with_url_metacharacters_is_percent_encoded_into_the_path`, `confirm_and_cancel_encode_the_id_too` | ✅ `percent-encodes a path id so it can never escape the /v1 namespace`, `percent-encodes a hostile id on confirm too` |
