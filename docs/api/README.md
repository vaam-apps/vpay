# API

vpay exposes three authenticated HTTP surfaces (four where a deployment names `mcp`) and one public callback path. Each
has its own credential model. Conflating them is a security bug.

| Surface                     | Caller                   | Page                      |
| --------------------------- | ------------------------ | ------------------------- |
| `/v1`                       | a merchant's backend     | [v1](v1.md)               |
| `/v1/browser`               | a payer's browser        | [browser](browser.md)     |
| `/dash/v1`                  | a logged-in staff member | [dashboard](dashboard.md) |
| `/mcp/v1`                   | a merchant's agent       | [mcp](mcp.md)             |
| `/provider/{code}/callback` | a payment rail           | [callback](callback.md)   |

`vpay_api::v1::V1_ROUTES` lists the `/v1` routes. [mcp-parity](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/api/mcp-parity.md) maps each to its MCP tool or a
dated gap. SDK support is in [parity](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/sdks/parity.md). The guide for people is at
[vpay-oss.vaam.store](https://vpay-oss.vaam.store).
