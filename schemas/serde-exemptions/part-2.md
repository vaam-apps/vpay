# serde exemptions (2/3)

| Type | File | Reason |
| --- | --- | --- |
| `ApiError` | `backends/crates/vpay-adapter-mtn-momo/src/wire.rs` | Models MTN's error envelope. That module's own doc comment forbids `rename_all` for every type in it, for the reason above. |
| `BasicUserInfo` | `backends/crates/vpay-adapter-mtn-momo/src/wire.rs` | Models MTN's OIDC-shaped `basicuserinfo` body (`given_name`, `family_name`). Already snake_case by coincidence — the same trap `TokenResponse` above names, and the same answer: the attribute would be a no-op today and a silent claim about MTN's wire tomorrow. Added 2026-09-05 (issue #47). |
| `WebPaymentRequest` | `backends/crates/vpay-adapter-orange-money/src/wire.rs` | Models Orange's Web Payment wire. Snake_case today, which makes the attribute more dangerous rather than less. |
| `WebPaymentResponse` | `backends/crates/vpay-adapter-orange-money/src/wire.rs` | Models Orange's Web Payment wire. |
| `TransactionStatusRequest` | `backends/crates/vpay-adapter-orange-money/src/wire.rs` | Models Orange's Web Payment wire. |
| `TransactionStatusResponse` | `backends/crates/vpay-adapter-orange-money/src/wire.rs` | Models Orange's Web Payment wire. |
| `TokenResponse` | `backends/crates/vpay-adapter-orange-money/src/wire.rs` | Models OAuth 2's token response as Orange serves it. |
| `CallbackBody` | `backends/crates/vpay-adapter-orange-money/src/wire.rs` | Models the body Orange POSTs to `notif_url`. |
