# The Tauri checkout plugin — `sdks/tauri/tauri-plugin-vpay-checkout` (11/19)

| Capability | `sdks/tauri/tauri-plugin-vpay-checkout` |
| --- | --- |
| Desktop's loopback server and redirect, and a status stream (SSE or WebSocket) for every platform | ⛔ 2026-12-16 — not built. Desktop still opens the system browser and has no return signal. vpay has no client-readable status stream, so every platform waits by bounded reads. See ADR 0040 § "Not decided here". Owner: SDK maintainers |
| Orange Money (a redirect rail) paid natively | ⛔ 2026-12-16 — impossible without a server change: Orange confirms with `next_action.redirect_to_url`, which needs a web page. Mobile deployments that need it set `presentation.mobile: in_app`. Owner: SDK maintainers |
