# Open decisions, continued

- **Checkout configuration failure:** whether `checkout_not_configured` maps to `503`. This changes the error-category policy in [ADR-0011](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0011-error-modelling.md).
- **Checkout deployment boundary:** whether `checkout.public_base_url` is a separate host or a path under the API host, and whether a checkout session may create a PaymentIntent inline. See [the hosted checkout flow](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/hosted-checkout.md).
- **Linking an existing staff member to an SSO identity:** no claim may link by email and no operator command links by `(iss, sub)`, so a password member cannot move to SSO. A `staff link` subcommand is the obvious answer and is the maintainer's call. See [ADR-0030](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0030-staff-sign-in-federates-to-an-oidc-provider.md), decision 7.
- **Privacy and operator policy:** all decisions D1 to D13 remain open in [RFC-0002](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/rfc/0002-gdpr-policy-and-operator-decisions.md). Implement no answer without its named owner.

Back to [open decisions](open-decisions.md).
