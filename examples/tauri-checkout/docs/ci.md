# What CI covers here

This example is the only thing in the repository that can compile the plugin's Kotlin and Swift.

- **Covered.** `pnpm-workspace.yaml` globs `examples/*`, so `cargo xtask ci` runs this package's `typecheck` and `lint` (`pnpm -r`), each chaining `pnpm run deps`, which builds `@vaam-apps/vpay-tauri-checkout`. `prettier --check .` reaches every file.
- **Not covered:** `src-tauri/` (the Rust, and every route to the plugin's `.kt` and `.swift`), and any script `pnpm -r` never calls, today `dev`. Both halves of #241 sat in that slice.
- **Why.** `src-tauri/Cargo.toml` carries its own `[workspace]`, so ADR-0023's T2 isolation applies again. Measured on `dd1a48b`, `examples/tauri-checkout` appears in no xtask recipe, no workflow and nothing under `.xtask/src/`.

No gate is proposed. `cargo check --locked` in `src-tauri/` would move the machine-checked `count:verify-gates` figure, and
putting Tauri Rust in CI is a runner-image change and the maintainer's call.

Back to the [example](../README.md).
