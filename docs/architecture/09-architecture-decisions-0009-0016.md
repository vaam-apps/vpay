# 9. Architecture decisions: 0009 to 0016

- 0009: vpay runs Authkestra as its own OpenID Provider for `/dash/v1`. Accepted; scope boundary superseded by 0010, amended by 0030.
- 0010: `/v1` authenticates merchants with OAuth2 `client_credentials` + `private_key_jwt`, not API keys. Accepted for the OP; superseded for `/v1` by 0035.
- 0011: Errors are typed at the leaves, composed per layer, classified once, and `anyhow` only at the edge. Accepted.
- 0012: Rail configuration requirements are validated in `vpay-config`, keyed by rail code, until the port grows a hook. Accepted (interim).
- [0013](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0013-database-backups-and-retention.md): Database backups, PITR and retention. Proposed.
- 0014: The builder's host musl triple, not a hardcoded x86_64 one. Accepted.
- 0015: The merchant SDKs are held to parity, per capability, machine-checked. Accepted.
- [0016](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0016-engineering-standards.md): Six engineering standards, three of them machine-checked. Accepted.

Back to the [index](09-architecture-decisions.md).
