# 9. Architecture decisions: 0001 to 0008

- 0001: Record architecture decisions. Accepted.
- 0002: Payment rails live behind a port, not in the core. Accepted.
- 0003: Administration is YAML in git, not an admin UI. Accepted.
- 0004: Static musl binaries with mimalloc. Accepted; superseded in part by 0014.
- [0005](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0005-rustls-only.md): rustls everywhere; native-tls is banned. Accepted.
- 0006: No test doubles in shipping processes. Accepted.
- [0007](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0007-lint-policy.md): A panic in a payment path is a defect. Accepted.
- 0008: The dashboard observes; it does not administer. Accepted; its credential superseded by 0036.

Back to the [index](09-architecture-decisions.md).
