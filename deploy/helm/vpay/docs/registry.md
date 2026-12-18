# Install a released chart from the registry

Every `v*` tag publishes the chart to `oci://ghcr.io/vaam-apps/charts/vpay` (`publish-chart` in
`.github/workflows/release.yml`; [release](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/runbooks/release.md), section 8). There is deliberately no `edge` chart, so
between releases only a local checkout installs it. `helm search` finds nothing: an OCI registry has no `index.yaml`.

```bash
# Chart.yaml's `version:`, not the app version or the git tag. release-please moves it with the tag.
VERSION=0.3.0

helm show chart oci://ghcr.io/vaam-apps/charts/vpay --version "$VERSION"
helm show values oci://ghcr.io/vaam-apps/charts/vpay --version "$VERSION"
helm upgrade --install vpay oci://ghcr.io/vaam-apps/charts/vpay --version "$VERSION" \
  -f my-values.yaml
```

Version history: `0.2.1` was deleted from GHCR on 2026-09-20 (mislabelled and unsigned; `cosign sign` failed
`UNAUTHORIZED` in the `v0.2.2` run). `0.3.0` is the first release that published and signed cleanly.

See also [verify the chart signature](verify.md). Back to the [chart](../README.md).
