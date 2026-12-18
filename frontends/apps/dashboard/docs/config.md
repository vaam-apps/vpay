# Dashboard configuration

Read once at start, with bracket notation (`src/config/runtime.ts`).

- `VPAY_DASH_API`: everything. vpay's base URL as this server reaches it.
- `VPAY_DASHBOARD_CLIENT_ID`: signing in. `dashboard_client.client_id`.
- `VPAY_DASHBOARD_REDIRECT_URI`: signing in. One of `dashboard_client.redirect_uris`, byte for byte, never visited.
- `VPAY_DASHBOARD_SCOPE`: signing in. `dashboard_client.scope`.
- `VPAY_DASHBOARD_PUBLIC_ORIGIN`: optional. The origin a browser reaches this app on (the origin check).
- `VPAY_DASHBOARD_SSO_ISSUER`: optional. `staff_auth.sso.issuer` as written; single sign-on is offered only if set.

The three client values matter only where vpay serves `human_login`. When it does and one is missing, `/login` names it and
renders no form.

Back to the [dashboard](../README.md).
