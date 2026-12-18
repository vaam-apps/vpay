# The frame and what crosses it

The iframe's `src` is `{checkoutBaseUrl}/e/{cs_id}?key={pk}#{client_secret}`. The publishable key is in the query because
vpay's page needs it server-side to derive `frame-ancestors` for your origin. The session secret is in the **fragment**,
which no browser sends to a server (D6).

Three messages come back, each acted on only when `event.origin` equals `new URL(checkoutBaseUrl).origin` **and**
`event.source` is this frame:

- `{ type: 'vpay:resize', height }`: sets the frame height. Until the first one the frame is `0px` tall.
- `{ type: 'vpay:complete', session, status }`: calls `onComplete`. Both members must be strings or it is ignored.
- `{ type: 'vpay:redirect', url }`: `window.top.location.assign(url)`, the redirect rail's hand-off. Refused unless `url` is an absolute `http(s)` URL.

This package posts nothing into the frame. The frame is sandboxed
`allow-scripts allow-same-origin allow-forms`, without `allow-top-navigation`, which is why the redirect hand-off is a
message your page acts on.

See also [the `Referrer-Policy` rule](referrer.md). Back to the [package](../README.md).
