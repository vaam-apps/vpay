# Engineering rules

The rules every change to vpay follows: the two machine-checked rules, the
engineering standards, the architecture rules, and the conventions per
language. [AGENTS.md](../AGENTS.md) lists the short form. Gotchas for coding
agents are in [engineering-rules.agent.md](engineering-rules.agent.md).

## The two rules

### 1. No test doubles in shipping processes

No mock, fake, stub or dummy may be reachable from `vpay-server` — the one
shipping binary since 2026-09-07 (issue #77), in any of its modes (`serve`,
`worker`, `staff`). It was two, `vpay-server` and `vpay-worker-bin`.

- `vpay-testkit`, `wiremock`, `testcontainers`, `mockall`, `fake` may appear
  **only** under `[dev-dependencies]`.
- A stub rail is a **WireMock host in configuration** (`compose.yml`), reached
  over HTTP exactly as a real rail is. It is never a linked implementation or a
  conditionally-compiled variant.
- `cargo xtask verify-no-mocks` fails the build otherwise.

Why: a mock compiled into the server is a code path that exists only outside
production. It diverges silently, and "passes in CI, breaks in prod" becomes
structurally possible.

### 2. Never claim a feature is done when it is not

- Unwritten code returns `ProviderError::NotImplemented("<crate>::<fn>")`. It
  **never** returns a plausible-looking success, an empty list, or a zero.
- Every such token must appear in `schemas/not-implemented.md`. `cargo xtask verify-status`
  fails the build otherwise — and it fails in both directions.
- Tests for unbuilt behaviour are `#[ignore = "not implemented: … — see
docs/status.md"]`, so a green run never overstates coverage.

- When you finish something, update `schemas/not-implemented.md` in the same
  commit. A list that lags is worse than none, because people trust it.

If you are unsure whether something counts as done: would a test fail if it
broke? If no, it is not done.

---

## Standards

Six engineering standards, written down in
[ADR-0016](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0016-engineering-standards.md) with the rationale for each,
what enforces it, and what only a reviewer can judge. Read the ADR once. These
are the parts you apply on **every** change:

1. **Errors** — a library crate's own failures are `thiserror` enums, each with
   one `impl vpay_core::error::Classify`; a layer that consumes several crates
   `#[from]`s them and delegates rather than re-deciding; `anyhow` only in
   `backends/apps/*` `main()` and `[dev-dependencies]`.
   ([ADR-0011](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0011-error-modelling.md), `verify-errors`)
2. **Adapters** — a rail is reached only through `ProviderAdapter`, and its
   failures are _mapped_ into `FailureCode`/`ProviderError`, never flattened
   into a `String`. ([ADR-0002](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0002-provider-port.md))
3. **serde** — every type deriving `Serialize`/`Deserialize` under
   `backends/crates/*/src` carries `#[serde(rename_all = "snake_case")]`, or
   renames every field/variant itself, or gets a row with a reason in
   ADR-0016's exemption table. Visibility is not part of the rule. `rename_all`
   is a statement about _our_ wire — a rail's casing is the rail's.
   (`verify-serde`; the table is checked in both directions, so a stale
   exemption fails too)
4. **SOLID and DRY** — no gate, and the ADR says so. Ask what would have to
   change for a piece of code to be wrong, and whether that lives in one place.
5. **Repositories** — `vpay-db` exposes traits; every implementation is
   `pub(crate)` and reached through `vpay_db::connect` or a function returning
   `impl Trait`. Name the trait, never `PgRepositories` or a `Sql…Store`.
   (`verify-repositories`)
6. **Docs** — an example in a doc comment is compiled (`cargo xtask test-doc`); never
   reach for ` ```ignore ` to make one build. Long reasoning goes in
   `docs/reference/<crate>.md`, not in an 80-line module header; a module doc
   that _is_ a document uses `#[doc = include_str!("…md")]`. Prefer one more
   `///` explaining why over one more `//` restating what.

**The migration rule: existing code is migrated as it is touched; a new crate
complies from its first commit.** Do not open a sweep. Do not, in particular,
add an exemption row to make a gate pass on code you did not have to touch.

---

## Architecture rules

**Rails live behind the port.** `if provider == "mtn_momo"` outside
`backends/crates/vpay-adapter-*` is a defect. Branch on capability _values_
(`flow`, `supports_refunds`), never on a provider code. ([ADR-0002](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0002-provider-port.md))

**No environment branching.** No `if (sandbox)`, no `NODE_ENV` check, no
profile-selected bean. A profile selects a _config file_, never a _code path_.
Sandbox and production are two deployments of the same image.
([ADR-0003](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0003-yaml-configuration.md))

**Money is integer minor units.** XAF is zero-decimal: `5000` means 5,000 FCFA.
Floating-point arithmetic is denied workspace-wide. One conversion function,
`Money::to_provider_string`. ([docs/flows/money.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/money.md))

**Never let a payer act on a transaction you cannot name.** Push rails: persist
the reference before submitting. Redirect rails: persist the rail's token before
redirecting. ([docs/flows/crash-safety.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/crash-safety.md))

**One charge per intent, forever.** Enforced by a plain unique index. Retry
means a new PaymentIntent.

**Callbacks are hints.** `parse_callback` returns identifiers only, never a
status. The authenticated status query is the only thing that moves money.
A verified signature changes nothing about that: `verify_callback`
(RFC-0014) decides only whether the charge's poll is pulled forward.

---

## Rust conventions

- Edition 2024, resolver 3. MSRV in `Cargo.toml`; toolchain pinned in
  `rust-toolchain.toml`.
- `unwrap`, `expect`, `panic`, `todo`, `unimplemented`, float arithmetic: denied
  in production code. Tests are exempt via `clippy.toml`. `unsafe` is forbidden.
  ([ADR-0007](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0007-lint-policy.md))
