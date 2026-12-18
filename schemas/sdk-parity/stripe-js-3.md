# The browser surface — `@vaam-apps/vpay-stripe-js` (3/10)

| Capability | `sdks/stripe-js` |
| --- | --- |
| Redirect semantics — `always` never settles, `if_required` resolves | ✅ `navigates and never settles when the rail asks for a redirect`, `navigates under an explicit redirect: 'always' too`, `resolves with the intent, and does not navigate, under redirect: 'if_required'`, `resolves normally on a push rail, where there is no next_action`, `does not navigate when the confirm itself failed` |
| `credentials: 'omit'` and `mode: 'cors'` on every request | ✅ `sets credentials: 'omit' and mode: 'cors' on a GET`, `sets credentials: 'omit' and mode: 'cors' on a POST`, `sends no Idempotency-Key and no Authorization — a preflight is the cost of either` |
| The `client_secret` stays out of diagnostics, errors and logs | ✅ `never reveals a client secret through inspect or JSON of the client`, `keeps the client secret out of every error it builds`, `has no console call anywhere in the shipping source`, `refuses a malformed clientSecret without polling at all` |
| Assignability to `@stripe/stripe-js`'s own types | ✅ `pins every assignability claim the README makes`, `narrows the same way Stripe.js's result does`, `accepts a Stripe error object wherever a vpay one is expected` |
