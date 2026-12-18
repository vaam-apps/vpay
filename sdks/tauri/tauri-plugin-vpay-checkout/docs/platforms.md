# Platforms and presentation

`new VpayCheckout({ …, presentation })` takes `"sheet"` (default) or `"fullScreen"`.

- **Android.** Sheet: a partial Custom Tab (90 % height, adjustable, rounded corners, close at START). Full screen: a normal Custom Tab. Dismissal is observed (the tab closing). Needs a browser with partial Custom Tabs; Chrome has them, others may open full height. Chrome on an API 36 emulator declined it: "partial" is a request.
- **iOS.** Sheet: `SFSafariViewController`, `.pageSheet` with a `.large()` detent and a grabber. Full screen: `.fullScreen`, no detent, no swipe-away, so Done is the only way out. Dismissal is observed (Done and swipe-away).
- **Web (no Tauri).** Sheet: a `window.open` pop-up, 480x760 capped to the screen, address bar visible. Full screen: a new tab. Dismissal is the pop-up's `closed`.
- **Desktop.** The system browser in both modes. Handing a URL to the default browser leaves the app no handle, so no dismissal signal exists and no focus-based one is invented.

`stopUrls` and `allowInsecureUrl` do not apply to the plain-browser host: a cross-origin pop-up's location cannot be read.

## Outcomes come from the poll

No surface reads an outcome off a URL, a message payload or an event. A host reports `dismissed` or `stopUrlReached`,
and the result comes from polling `GET /v1/browser/payment_intents/{id}` afterwards (decision D1). That is why a reached
`success_url` with a still-processing intent answers `pending`.

Back to the [plugin](../README.md).
