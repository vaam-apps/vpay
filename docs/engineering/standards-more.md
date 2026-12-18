# Standards, continued

4. **SOLID and DRY.** No gate. Ask what would have to change for the code to be wrong, and whether that lives in one place.
5. **Repositories.** `vpay-db` exposes traits; every implementation is `pub(crate)`, reached through `vpay_db::connect` or a function returning `impl Trait`. Name the trait, never `PgRepositories` or a `Sql…Store`. (`verify-repositories`)
6. **Docs.** A doc-comment example is compiled (`cargo xtask test-doc`); never mark one `ignore`. Long reasoning goes in `docs/reference/<crate>.md`, and a module doc that _is_ a document uses `#[doc = include_str!("…md")]`. Prefer one more `///`explaining why over one more`//` restating what.

**Existing code is migrated as it is touched; a new crate complies from its first commit.** Do not open a sweep, and do not
add an exemption row to make a gate pass on code you did not have to touch.

Back to the [rules](../engineering-rules.md).
