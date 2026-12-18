# The Flutter checkout plugin — `sdks/flutter/vpay_checkout_flutter` (15/18)

| Capability | `sdks/flutter/vpay_checkout_flutter` |
| --- | --- |
| The Dart port of `failures.ts`'s `providerReason` — capped at 300 chars, control characters stripped, shown beside the translated failure rather than instead of it | ✅ `C0 control characters (e.g. NUL, a bell) are stripped`, `the Unicode line separators are stripped`, `a message at exactly the cap is untouched` |
| Jittered polling (`client.ts`'s `[0.75, 1.25] × interval` ladder) — deterministic given an injected RNG, so payers do not poll in lockstep | ✅ `a source that always answers 0.0 gives the minimum, 0.75×`, `two different draws from the same source answer two different delays — payers do not poll in lockstep`, `a budget already at or below zero answers Duration.zero without drawing further delay` |
| No rail code branched on anywhere in `lib/` — checked mechanically against the source tree, not merely asserted (#189) | ✅ `MUTATION PROOF: no lib/ source file branches on a rail code literal` |
| The native checkout sheet (`VpayCheckoutSheet`, `showVpayCheckoutSheet`/`showVpayCheckoutSheetRoute`) renders MTN's push form and Orange's redirect prompt from the server's own `rails`, inheriting `ThemeData` (#189 Lane 2) | ✅ `renders the loading screen, then the msisdn form for one supported rail` |
