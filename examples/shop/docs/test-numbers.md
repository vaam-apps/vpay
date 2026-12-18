# Test numbers

Each is a valid Cameroon mobile number to a phone parser (`67x` MTN, `69x` Orange), and means something only because the
demo stack's WireMock stubs are configured to answer it
(`backends/tests/conformance/wiremock/mtn/mappings/demo-outcomes.json` and the Orange counterpart). **No branch on these
values exists in vpay, this shop or either adapter**, and against a real rail they do nothing.

They are real numbers because `resolve_payer_fields` validates phones server-side, so a fake prefix gets vpay's own `400`
before the rail is asked.

`src/lib/test-numbers.ts` holds the same tables, and `src/lib/test-numbers.test.ts` fails if these pages and that module
disagree in either direction.

- [MTN MoMo](mtn.md): a push rail, the number is typed on vpay's page.
- [Orange Money](orange.md): a redirect rail, the number is typed on the rail's page.

## Notch Pay: none, on purpose

`notchpay` is a third linked rail. No stack here enables it (`config/application.yml` carries its block commented out), so a
table would promise outcomes nobody can reach. Its WireMock stub steers by charge reference, not phone number, and
Notch Pay's real sandbox (steered by last digits, `…000000` success to `…000004` canceled) has never been called from
here. `SHOP_PAYMENT_METHOD_TYPES=notchpay` works against a deployment that enables it. Read
[adapter-notchpay](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/adapter-notchpay.md), "Production risks", before using real keys.

Back to the [shop](../README.md).
