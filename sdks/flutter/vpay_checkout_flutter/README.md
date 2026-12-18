# vpay_checkout_flutter

Opens vpay's hosted checkout page in the payer's **browser** (a bottom-sheet Custom Tab on Android, a detented
`SFSafariViewController` on iOS) and answers a typed `VpayCheckoutResult` once the payment intent settles.

Design: [flutter-plugin](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/plans/2026-09-13-flutter-plugin.md). Decisions: [ADR-0021](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0021-flutter-checkout-plugin.md).

## Pages

- [Getting started](docs/start.md)
- [Handle every outcome](docs/outcomes.md)
- [Customising the sheet](docs/customise.md) and [its limits](docs/limits.md)
- [Platform hosts](docs/hosts.md)
- [Credentials and redaction](docs/redaction.md)
- [App Store and Play policy](docs/policy.md): read before shipping

This package never holds a merchant token, a private key or an `Authorization` header: only a publishable key and one
session's short-lived credentials from the `url` your server returned. `POST /v1/checkout/sessions` stays on your server.

The guide for people is at [vpay-oss.vaam.store](https://vpay-oss.vaam.store). SDK support: [parity](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/sdks/parity.md).
