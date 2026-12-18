# The browser surface — `@vaam-apps/vpay-stripe-js` (9/10)

| Capability | `sdks/stripe-js` |
| --- | --- |
| `notifyCheckoutOpener` — the popup half, which posts to a named origin and never to `'*'`, and is inert without an opener | ✅ `posts vpay:complete to the opener's origin and closes the window`, `never posts to '*', even when the caller names another origin`, `does nothing and answers false when the page has no opener`, `leaves the window open when the caller asks it to`, `refuses to post without a session id`, `delivers the return page's message to the opener's onComplete` |
| The popup surface driven by a **real browser** | ⛔ 2026-09-06 — every window in `src/popup.test.ts` is a stub, because jsdom implements neither `window.open` nor cross-window `postMessage`. `examples/shop`'s popup mode was exercised by hand against the demo stack and no Cypress spec covers it, so "a real browser opens a real window and the return page reaches the opener" is unproven here. Owner: SDK maintainers |
