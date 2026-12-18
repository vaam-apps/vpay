# App Store and Play policy

Raised by the maintainer: "won't apple flag us? Even if we're using a browser, technically we're still in app right?"

**The rule keys on what is sold, not where the payment UI lives.** A browser sheet and an in-app web view are treated
alike by both stores.

- **A physical good, or a service consumed outside the app.** Apple's guideline **3.1.3(e)** requires a method other than in-app purchase ("such as Apple Pay or traditional credit card entry"). This plugin is such a method. Play Billing is for digital items only.
- **Unlocking something within the app** (a subscription, credits, levels, premium content, a digital gift card). Apple's **3.1.1** requires In-App Purchase, and a vpay checkout for any of it is a rejection.
- **The trap.** A browser does not move a digital-goods app out of 3.1.1. Under **3.1.1(a)**, outside the US storefront an app "may not include buttons, external links, or other calls to action that direct customers to purchasing mechanisms other than in-app purchase" without a region-limited StoreKit entitlement. For digital goods, opening a browser can itself be the violation.

This is a reading of the guidelines on 2026-09-13, not legal advice or a review outcome; reviewers decide case by case and
the rules move. Fuller quotes and sources: [mobile-checkout](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/mobile-checkout.md).

Back to the [package](../README.md).
