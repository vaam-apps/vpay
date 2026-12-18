# Gap ledger (6/6)

| Gap | Where | Found | Owner |
| --- | --- | --- | --- |
| ~~Nothing has run against a running vpay, let alone a real rail~~ **— the vpay half closed by Lane D2 (three real sessions, two paid to `succeeded` on GHCR `edge` images, cross-checked under a merchant token; no merchant webhook verified). The rail half stands: WireMock, no MTN endpoint, no money moved** | `sdks/tauri/tauri-plugin-vpay-checkout` | 2026-09-22 | SDK maintainers |
| ~~No device, emulator or simulator run of any kind — the Swift compiles and has never been launched~~ **— narrowed twice: launched (Lane D), then a full checkout driven on both an Android emulator and an iOS Simulator (Lane D2). Still open: no physical device, no desktop checkout, and no window has ever closed itself** | `sdks/tauri/tauri-plugin-vpay-checkout` | 2026-09-22 | SDK maintainers |
| Chrome presented the Android Custom Tab **full-height**, declining the partial sheet the plugin requests via `setInitialActivityHeightPx` | `sdks/tauri/tauri-plugin-vpay-checkout` | 2026-09-22 | SDK maintainers |
