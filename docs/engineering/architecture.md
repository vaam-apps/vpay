# Architecture rules

- **Rails live behind the port.** `if provider == "mtn_momo"` outside `backends/crates/vpay-adapter-*` is a defect. Branch on capability values (`flow`, `supports_refunds`), never on a provider code. ([ADR-0002](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0002-provider-port.md))
- **No environment branching.** No `if (sandbox)`, no `NODE_ENV` check, no profile-selected bean. A profile selects a config file, never a code path. Sandbox and production are two deployments of one image. ([ADR-0003](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0003-yaml-configuration.md))
- **Money is integer minor units.** XAF is zero-decimal: `5000` is 5,000 FCFA. Floating-point arithmetic is denied workspace-wide. One conversion function, `Money::to_provider_string`. ([money](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/money.md))
- **Never let a payer act on a transaction you cannot name.** Push rails: persist the reference before submitting. Redirect rails: persist the rail's token before redirecting. ([crash-safety](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/crash-safety.md))
- **One charge per intent, forever,** by a plain unique index. Retry means a new PaymentIntent.
- **Callbacks are hints.** `parse_callback` returns identifiers only, never a status. The authenticated status query is the only thing that moves money. A verified signature (`verify_callback`, RFC-0014) only decides whether the charge's poll is pulled forward.

Back to the [rules](../engineering-rules.md).
