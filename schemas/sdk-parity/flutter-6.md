# The Flutter checkout plugin — `sdks/flutter/vpay_checkout_flutter` (6/18)

| Capability | `sdks/flutter/vpay_checkout_flutter` |
| --- | --- |
| The window's one event cannot be lost, and a window that never opens is a typed result, not a throw | ✅ `an outcome reported after show() resolves is still received, though the stream is broadcast`, `a window that closes without reporting an outcome resolves unresolved rather than hanging`, `resolves unresolved with a fixed message that never quotes the thrown value` |
| D6's insecure-base opt-in reaches the platform host instead of being hard-coded | ✅ `allowInsecureUrl mirrors allowInsecureBaseUrl instead of being hard-coded false`, `and stays false for an https base, which is every non-demo deployment`, `forwards allowInsecureUrl true unchanged` |
| A 200 whose `object` is right but whose body is not decodable is an error, never a thrown `TypeError` | ✅ `a payment intent missing a required key answers unexpected_response instead of throwing`, `a checkout session missing a required key answers unexpected_response instead of throwing`, `a session whose expanded payment_intent is broken fails the session read, not the poll later` |
| Tests run by `cargo xtask test-flutter`, gated by `cargo xtask ci` | ⛔ 2026-09-13 — `install-flutter`/`analyze-flutter`/`test-flutter` exist (Lane B) but none is in `cargo xtask ci` (D-M3): a Flutter SDK in the CI image and the `vpay-ci` VM is a prerequisite this repository does not have yet. Every count in this row is a human running `cargo xtask test-flutter` by hand. Owner: SDK maintainers |
