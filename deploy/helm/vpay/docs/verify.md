# Verify the chart signature

```bash
IMAGE=ghcr.io/vaam-apps/charts/vpay:<VERSION>

cosign verify \
  --certificate-identity-regexp '^https://github\.com/vaam-apps/vpay/\.github/workflows/release\.yml@refs/tags/v.*$' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  "$IMAGE"
```

The identity is tightened to tags, since only a tag publishes a chart. **Nobody has run this command to success.**
`cosign download signature` finds a signature for `0.3.0`, but `cosign verify` was attempted once from an authoring
machine and could not reach sigstore's TUF CDN. So the certificate identity and Rekor entry are unchecked, and the
command is written from Fulcio's documented identity format.

Back to the [chart](../README.md).
