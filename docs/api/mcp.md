# `/mcp/v1`: the merchant MCP endpoint

The endpoint (ADR-0033) for a merchant's agent: MCP revision `2026-07-28` over Streamable
HTTP, mounted only when `deployment.surfaces` names `mcp`. It takes a bearer token from vpay's own OP with audience
`{public_base_url}/mcp/v1`; a merchant opts in via `allowed_audiences`. A `vpay:v1` token is refused here, and every bearer
token, an MCP one included, is refused on `/v1`.

Each tool runs the `/v1` route it stands for. [mcp-parity](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/api/mcp-parity.md) lists which have a tool, and
`cargo xtask verify-mcp-parity` keeps it complete. Process: [mcp](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/mcp.md).
