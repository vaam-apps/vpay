# Against a running stack

`frontends/tests/e2e/cypress/e2e/dashboard-human-login.cy.ts` drives this app in a real browser against `compose.e2e.yml` +
`compose.demo.yml`. CI's `e2e (compose)` job runs it, and its first run passed 7 of 7
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/status/verification/2026-10-30-vpa5c-dashboard-e2e.md)).

- **Reach the app on `localhost`.** The cookies are `__Host-` and `Secure`; over `http` a browser stores them only on a secure context, which `localhost` is and `http://dashboard:3000` is not.
- **The stack sets the three client variables, not the issuer.** `compose.e2e.yml` matches them to the overlay's `dashboard_client`. With no `VPAY_DASHBOARD_SSO_ISSUER` there is no button and no single sign-on case.
- **The member's password is a file.** `cargo xtask demo-staff` keeps the one-time password in `.e2e/<project>/staff-password.txt`; the spec gets the path, never the value.
- **On Kubernetes** the chart renders the four variables from `dashboard.clientId`, `redirectUri`, `scope` and `ssoIssuer` ([the chart](../../../../deploy/helm/vpay/README.md)).

An axe pass runs on each sign-in screen (WCAG A and AA, not `color-contrast`; `src/a11y.test.tsx` and Storybook own the rest).

Back to the [dashboard](../README.md).
