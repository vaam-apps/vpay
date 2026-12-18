# The popup

The window opens **before** `fetchCheckoutUrl` is awaited, because `window.open` succeeds only inside the user gesture.
A refused window is a `CheckoutPopupBlockedError`, the one failure a correct integration can still hit: fall back from it.
`location=yes` stays in the features on purpose, because a payment window without an address bar teaches phishing.

`windowName` defaults to `vpay-checkout`; reusing it navigates the first window (by `location.href`, the setter an opener
may use on vpay's origin) instead of opening a second.

`onCancel` is opt-in, and passing it starts a `closed` poll, since a closed window fires no event. It means the payer
dismissed the window, **not** that the charge was cancelled; it may still settle.

## Two traps

- **An opener is not proof of a vpay popup.** A tab opened by someone else's `window.open` has one too, and a payer using the redirect integration reaches the same return page. The default `close: true` then closes that tab. Pass `close: false` on a return page that also serves redirects.
- **A `success_url` on another origin than the opener is a silent no-op.** `targetOrigin` defaults to the return page's origin and `completionOrigin` to the opener's, so the browser drops the message while `notifyCheckoutOpener` still answers `true`. Name both when the origins differ.

Back to the [package](../README.md).
