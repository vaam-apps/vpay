# 0040: amendment (2026-12), the sheet is paged and drawn with Compose and SwiftUI

To [ADR 0040](0040-tauri-checkout-confirms-mobile-money-natively.md).

The product owner rejected the first sheet: one form, plain views, no icons.
What changes, and what does not:

- The core now emits one page per decision: choose a method, one page per field
  of that method, a review, the wait and the result (`core/src/wizard.rs`). All
  validation and wording stay in Rust; the field kinds are `phone`, `text`,
  `email`, `card_number`, `expiry` and `cvc`.
- Android draws with Jetpack Compose and Material 3 Expressive, iOS with
  SwiftUI. Neither owns logic. The seed colour comes from the app's `theme`,
  then the deployment's `branding.primary_color`.
- vpay serves the method icons: each rail of a browser session carries an
  `icon_url`, a default PNG vpay serves itself or the operator's override
  (`checkout.rail_icons`). The plugin bundles none.
- Unchanged: the config document, `presentation.mobile`, the bounded reads, the
  outcome contract and the no-secret-in-logs rule.
- Cost: the Android library now needs Kotlin 2 and pins a Compose pre-release
  (`material3:1.5.0-alpha16`), because the Expressive APIs are public only
  there while the apps this serves are on AGP 8.x and `compileSdk` 36.
