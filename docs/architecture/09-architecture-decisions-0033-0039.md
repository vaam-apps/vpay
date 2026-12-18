# 9. Architecture decisions: 0033 to 0039

- 0033: MCP is the primary agent surface. Proposed.
- [0034](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0034-security-asset-and-control-evidence-inventory.md): Security assets, trust boundaries and ISO 27001 control evidence share one inventory architecture. Proposed.
- [0035](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0035-v1-is-a-signed-message-not-a-token.md): `/v1` is a signed message, not a token. Accepted; superseded in part by 0037.
- [0036](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0036-the-console-is-a-signed-message-under-a-paired-key.md): The console is a signed message under a paired key. Accepted; supersedes 0017 and 0030; amended by 0038.
- [0037](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0037-authentication-methods-are-deployment-configuration.md): Authentication methods are deployment configuration. Accepted; supersedes 0035 in part.
- [0038](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0038-break-glass-console-keys-are-bounded-and-audited.md): Break-glass console keys are bounded and audited. Accepted; amends 0036.
- 0039: OpenTelemetry through the SDK, and dashboards generated from Python. Accepted.

Back to the [index](09-architecture-decisions.md).
