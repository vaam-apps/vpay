# The pages

- `/login`: the work email, then the password.
- `/login/totp`: the six-digit code. A first sign-in also shows the QR code (the typed key is in a bottom sheet).
- `/login/password`: while the one-time password is in force: current, new, new again.
- `/`: the account page (who, which merchant, Sign out), or why vpay would not mint a token.
- `/signed-out`: a route handler that forgets a dead session cookie, then `/login`.
- `/healthz`: "Next is answering"; probes nothing.

**A signed-in person vpay will not mint a token for** (an account on another merchant than the dashboard is bound to) sees
"Signed in, but not authorised" at `/`, with vpay's sentence, the request id and Sign out. It is a page, not a redirect,
because the session is good and every redirect from it leads back to `/` (`StaffGate`'s `refused`,
`src/components/mint-refused.tsx`). A sign-out vpay did not confirm keeps the cookie and says so; the button still works.
Every call to vpay has a five-second deadline (`src/server/dash-fetch.ts`), and a timeout is an outage, never "paired key".

Continued: [how the screens are built](screens.md). Back to the [dashboard](../README.md).
