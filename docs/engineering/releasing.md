# Releasing

Nobody hand-edits a version. Every merge to `master` updates a standing `chore: release X.Y.Z` pull request; merging it
creates the `vX.Y.Z` tag, which triggers `release.yml`'s `type=semver` path.

**Why not bump by hand.** `deny.toml`'s `[bans] wildcards = "deny"` forces every internal Cargo dependency to carry
`version = "X.Y.Z"` beside its `path`. A bare `"0.1.0"` is `^0.1.0`, and a 0.x caret range does not cross a minor boundary, so
moving `[workspace.package].version` to `0.2.0` fails to resolve:

```text
error: failed to select a version for the requirement `vpay-core = "^0.1.0"`
candidate versions found which didn't match: 0.2.0
```

Fourteen such pins exist (eleven in the root manifest; three in `vpay-api`, `vpay-worker` and `backends/tests/integration`).
All nineteen version lines this repository owns carry an `x-release-please-version` comment, and `cargo xtask
verify-versions` fails if one is missing, including on a **new** internal dependency.

**Not bumped:** every `0.0.0` private package, and the Flutter plugin's podspec and gradle boilerplate (`0.0.1` and
`1.0-SNAPSHOT`, never wired to `pubspec.yaml`).

See [what is synced](releasing-sync.md) and [the traps](releasing-traps.md). Back to the [agent page](../engineering-rules.agent.md).
