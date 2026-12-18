# The browser surface — `@vaam-apps/vpay-stripe-js` (1/10)

| Capability | `sdks/stripe-js` |
| --- | --- |
| `loadStripe` validates its inputs and normalises the base URL | ✅ `rejects a blank publishable key — an integration mistake, not a payer failure`, `rejects a blank base URL`, `strips trailing slashes so the path cannot become //v1/browser`, `strips a long run of trailing slashes in linear time, not just one`, `uses the injected fetch rather than the global one` |
| `retrievePaymentIntent` — the polling endpoint, every key it types (all but `customer`) | ✅ `GETs the browser route with key and client_secret in the query string`, `renders all fourteen keys of the sample PaymentIntentWithSecret` |
| `confirmPayment` — the form body, byte for byte | ✅ `POSTs the form-encoded body the design specifies, byte for byte`, `omits return_url and payment_method_data when the caller sent neither`, `answers invalid_request_error rather than sending an unencodable payment_method_data` |
| `confirmMobileMoneyPayment` — the push-rail shorthand | ✅ `writes the rail code as both payment_method_data[type] and the nested key` |
| `handleNextAction` | ✅ `retrieves, and resolves unchanged when there is nothing to act on`, `navigates for an intent already in requires_action, and never settles` |
