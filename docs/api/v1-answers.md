# `/v1`: what a request gets

| Request                            | Answer                                                           |
| ---------------------------------- | ---------------------------------------------------------------- |
| Signed, known key, first sight     | The handler's answer, sealed                                     |
| Signed, a path no operation serves | A sealed `404 unknown_route`                                     |
| Anything else, for any reason      | The coarse unsigned `401`, byte for byte the same                |
| A foreign tenant's resource id     | The same sealed `404 resource_missing` as one that never existed |
| A replay inside its window         | The coarse `401`; the handler did not run again                  |

The coarse `401` (`{"code":"UNAUTHORIZED"}`, or CBOR) is not the error envelope, on purpose: naming a cause would make an oracle.

Scopes are the registered key's: `payments:write` for non-read methods, `payments:read` or `payments:write` for
`GET`/`HEAD`, else a sealed `403 forbidden`.

## Errors

Every non-2xx is `{ "error": { "type", "code", "message", "param"? } }`. Status, `type` and `code` derive from the error's
classification (`vpay_core::error::Classify`), never per handler. `message` never holds hosts, tables or credentials. The table is in [errors](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/errors.md); the decision is [ADR-0011](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0011-error-modelling.md).

Back to [`/v1`](v1.md).
