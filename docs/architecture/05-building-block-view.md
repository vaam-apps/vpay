# 5. Building block view

## Containers

```mermaid
flowchart LR
  checkout["Checkout page<br/>[Container: Next.js]<br/>The page a payer pays on"]
  dashboard["Dashboard<br/>[Container: Next.js]<br/>The staff console, read-only"]
  serve["vpay-server serve<br/>[Container: Rust]<br/>The HTTP surfaces"]
  worker["vpay-server worker<br/>[Container: Rust]<br/>Submits, polls, reconciles, delivers"]
  pg[("PostgreSQL<br/>[Container: database]<br/>Payments, ledger, events")]
  checkout -->|"/v1/browser, HTTPS"| serve
  dashboard -->|"/dash/v1, HTTPS"| serve
  serve -->|"SQL"| pg
  worker -->|"SQL"| pg
```

| Container     | Where                                          | What it does                                                                                                                           |
| ------------- | ---------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| `vpay-server` | `backends/apps/vpay-server`                    | One static musl binary in one image. `serve` runs the HTTP surfaces, `worker` the jobs, and the staff commands run in the same binary. |
| Checkout page | `frontends/apps/checkout`                      | The payment page vpay serves, hosted or framed.                                                                                        |
| Dashboard     | `frontends/apps/dashboard`                     | The staff console. It observes and does not administer (ADR-0008).                                                                     |
| Helm chart    | `deploy/helm/vpay`                             | Renders the server, the worker, and, when enabled, the management tier, the checkout page and the dashboard.                           |
| Merchant SDKs | `sdks/rust`, `sdks/nodejs`                     | Seal each `/v1` request and open each answer. `docs/sdks/parity.md` holds them to one capability matrix.                               |
| Payer SDKs    | `sdks/stripe-js`, `sdks/flutter`, `sdks/tauri` | Open the checkout from a browser page or an app, and learn the outcome by polling the intent.                                          |

## Components of the server

| Crate                                                                         | Role                                                                                  |
| ----------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| `vpay-core`                                                                   | Domain types shared by every part of vpay                                             |
| `vpay-config`                                                                 | Loads and validates the YAML configuration, then reconciles it into the database      |
| `vpay-api`                                                                    | The Stripe-shaped HTTP surface                                                        |
| `vpay-wire`                                                                   | What a signed `/v1` request binds and what the server accepts                         |
| `vpay-provider`                                                               | The provider port: the one interface every rail implements                            |
| `vpay-adapter-mtn-momo`, `vpay-adapter-orange-money`, `vpay-adapter-notchpay` | One adapter per rail                                                                  |
| `vpay-notchpay`                                                               | A typed client for the Notch Pay REST API                                             |
| `vpay-worker`                                                                 | Submit, poll, reconcile, deliver                                                      |
| `vpay-ledger`                                                                 | Double-entry ledger primitives                                                        |
| `vpay-db`                                                                     | The repository traits every consumer uses, and their PostgreSQL implementations       |
| `vpay-telemetry`                                                              | Traces, metrics and logs through the OpenTelemetry SDK, off unless an endpoint is set |
| `vpay-testkit`                                                                | Test-only helpers: containers and rail stubs, never linked into the server            |

`backends/migrations` is the database schema. `schemas/vpay.cstack` is the
CrateStack schema that `vpay-db` compiles.
