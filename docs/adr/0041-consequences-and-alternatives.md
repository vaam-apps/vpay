# 0041: context, consequences and alternatives

The decision is in [ADR 0041](0041-tauri-checkout-shows-the-bank-page-inside-the-sheet.md).

## Context and problem statement

ADR 0023 D5 keeps every payment page out of a web view, so the embedding app cannot read it. ADR 0040 made the sheet native, but a card the bank asks to confirm (3-D Secure) still needs the bank's own page. The owner asked for it inside the sheet, never in an external browser.

## Consequences

- Bad: the one-time code the payer types into the bank's page now lives in the
  app's process. The embedding app could reach it; a Custom Tab or
  `SFSafariViewController` page it could not. The gate limits where the page
  can go, not who can read it.
- Bad: Android's cookie jar is shared with the host's web view, so cleanup is
  best effort.
- Bad: Kotlin, Swift and Rust hold the same rules, kept together only by the
  shared table. The Swift copy has no test yet.
- Good: the payer never leaves the sheet, and the result returns by itself.

## Alternatives considered

- **Custom Tabs and `SFSafariViewController`.** They keep the page out of the
  app's process, but they leave the sheet, give the app no way to see the
  return URL except a deep link, and cannot show the sheet's own bar and note.
  The owner chose the in-app page.
- **Leave a redirect `unavailable`.** Safe, and no card payment that needs a
  bank check completes.
