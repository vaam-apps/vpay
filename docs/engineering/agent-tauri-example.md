# `examples/tauri-checkout` is ungated

It is the only thing that can compile the plugin's Kotlin and Swift, and it appears in no `cargo xtask` job, no workflow and
nothing under `.xtask/src/` (measured 2026-09-23). Its TypeScript is reached by `pnpm -r`; `src-tauri/` and any script
`pnpm -r` never calls (`dev`) are not. Its `Cargo.lock` pins the plugin **by version** though the dependency is by path, so a
hand-edit of the crate's version strands it, and no gate notices (PR [#240](https://github.com/vaam-apps/vpay/pull/240); repaired in
[#241](https://github.com/vaam-apps/vpay/pull/241)). Release-please self-heals it. After a manual bump, run `cargo metadata` in
`src-tauri/` and commit the lockfile in the same change ([the example](../../examples/tauri-checkout/docs/lock.md)).

Back to the [plugin traps](agent-tauri.md).
