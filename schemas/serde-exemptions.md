# serde exemptions: the data

`cargo xtask verify-serde` reads every Markdown file in `serde-exemptions/`. Each row of the table names a type that keeps another casing than `#[serde(rename_all = "snake_case")]`, and why (ADR-0016, standard 3). The gate fails on a stale row too.

The table, in 3 files: [1](serde-exemptions/part-1.md) [2](serde-exemptions/part-2.md) [3](serde-exemptions/part-3.md)
