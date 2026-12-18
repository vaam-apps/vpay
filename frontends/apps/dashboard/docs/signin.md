# How it signs in, and configuration

The app is the OAuth client and runs the code leg in its own process (ADR-0017 decision 4). The session token lives in an
httpOnly, Secure, `SameSite=Lax` cookie on this app's origin (`__Host-vpay_dash_session`, no `Domain`, 12 hours; the
[cookie needs a secure origin](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/dashboard-auth/human-login.md#the-cookie-needs-a-secure-origin)).
The `/dash/v1` access token is minted by running `GET /oauth/authorize` and `POST /oauth/token` from the session, with PKCE
S256, an exact `redirect_uri` and a checked `state`, and read back off the session row on every render. **There is no refresh
grant**: a token at 80% of its life is replaced by running the request again. `dashboard_client` is public; no secret exists.

`src/server/dash-fetch.ts` is the one function that builds a request to vpay. It attaches **one** credential (a session
header, a bearer, and from VP-6b a signed console key) and copies nothing from the browser's request. A request with both
a signature and an `Authorization` header is `400` at vpay. Which wins when a browser holds a session and a key is VP-6b's call.

Continued: [dashboard configuration](config.md). Back to the [dashboard](../README.md).
