# `backends/migrations`

Every `.sql` file here is applied in filename order by `sqlx::migrate!("../../migrations")`, from
`vpay_db::migrations` (both binaries call it at boot) and from every container-backed test suite. There are
**64** <!-- count:files-with-suffix backends/migrations .sql --> of them. `cargo xtask verify-doc-counts` re-counts the
directory, so this figure cannot drift.

## The one rule: a migration that has shipped is never edited

`sqlx::migrate!` records a **SHA-384 of each file's whole bytes, comments included**, in `_sqlx_migrations.checksum`, and
refuses to run against a database whose recorded checksum no longer matches. Changing a word in a comment stops every
database that applied the original from booting:

```text
migration 28 was previously applied but has been modified
```

That happened: the npm rename (PR #39) rewrote one comment in `0028_create-checkout-sessions.sql`, and every stack exited 78 (issue #76).

**To fix a mistake in an applied migration, write a new migration that corrects it.** Never touch the old file. That works
for anything SQL can reach (a `COMMENT ON`, a constraint, a default). It does not work for a `--` comment in a file's header,
which is in no database: those go in the [errata](docs/errata.md).

- [Errata: statements in applied migrations that are now false](docs/errata.md)
- [Adding a migration](docs/adding.md)

The SHA-384 values sqlx stores, and the repair for a database that applied the original 0028, are in the
[migrations runbook](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/runbooks/migrations.md).
