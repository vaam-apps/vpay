# SDK parity matrix: the data

`cargo xtask verify-sdk-parity` reads every Markdown file in `sdk-parity/` and checks each table whose first header cell is `Capability` against the SDK trees, in both directions (ADR-0015). Each file holds one slice of a table, so a page stays short.

- [How a capability row is named](sdk-parity/naming.md)
- [Signing — the signed transport](sdk-parity/signing.md)
- [Transport, headers and URLs](sdk-parity/transport.md)
- [`/v1` resource operations](sdk-parity/v1-resources.md)
- [Request validation](sdk-parity/validation.md)
- [Error mapping](sdk-parity/errors.md)
- [Diagnostics and redaction](sdk-parity/diagnostics.md)
- [Webhook verification](sdk-parity/webhooks.md)
- [Interoperability with the official Stripe SDK](sdk-parity/stripe-interop.md)
- [The browser surface — `@vaam-apps/vpay-stripe-js`](sdk-parity/stripe-js.md)
- [The Flutter checkout plugin — `sdks/flutter/vpay_checkout_flutter`](sdk-parity/flutter.md)
- [The Tauri checkout plugin — `sdks/tauri/tauri-plugin-vpay-checkout`](sdk-parity/tauri.md)
- [Gap ledger](sdk-parity/gap-ledger.md)
