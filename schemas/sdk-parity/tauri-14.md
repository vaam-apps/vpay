# The Tauri checkout plugin — `sdks/tauri/tauri-plugin-vpay-checkout` (14/19)

| Capability | `sdks/tauri/tauri-plugin-vpay-checkout` |
| --- | --- |
| A `stopUrlReached` outcome on iOS, and the Swift driven at runtime | ⛔ 2026-09-22 — stopUrlReached is unreachable on iOS (T6): tauri 2.11.6's Swift Plugin class has no app-lifecycle hook, and the deep-link plugin has no ios directory. Every iOS checkout ends dismissed; matchesStopUrl and handleUniversalLink exist and nothing calls them. The Swift builds (tauri ios build --debug --target aarch64-sim) and ran on an iPhone 17 simulator (iOS 26.3.1): SFSafariViewController opened the hosted page, an MTN push reached Payment received, and closing the sheet resolved succeeded; swiping it away unpaid resolved pending. Not driven: stopUrlReached, and dismiss from the app (the large detent covers the app's UI). Evidence: docs/status/verification/2026-09-22-tauri-plugin.md, Lane D2. Owner: SDK maintainers |
