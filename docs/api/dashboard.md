# `/dash/v1`: the dashboard API

Called server-side from Next.js only. It is a COSE_Sign1 message under a paired P-256 console key
([ADR-0036](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0036-the-console-is-a-signed-message-under-a-paired-key.md)); `/svc/v1` is where vaam pairs one. There
is no sign-in, TOTP, token exchange or `require_dashboard_token`.

It stays apart from `/v1` on purpose: a merchant's key authenticates a backend with standing payment authority, a console
key a human with read-only scope. Mixing them would let a browser-held credential reach payment endpoints.
See [ADR-0008](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0008-dashboard-scope.md).

Mounting is conditional: only a deployment that registers a `dashboard:` and loads the envelope keys mounts it (ADR-0022's
`deployment.surfaces`). Others get the honest `404`. Integration suites: `console_pairing.rs`,
`dashboard_read_surface.rs`, `dashboard_procedure_transport.rs` (`backends/tests/integration/tests/`).

**Implemented and tested is not deployed.** Per [status](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/status.md), no cluster run is on record, and the dashboard
application cannot sign in until VP-6b. Mechanism: [dashboard-auth](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/dashboard-auth.md).
