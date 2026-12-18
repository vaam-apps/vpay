# The native sheet: pages

One decision per page, all driven by the core. Every page has a drag handle, a top bar (Back only when a page precedes,
and Close), the order strip (merchant, item, amount), a heading, the content and one 64dp pill. The step is in the
supporting line ("Step 1 of 3. ..."): no step bars, no labels above inputs.

1. **Choose a method.** Skipped when the session offers one.
2. **One page per field**, number keypad open. Kinds: `phone`, `text`, `email`, `card_number`, `expiry`, `cvc`; an unknown kind is drawn as text. Each is checked in Rust before Continue.
   - Phone: one field with a country button that opens the country page (search, current one checked). Grouped as typed (`6 70 12 34 00`). Only Cameroon is charged today (`core/src/msisdn.rs`). Countries are `COUNTRIES` in `core/src/phone.rs`.
   - Card number: grouped by brand (Visa, Mastercard 4-4-4-4; Amex 4-6-5).
   - Expiry: two cells with a slash. Security code: one masked cell per digit (three, four for Amex).
3. **Review.** A Change on each row. "Remember this number" is a switch here. A card shows as `Visa ···· 4242` and expiry, never its code.
4. **Approve** (waiting). A local time-left tick, and a "No prompt?" row only when vpay sends the rail's `ussd` fallback. Cancel opens "Stop waiting?" ("Stop waiting" or "Keep waiting").
5. **Result.** Paid, or Not paid with Try again and Use another method. A card is typed again; a phone goes back to review.

See [input, close and privacy rules](input.md). Back to [the sheet](../NATIVE.md).
