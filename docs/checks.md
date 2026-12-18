# The checks and jobs

Every check and task in this repository is a `cargo xtask <job>` command, run from the repository root. The alias in
`.cargo/config.toml` builds the `.xtask` crate and runs it. `cargo xtask jobs` lists every job; `cargo xtask help` lists the
older gates by name.

## Before you push

```bash
cargo xtask fmt      # format everything
cargo xtask ci       # CI's self-checks, rust, web and supply-chain steps, in order
```

`cargo xtask verify` runs the gates below in order, stops at the first failure, and ends with `verify-docs`, a report that
never fails.

The gates are listed on [the gates page](checks-gates.md).

`verify-icons` (Feather is the only icon set) and `verify-generated` (no generated file is tracked) run in `cargo xtask ci`
beside the gates.

More: [the gates](checks-gates.md), [the jobs by group](checks-jobs.md), [add a job](checks-add.md).
