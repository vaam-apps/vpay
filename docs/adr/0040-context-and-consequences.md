# 0040: context

The decision is in [ADR 0040](0040-tauri-checkout-confirms-mobile-money-natively.md).

## Context and problem statement

ADR 0023 sends every Tauri payer to vpay's hosted checkout page in a browser: a
partial Custom Tab on Android, a detented `SFSafariViewController` on iOS, a
pop-up on the web, the default browser on desktop. Two facts make that wrong on
a phone. The payer of a mobile-money push needs a phone number and nothing else,
so a hosted page adds a browser, cookies and a context switch for no gain. And
the owner's direction for the SDK is native UI on mobile, with the deployment
(not the calling app) choosing how a checkout is presented.

vpay's browser surface already lets a client without any merchant credential do
what the hosted page does: read a checkout session, confirm its payment intent
with a mobile-money rail and a phone number, and read the intent's status. Each
call carries the publishable key and a client secret
(`backends/crates/vpay-api/src/browser/mod.rs`).

Next: [consequences](0040-consequences.md). Back to [ADR 0040](0040-tauri-checkout-confirms-mobile-money-natively.md).
