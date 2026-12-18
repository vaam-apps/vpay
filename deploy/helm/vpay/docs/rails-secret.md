# The rails Secret

It holds ten keys today: `MERCHANT_WEBHOOK_SECRET`, `MTN_API_KEY`, `MTN_API_USER`, `MTN_SUBSCRIPTION_KEY`,
`MTN_DISBURSEMENT_API_KEY`, `MTN_DISBURSEMENT_API_USER`, `MTN_DISBURSEMENT_SUBSCRIPTION_KEY`, `ORANGE_CLIENT_ID`,
`ORANGE_CLIENT_SECRET`, `ORANGE_MERCHANT_KEY`, and the list grows. The three `MTN_DISBURSEMENT_*` may be empty but must
be present: unset is exit 78. Rotation: [rotate-rail-credentials](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/runbooks/rotate-rail-credentials.md).

Back to the [chart](../README.md).
