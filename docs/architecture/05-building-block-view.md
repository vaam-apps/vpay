# 5. Building block view

![The deployable parts of vpay](figures/containers.svg)

- `vpay-server` (`backends/apps/vpay-server`): one static musl binary in one image. `serve` runs the HTTP surfaces, `worker` the jobs, and the staff commands run in the same binary.
- Checkout page (`frontends/apps/checkout`): the payment page vpay serves, hosted or framed.
- Dashboard (`frontends/apps/dashboard`): the staff console. It observes and does not administer (ADR-0008).
- Helm chart (`deploy/helm/vpay`): renders the server, the worker and, when enabled, the management tier, the checkout page and the dashboard.
- Merchant SDKs (`sdks/rust`, `sdks/nodejs`): seal each `/v1` request and open each answer. `schemas/sdk-parity.md` holds them to one capability matrix.
- Payer SDKs (`sdks/stripe-js`, `sdks/flutter`, `sdks/tauri`): open the checkout from a page or an app and learn the outcome by polling the intent.

`backends/migrations` is the database schema. `schemas/vpay.cstack` is the CrateStack schema `vpay-db` compiles.

The crates of the server: [components](05-components.md).
