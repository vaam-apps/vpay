# Orange: the payer's window

vpay enqueues the first status query at `now()`, deliberately ([crash-safety](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/crash-safety.md)), so the stub's
catch-all `SUCCESS` once settled a charge before a payer could reach the form. The fix is in the stub
(`backends/tests/conformance/wiremock/orange/mappings/stub-hosted-page.json`), not vpay. It answers `PENDING`:

- once, from the moment the charge is submitted (it costs every Orange charge one ten-second rung);
- four more times once a payer loads the page, about 105 seconds, after which the page expires and the order is `failed` with `payer_timeout`.

**Pay** or **Cancel** on the rail's page ends the window at once. Cancel is `EXPIRED` too, because Orange documents no
`CANCELLED`.

**One payment at a time.** The payer's state is one WireMock scenario on one container, and scenarios cannot be keyed on a
payment. With two Orange charges in flight the second never gets its `PENDING` rung, and a click decides whichever charge
asks the rail next. Charges steered by amount (`5001`, `5002`) outrank a click; those steered by a number typed on their
own page do not. Two browser tabs on two orders will hit this.

Back to [Orange](orange.md).
