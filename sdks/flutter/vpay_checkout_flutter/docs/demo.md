# Test against the demo stack

`compose.demo.yml` serves plain HTTP, which `BrowserClient` refuses unless you opt in by name (never inferred from a debug
build): `VpayCheckout(baseUrl: 'http://localhost:8080', publishableKey: 'pk_test_…', allowInsecureBaseUrl: true)`.

`example/` is a runnable app; prefill its fields at build time:

```bash
flutter run \
  --dart-define=VPAY_BASE_URL=http://localhost:8080 \
  --dart-define=VPAY_PUBLISHABLE_KEY=pk_test_… \
  --dart-define='VPAY_SESSION_URL=http://localhost:3080/c/cs_…#cs_…_secret_…'
```

Back to the [package](../README.md).
