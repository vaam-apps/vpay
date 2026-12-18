# 9. Architecture decisions: 0017 to 0024

- [0017](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0017-staff-authentication.md): How a staff member signs in to `/dash/v1`. Superseded by 0036.
- 0018: A cross-tenant admin role for `/dash/v1`. Accepted.
- 0019: Credentials are their own object, generic over kind and subject. Accepted; reserved decisions taken in 0030.
- [0020](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0020-privacy-controls-and-evidence.md): Privacy controls share one inventory and evidence architecture. Accepted.
- 0021: A Flutter checkout plugin: a payer surface, polling never a URL. Accepted.
- 0022: Surface isolation and independent scaling. Proposed.
- 0023: A Tauri v2 checkout plugin: one state machine, three hosts. Proposed.
- 0024: Customer filters on list endpoints, and manual (out-of-band) invoice payments. Accepted.

Back to the [index](09-architecture-decisions.md).
