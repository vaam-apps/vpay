# Security gaps

`schemas/security-inventory.yaml` tracks each gap in the security controls, and `verify-security-inventory` checks that the
docs cite each gap's issue.

Open:

- `GAP-56`: account-holder lookup audit and rate limiting controls. [#56](https://github.com/vaam-apps/vpay/issues/56)
- `GAP-151`: formal secure SDLC policy and vulnerability remediation evidence. [#151](https://github.com/vaam-apps/vpay/issues/151)
- `GAP-152`: hardened privileged access and cryptographic key lifecycle. [#419](https://github.com/vaam-apps/vpay/issues/419)
- `GAP-152-DUAL-CONTROL`: break-glass has no second approver, no authenticated operator identity and no journal of refused attempts. [#418](https://github.com/vaam-apps/vpay/issues/418)
- `GAP-153`: repeatable backup and disaster-recovery restore drills. [#153](https://github.com/vaam-apps/vpay/issues/153)
- `GAP-154`: centralized security logging, SIEM ingestion and incident evidence. [#154](https://github.com/vaam-apps/vpay/issues/154)
- `GAP-CALLBACK-VERIFICATION`: MTN and Orange callbacks are not verified; Notch Pay has no per-account secret. RFC-0014, in the private records.

Closed:

- `GAP-103`: web dependency audit allowlist and ignored advisories. [#103](https://github.com/vaam-apps/vpay/issues/103)
- `GAP-152-BREAK-GLASS`: break-glass access was not time-bounded or auditable. [#152](https://github.com/vaam-apps/vpay/issues/152)

Back to the [roadmap](../../ROADMAP.md).
