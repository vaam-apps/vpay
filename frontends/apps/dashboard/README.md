# `@vpay/dashboard`

The staff dashboard. Its intended scope is [dashboard](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/dashboard.md); this file covers what the app does **today** and
how a screen is built.

**Today it signs a staff member in with a password and an authenticator code and lands on a page that says who they are.**
Nothing reads `/dash/v1` yet (VP-6b). It signs in **only where
vpay serves `human_login`** ([ADR-0037](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0037-authentication-methods-are-deployment-configuration.md)). Since VP-6a
([ADR-0036](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0036-the-console-is-a-signed-message-under-a-paired-key.md)) a deployment that does not is signed with a paired
P-256 key, which this app cannot do until VP-6b.

`/login` reads `GET /.well-known/vpay-auth` on every render:

- vpay could not be asked: "Sign-in is not reachable", with the request id.
- `human_login` not served: "This console signs in with a paired key", no field.
- Served, client values missing: the variable names to set, no form.
- Served, configured: the first question.

## Pages

- [The pages](docs/pages.md) and [how the screens are built](docs/screens.md)
- [How it signs in](docs/signin.md) and [configuration](docs/config.md)
- [Single sign-on](docs/sso.md)
- [Against a running stack](docs/e2e.md)
- [What is kept](docs/rules.md) and [the rules](docs/rules-list.md)
- [Testing this app](docs/testing.md)

The BFF, `middleware.ts` and Refine auth are deleted and stay so.
