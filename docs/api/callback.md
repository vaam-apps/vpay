# `/provider/{code}/callback`: rail callbacks

Public and unauthenticated by necessity. A callback **never changes charge or intent state**: it only pulls that charge's
poll job forward, so the status read decides ([reconciler](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/reconciler.md)). No rail has called it yet.

`POST` only. It resolves the adapter by `code`, `parse_callback`s the body, finds the charge by its rail reference, then in
one transaction runs `enqueue_in_tx` (`ON CONFLICT DO NOTHING`; it inserts a poll job if the charge's was deleted or
finished) and `pull_forward_in_tx` (`UPDATE jobs SET run_at = now()`).

- Unknown rail code: `404`, byte-identical to the router's fallback.
- Unparseable body: `400`. Body bound: 16 KiB.
- Unknown reference: `202`. A different answer would be an oracle for which references exist.
- Accepted: `202`.
- `GET`: axum's bare `405`, not the Stripe envelope.

Neither rail signs a callback, so it is a hint on both. MTN sends a callback once and never retries
([docs](https://momodeveloper.mtn.com/api-documentation/callback)); no Orange source says either way. Every parsed body was
transcribed from `docs/flows/adapter-*.md` by this repository's tests.
