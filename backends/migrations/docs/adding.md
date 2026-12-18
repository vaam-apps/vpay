# Adding a migration

1. Write `NNNN_short-name.sql`, numbered one above the current highest.
2. `just migrations-manifest` appends its SHA-256 to `MANIFEST.sha256`. It runs on Linux and macOS (`find … -exec basename`, and `sha256sum` or else `shasum -a 256`), so never append the line by hand.
3. Commit the `.sql` file and `MANIFEST.sha256` **in the same commit**.

`MANIFEST.sha256` makes the rule enforceable. `cargo xtask verify-migrations` (a gate in `just verify` and CI's `self-checks`)
fails if a file's SHA-256 moved, a `.sql` file has no manifest line, or a line names a missing file. `just
migrations-manifest` **refuses** to rewrite an existing line, so regenerating cannot silence the gate.

The manifest's SHA-256 is not the checksum sqlx stores. It is what `sha256sum` writes, so any line can be checked by hand:

```bash
sha256sum backends/migrations/0028_create-checkout-sessions.sql
# macOS without sha256sum:
shasum -a 256 backends/migrations/0028_create-checkout-sessions.sql
```

Back to the [migrations](../README.md).
