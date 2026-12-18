# Signed requests

vpay matches Stripe's object model, idempotency rules and webhook signatures.
Authentication is where it differs.

`/v1` accepts no API key and no token. Every request is a signed message
(COSE_Sign1, Ed25519), and vpay signs every answer.

The merchant SDKs sign for you. For the wire details, see
[the API pages](api/README.md).
