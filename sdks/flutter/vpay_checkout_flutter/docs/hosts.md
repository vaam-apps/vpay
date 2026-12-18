# Platform hosts

- **Android.** `VpayCheckoutActivity` launches a partial Custom Tab (`setInitialActivityHeightPx`, `androidx.browser` 1.8.0). It stays `android:exported="false"` because it receives the credential-bearing URL; exporting it would be an intent-redirection hole. It also closes the tab: relaunching an activity beneath it with `FLAG_ACTIVITY_CLEAR_TOP` finishes it. `VpayCheckoutAppLinkActivity` is a second, narrow exported component that only forwards an App Link and never sees the secret. It ships **no** `<intent-filter>`, since a hostless `https` filter would make every app using the plugin a handler for every link; declare one for your own verified host.
- **iOS.** `SFSafariViewController` at a `.large()` detent, from `VpayCheckoutFlutterPlugin`. Floor iOS 15.
- **macOS.** `NSWorkspace.shared.open(url)`, the default browser. Floor macOS 12. It cannot observe dismissal.
- **Web.** `WebVpayCheckoutPlatform` uses `window.open`, as `sdks/stripe-js/src/popup.ts` does. Signals: a `{type: 'vpay:complete', …}` `postMessage` from the popup's page (origin **and** `event.source` pinned), and the popup's polled `closed`.

On the Apple hosts `show` and `dismiss` are `@MainActor`, and that is load-bearing: pigeon's dispatcher wraps the call in
`Task { @MainActor in … }`, but the protocol requirement is nonisolated `async`, so Swift hops back off the main actor.
Without the annotation the first tap dies on `NSInternalInconsistencyException: Call must be made on main thread`.

Back to the [package](../README.md).
