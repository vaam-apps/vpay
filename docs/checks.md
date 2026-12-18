# The checks and jobs

Every check and every task in this repository is a `cargo xtask <job>` command. Run it from the
repository root. The alias in `.cargo/config.toml` builds the `.xtask` crate and runs it.
`cargo xtask jobs` lists every job. `cargo xtask help` lists the older gates by name.

## Before you push

```bash
cargo xtask fmt      # format everything
cargo xtask ci       # what CI's self-checks, rust, web and supply-chain steps run, in order
```

`cargo xtask verify` runs the gates below, in order, and stops at the first one that fails. It ends
with `verify-docs`, a report that never fails.

| Gate                        | What it fails on                                                                                |
| --------------------------- | ----------------------------------------------------------------------------------------------- |
| `verify-no-mocks`           | A test double is reachable from `vpay-server`.                                                  |
| `verify-status`             | A `NotImplemented` that `schemas/not-implemented.md` does not declare.                          |
| `verify-errors`             | An error type with no class, or `anyhow` outside the binaries.                                  |
| `verify-sdk-parity`         | The SDK parity matrix and the SDKs disagree.                                                    |
| `verify-links`              | A relative link in a tracked `.md` file that does not resolve.                                  |
| `verify-npm-scope`          | A publishable npm package that is not `@vaam-apps/vpay-*`.                                      |
| `check-schema`              | `schemas/vpay.cstack` does not type-check, or the dashboard client no longer generates from it. |
| `verify-serde`              | A serialisable type with no `snake_case` rule.                                                  |
| `verify-repositories`       | Code outside `vpay-db` names a concrete repository.                                             |
| `verify-toolchain`          | `backends/Dockerfile` and `rust-toolchain.toml` name different compilers.                       |
| `verify-ui`                 | A UI convention is broken: palette colours, daisyUI 4 classes and so on.                        |
| `verify-migrations`         | A shipped migration was edited.                                                                 |
| `verify-versions`           | The versions release-please owns disagree.                                                      |
| `verify-privacy-inventory`  | A database column the privacy inventory does not classify.                                      |
| `verify-doc-counts`         | A number in a document that no longer matches the tree.                                         |
| `verify-security-inventory` | The security inventory and the code disagree.                                                   |
| `verify-mcp-parity`         | The MCP tools and their documentation disagree.                                                 |

`verify-icons` (Feather is the only icon set) and `verify-generated` (no generated file is tracked by git) run in `cargo xtask ci` beside the gates.

## The jobs, by group

| Group                      | Jobs                                                                                                                                                     |
| -------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Build and test             | `build`, `build-rust`, `build-web`, `build-dist`, `test`, `test-rust`, `test-rust-all`, `test-doc`, `test-web`, `verify-ignored`                         |
| Format and lint            | `fmt`, `fmt-check`, `clippy`, `lint`, `lint-web`, `deny`, `audit-web`                                                                                    |
| SDKs and web               | `test-sdk-*`, `build-sdk-*`, `build-checkout-browser`, `build-storybook`, `test-storybook`, `wasm-tools`, `build-wasm`, `dashboards`, `dashboards-check` |
| Schema and generated files | `check-schema`, `gen-dash-client`, `gen-pigeon`, `verify-generated`, `cratestack-version`, `migrations-manifest`                                         |
| Tauri plugin               | `test-tauri-*`, `clippy-tauri-rust`, `check-tauri-mobile`, `gen-tauri-wire-types`, `compile-tauri-android`, `compile-tauri-ios`                          |
| Flutter plugin             | `install-flutter`, `analyze-flutter`, `test-flutter`, `test-flutter-web`, `test-flutter-e2e`, `test-flutter-emulator`                                    |
| Chart and release          | `helm-check`, `test-alert-rules`, `release-dry-run`                                                                                                      |
| Demo stack                 | `gen-demo-keys`, `demo`, `demo-up`, `demo-walk`, `demo-status`, `demo-down`, `demo-staff`, `e2e-specs`, `test-e2e`, `stripe-compat`, `sdk-live`          |
| Manual tools               | `mtn-sandbox <setup\|pay\|status\|reset>`                                                                                                                |

The demo stack reads its ports from `VPAY_DEMO_PORT`, `VPAY_DEMO_CHECKOUT_PORT` and the other
`VPAY_DEMO_*` variables that the compose files read. For example,
`VPAY_DEMO_PORT=18084 cargo xtask demo` moves the server.

## Add a job

1. Write the job as a function in `.xtask/src/tasks/<group>.rs` and add its name to `dispatch` in
   `.xtask/src/tasks/mod.rs`. Add it to the `JOBS` list there, so `cargo xtask jobs` shows it.
2. Use the helpers in `.xtask/src/tasks/sh.rs`: `Cmd` runs a child process. A child does not
   inherit `RUSTUP_TOOLCHAIN` or the `CARGO_*` variables that `cargo run` sets, so a nested `cargo`
   builds with its own directory's toolchain.
3. Write the unit test first and see it fail. Then run `cargo test -p xtask`.
4. Call the job from the workflow. A workflow step names one `cargo xtask` job; the logic lives in Rust.

## No new bash script

`cargo xtask check no-shell` fails on a `.sh` file that `.xtask/shell.allow` does not list, and on a
listed file that is gone. The list only shrinks. One script stays: `examples/shop/docker-entrypoint.sh`
runs as the shop image's entrypoint, where there is no cargo. Never add a line to the list.

## Tools the jobs call

Some jobs call a tool you install yourself: `docker`, `helm`, `kubeconform`, `promtool`, `pnpm`,
`cratestack` (version in `schemas/cratestack.version`), `flutter`, `adb`, `openssl`, `curl`. A job
that needs a missing tool stops first and names it.
