# Roadmap

What vpay has not built yet, and the choices its maintainers have not made.
The older plans and the status history are in the maintainers' private records.

## Not built yet

Each item is a `ProviderError::NotImplemented` token that shipping code
returns. [schemas/not-implemented.md](schemas/not-implemented.md) lists them,
and `verify-status` checks that list against the code.

- `orange_money::refund`: an Orange refund is an outbound transfer, and no
  Orange transfer API is documented here.
- `notchpay::refund`: Notch Pay's refund request carries no idempotency key, so
  a re-sent refund could pay twice.

## Security gaps

`schemas/security-inventory.yaml` tracks each gap in the security controls,
and `verify-security-inventory` checks that this page cites each gap's issue.

| Gap                         | What is missing                                                                                           | Status | Issue                                                |
| --------------------------- | --------------------------------------------------------------------------------------------------------- | ------ | ---------------------------------------------------- |
| `GAP-56`                    | Account-holder lookup audit and rate limiting controls                                                    | open   | [#56](https://github.com/vaam-apps/vpay/issues/56)   |
| `GAP-151`                   | Formal secure SDLC policy and vulnerability remediation evidence                                          | open   | [#151](https://github.com/vaam-apps/vpay/issues/151) |
| `GAP-152`                   | Hardened privileged access and cryptographic key lifecycle                                                | open   | [#419](https://github.com/vaam-apps/vpay/issues/419) |
| `GAP-152-DUAL-CONTROL`      | Break-glass has no second approver, no authenticated operator identity and no journal of refused attempts | open   | [#418](https://github.com/vaam-apps/vpay/issues/418) |
| `GAP-153`                   | Repeatable backup and disaster-recovery restore drills                                                    | open   | [#153](https://github.com/vaam-apps/vpay/issues/153) |
| `GAP-154`                   | Centralized security logging, SIEM ingestion and incident evidence                                        | open   | [#154](https://github.com/vaam-apps/vpay/issues/154) |
| `GAP-CALLBACK-VERIFICATION` | MTN and Orange callbacks are not verified; Notch Pay has no per-account secret                            | open   | RFC-0014, in the private records                     |
| `GAP-103`                   | Web dependency audit allowlist and ignored advisories                                                     | closed | [#103](https://github.com/vaam-apps/vpay/issues/103) |
| `GAP-152-BREAK-GLASS`       | Break-glass access is not time-bounded or auditable                                                       | closed | [#152](https://github.com/vaam-apps/vpay/issues/152) |

## Open decisions

These choices must not be made by default in code. A decision becomes an ADR
once it is taken.

- **Merchant-token lifetime and revocation:** choose the `/v1` access-token TTL.
  Choose the response to Authkestra's lack of a revocation endpoint, and the
  signing-key overlap that must cover that TTL. See
  [ADR-0009](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0009-dashboard-oidc-provider.md) and
  [the signing-key rotation runbook](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/runbooks/rotate-signing-key.md).
- **Merchant assertion and ingress controls:** decide whether `jti` values can
  be scoped per merchant and how ingress rate limits `/v1/oauth/token` and
  `/v1`. See [merchant-auth limits](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/merchant-auth/verification-and-limits.md).
- **Account-holder lookup controls:** decide the rate-limit shape, audit-log
  policy, and dedicated scope for the lookup endpoint. See
  [account-holder lookup](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/account-holder-lookup.md).
- **Dashboard procedure adoption:** decide whether the dashboard frontend
  should replace its cursor-paged `GET /dash/v1/payment_intents` read with the
  offset-paged CrateStack procedure. See
  [dashboard status](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/dashboard/status-styling-and-demo.md).
- **Provider references:** decide whether `charges.provider_reference_id` must
  be unique.
- **SSRF address policy:** decide whether the egress guard must reject all of
  `2001::/23`, rather than only narrower reserved ranges.
- **Checkout configuration failure:** decide whether `checkout_not_configured`
  should map to `503`; this changes the error-category policy in
  [ADR-0011](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0011-error-modelling.md).
- **Checkout deployment boundary:** decide whether `checkout.public_base_url`
  uses a separate host or a path under the API host. Decide whether a checkout
  session may create a PaymentIntent inline. See
  [the hosted checkout flow](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/hosted-checkout.md).
- **Linking an existing staff member to an SSO identity:** no claim may link by
  email, and no operator command links by `(iss, sub)`. So a password member
  cannot move to SSO. A `staff link` subcommand is the obvious answer and is the
  maintainer's call. See
  [ADR-0030](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0030-staff-sign-in-federates-to-an-oidc-provider.md) decision 7.
- **Privacy and operator policy:** all decisions D1-D13 remain open in
  [RFC-0002](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/rfc/0002-gdpr-policy-and-operator-decisions.md). Do not implement
  an answer without its named owner.
