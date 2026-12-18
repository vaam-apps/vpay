# The native sheet: inputs, close and privacy

Back is one page back. The close circle, system back, a tap outside and a swipe down are one `cancel`: before Pay it ends
the sheet, afterwards the core asks "Stop waiting?" first. Card details are never kept: a card page clears when the payer
returns to it. Only a phone number can be remembered, and only when the deployment's `page_memory` is on. A card number
is in its own page's view while typed, in no other view; a security code in none.

Inputs: `selectMethod`, `setField`, `setRemember`, `openCountries`, `searchCountries`, `pickCountry`, `change`, `next`,
`back`, `pay`, `cancel`, `close`, `tick`, `keepWaiting`, `stopWaiting`, `tryAgain`, `otherMethod`. Views: `loading`,
`chooseMethod`, `field`, `country`, `review`, `confirming`, `waiting`, `bankCheck`, `done`. See `core/src/wizard.rs` and
`flow.rs`.

Back to [the pages](pages.md).
