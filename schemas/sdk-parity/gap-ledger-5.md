# Gap ledger (5/6)

| Gap | Where | Found | Owner |
| --- | --- | --- | --- |
| ~~The Android Kotlin host is compiled by nobody — no `kotlinc`, no Gradle and no gate that builds it~~ **— narrowed twice the same day: the Kotlin compiles into a real APK (Lane D), and Lane D2 then drove it against a running vpay to a real `succeeded`. Still open: no gate builds it** | `sdks/tauri/tauri-plugin-vpay-checkout` | 2026-09-22 | SDK maintainers |
| `stopUrlReached` is unreachable on iOS: tauri-v2.11.6 exposes no Swift app-delegate hook, so every iOS checkout ends `dismissed` | `sdks/tauri/tauri-plugin-vpay-checkout` | 2026-09-22 | SDK maintainers |
| Desktop has no dismissal signal at all, by decision, and `open::that_detached` has never executed — now the only host of the three never driven at runtime, Lane D2 having exercised iOS and Android only | `sdks/tauri/tauri-plugin-vpay-checkout` | 2026-09-22 | SDK maintainers |
| No deep-link return has ever been observed on any platform — needs a merchant-hosted `assetlinks.json`/`apple-app-site-association` this repository cannot deploy, and on iOS there is no intake at all; **confirmed by Lane D2, whose two real successful checkouts both ended with a manual close plus D4's poll** | `sdks/tauri/tauri-plugin-vpay-checkout` | 2026-09-22 | SDK maintainers |
