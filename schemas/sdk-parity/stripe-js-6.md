# The browser surface — `@vaam-apps/vpay-stripe-js` (6/10)

| Capability | `sdks/stripe-js` |
| --- | --- |
| The three messages the framed page sends — resize, complete, redirect | ✅ `sets the frame height from a vpay:resize message`, `calls onComplete with the payload of a vpay:complete message`, `ignores a vpay:complete whose session or status is not a string`, `assigns window.top.location for a vpay:redirect message, with the exact URL`, `refuses a javascript: URL in a vpay:redirect rather than navigating to it` |
| The embedded handle's lifecycle — mount, unmount, destroy | ✅ `unmount() detaches the frame and mount() re-attaches the same one`, `destroy() removes the message listener`, `refuses a second mount() while already mounted`, `refuses a selector that matches nothing`, `mounts into an element as well as a selector` |
| An embedded-checkout integration mistake rejects rather than degrading | ✅ `rejects when loadStripe was given no checkoutBaseUrl`, `rejects a checkoutBaseUrl that is not an absolute http(s) URL, at loadStripe`, `rejects when fetchClientSecret does not return a checkout-session secret`, `propagates a rejection from fetchClientSecret unchanged` |
