# `@vaam-apps/vpay-tauri-checkout`

The guest-JS half of `tauri-plugin-vpay-checkout`: vpay's checkout from a Tauri v2 app, answered with a typed result once
the payment intent settles.

On Android and iOS the checkout is a **native sheet**, not a browser (Jetpack Compose or SwiftUI over a shared Rust core;
the app may pass `theme: { primary, dark }`). Web uses a pop-up or tab, desktop the system browser. See [NATIVE.md](NATIVE.md).

**Not on any registry, and whether it ever will be is undecided**
([ADR-0023](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0023-tauri-checkout-plugin.md), "Left to the maintainer", item 1). `pnpm add @vaam-apps/vpay-tauri-checkout`
404s. Take it from a checkout: `"@vaam-apps/vpay-tauri-checkout": "workspace:*"` inside the workspace (as
`examples/tauri-checkout` does), or a `file:`/`link:` dependency on the built package outside it.

## Pages

- [Getting started](docs/getting-started.md)
- [Platforms and presentation](docs/platforms.md)
- [Tauri setup](docs/setup.md)
- [Errors, credentials, iOS minimum, generated types](docs/rules.md)
- [Status and what was verified](docs/status.md)
- [The native sheet](NATIVE.md)

Why the payer's own browser and not a WebView: [mobile-checkout](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/mobile-checkout.md); read it before changing the window. The exception is the bank's 3-D Secure page ([ADR 0041](../../../docs/adr/0041-tauri-checkout-shows-the-bank-page-inside-the-sheet.md)).
