# What the deployment chooses

The sheet downloads `GET {checkout}/.well-known/vpay-checkout`, caches it 24 hours, and adapts. A failed fetch changes
how the sheet looks, never whether a payment can happen. The Helm value `checkout.config.presentation` sets:

- `presentation.mobile`: `native` (default) draws the sheet; `in_app` opens the hosted page in the in-app browser sheet (Custom Tab, `SFSafariViewController`).
- `presentation.web`: `popup` (default) or `new_tab`; needs `checkoutBaseUrl`.

The app's `presentation` option (`sheet` or `fullScreen`) only sizes the native sheet; it cannot override the deployment.
Desktop always opens the system browser.

The rest of the document:

- `branding.display_name`: the heading when the session names no merchant.
- `branding.logo_url`: the logo. PNG or JPEG, at most 128 KiB, https; SVG refused.
- `branding.primary_color`: the accent (`#RRGGBB`; else ignored).
- `branding.support_contact`: shown on the sheet and on a failure.
- `checkout.allowed_methods`: an operator floor. The call's `allowedMethods` can narrow it, never widen it.
- `checkout.features.page_memory`: offers "remember this number on this device" (90 days, written only after the server accepts the number).
- `checkout.public_base_url`: not used. Trusting a second origin named inside the document would let a poisoned document redirect later reads.

Back to [the sheet](../NATIVE.md).
