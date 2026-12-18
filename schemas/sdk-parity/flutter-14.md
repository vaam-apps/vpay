# The Flutter checkout plugin — `sdks/flutter/vpay_checkout_flutter` (14/18)

| Capability | `sdks/flutter/vpay_checkout_flutter` |
| --- | --- |
| The return machine (`src/sheet/return_screen.dart`, the Dart port of `return.ts`) is a separate reducer with no `confirm`-shaped transition — `ReturnPaymentIntent` carries no `client_secret` at all (D6) | ✅ `carries only status and lastPaymentError, nothing a confirm needs`, `an open session with a still-moving intent is "polling", carrying the previous notice` |
| The Dart port of `rails.ts`'s rail-support decision, rebuilt structural rather than per-code (D9) — flow and field kind decide, never `RailSpec.code`, so an unheard-of rail still renders | ✅ `a rail with an unknown flow is unsupported, with its code named`, `a rail the session offers but the operator excludes lands in unsupported`, `allowedMethods can only narrow, never add a rail the session did not offer` |
| The Dart port of `money.ts`'s no-float digit surgery (`toDecimalString`) and the zero-decimal currency table | ✅ `5000 at exponent 2 is "50.00" — not "50.0" or "50"`, `a negative amount keeps its sign in front of the digits`, `the six zero-decimal currencies are exponent 0` |
| The Dart port of `msisdn.ts`'s Cameroon MSISDN normaliser, NBSP and narrow-NBSP separators included | ✅ `every Cameroon mobile number begins with 6 — a 7 is refused`, `wrong digit count is refused, not truncated or padded`, `groups the canonical form the way a Cameroonian reads it` |
