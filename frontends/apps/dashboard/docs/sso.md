# Single sign-on

Offered when vpay serves `human_login`, `GET /dash/v1/staff/sso` says `enabled: true` and `VPAY_DASHBOARD_SSO_ISSUER` is set.
`/login` then draws a button under the email question. If the status read fails it says "Single sign-on could not be
checked" and keeps the password question; it never hides the button silently.

- `POST /api/auth/sso/start` (origin-checked) asks vpay to start a flow, stores the pending token in `__Host-vpay_dash_sso_pending` (ten minutes) and `303`s to the provider's URL, **only if** it is `https` (`http` for loopback), on the origin of `VPAY_DASHBOARD_SSO_ISSUER`, with no userinfo and no fragment.
- `GET /api/auth/sso/callback` takes exactly one `code` and one `state`, stops on an `error` parameter before vpay is called, and on `signed_in` replaces the session cookie (asking vpay to revoke the old one, best effort) and clears the pending one. It may take 25 seconds, not five, because vpay calls the provider inside it. Every other outcome lands on `/login?sso=failed`. There is no `return_to`. Both routes send `Cache-Control: no-store` and `Referrer-Policy: no-referrer`.
- **`staff_auth.sso.redirect_uri` must end in `/api/auth/sso/callback`**, on this app's public origin, and the provider's client must list it. It is not `dashboard_client.redirect_uris`, which is never visited.

Back to the [dashboard](../README.md).
