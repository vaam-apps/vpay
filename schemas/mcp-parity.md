# MCP parity with `/v1`: the data

`cargo xtask verify-mcp-parity` reads this table: every `/v1` route has one row,
naming the MCP tool that serves it or a dated gap (ADR-0033 D8).

| Route                                       | MCP                                                                          |
| ------------------------------------------- | ---------------------------------------------------------------------------- |
| `POST /v1/payment_intents`                  | tool `create_payment_intent`                                                 |
| `GET /v1/payment_intents`                   | tool `search_payment_intents`                                                |
| `GET /v1/payment_intents/{id}`              | tool `retrieve_payment_intent`                                               |
| `POST /v1/payment_intents/{id}/confirm`     | tool `confirm_payment_intent`                                                |
| `POST /v1/payment_intents/{id}/cancel`      | tool `cancel_payment_intent`                                                 |
| `POST /v1/refunds`                          | tool `create_refund`                                                         |
| `GET /v1/refunds`                           | tool `search_refunds`                                                        |
| `GET /v1/refunds/{id}`                      | tool `retrieve_refund`                                                       |
| `POST /v1/refunds/{id}`                     | gap 2026-10-26: the metadata update; ADR-0033 step 4                         |
| `POST /v1/refunds/{id}/cancel`              | tool `cancel_refund`                                                         |
| `GET /v1/events`                            | gap 2026-10-26: ADR-0033 step 4                                              |
| `GET /v1/events/{id}`                       | gap 2026-10-26: ADR-0033 step 4                                              |
| `GET /v1/account_holders`                   | gap 2026-10-26: ADR-0033 step 4; its payer lookup needs its own threat row   |
| `POST /v1/checkout/sessions`                | gap 2026-10-26: ADR-0033 step 4                                              |
| `GET /v1/checkout/sessions`                 | gap 2026-10-26: ADR-0033 step 4                                              |
| `GET /v1/checkout/sessions/{id}`            | gap 2026-10-26: ADR-0033 step 4                                              |
| `POST /v1/checkout/sessions/{id}/expire`    | gap 2026-10-26: ADR-0033 step 4                                              |
| `POST /v1/customers`                        | gap 2026-10-26: ADR-0033 step 4                                              |
| `GET /v1/customers`                         | gap 2026-10-26: ADR-0033 step 4                                              |
| `GET /v1/customers/{id}`                    | gap 2026-10-26: ADR-0033 step 4                                              |
| `POST /v1/customers/{id}`                   | gap 2026-10-26: ADR-0033 step 4                                              |
| `DELETE /v1/customers/{id}`                 | gap 2026-10-26: ADR-0033 step 4; an erasure an agent triggers needs a ruling |
| `POST /v1/invoices`                         | gap 2026-10-26: ADR-0033 step 4                                              |
| `GET /v1/invoices`                          | gap 2026-10-26: ADR-0033 step 4                                              |
| `GET /v1/invoices/{id}`                     | gap 2026-10-26: ADR-0033 step 4                                              |
| `POST /v1/invoices/{id}`                    | gap 2026-10-26: ADR-0033 step 4                                              |
| `PATCH /v1/invoices/{id}`                   | gap 2026-10-26: ADR-0033 step 4                                              |
| `DELETE /v1/invoices/{id}`                  | gap 2026-10-26: ADR-0033 step 4                                              |
| `POST /v1/invoices/{id}/finalize`           | gap 2026-10-26: ADR-0033 step 4                                              |
| `POST /v1/invoices/{id}/void`               | gap 2026-10-26: ADR-0033 step 4                                              |
| `POST /v1/invoices/{id}/mark_uncollectible` | gap 2026-10-26: ADR-0033 step 4                                              |
| `POST /v1/invoices/{id}/pay`                | gap 2026-10-26: ADR-0033 step 4                                              |
| `POST /v1/invoice_items`                    | gap 2026-10-26: ADR-0033 step 4                                              |
| `GET /v1/invoice_items/{id}`                | gap 2026-10-26: ADR-0033 step 4                                              |
| `POST /v1/invoice_items/{id}`               | gap 2026-10-26: ADR-0033 step 4                                              |
| `PATCH /v1/invoice_items/{id}`              | gap 2026-10-26: ADR-0033 step 4                                              |
| `DELETE /v1/invoice_items/{id}`             | gap 2026-10-26: ADR-0033 step 4                                              |
