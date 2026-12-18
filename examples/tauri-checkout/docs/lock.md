# The `Cargo.lock` trap

`src-tauri/Cargo.lock` is tracked (this is an application; the plugin crate has no lock of its own). It records
`tauri-plugin-vpay-checkout` **by version** (`0.4.1`) even though `src-tauri/Cargo.toml` depends on it by path. A
hand-edit of the crate's `version` leaves the lock stale, and **no gate catches it**:

- `--locked` appears only on `cargo install` lines.
- `cargo xtask verify-versions` reads manifests and `release-please-config.json`, never a lockfile.
- `src-tauri/Cargo.toml` has its own `[workspace]`, so no root cargo command resolves it.

vpay #240 moved the plugin to `0.4.1` and left this lock at `0.4.0`; #241 repaired it after a build on real hardware.

A release-please bump is safe: the "Refresh Cargo.lock" step in `release-please.yml` runs `cargo metadata` in every
tracked `Cargo.lock` directory. Only a **manual** bump is exposed. If you edit the plugin's `Cargo.toml` `version` by hand,
in the same change:

```bash
cd examples/tauri-checkout/src-tauri
cargo metadata --format-version 1 > /dev/null   # rewrites Cargo.lock
git add Cargo.lock
```

Back to the [example](../README.md).
