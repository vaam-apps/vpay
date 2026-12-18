# serde exemptions (3/3)

| Type | File | Reason |
| --- | --- | --- |
| `ExpandableIntent` | `backends/crates/vpay-api/src/model.rs` | `#[serde(untagged)]` — the wire shape is a string or an object with no discriminator, exactly as Stripe's expansion is. |
| `Currency` | `backends/crates/vpay-core/src/money.rs` | `rename_all = "UPPERCASE"`: ISO-4217 codes, not vpay field names. `"XAF"` is the spelling the database, both adapters and `Currency::code` already agree on. |
