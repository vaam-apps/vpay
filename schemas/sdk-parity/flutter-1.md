# The Flutter checkout plugin — `sdks/flutter/vpay_checkout_flutter` (1/18)

| Capability | `sdks/flutter/vpay_checkout_flutter` |
| --- | --- |
| `BrowserClient` construction — the base URL is validated, not trusted | ✅ `refuses a non-https base URL by default`, `accepts a non-https base URL when allowInsecureBaseUrl is true`, `strips a run of trailing slashes so the path cannot become //v1/browser` |
| `retrievePaymentIntent` — the polling endpoint, wire shape | ✅ `GETs the browser route with key and client_secret in the query string`, `refuses a malformed clientSecret without polling at all` |
| `retrieveCheckoutSession` — the route, the object, and the second credential | ✅ `GETs the browser checkout-session route with key and client_secret in the query string`, `refuses a payment-intent secret where a checkout-session secret belongs, without sending anything` |
| A client secret whose id is empty or only dots is refused without sending — so no route can put a dot segment in a path — and an id carrying `/../` stays one segment | ✅ `refuses a client secret whose id is empty or only dots on retrievePaymentIntent, sending nothing`, `refuses a client secret whose id is empty or only dots on confirmPaymentIntent, sending nothing`, `refuses a client secret whose id is empty or only dots on retrieveCheckoutSession, sending nothing`, `keeps an id that carries /../ inside one path segment on every route` |
