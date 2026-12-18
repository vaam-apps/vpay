# Open decisions

These choices must not be made by default in code. A decision becomes an ADR once taken.

- **Merchant-token lifetime and revocation:** choose the `/v1` access-token TTL, the response to Authkestra's lack of a revocation endpoint, and the signing-key overlap that must cover the TTL. See [ADR-0009](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0009-dashboard-oidc-provider.md) and [the rotation runbook](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/runbooks/rotate-signing-key.md).
- **Merchant assertion and ingress controls:** whether `jti` values can be scoped per merchant, and how ingress rate-limits `/v1/oauth/token` and `/v1`. See [merchant-auth limits](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/merchant-auth/verification-and-limits.md).
- **Account-holder lookup controls:** the rate-limit shape, audit-log policy and a dedicated scope. See [account-holder lookup](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/account-holder-lookup.md).
- **Dashboard procedure adoption:** whether the dashboard replaces its cursor-paged `GET /dash/v1/payment_intents` with the offset-paged CrateStack procedure. See [dashboard status](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/dashboard/status-styling-and-demo.md).
- **Provider references:** whether `charges.provider_reference_id` must be unique.
- **SSRF address policy:** whether the egress guard must reject all of `2001::/23`, not only narrower reserved ranges.

More: [the rest](open-decisions-more.md). Back to the [roadmap](../../ROADMAP.md).
