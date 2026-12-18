# Your `Referrer-Policy` must send vpay your origin

vpay matches `document.referrer` against your registered `checkout_origins` and refuses when there is none. With
`no-referrer` or `same-origin` the popup gets **no** primary message, silently, and completes later through the
`success_url` fallback. Serve the opening page with `strict-origin-when-cross-origin` (the default; set it explicitly if a
proxy might be stricter) or `origin`. An `https` page opening an `http` checkout sends nothing under `strict-` policies,
so do not mix the two. `examples/shop` pins it with a test.

Back to the [frame](frame.md).
