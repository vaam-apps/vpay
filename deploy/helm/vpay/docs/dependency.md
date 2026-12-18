# The chart as a dependency of another chart

A wrapper chart can list this one under `dependencies:`. Helm hands the parent's `global` values to every subchart and
validates them against its `values.schema.json`, so the schema lists `global` (an object, any keys). **`global` has no
effect here**: nothing reads `.Values.global`. Configure vpay from the parent under the `vpay:` key. Every other unknown
key, top level or under `vpay:`, is refused.

`deploy/helm/fixtures/wrapper` is a parent chart depending on this one by `file://` path and setting `global`;
`cargo xtask helm-check` lints and renders it. Nobody has installed the published OCI chart as a dependency from a
registry.

Back to the [chart](../README.md).
