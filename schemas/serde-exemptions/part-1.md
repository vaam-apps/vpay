# serde exemptions (1/3)

| Type | File | Reason |
| --- | --- | --- |
| `TokenResponse` | `backends/crates/vpay-adapter-mtn-momo/src/token.rs` | Models MTN's OAuth token response. Already snake_case by coincidence, which is what makes the attribute a promise rather than a no-op. |
| `ExpiresIn` | `backends/crates/vpay-adapter-mtn-momo/src/token.rs` | `#[serde(untagged)]` — variant names never reach the wire, so there is nothing for `rename_all` to rename. |
| `RequestToPay` | `backends/crates/vpay-adapter-mtn-momo/src/wire.rs` | Models MTN's camelCase Collections wire (`externalId`); the per-field `rename`s are what make it exact. |
| `Transfer` | `backends/crates/vpay-adapter-mtn-momo/src/wire.rs` | Models MTN's camelCase **Disbursements** wire (`externalId`) — `RequestToPay`'s reason, on the refund body. `Payee` beside it needs no row because it renames every field. Added 2026-09-15 (RFC-0003 § 5). |
| `StatusResponse` | `backends/crates/vpay-adapter-mtn-momo/src/wire.rs` | Models MTN's camelCase Collections wire (`financialTransactionId`). |
| `Reason` | `backends/crates/vpay-adapter-mtn-momo/src/wire.rs` | `#[serde(untagged)]` — MTN sends `reason` as a bare string or as an object, and neither shape carries a variant name. |
| `Scalar` | `backends/crates/vpay-adapter-mtn-momo/src/wire.rs` | `#[serde(untagged)]` — a value MTN sends as a string or a number; no variant name on the wire. |
