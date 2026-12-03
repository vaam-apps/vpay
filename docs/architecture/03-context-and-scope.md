# 3. Context and scope

vpay sits between a merchant's backend and the mobile-money rails. Payers and
staff reach it through its own web apps.

```mermaid
flowchart LR
  merchant["Merchant backend<br/>[System]<br/>Creates and confirms payments"]
  payer["Payer<br/>[Person]<br/>Pays on a checkout page"]
  staff["Staff member<br/>[Person]<br/>Reads payments on the dashboard"]
  vpay["vpay<br/>[System: Rust, Next.js]<br/>Payments, ledger, webhooks"]
  rails["Mobile-money rails<br/>[External: MTN MoMo, Orange Money, Notch Pay]<br/>Collect the money"]
  pg[("PostgreSQL<br/>[External database]<br/>Holds every record")]
  merchant -->|"Signed requests, HTTPS /v1"| vpay
  vpay -->|"Signed webhooks, HTTPS"| merchant
  payer -->|"Pays, HTTPS /v1/browser"| vpay
  staff -->|"Reads, HTTPS /dash/v1"| vpay
  vpay -->|"Submits charges, reads status, HTTPS"| rails
  rails -->|"Callbacks, hints only, HTTPS"| vpay
  vpay -->|"Reads and writes, SQL"| pg
```

## What crosses each boundary

| Boundary                    | Direction | What crosses                                                                                            |
| --------------------------- | --------- | ------------------------------------------------------------------------------------------------------- |
| `/v1`                       | in        | A merchant's request, a COSE_Sign1 message under its Ed25519 key. vpay keeps only the public key.       |
| Webhooks                    | out       | Stripe's event types, signed with `Vpay-Signature` (HMAC-SHA256), delivered at least once with retries. |
| `/v1/browser`               | in        | A payer's browser, with its own credential model and its own route table.                               |
| `/dash/v1`                  | in        | A signed-in staff member's reads.                                                                       |
| `/mcp/v1`                   | in        | Agents, where a deployment names the `mcp` surface (ADR-0033).                                          |
| `/provider/{code}/callback` | in        | A rail's callback. It carries identifiers only, and can at most bring the next status read forward.     |
| Rail APIs                   | out       | A charge submit, then status reads until the rail gives a final answer.                                 |

The four HTTP surfaces and their credentials are in
[docs/api/README.md](../api/README.md). The webhook scheme is in
[docs/flows/webhooks.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/webhooks.md).
