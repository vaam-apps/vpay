# MCP parity with /v1 (1/2)

| Route | MCP |
| --- | --- |
| `POST /v1/payment_intents` | tool `create_payment_intent` |
| `GET /v1/payment_intents` | tool `search_payment_intents` |
| `GET /v1/payment_intents/{id}` | tool `retrieve_payment_intent` |
| `POST /v1/payment_intents/{id}/confirm` | tool `confirm_payment_intent` |
| `POST /v1/payment_intents/{id}/cancel` | tool `cancel_payment_intent` |
| `POST /v1/refunds` | tool `create_refund` |
| `GET /v1/refunds` | tool `search_refunds` |
| `GET /v1/refunds/{id}` | tool `retrieve_refund` |
| `POST /v1/refunds/{id}` | gap 2026-10-26: the metadata update; ADR-0033 step 4 |
| `POST /v1/refunds/{id}/cancel` | tool `cancel_refund` |
| `GET /v1/events` | gap 2026-10-26: ADR-0033 step 4 |
| `GET /v1/events/{id}` | gap 2026-10-26: ADR-0033 step 4 |
| `GET /v1/account_holders` | gap 2026-10-26: ADR-0033 step 4; its payer lookup needs its own threat row |
| `POST /v1/checkout/sessions` | gap 2026-10-26: ADR-0033 step 4 |
| `GET /v1/checkout/sessions` | gap 2026-10-26: ADR-0033 step 4 |
| `GET /v1/checkout/sessions/{id}` | gap 2026-10-26: ADR-0033 step 4 |
| `POST /v1/checkout/sessions/{id}/expire` | gap 2026-10-26: ADR-0033 step 4 |
| `POST /v1/customers` | gap 2026-10-26: ADR-0033 step 4 |
| `GET /v1/customers` | gap 2026-10-26: ADR-0033 step 4 |
| `GET /v1/customers/{id}` | gap 2026-10-26: ADR-0033 step 4 |
| `POST /v1/customers/{id}` | gap 2026-10-26: ADR-0033 step 4 |
| `DELETE /v1/customers/{id}` | gap 2026-10-26: ADR-0033 step 4; an erasure an agent triggers needs a ruling |
