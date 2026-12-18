# What rejects, and what is never logged

No message contains a `client_secret` or a publishable key, and the shipping source has no `console` call. Tests pin both,
because the request URL carries both credentials and a thrown `fetch` error's `cause` can carry the URL.

`loadStripe` and `initEmbeddedCheckout` do reject: a blank publishable key, a `checkoutBaseUrl` that is not an absolute
`http(s)` URL (or missing where needed), or a `fetchClientSecret` that did not return `cs_…_secret_…`. These are
integration mistakes, visible on the first page load. A rejection from your own `fetchClientSecret` passes through unchanged.

Back to [errors](errors.md).
