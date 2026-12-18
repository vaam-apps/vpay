# Add a job

1. Write the job as a function in `.xtask/src/tasks/<group>.rs` and add its name to `dispatch` in `.xtask/src/tasks/mod.rs` and to the `JOBS` list there, so `cargo xtask jobs` shows it.
2. Use the helpers in `.xtask/src/tasks/sh.rs`. `Cmd` runs a child process. A child does not inherit `RUSTUP_TOOLCHAIN` or the `CARGO_*` variables `cargo run` sets, so a nested `cargo` builds with its own directory's toolchain.
3. Write the unit test first and see it fail. Then `cargo test -p xtask`.
4. Call the job from the workflow. A workflow step names one `cargo xtask` job; the logic lives in Rust.

## No new bash script

`cargo xtask check no-shell` fails on a `.sh` file that `.xtask/shell.allow` does not list, and on a listed file that is
gone. The list only shrinks. One script stays: `examples/shop/docker-entrypoint.sh` runs as the shop image's entrypoint,
where there is no cargo. Never add a line to the list.

Back to the [checks](checks.md).
