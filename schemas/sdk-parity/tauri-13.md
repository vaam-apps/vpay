# The Tauri checkout plugin — `sdks/tauri/tauri-plugin-vpay-checkout` (13/19)

| Capability | `sdks/tauri/tauri-plugin-vpay-checkout` |
| --- | --- |
| The Android Kotlin host compiled, and driven at runtime | ⛔ 2026-09-22 — no test title proves the Kotlin host, which is all a ✅ may rest on, and no gate or cargo xtask job builds it; that stays until the CI image has Kotlin and Gradle. Run by hand: tauri android build --debug --target aarch64 --apk on examples/tauri-checkout exits 0, and the built APK's manifest has VpayCheckoutActivity exported=false and VpayCheckoutAppLinkActivity exported=true. Against a real vpay on an API 36 arm64 emulator, show reached the Kotlin, the Custom Tab opened the hosted page, an MTN push reached Payment received, and closing the tab resolved succeeded, confirmed by a merchant-token GET /v1/payment_intents/{id}. Evidence: docs/status/verification/2026-09-22-tauri-plugin.md, Lane D2. Owner: SDK maintainers |
