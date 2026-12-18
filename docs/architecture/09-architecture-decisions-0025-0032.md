# 9. Architecture decisions: 0025 to 0032

- 0025: A checkout session's customer is written onto a customer-less intent. Accepted.
- 0026: The database's clock schedules jobs. Accepted (2026-10-08).
- 0027: Customer erasure also reaches payments through a checkout session. Accepted.
- [0028](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0028-a-spent-jti-outlives-the-validators-leeway.md): A spent client-assertion `jti` outlives the validator's leeway. Accepted.
- 0029: Card and bank providers as adapters, and payment-method routing. Accepted in part.
- [0030](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0030-staff-sign-in-federates-to-an-oidc-provider.md): Staff sign-in federates to an OpenID Connect provider. Superseded by 0036; restored under 0037 decision 8.
- [0031](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0031-a-status-read-authenticated-by-a-server-side-key.md): A status read authenticated by a key the deployment keeps server-side. Accepted.
- 0032: A rail-issued reference is committed before the prompt. Accepted (2026-10-23).

Back to the [index](09-architecture-decisions.md).
