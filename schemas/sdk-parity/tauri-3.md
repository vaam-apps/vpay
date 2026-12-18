# The Tauri checkout plugin — `sdks/tauri/tauri-plugin-vpay-checkout` (3/19)

| Capability | `sdks/tauri/tauri-plugin-vpay-checkout` |
| --- | --- |
| **D4 — a dismissal polls before it reports**, on the same loop and a shorter budget | ✅ `a dismissal with a succeeded intent reports succeeded, not canceled`, `a dismissal with an intent still in flight after the short poll reports pending, not canceled`, `a dismissal with a genuinely canceled intent reports canceled`, `a dismissal runs the same loop as a reached stop URL, only shorter`, `a dismissal with a still-processing intent resolves to pending` |
| The terminal rule — bare `requires_payment_method` is not terminal, and a later poll is the one that answers | ✅ `requires_payment_method with a last_payment_error reports failed with the rail code`, `a bare requires_payment_method keeps polling rather than reporting failed`, `an intent that settles on a later poll is reported from that poll, not the first`, `a poll that itself errors resolves unresolved with the typed error` |
| An intent whose id is not the pre-flight's is `unresolved`, never `succeeded` | ✅ `a succeeded intent with a different id is unresolved, never succeeded` |