- Errors are typed at the leaves, composed per layer, classified once
  ([ADR-0011](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0011-error-modelling.md),
  [docs/flows/errors.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/errors.md)). A library crate defines closed
  `thiserror` enums for its own concerns and each one implements
  `vpay_core::error::Classify`; a layer that consumes several crates defines a
  composite that `#[from]`s the leaves and _delegates_ its classification
  rather than re-deciding it; `anyhow` appears only at the boundary — in
  `backends/apps/*` `main()`, and in `[dev-dependencies]`. Status, retry
  policy, log severity and exit code are all derived from `Category`, never
  chosen at a call site. `cargo xtask verify-errors` fails the build if a `pub`
  `…Error`/`…Rejection` type in `backends/crates` has no `impl Classify`, or if
  a library crate lists `anyhow` under `[dependencies]`.
- TLS: rustls only. `openssl`, `openssl-sys` and `native-tls` are banned in
  `deny.toml`; do not add a dependency that needs them without a new ADR.
- Doc comments on every public item, explaining _why_, not restating the name.
  An example in one is compiled and run — `cargo xtask test-doc` (`cargo test --doc
--workspace`) is part of `cargo xtask ci` and of CI's `rust` job, because
  `cargo nextest` runs no doctests, so until 2026-09-03 not one of them had
  ever been compiled by CI. Do not reach for ` ```ignore ` or ` ```no_run `
  to make an example compile: an example nothing runs is a claim nothing
  checks. Use ` ```text ` if it is not Rust, and otherwise make it real.
- The reasoning behind a piece of code goes in `docs/reference/<crate>.md`, not
  in an 80-line module header. One paragraph of what and why plus a link;
  `# Errors`, `# Panics` and `# Examples` stay in the source.

## TypeScript conventions

- TS strict, plus `noUncheckedIndexedAccess` and `exactOptionalPropertyTypes`.
- Components: `class-variance-authority` for variants, `@base-ui/react` for
  behaviour, daisyUI 5 on Tailwind 4 for tokens (theme `bumblebee`). Do not
  hand-roll a component `@base-ui/react` already solves. **Corrected
  2026-09-07:** this line named Headless UI, framer-motion and vaul, none of
  which is a dependency of any `package.json` in this repository, and no
  motion or sheet library is. `cargo xtask verify-ui` is the gate on the daisyUI
  half. **Corrected again, 2026-09-12:** `frontends/packages/ui` (`@vpay/ui`)
  was deleted — both apps now compose the published `@vaam-apps/ui` instead.
  `@base-ui/react` leaves the repository entirely with it; `@vaam-apps/ui`'s
  behaviour comes from Headless UI (`@headlessui/react`) and Radix
  (`@radix-ui/react-dialog`), and its themes register under daisyUI's
  built-in names — `dark`, the default, not `bumblebee`, and since 0.1.2 an
  opt-in `light` (this said "its one theme" until 2026-09-23) —
  `frontends/apps/checkout` keeps a
  runtime brand-colour retarget on top of it (`src/config/theme.ts`), the
  dashboard does not. `class-variance-authority` remains a real dependency
  (of `@vaam-apps/ui` itself) but neither app calls it directly any more.
- Status colour and copy come from `@vpay/tokens`. Never inline a status colour
  in a component — a status must not be green in one view and grey in another.
  **Extended 2026-09-12:** this is now machine-enforced for the first time —
  `cargo xtask verify-ui`'s check 7a-ii refuses any of `@vaam-apps/ui`'s
  `text-state-<hue>-fg`/`bg-state-<hue>-bg`/`border-state-<hue>-border`/
  `text-destructive` tokens written directly in an app; status presentation
  goes through `defineStatusSystem` (`StatusPill`/`StateChip`) or an
  `InlineBanner` variant, both of which carry the hue for the caller.
- The dashboard never holds a merchant API key. It calls `/dash/v1` server-side
  under an OIDC session. ([ADR-0008](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0008-dashboard-scope.md))

## Testing

| Layer               | Tool                                        | Where                        |
| ------------------- | ------------------------------------------- | ---------------------------- |
| Rust unit           | `cargo nextest`                             | alongside the code           |
| Rust doctests       | `cargo test --doc` (`cargo xtask test-doc`) | in `///` examples            |
| Rust integration    | testcontainers                              | `backends/tests/integration` |
| Adapter conformance | shared suite                                | `backends/tests/conformance` |
| TS unit             | vitest                                      | alongside the code           |
| Browser e2e         | Cypress against `compose.e2e.yml`           | `frontends/tests/e2e`        |

**The conformance suite is one suite, parameterised over every adapter.** Adding
a rail means making it pass — not writing a new suite. If you find yourself
writing rail-specific conformance tests, the port leaked.

Do not stub inside the browser in Cypress. The rails are stubbed at the
infrastructure layer, so the app under test is the app that ships.

## Commits and PRs

- Conventional commits (`feat:`, `fix:`, `docs:`, `chore:`, `refactor:`) — and
  since release-please landed, the **pull request title** is the one that
  matters, because this repository squash-merges with `PR_TITLE` and that
  title becomes the commit subject on `master`. `.github/workflows/pr-title.yml`
  enforces it. `wip:` stays fine on a commit inside your branch; it is not a
  PR title.
- A PR that changes behaviour an agent has to know about opens its companion PR
  against [vaam-apps/vpay-skills](https://github.com/vaam-apps/vpay-skills) and
  links the two.
- `cargo xtask ci` must pass locally before review.

## Before you open a PR

```bash
cargo xtask fmt
cargo xtask ci
```

Then ask yourself the one question this repo cares about most: **does anything I
wrote imply something works that I have not actually seen work?** If so, fix the
claim, not just the code.
