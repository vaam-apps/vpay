# Getting started

1. **Add the package.** Nothing to add to `AndroidManifest.xml` or `Info.plist`.

   ```yaml
   dependencies:
     vpay_checkout_flutter:
       path: ../path/to/sdks/flutter/vpay_checkout_flutter # not published yet
   ```

2. **Your server creates the session** and returns its `url`. A merchant credential on a payer's device has left your
   control, so the app never does it. The `url`'s fragment is the session's `client_secret`; treat it like one.

   ```jsonc
   { "url": "https://checkout.vpay.example/c/cs_abc123?key=pk_test_…#cs_abc123_secret_…" }
   ```

3. **Open the sheet.**

   ```dart
   import 'package:vpay_checkout_flutter/vpay_checkout_flutter.dart';

   final VpayCheckoutResult result = await showVpayCheckoutSheet(
     context,
     sessionUrl: sessionUrl,
     baseUrl: 'https://api.vpay.example',
     publishableKey: 'pk_test_…',
     merchantName: 'Njangi Store',
   );
   ```

A native bottom sheet rises over your app. It returns when the outcome is known, not when the payer closes the sheet: it
confirms, then polls `GET /v1/browser/payment_intents/{id}` until a terminal state or the budget runs out. Rails that need
the rail's own site (Orange Money) hand off to a browser sheet and come back; the server's rail spec decides that.
`showVpayCheckoutSheetRoute` is the same as a full-screen route.

Test it on the [demo stack](demo.md). Next: [outcomes](outcomes.md). Back to the [package](../README.md).
