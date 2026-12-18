# The browser surface — `@vaam-apps/vpay-stripe-js` (5/10)

| Capability | `sdks/stripe-js` |
| --- | --- |
| The session's own uniform 404, and a 200 that is not a session | ✅ `maps the uniform 404 every checkout-session credential failure renders`, `reports a 200 that is not a checkout session as unexpected_response`, `reports a refused connection on the session route as api_connection_error and never rejects`, `keeps the session client secret out of a non-envelope failure it reports` |
| `initEmbeddedCheckout` — the frame's exact `src`, and what the frame may do | ✅ `mounts an iframe whose src carries the session id, the key in the query and the secret in the fragment`, `sandboxes the frame without allow-top-navigation, so only the parent can navigate`, `strips trailing slashes from checkoutBaseUrl so the frame src cannot become //e` |
| The `postMessage` origin check, and that this side posts nothing | ✅ `ignores a message from an origin that is not the checkout app`, `ignores a message that is not from this frame, even from the checkout origin`, `ignores a message whose type it does not know`, `posts no message into the frame, so there is no target origin to get wrong` |
