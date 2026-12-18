# Status and what was verified

## Run end to end on 2026-09-22 (lane D2, `examples/tauri-checkout`)

- **iOS** (iPhone 17 simulator, iOS 26.3.1): Pay opened `SFSafariViewController` on vpay's real hosted page, an MTN MoMo push was driven to `Payment received`, the payer closed the sheet, and `start()` resolved `succeeded`. A second run swiped the sheet away unpaid and resolved `pending`, never a fabricated `canceled`.
- **Android** (API 36 arm64 emulator): the Custom Tab opened on the same page, the same push was driven to `Payment received`, and `start()` resolved `succeeded`.

## What that does not cover

- The stack was `ghcr.io/vaam-apps/vpay-*:edge` images, not a build of this tree.
- The rail was WireMock: no real MTN endpoint was called and no money moved.
- No merchant webhook was verified.
- No `stopUrlReached` fired on either platform.
- No physical device, no desktop, no Orange Money, no failure MSISDNs.
- `webHost` has not run in a real browser.

## This package's own suite

`typecheck`, `lint` (`--max-warnings 0`), `test` (71 tests, 8 files) and `build` of `@vaam-apps/vpay-tauri-checkout` all exit 0.
They are Node unit tests with `fetch`, the clock, the host and the `Window` injected; no test opens a socket.

Evidence: [2026-09-22-tauri-plugin](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/status/verification/2026-09-22-tauri-plugin.md), "Lane D2".

Back to the [plugin](../README.md).
