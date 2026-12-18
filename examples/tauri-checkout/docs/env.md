# Environment variables

Optional form prefills, read by vite at **build** time and inlined into the bundle. Put them in a `.env.local` here.

- `VITE_VPAY_BASE_URL`: API base URL.
- `VITE_VPAY_PUBLISHABLE_KEY`: publishable key.
- `VITE_VPAY_SESSION_URL`: checkout session URL.

**Quote `VITE_VPAY_SESSION_URL`, every time.** The URL ends in `#<session secret>`, and vite's dotenv parser treats an
unquoted `#` as a comment, so the value is silently truncated and the app gets a URL with no fragment. Nothing warns. The
first iOS run against a real stack failed this way: `unresolved … invalid_request`, with nothing reaching `vpay-server`.

```bash
# WRONG: everything from the # onwards is discarded
VITE_VPAY_SESSION_URL=http://localhost:3080/c/cs_123?key=pk_test_x#cs_123_secret_abc
# RIGHT
VITE_VPAY_SESSION_URL="http://localhost:3080/c/cs_123?key=pk_test_x#cs_123_secret_abc"
```

A `VITE_` variable ends up in the shipped JavaScript. The session URL's fragment **is** a payer credential. It is
acceptable in this gitignored `.env.local` for a throwaway session, and never in anything you ship: the session is minted
server-side and handed to the app. A publishable key is not secret; a secret key, an API token and a session secret are.

Back to the [example](../README.md).
