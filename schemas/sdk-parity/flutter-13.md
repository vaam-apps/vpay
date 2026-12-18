# The Flutter checkout plugin — `sdks/flutter/vpay_checkout_flutter` (13/18)

| Capability | `sdks/flutter/vpay_checkout_flutter` |
| --- | --- |
| The server-driven rail spec (#186/#189) — `CheckoutSession.rails`: flow, label_key, display_name, and each field's typed kind | ✅ `parses a full push rail: flow, label_key, display_name and its one phone field`, `a redirect rail parses with an empty fields array and no display_name`, `a field type this SDK does not recognise decodes to RailFieldKindUnknown, never throws` |
| The payment screen state machine (`src/sheet/checkout_screen.dart`, the Dart port of `machine.ts`) — 14 screens, D9's refusal when no rail is supported | ✅ `a still-moving intent with zero supported rails is refused (D9)`, `more than one supported rail is select_rail`, `a processing intent is "waiting" with no rail named, even with several rails offered`, `requires_action offers to resume the redirect, never a false wait`, `requires_action with no redirect url falls back to waiting` |
| The poll's terminal rule, ported into the screen machine — bare `requires_payment_method` is never terminal | ✅ `intent_updated on confirming with a non-terminal intent becomes waiting, carrying the rail`, `a second intent_updated after forwarding does nothing` |
