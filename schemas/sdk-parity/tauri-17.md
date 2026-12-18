# The Tauri checkout plugin — `sdks/tauri/tauri-plugin-vpay-checkout` (17/19)

| Capability | `sdks/tauri/tauri-plugin-vpay-checkout` |
| --- | --- |
| Exercised against a running vpay, or against a real rail | ⛔ 2026-09-22 — no test title proves it, and the rail half is untouched. Lane D2 ran postgres, three WireMocks, vpay-server, vpay-worker and vpay-checkout from the edge images on GHCR (not a build of this tree), minted three real sessions, and paid two through the hosted page to succeeded, cross-checked under a merchant token. No merchant webhook was verified (vpay-shop did not run), and the guest-JS suite still uses a scripted fetch. The rail is a wiremock/wiremock container: no MTN endpoint was called and no money moved. Orange Money and the failure MSISDNs were not exercised. Evidence: docs/status/verification/2026-09-22-tauri-plugin.md, Lane D2. Owner: SDK maintainers |
