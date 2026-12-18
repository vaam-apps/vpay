# The Flutter checkout plugin — `sdks/flutter/vpay_checkout_flutter` (18/18)

| Capability | `sdks/flutter/vpay_checkout_flutter` |
| --- | --- |
| A redirect confirm answering with no `next_action` polls directly, without ever opening a window | ✅ `a confirm answering with no next_action polls directly, without ever showing a window` |
| A sheet dismissed before any confirm was sent resolves `VpayCheckoutUnresolved`, never a synthesised `VpayCheckoutCanceled` | ✅ `before any confirm, resolves Unresolved — never canceled` |
| A sheet dismissed mid-payment (after confirm, intent still moving) polls before answering (D4) and resolves `VpayCheckoutPending`, never `VpayCheckoutCanceled` | ✅ `mid-payment (after confirm, still moving) resolves Pending — never canceled` |
| "Remember this number on this device" — opt-in, written only on a real accepted submit, 90-day TTL enforced on read, a "Forget" affordance, and no PIN ever stored | ✅ `read returns exactly what was remembered, for the matching rail`, `a record exactly at the 90-day boundary is still readable`, `a record one microsecond past the 90-day TTL is no longer readable`, `forget clears the record entirely`, `no PIN field exists anywhere on the record — RememberedMsisdnRecord carries only msisdn, railCode and rememberedAt` |
| Locale-aware amount presentation (grouping, zero-decimal currencies) built on Lane 1's no-float digit surgery, never `amount / 100.0` | ✅ `a zero-decimal currency (XAF) never gains a decimal point`, `never touches a float — digit surgery only, reusing money.dart` |
