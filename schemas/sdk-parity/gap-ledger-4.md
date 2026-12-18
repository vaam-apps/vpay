# Gap ledger (4/6)

| Gap | Where | Found | Owner |
| --- | --- | --- | --- |
| D8's tier 1 (Android App Links / iOS 17.4+ Associated Domains, so an external window can close itself) is not implemented on any platform — needs a merchant-hosted deployment this repository cannot provide | `sdks/flutter/vpay_checkout_flutter` | 2026-09-14 | SDK maintainers |
| ~~Nothing has run against a real rail, or even a running vpay — every server in this package's suite is `MockClient`~~ **— narrowed 2026-09-14: `test_e2e/real_stack_e2e_test.dart` (`cargo xtask test-flutter-e2e`) drives `BrowserClient`/`CheckoutController` against a real, running vpay (`compose.demo.yml`), minting real sessions through `examples/shop`'s real `private_key_jwt` exchange — and it found a real bug no `MockClient` fixture could: `CheckoutSession.fromJson` required a `client_secret` field the real server never sends back. The rail behind that stack is still WireMock — see the row below, which is what remains open** | `sdks/flutter/vpay_checkout_flutter` | 2026-09-13 | SDK maintainers |
| Nothing has run against a real rail — this deployment's rail is WireMock, like every other test in this repository (`docs/status.md`'s banner) | `sdks/flutter/vpay_checkout_flutter` | 2026-09-14 | SDK maintainers |
| The Rust, Kotlin and Swift halves are in no `cargo xtask ci` or `cargo xtask verify` gate (T7) — only the TypeScript half is, through `pnpm -r` | `sdks/tauri/tauri-plugin-vpay-checkout` | 2026-09-22 | SDK maintainers |
