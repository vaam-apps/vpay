# vpay task runner. `just` with no argument lists everything.
#
# Seventeen invariants this repo enforces on itself, all wired into `just verify`:
#   * no test double is reachable from a shipping binary
#   * every unimplemented item is declared in docs/status.md
#   * every error type is classified (ADR-0011) and anyhow stays in the binaries
#   * the merchant SDKs stay at parity (ADR-0015): every claimed capability
#     names a test that exists, every gap is dated and owned, and the matrix
#     and the SDKs agree in BOTH directions — every <resource>.<method> either
#     SDK declares has a row, and no row survives the method it named
#     (two-directional since 2026-09-06; before it, deleting a whole row
#     passed)
#   * every relative link in a tracked *.md resolves to a tracked path
#   * every publishable npm package under sdks/ is named @vaam-apps/vpay-*
#     and is publishable for real (`verify-npm-scope`, 2026-09-05)
#   * schemas/vpay.cstack parses and type-checks against the real CrateStack
#     grammar, at the pinned CLI version (`check-schema`, 2026-09-05)
#   * every serialisable type in backends/crates carries
#     #[serde(rename_all = "snake_case")], renames every field itself, or is
#     exempted with a reason in ADR-0016's table (`verify-serde`, 2026-09-05)
#   * nothing outside vpay-db names a concrete repository implementation
#     (`verify-repositories`, 2026-09-05)
#   * backends/Dockerfile's `FROM rust:<version>` names the compiler
#     rust-toolchain.toml pins (`verify-toolchain`, 2026-09-05)
#   * no palette colour, no daisyUI 4 class daisyUI 5 removed, no
#     `!important` outside the documented exceptions, no `cva` call in an
#     app, no computed `className`, no status-colour theme token or
#     over-60-character class string in an app, no daisyUI component class
#     in an app, and nothing importing or path-reaching the `@vpay/ui`
#     package deleted 2026-09-12 (`verify-ui`, 2026-09-07 — exp26 UI revamp;
#     the line ceiling and the class rule 2026-09-11; the line ceiling
#     deleted and the class rule rewritten as three narrower rules,
#     2026-09-12, when `@vpay/ui` itself was deleted — see the recipe's own
#     comment block for the reasoning)
#   * every migration file's SHA256 matches its entry in the manifest; applied
#     migrations are immutable (`verify-migrations`, 2026-09-07, issue #76)
#   * every version release-please owns agrees, and every line it must rewrite
#     still carries its `x-release-please-version` comment
#     (`verify-versions`, 2026-09-17, PR #201)
#   * every database column the migrations create is classified in
#     schemas/privacy-inventory.yaml, and every classification names a live
#     column, in both directions (`verify-privacy-inventory`, 2026-09-16,
#     issue #144 — ADR-0020, RFC-0002)
#   * every number a document marks `<!-- count:KIND ARG... -->` still equals
#     what the tree measures — including this list's own gate tally, which the
#     `verify-gates` measurer reads off the `verify:` recipe below rather than
#     off any prose (`verify-doc-counts`, 2026-09-20)
#   * every security asset, trust tier, live table, secret class, control
#     evidence path and tracked gap in schemas/security-inventory.yaml still
#     matches the tree, in both directions for the table set
#     (`verify-security-inventory`, 2026-10-26 — issue #150, ADR-0034)
#
# This block said "Eleven" and listed eleven until 2026-09-11: the
# `verify-migrations` bullet had been pasted into the MIDDLE of the sentence
# below, which both hid it from the count and left that sentence unreadable.
#
# It then said "Twelve" and listed twelve until 2026-09-17, and had been wrong
# since PR #201 landed `verify-versions` earlier the same day: that change
# moved the recipe, the echo, `verify-all` and the CI step, and left this block
# and every prose count in the tree behind it. Hours later the same day,
# `verify-privacy-inventory` (#187, issue #144) made it **fourteen**, from a
# branch that had not seen #201 — the same collision `verify-npm-scope` and
# `check-schema` had on 2026-09-05, and resolved the same way: both, in the
# order they landed. Both bullets are above; the recipe below is the list, and
# it echoes its own count.
#
# `verify-doc-counts` makes it **fifteen** on 2026-09-20, out of a survey that
# found thirteen drifted numbers in the live docs and not one in a gated
# claim. It is the first gate whose own arrival changes a number it checks:
# every "fourteen" below became a "fifteen" in the same change, and the gate
# would have failed the build if one had been missed.
#
# `verify-security-inventory` makes it **sixteen** on 2026-10-26 (issue #150,
# ADR-0034). It reads schemas/security-inventory.yaml, checks paths and tables
# against the tree in both directions, and ties every control gap to a tracker.
# It is appended after `verify-doc-counts` and before `verify-docs`; both
# annotated tallies moved to sixteen in the same change.
#
# `verify-mcp-parity` makes it **seventeen** on 2026-10-26 (ADR-0033 D8): every
# `/v1` route is mapped to an MCP tool or a dated gap, in both directions.
#
# `verify-adr-numbers` makes it **eighteen** on 2026-11-16 (issue #170): every
# file in `docs/adr/` matches `NNNN-slug.md` and no two share a leading number.
# It left on 2026-12-03, with the ADRs, and the count is seventeen again.
#
# `just verify` prints a nineteenth thing that is NOT an invariant and never
# fails the build: `verify-docs`, a report on doc-comment volume, in-file
# comment volume, externalised module docs, long functions, ```ignore fences
# and #[allow]s (Step 7 decision 4; ADR-0016 standard 6 keeps it a report).
#
# A twentieth check is a gate that is NOT in `just ci`, because it needs the
# network: `just docs-check-citations` resolves every run id, PR and issue a
# document cites against GitHub. See its recipe at the bottom of this file.

set shell := ["bash", "-uc"]

export CYPRESS_INSTALL_BINARY := env_var_or_default("CYPRESS_INSTALL_BINARY", "")

default:
    @just --list

# ---------------------------------------------------------------- setup ----

install: install-rust install-node
    @echo "toolchains ready"

install-rust:
    rustup show
    cargo install cargo-nextest --locked || true
    cargo install cargo-deny --locked || true

# The Node baseline lives in `.nvmrc` (`22.23.2`, the current 22 LTS) and is
# enforced, not merely suggested: `.npmrc` sets `engine-strict=true`, the root
# `package.json` declares `engines.node: >=22.13.0`, and CI's `web`, `rust` and
# `e2e` jobs all install Node with `node-version-file: .nvmrc`. It moved from
# `22.11.0` to `22.x` on 2026-09-05 because the ESLint 9.39 dependency tree
# (`eslint-visitor-keys@5.0.1`) requires `^20.19.0 || ^22.13.0 || >=24`, which
# `22.11.0` does not satisfy — `pnpm install --frozen-lockfile` exits 1 under
# it. `frontends/Dockerfile` and `examples/shop/Dockerfile` build on
# `node:22-alpine`, a floating tag with no minor pin, which resolves to the
# same 22 LTS; nothing there needs to change when this line does.
install-node:
    corepack enable
    pnpm install

# ----------------------------------------------------------------- build ---

build: build-rust build-web

build-rust:
    cargo build --workspace

build-web:
    pnpm -r build

# Storybook, restored 2026-09-12 inside the app whose screens it renders.
#
# It lived in `@vpay/ui` until that package was deleted in the
# `@vaam-apps/ui` cutover, which took this install, the 22 checkout-screen
# stories and the a11y addon with it — a named, accepted gap with a filed
# task, which this closes. There is no shared package to host it in any
# more, so it lives in `frontends/apps/checkout`, which is where the
# subjects were all along.
#
# EXTENDED 2026-09-13 rather than given a second one-app pair: the dashboard
# never had a Storybook at all (a separate gap from the checkout's, closed in
# the same shape). Both recipes still read as "build every app's Storybook"
# and "check every app's stories", which is true either way you count the
# apps, and a caller who wants just one still has `pnpm --filter <app>
# build-storybook` / `test-storybook` directly — the justfile recipe is the
# CI-facing gate, not the only way to reach either app's own script.
#
# THE BUILD IS ALSO WHERE THE THEME CHECK BELONGS, ADDED 2026-09-13 ON
# REVIEW. Both apps' `src/a11y-gate.test.ts` carry a case asserting the BUILT
# stylesheet defines `--color-base-100` — PR #135's exact failure was a build
# that referenced it 22 times and defined it 0. That case runs in the jsdom
# suite, and CI's `web` job runs `pnpm -r test` BEFORE this recipe, so
# `storybook-static/` never exists when it runs there: it skipped, every
# time, and a skipped test is not a passing test. It still skips (it is the
# regression net for anyone who HAS built locally), and the assertion that
# actually runs in CI is here, against the artefact this recipe just
# produced. _(Since 2026-10-23 this recipe also RUNS that case, after the
# count, with `VPAY_STORYBOOK_BUILT=1` so it cannot skip: the case had been
# asserting a hex `--color-base-100` the 0.5.0 theme no longer writes, and
# failed locally for two days while CI skipped it. It now resolves one
# `var()` to a colour.)_ It matters most for the dashboard, whose `.storybook/main.ts`
# deliberately carries no `@vaam-apps/ui/styles/theme.css` resolve alias —
# measured unnecessary on today's dependency tree, and this is what would
# catch a dependency bump making it necessary again.
#
# AND THE RECIPE NOW RUNS THAT CASE ITSELF — 2026-10-23. "It still skips
# (it is the regression net for anyone who HAS built locally)" above was the
# whole problem. `@vaam-apps/ui` 0.5.0 (vaam-apps/vpay#318) made the token
# `--color-base-100:var(--md-sys-color-surface)`. The case still demanded a
# hex, so it failed after every correct build, on every machine that built,
# and CI never saw it, because CI only ever reached the skip. Both apps'
# case now follows the `var()` chain to the colour the package's own
# `theme.css` resolves to, in both themes, and this recipe runs each app's
# `a11y-gate.test.ts` against the artefact it has just built. The grep stays:
# it is the cheap first check, and its counts are the diagnostic. But it
# cannot follow a `var()`. A sheet with the mapping and without the roles
# behind it prints "defined 3x" and passes the grep; the case fails it
# (measured, both apps).
#
# The JSON report is read because Vitest exits 0 on a skipped case
# (measured: `numPendingTests: 1`, exit 0). The grep has just proved the
# stylesheet exists, so the case should not skip here. If it ever does, say
# because the directory it reads moves, this check fails the recipe instead
# of reporting a skip as a pass.
build-storybook:
    #!/usr/bin/env bash
    set -euo pipefail
    pnpm --filter @vpay/checkout build-storybook
    pnpm --filter @vpay/dashboard build-storybook
    for app in checkout dashboard; do
      sheets=(frontends/apps/"$app"/storybook-static/assets/*.css)
      if [ ! -e "${sheets[0]}" ]; then
        echo "build-storybook: $app emitted no stylesheet at all" >&2
        exit 1
      fi
      # `grep -o | wc -l` counts OCCURRENCES; `grep -c` counts matching
      # LINES, and a minified stylesheet is one line, so it would answer 1
      # whether the theme defined the variable once or thirty times.
      # `|| true` on both: under `set -euo pipefail` a `grep` that matches
      # nothing exits 1, which is precisely the case this check exists to
      # REPORT — without it the recipe died at the assignment and printed no
      # diagnostic at all (measured, on the `@import`-after-`@plugin`
      # mutation).
      defined=$( { cat "${sheets[@]}" | grep -o -- '--color-base-100:' || true; } | wc -l)
      referenced=$( { cat "${sheets[@]}" | grep -o 'var(--color-base-100' || true; } | wc -l)
      echo "build-storybook: $app --color-base-100 defined ${defined}x, referenced ${referenced}x"
      if [ "$defined" -eq 0 ]; then
        echo "build-storybook: $app built a stylesheet that REFERENCES --color-base-100 ${referenced} times and DEFINES it 0 times." >&2
        echo "  The @vaam-apps/ui theme was dropped from the build. Every story now renders on the browser's default white," >&2
        echo "  so every colour-contrast verdict test-storybook returns is about a ground no user ever sees (PR #135)." >&2
        exit 1
      fi
      report=$(mktemp)
      # `VPAY_STORYBOOK_BUILT=1` makes the case itself fail, with its own
      # message, if it finds no artefact; the JSON report below catches any
      # other skip. #355 ran this file a second time after the loop with only
      # the variable; merged into this one run on 2026-10-24.
      VPAY_STORYBOOK_BUILT=1 pnpm --filter "@vpay/$app" exec vitest run src/a11y-gate.test.ts \
        --reporter=default --reporter=json --outputFile.json="$report"
      node -e '
        const r = JSON.parse(require("node:fs").readFileSync(process.argv[1], "utf8"));
        if (r.numTotalTests === 0 || r.numPassedTests !== r.numTotalTests) {
          console.error(`build-storybook: ${process.argv[2]} a11y-gate.test.ts passed ${r.numPassedTests} of ${r.numTotalTests} cases against the artefact just built; a skipped case measured nothing`);
          process.exit(1);
        }' "$report" "$app"
      rm -f "$report"
    done

# Every checkout AND dashboard story, rendered in a real Chromium, with axe
# over each one.
#
# NOT part of `just ci`: it needs a network the first time, for a ~115 MB
# Playwright Chromium, and it is slow. CI's `web` job runs it.
#
# This said "and `just ci` is expected to pass offline", which stopped being
# true on 2026-09-11 when `audit-web` joined `just ci` (issue #103); corrected
# 2026-09-16. The size and the wall-clock still justify the exclusion on their
# own — a 115 MB download is not a 200 ms advisory lookup — but the
# offline-safe premise no longer does. See the `ci` recipe's comment.
#
# WHAT IT PROVES THAT NOTHING ELSE DOES. `just ci` builds neither web app.
# The jsdom axe suites next to each app's components
# (`screens.axe.test.tsx`/`outcome-contrast.test.ts` in the checkout,
# `a11y.test.tsx` in the dashboard) run where there is no layout and no
# cascade, so they compute no colour and answer `color-contrast`
# "incomplete" rather than pass or fail; issue #73's Cypress attempt could
# not get a verdict out of the real page either. This is the only thing in
# the repository that returns a colour-contrast VERDICT for either app's
# screens.
#
# THE CACHE IS CLEARED FIRST, AND THAT IS NOT TIDINESS. Vite's dep
# pre-bundle cache can leave the suite reporting every story PASSING while
# they throw during render and axe runs on none of them — a story that
# throws still counts as a passing test, so only the unhandled-error count
# and the exit code give it away, and it reproduces from a COLD cache only.
# Ten seconds a run is the price of a local green meaning what CI's means.
# CORRECTED 2026-09-13 ON REVIEW: `node_modules/.cache/storybook` at the
# repository root does not exist in this workspace and never has — measured,
# `ls node_modules/.cache` is "No such file or directory" after a full
# install and a full run of both apps' suites. The clear was a no-op. Vite's
# dep pre-bundle for a browser-mode vitest run lives at
# `frontends/apps/<app>/node_modules/.vite` (renamed to `.vite-temp` on the
# way out), one per app, so both are named below. The root path is kept
# because the Storybook BUILDER cache does land there in other layouts and
# removing a directory that is absent costs nothing; what was wrong was the
# claim that it covered the apps.
#
# WHAT KEEPS IT HONEST. `frontends/apps/checkout/src/a11y-gate.test.ts` and
# `frontends/apps/dashboard/src/a11y-gate.test.ts` both run in the jsdom
# suite — so in `just test-web`, so in `just ci` — and each asserts its own
# app's addon is still loaded, that a violation still FAILS rather than
# warns, that `preview.ts` still paints the document shell the real page
# paints, and that `app/globals.css` still imports the theme BEFORE any
# other at-rule. That last one is not pedantry: CSS drops an `@import` that
# follows another at-rule, Tailwind's own parser does not, and for six runs
# the checkout's suite rendered every story completely unstyled on the
# browser's default white while the shipped page is #0a0b0d — passing all
# 22 stories, and passing a deliberately unreadable probe with them. The
# dashboard's own gate additionally asserts its `next/navigation` alias
# stays wired — a trap the checkout's stories never hit, because none of
# them render a component that calls a Next router hook.
test-storybook: playwright-browser
    rm -rf node_modules/.cache/storybook
    rm -rf frontends/apps/checkout/node_modules/.vite frontends/apps/checkout/node_modules/.vite-temp
    rm -rf frontends/apps/dashboard/node_modules/.vite frontends/apps/dashboard/node_modules/.vite-temp
    pnpm --filter @vpay/checkout test-storybook
    pnpm --filter @vpay/dashboard test-storybook

# Chromium only; `--with-deps` is deliberately not passed, because it needs
# root and CI's ubuntu-latest image already carries the shared libraries.
playwright-browser:
    pnpm --filter @vpay/checkout exec playwright install chromium

# musl static binaries, as shipped
build-dist:
    cargo build --profile dist --target x86_64-unknown-linux-musl -p vpay-server

# ------------------------------------------------------------------ test ---

test: test-rust test-doc test-web

test-rust:
    cargo nextest run --workspace

# Includes the cases that are #[ignore]d because they are not implemented.
# Expect failures; this is for seeing what is NOT covered, not for CI.
test-rust-all:
    cargo nextest run --workspace --run-ignored all

# Doctests — a SECOND test runner, not a flag on the first one.
#
# `cargo nextest` does not run doctests at all, so from this repository's
# first commit until 2026-09-03 (Step 7) neither `just test-rust` nor CI's
# `rust` job ever compiled one. There was exactly one to miss
# (`vpay_core::money`), which is the point: an example in a doc comment that
# nothing compiles is a claim about the code that nothing checks, and this
# repo's whole discipline is that a claim nobody checks decays. `just ci` and
# CI's `rust` job both run this recipe now, and `just test` above depends on
# it so that "I ran the tests" means the doctests too.
#
# `--workspace`, so `sdks/rust` and `.xtask` are covered as well as
# `backends/`. It compiles the workspace a second time under rustdoc, which
# is why it is its own recipe and its own CI step: a doctest failure should
# be reported by the step whose job it is.
#
# Run the workspace's doctests (nextest does not).
test-doc:
    cargo test --doc --workspace

test-web:
    pnpm -r test

# `test-rust` above already covers this (it runs --workspace, which now
# includes sdks/rust); this recipe exists to scope a run to just the SDK
# while iterating on it.
test-sdk-rust:
    cargo nextest run -p vpay-sdk

test-sdk-node:
    pnpm --filter @vaam-apps/vpay-sdk test

build-sdk-node:
    pnpm --filter @vaam-apps/vpay-sdk build

test-sdk-browser:
    pnpm --filter @vaam-apps/vpay-stripe-js test

# `@vaam-apps/vpay-stripe-js` is browser ESM: nothing in the workspace imports it as a
# TypeScript source, so `lint-web` does not need it built the way it needs
# `build-sdk-node`. The static checkout example loads `dist/index.js`
# directly, which is what this recipe is for.
build-sdk-browser:
    pnpm --filter @vaam-apps/vpay-stripe-js build

# --------------------------------------------------------------- flutter ---
#
# `vpay_checkout_flutter` (docs/plans/2026-09-13-flutter-plugin.md) — a payer
# surface, not a merchant SDK, so these three recipes live here rather than
# beside `test-sdk-*` above. **None of the three is in `just ci`** (D-M3,
# decided 2026-09-13): a Flutter SDK in the CI image and in the `vpay-ci` VM
# is a prerequisite this repository does not have yet, and the plugin should
# not wait on it. `docs/sdks/parity.md`'s Flutter table carries the dated ⛔
# that says so; it is the honest form of "later" and not this comment's job
# to duplicate.
#
# `flutter-toolchain.toml` is the one place the pinned version lives, the way
# `rust-toolchain.toml` pins the compiler — read that file's own comment for
# why its `channel` is not a clean one the way Rust's is.
#
# **On this branch `sdks/flutter/vpay_checkout_flutter/` does not exist.**
# Lane A of the plugin work creates it; until it lands, all three recipes
# below refuse with a clear message naming the missing directory rather than
# failing three commands deep inside `flutter`/`dart` with a stack trace that
# names neither this repository nor the actual problem.
flutter_plugin_dir := "sdks/flutter/vpay_checkout_flutter"

# Fail clearly, and only once, when the plugin does not exist yet or the SDK
# is not on PATH — shared by all three recipes below so the message is
# identical everywhere it can occur, and there is exactly one place to fix it
# if the plugin's path or the pin's location ever change.
_flutter-preflight:
    #!/usr/bin/env bash
    set -euo pipefail
    pinned="$(awk -F'"' '/^version = / {print $2; exit}' flutter-toolchain.toml)"
    if [ ! -d "{{ flutter_plugin_dir }}" ]; then
        echo "{{ flutter_plugin_dir }}: FAIL — this directory does not exist." >&2
        echo "  Lane A of docs/plans/2026-09-13-flutter-plugin-brief.md creates it;" >&2
        echo "  until it lands there is nothing here for Flutter to build, analyze" >&2
        echo "  or test, and this recipe refuses rather than fail inside 'flutter'" >&2
        echo "  or 'dart' with a stack trace naming neither this repository nor" >&2
        echo "  the actual problem." >&2
        exit 1
    fi
    if ! command -v flutter >/dev/null 2>&1; then
        echo "flutter: FAIL — needs the Flutter SDK on PATH, and it is not there." >&2
        echo "  This repository pins Flutter $pinned (see flutter-toolchain.toml)." >&2
        echo "  Install it — https://docs.flutter.dev/get-started/install — and add" >&2
        echo "  its bin/ to PATH, then re-run this recipe." >&2
        exit 1
    fi
    found="$(flutter --version 2>&1 | head -1 | awk '{print $2}')"
    if [ "$found" != "$pinned" ]; then
        echo "flutter: WARNING — Flutter $found on PATH, this repository pins $pinned." >&2
        echo "  The command below still ran in full, against $found." >&2
    fi

# `flutter pub get` for the plugin and its `example/` app. The version-and-
# existence guard is `_flutter-preflight`, above; this recipe is real work
# once that has passed.
install-flutter: _flutter-preflight
    cd {{ flutter_plugin_dir }} && flutter pub get

# `--fatal-infos`, not the bare default: an info-level lint that nobody acts
# on is exactly how a Dart package accumulates the kind of drift
# `verify-serde`/`verify-errors` exist to catch on the Rust side, and this
# plugin has no such gate of its own yet (D-M3) — `dart analyze` is the
# closest thing it has, so it is run at its strictest setting.
analyze-flutter: _flutter-preflight
    cd {{ flutter_plugin_dir }} && dart analyze --fatal-infos

# Unit tests only (`flutter test`, no device) — the plugin's `checkout_
# controller.dart` is pure by design (docs/plans/2026-09-13-flutter-plugin.md,
# D1/D4: no HTTP, no timers, no platform calls in the state machine itself),
# so this needs no emulator, no simulator and no `adb`.
test-flutter: _flutter-preflight
    cd {{ flutter_plugin_dir }} && flutter test

# The ONLY recipe that runs `web_checkout_platform.dart` at all — until this
# landed, the web platform (`window.open`, the origin-pinned `vpay:complete`
# listener, the `popup.closed` poll) had never been executed, only compiled
# (`docs/sdks/parity.md`'s Flutter table row). `test/web/` is `@TestOn
# ('chrome')`, so a bare `flutter test` excludes it entirely (proven: `flutter
# test` still reports "82 passed, 0 skipped" with those files present — this
# is neither a pass nor a skip, it is not in the run at all) and only
# `flutter test --platform chrome` — this recipe, never `just test-flutter`
# — compiles and runs them, in a REAL Google Chrome. Read
# `test/web/web_checkout_platform_test.dart`'s own header before citing a ✅
# off this recipe: it is a browser-executed unit test against a fixture page
# this suite serves itself, never a run against vpay's actual hosted
# checkout page — that header explains the structural reason (an origin
# mismatch between this dev server and `examples/shop`) a true end-to-end
# popup run was attempted and could not be made to work here.
#
# THE DECISIVE PROPERTY: refuses LOUDLY, never a skip, the moment no Chrome
# is reachable — a green run that silently never opened a browser would be
# worse than no test at all. `CHROME_EXECUTABLE` overrides which binary;
# unset, `flutter_tools` itself looks for `google-chrome` on PATH, so this
# recipe's own preflight check mirrors that default rather than inventing a
# different one.
test-flutter-web: _flutter-preflight
    #!/usr/bin/env bash
    set -euo pipefail
    chrome="${CHROME_EXECUTABLE:-google-chrome}"
    if ! command -v "$chrome" >/dev/null 2>&1; then
        echo "test-flutter-web: FAIL — no Chrome reachable ('$chrome' is not on PATH)." >&2
        echo "test-flutter-web: this is a REAL browser suite and refuses to fake one." >&2
        echo "test-flutter-web: install Google Chrome, or set CHROME_EXECUTABLE to point at it." >&2
        exit 1
    fi
    echo "test-flutter-web: using $chrome"
    cd {{ flutter_plugin_dir }}
    CHROME_EXECUTABLE="$chrome" flutter test --platform chrome test/web

# The plugin's Dart core against a REAL, RUNNING vpay stack — Lane D,
# `docs/plans/2026-09-14-flutter-e2e-real-stack.md`. No `MockClient` anywhere
# in the path: `sdks/flutter/vpay_checkout_flutter/test_e2e/
# real_stack_e2e_test.dart` drives the package's own `BrowserClient` and
# `CheckoutController` against real HTTP, on a session minted through
# `examples/shop`'s real server (a real `POST /v1/payment_intents` + `POST
# /v1/checkout/sessions`, authenticated with a real `private_key_jwt`
# exchange).
#
# Since the merchant-loop addition (2026-09-15), this also proves the OTHER
# half of design D1 — that a merchant, not just the payer's device, learns
# a payment happened. The success fixture is the shop's own real order
# (`orders.create`, same as ever); this recipe now also captures that
# order's id and hands it to the Dart suite, which — once the plugin's own
# poll reaches `VpayCheckoutSucceeded` — asks `examples/shop`'s `orders.get`
# whether ITS OWN row, written only by its webhook handler
# (`examples/shop/src/server/webhook.ts`) after a real, signature-verified
# `payment_intent.succeeded` delivery from `vpay-worker`, says `paid`. That
# is a second, independent observer: the shop process, driven by a real
# webhook delivery, never by anything the plugin told it.
#
# Separate from `test-flutter`, the way `test-e2e` is separate from
# `test-web`: `test-flutter` stays stack-independent and MUST keep passing —
# 80 passed, 0 skipped — with the stack down. This recipe needs a stack and
# refuses LOUDLY, never a skip, the moment one is not reachable: a green run
# against nothing listening would be worse than no test at all.
#
# Does NOT bring the stack up and does NOT tear it down — `just demo-up` may
# already be running, shared with other work on this host. It reads two new
# orders through the shop and expires the second one's session; it never
# touches anything else already on the stack.
#
# The one merchant-only call this needs — expiring the second session, to
# prove a session that is not `open` refuses the confirm — is a signed `/v1`
# call this recipe makes itself, with `sdks/nodejs/scripts/vpay-call.mjs` (the
# SDK's sealing path from a shell): it reads WHICHEVER signing seed the running
# shop container already has mounted (`docker cp`, never generated or committed
# here) and pins the server keys `gen-demo-keys` wrote under `.e2e/envelope/`.
test-flutter-e2e: _flutter-preflight
    #!/usr/bin/env bash
    set -euo pipefail
    for tool in curl docker jq node pnpm; do
        command -v "$tool" >/dev/null 2>&1 || { echo "test-flutter-e2e: FAIL — needs '$tool' on PATH" >&2; exit 1; }
    done

    base_url="http://localhost:{{demo_port}}"
    shop_url="http://localhost:{{demo_shop_port}}"

    # THE DECISIVE CHECK. Everything below assumes a real stack; this is
    # where a down stack is refused LOUDLY rather than the rest of this
    # script failing three tools deep with a message that names neither.
    echo "test-flutter-e2e: checking $base_url/healthz"
    if ! curl -fsS -o /dev/null --max-time 5 "$base_url/healthz"; then
        echo "test-flutter-e2e: FAIL — nothing answers $base_url/healthz." >&2
        echo "test-flutter-e2e: this is a REAL end-to-end test and refuses to fake one." >&2
        echo "test-flutter-e2e: bring a stack up first: just demo-up" >&2
        exit 1
    fi
    if ! curl -fsS -o /dev/null --max-time 5 "$shop_url/healthz"; then
        echo "test-flutter-e2e: FAIL — nothing answers $shop_url/healthz (examples/shop)." >&2
        echo "test-flutter-e2e: bring a stack up first: just demo-up" >&2
        exit 1
    fi
    echo "test-flutter-e2e: stack is up"

    export VPAY_DEMO_PROJECT={{demo_project}}
    export VPAY_DEMO_PORT={{demo_port}}
    export VPAY_DEMO_RECEIVER_PORT={{demo_receiver_port}}
    export VPAY_DEMO_ORANGE_PORT={{demo_orange_port}}
    export VPAY_DEMO_CHECKOUT_PORT={{demo_checkout_port}}
    export VPAY_DEMO_SHOP_PORT={{demo_shop_port}}
    export VPAY_DEMO_DASHBOARD_PORT={{demo_dashboard_port}}

    shop_container="$(docker compose {{demo_compose}} ps -q vpay-shop)"
    if [ -z "$shop_container" ]; then
        echo "test-flutter-e2e: FAIL — no running 'vpay-shop' container under project {{demo_project}}." >&2
        exit 1
    fi

    shop_env="$(docker inspect "$shop_container" --format '{{{{range .Config.Env}}{{{{println .}}{{{{end}}')"
    client_id="$(printf '%s\n' "$shop_env" | sed -n 's/^VPAY_CLIENT_ID=//p')"
    publishable_key="$(printf '%s\n' "$shop_env" | sed -n 's/^VPAY_PUBLISHABLE_KEY=//p')"
    seed_path="$(printf '%s\n' "$shop_env" | sed -n 's/^VPAY_SIGNING_SEED_FILE=//p')"
    if [ -z "$client_id" ] || [ -z "$publishable_key" ] || [ -z "$seed_path" ]; then
        echo "test-flutter-e2e: FAIL — could not read VPAY_CLIENT_ID/VPAY_PUBLISHABLE_KEY/VPAY_SIGNING_SEED_FILE" >&2
        echo "test-flutter-e2e:   off the running vpay-shop container's own environment." >&2
        exit 1
    fi
    echo "test-flutter-e2e: shop container is client_id=$client_id"

    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT
    docker cp "$shop_container:$seed_path" "$tmp/merchant.seed"

    # Two real orders, through the shop's real server — the same
    # `orders.create` mutation a buyer's browser calls
    # (`examples/shop/src/server/routers/orders.ts`), which performs the
    # real `POST /v1/payment_intents` + `POST /v1/checkout/sessions` with
    # `private_key_jwt` (`examples/shop/src/server/orders.ts:273`,`:295`).
    mint_order() {
        curl -sS -X POST "$shop_url/api/trpc/orders.create" \
            -H 'Content-Type: application/json' \
            -d "{\"email\":\"$1\",\"lines\":[{\"productId\":\"njangi-tote\",\"quantity\":1}],\"mode\":\"hosted\"}"
    }

    success_order="$(mint_order flutter-e2e-success@example.test)"
    success_url="$(printf '%s' "$success_order" | jq -er '.result.data.url')" || {
        echo "test-flutter-e2e: FAIL — orders.create (success fixture) answered: $success_order" >&2
        exit 1
    }
    # The shop's OWN order id for this session — `examples/shop`'s database
    # row, not anything vpay knows the name of. This is what lets the Dart
    # suite ask the MERCHANT, independently of the poll it already did
    # against vpay itself, whether the payment actually happened
    # (docs/flows/hosted-checkout.md, "every 'it was paid' assertion made on
    # the shop's own database" — the same authority
    # `frontends/tests/e2e/cypress/support/shop.ts`'s `readOrder` is for
    # Cypress).
    success_order_id="$(printf '%s' "$success_order" | jq -er '.result.data.orderId')" || {
        echo "test-flutter-e2e: FAIL — orders.create (success fixture) answered no orderId: $success_order" >&2
        exit 1
    }

    expiring_order="$(mint_order flutter-e2e-expired@example.test)"
    expiring_url="$(printf '%s' "$expiring_order" | jq -er '.result.data.url')" || {
        echo "test-flutter-e2e: FAIL — orders.create (expiry fixture) answered: $expiring_order" >&2
        exit 1
    }
    expiring_cs_id="$(printf '%s' "$expiring_url" | sed -E 's#^[^#]*/c/([a-zA-Z0-9_]+).*#\1#')"
    expiring_cs_secret="${expiring_url#*#}"
    echo "test-flutter-e2e: minted 2 real checkout sessions (real signed calls, real cs_… ids)"

    # Read the expiring session ONCE while it is still `open`, to capture
    # the intent's own client_secret (D2 item 1) BEFORE expiring it below —
    # the whole point of this fixture
    # (docs/flows/hosted-checkout.md, "A session that is not open refuses
    # the confirm").
    expiring_session="$(curl -fsS "$base_url/v1/browser/checkout/sessions/${expiring_cs_id}?key=${publishable_key}&client_secret=${expiring_cs_secret}")"
    expiring_intent_id="$(printf '%s' "$expiring_session" | jq -er '.payment_intent.id')"
    expiring_intent_secret="$(printf '%s' "$expiring_session" | jq -er '.payment_intent.client_secret')"

    # The merchant-only call: a signed `POST /v1/checkout/sessions/{id}/expire`,
    # sealed with whichever seed the running shop container actually has.
    pnpm install --filter @vaam-apps/vpay-sdk... >/dev/null
    pnpm --filter @vaam-apps/vpay-sdk build >/dev/null
    expire_status=0
    VPAY_BASE_URL="$base_url" VPAY_MERCHANT_CLIENT_ID="$client_id" \
        VPAY_MERCHANT_SIGNING_SEED_PATH="$tmp/merchant.seed" \
        VPAY_SERVER_KEY_CURRENT_PATH="$PWD/.e2e/envelope/current.pub" \
        VPAY_SERVER_KEY_NEXT_PATH="$PWD/.e2e/envelope/next.pub" \
        VPAY_AUDIENCE="$base_url" \
        node sdks/nodejs/scripts/vpay-call.mjs POST "/checkout/sessions/${expiring_cs_id}/expire" \
            --key "test-flutter-e2e-expire-$(date +%s)-$$" >"$tmp/expire.json" 2>"$tmp/expire.err" || expire_status=$?
    if [ "$expire_status" != "0" ]; then
        echo "test-flutter-e2e: FAIL — expiring the fixture session failed (exit $expire_status):" >&2
        cat "$tmp/expire.err" "$tmp/expire.json" >&2
        exit 1
    fi
    echo "test-flutter-e2e: expired session $expiring_cs_id (real signed call, real 200)"

    fixture="$tmp/fixture.json"
    jq -n \
        --arg baseUrl "$base_url" \
        --arg publishableKey "$publishable_key" \
        --arg successSessionUrl "$success_url" \
        --arg expiredSessionUrl "$expiring_url" \
        --arg expiredIntentId "$expiring_intent_id" \
        --arg expiredIntentClientSecret "$expiring_intent_secret" \
        --arg shopUrl "$shop_url" \
        --arg successOrderId "$success_order_id" \
        '{baseUrl: $baseUrl, publishableKey: $publishableKey, successSessionUrl: $successSessionUrl, expiredSessionUrl: $expiredSessionUrl, expiredIntentId: $expiredIntentId, expiredIntentClientSecret: $expiredIntentClientSecret, shopUrl: $shopUrl, successOrderId: $successOrderId}' \
        > "$fixture"

    echo "test-flutter-e2e: fixture written — driving the plugin's own BrowserClient/CheckoutController"
    cd {{ flutter_plugin_dir }}
    VPAY_E2E_FIXTURE_FILE="$fixture" flutter test test_e2e

# Lane E (docs/plans/2026-09-13-flutter-plugin.md D1/D5) — the ONLY recipe in
# this file that drives the real `VpayCheckoutActivity` and the real
# browser tab (a Custom Tab) it opens, on a real (headless) Android
# emulator. Everything above this line proves the Dart core; nothing above
# it has ever opened the native window at all — `docs/sdks/parity.md`'s
# dated ⛔ rows say so.
#
# This used to also drive an in-app `WebView` (`checkout_window_test.dart`,
# run as a third "window suite" alongside the two below) — retired
# 2026-09-16 along with the WebView itself, D5's "browser, not WebView"
# revision (`docs/status/mobile-flutter-plugin.md`).
#
# Separate from `test-flutter` (stack-independent, MUST keep passing with
# nothing running) and from `test-flutter-e2e` (no device, no window —
# `test_e2e/real_stack_e2e_test.dart`'s own header names exactly this gap).
# THE DECISIVE PROPERTY: this recipe refuses LOUDLY, never a skip, the
# moment no Android device answers `adb` — a green run with nothing
# connected would be worse than no test at all.
#
# Needs, on top of `test-flutter-e2e`'s own tools, `adb` on PATH and an
# emulator or device already running. It does not boot one itself — booting
# is slow, this host is shared, and a recipe that silently starts an
# emulator is a recipe that silently leaves one running. Point it at a
# specific device with `VPAY_EMULATOR_SERIAL=emulator-5566 just
# test-flutter-emulator`; left unset, it looks for exactly one attached
# device whose own AVD name is `vpay_e2e_avd` (Lane E's own AVD, never
# `webank_kyc` or any other device already on this host) and refuses if it
# finds zero or more than one.
#
# Does NOT bring the stack up and does NOT tear it down, the same contract
# `test-flutter-e2e` has — this host runs `just demo-up` shared with other
# work. It DOES call `adb reverse` on the device it selected, for the two
# ports the checkout page needs reachable from inside the emulator's own
# network namespace as plain "localhost" (`EmulatorFixture.baseUrl`'s own
# doc comment explains why `adb reverse` rather than rewriting the URL to
# `10.0.2.2`: the checkout page's OWN client-side JS calls
# `NEXT_PUBLIC_VPAY_API_URL`, baked into the container as `localhost:8080`,
# and `adb reverse` is the one fix that makes that string resolve correctly
# for both this recipe's own HTTP calls and the payer's browser's).
test-flutter-emulator: _flutter-preflight
    #!/usr/bin/env bash
    set -euo pipefail
    for tool in adb curl docker jq; do
        command -v "$tool" >/dev/null 2>&1 || { echo "test-flutter-emulator: FAIL — needs '$tool' on PATH" >&2; exit 1; }
    done

    # THE DECISIVE CHECK, first and loud — see this recipe's own comment.
    device="${VPAY_EMULATOR_SERIAL:-}"
    if [ -z "$device" ]; then
        candidates=""
        while IFS=$'\t' read -r serial state; do
            [ "$state" = "device" ] || continue
            case "$serial" in emulator-*) ;; *) continue ;; esac
            avd_name="$(adb -s "$serial" emu avd name 2>/dev/null | head -1 | tr -d '\r')"
            if [ "$avd_name" = "vpay_e2e_avd" ]; then
                candidates="$candidates $serial"
            fi
        done < <(adb devices | tail -n +2)
        candidates="$(echo "$candidates" | xargs -n1 2>/dev/null || true)"
        count="$(echo -n "$candidates" | grep -c . || true)"
        if [ "$count" -eq 0 ]; then
            echo "test-flutter-emulator: FAIL — no attached device is running the 'vpay_e2e_avd' AVD." >&2
            echo "test-flutter-emulator: this is a REAL emulator suite and refuses to fake one." >&2
            echo "test-flutter-emulator: boot it first, e.g.:" >&2
            echo "test-flutter-emulator:   \$ANDROID_HOME/emulator/emulator -avd vpay_e2e_avd -no-window -no-audio -no-boot-anim -gpu swiftshader_indirect -no-snapshot" >&2
            echo "test-flutter-emulator: or set VPAY_EMULATOR_SERIAL to name a different attached device." >&2
            exit 1
        fi
        if [ "$count" -gt 1 ]; then
            echo "test-flutter-emulator: FAIL — more than one attached device is running 'vpay_e2e_avd':$candidates" >&2
            echo "test-flutter-emulator: set VPAY_EMULATOR_SERIAL to disambiguate." >&2
            exit 1
        fi
        device="$(echo "$candidates" | xargs)"
    fi
    if ! adb -s "$device" get-state >/dev/null 2>&1; then
        echo "test-flutter-emulator: FAIL — '$device' is not answering adb." >&2
        exit 1
    fi
    echo "test-flutter-emulator: driving device $device"

    base_url="http://localhost:{{demo_port}}"
    checkout_url="http://localhost:{{demo_checkout_port}}"
    shop_url="http://localhost:{{demo_shop_port}}"

    echo "test-flutter-emulator: checking $base_url/healthz"
    if ! curl -fsS -o /dev/null --max-time 5 "$base_url/healthz"; then
        echo "test-flutter-emulator: FAIL — nothing answers $base_url/healthz." >&2
        echo "test-flutter-emulator: bring a stack up first: just demo-up" >&2
        exit 1
    fi
    if ! curl -fsS -o /dev/null --max-time 5 "$shop_url/healthz"; then
        echo "test-flutter-emulator: FAIL — nothing answers $shop_url/healthz (examples/shop)." >&2
        exit 1
    fi
    echo "test-flutter-emulator: stack is up"

    # Makes "localhost:8080" and "localhost:3080" inside the emulator's own
    # network namespace tunnel back to this host's same ports over adb —
    # see this recipe's own header comment for why this, not 10.0.2.2.
    adb -s "$device" reverse "tcp:{{demo_port}}" "tcp:{{demo_port}}"
    adb -s "$device" reverse "tcp:{{demo_checkout_port}}" "tcp:{{demo_checkout_port}}"
    echo "test-flutter-emulator: adb reverse armed for {{demo_port}} and {{demo_checkout_port}}"

    # Two real, independent hosted sessions through examples/shop's own
    # real server (D2/D6) — the same `orders.create` mutation a buyer's
    # browser calls (`examples/shop/src/server/routers/orders.ts`), which
    # performs a real `POST /v1/payment_intents` + `POST
    # /v1/checkout/sessions`. Neither is pre-confirmed: unlike
    # `test-flutter-e2e`'s fixture, both the dismiss and external-browser
    # suites below open a real session and drive it to a real dismissal,
    # never a confirm, so `requires_payment_method` sessions serve them
    # just as well as ones this recipe already settled with a raw HTTP
    # call — kept unconfirmed anyway since nothing here needs them settled.
    mint_order() {
        curl -sS -X POST "$shop_url/api/trpc/orders.create" \
            -H 'Content-Type: application/json' \
            -d "{\"email\":\"$1\",\"lines\":[{\"productId\":\"njangi-tote\",\"quantity\":1}],\"mode\":\"hosted\"}"
    }

    # `EmulatorFixture` still carries `sessionUrl`/`publishableKey` under
    # the "window"-flavoured names history left behind — the suite that
    # read `publishableKey` (`checkout_window_test.dart`, driving a real
    # MTN push through an in-app WebView's own confirm UI) was retired
    # 2026-09-16 along with that WebView (`docs/status/
    # mobile-flutter-plugin.md`). `sessionUrl` itself lives on: it is what
    # `checkout_dismiss_test.dart` opens and back-presses out of below.
    # `publishable_key` is still minted and still sent in the fixture JSON
    # only because `support/fixture.dart`'s `EmulatorFixture.load` still
    # requires the field non-empty — trimming it is a separate change.
    session_order="$(mint_order laneE-session@example.test)"
    session_url="$(printf '%s' "$session_order" | jq -er '.result.data.url')" || {
        echo "test-flutter-emulator: FAIL — orders.create (session fixture) answered: $session_order" >&2
        exit 1
    }
    dismiss_order="$(mint_order laneE-dismiss@example.test)"
    dismiss_url="$(printf '%s' "$dismiss_order" | jq -er '.result.data.url')" || {
        echo "test-flutter-emulator: FAIL — orders.create (dismiss fixture) answered: $dismiss_order" >&2
        exit 1
    }
    publishable_key="$(printf '%s' "$session_url" | sed -E 's/.*[?&]key=([^&#]*).*/\1/')"
    if [ -z "$publishable_key" ] || [ "$publishable_key" = "$session_url" ]; then
        echo "test-flutter-emulator: FAIL — could not read ?key=... off the minted session url: $session_url" >&2
        exit 1
    fi
    echo "test-flutter-emulator: minted 2 real, unconfirmed hosted sessions (key=$publishable_key)"

    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"; adb -s "'"$device"'" reverse --remove "tcp:{{demo_port}}" >/dev/null 2>&1 || true; adb -s "'"$device"'" reverse --remove "tcp:{{demo_checkout_port}}" >/dev/null 2>&1 || true' EXIT
    fixture="$tmp/fixture.json"
    jq -n \
        --arg baseUrl "$base_url" \
        --arg publishableKey "$publishable_key" \
        --arg sessionUrl "$session_url" \
        --arg dismissSessionUrl "$dismiss_url" \
        --arg mtnSucceedsMsisdn "237600000100" \
        '{baseUrl: $baseUrl, publishableKey: $publishableKey, sessionUrl: $sessionUrl, dismissSessionUrl: $dismissSessionUrl, mtnSucceedsMsisdn: $mtnSucceedsMsisdn}' \
        > "$fixture"
    # `--dart-define`, not `VPAY_E2E_FIXTURE_FILE` in the child process's
    # environment — `integration_test` runs the compiled app ON THE
    # DEVICE, a separate Android process the host shell's environment
    # never reaches. See `support/fixture.dart`'s own doc comment.
    fixture_b64="$(base64 -w0 "$fixture")"

    example_dir="{{ flutter_plugin_dir }}/example"
    echo "test-flutter-emulator: resolving the example app's own dependencies"
    (cd "$example_dir" && flutter pub get) >/dev/null

    echo "test-flutter-emulator: === dismiss suite (real back press -> real dismissal) ==="
    dismiss_log="$tmp/dismiss.log"
    : > "$dismiss_log"
    (cd "$example_dir" && flutter test integration_test/checkout_dismiss_test.dart -d "$device" --dart-define="VPAY_E2E_FIXTURE_B64=$fixture_b64" > "$dismiss_log" 2>&1) &
    dismiss_pid=$!

    # Watched off `$dismiss_log` itself, NOT `adb logcat` — measured on
    # this host: `print()` inside a `flutter test integration_test/…`
    # process reaches the flutter tool's own relayed console (what lands
    # in `$dismiss_log`) but never reaches `adb logcat` at all under this
    # execution mode, so a logcat-based watch here silently never fires
    # and every run fell through to the WARNING below and then to the
    # dismiss suite's own timeout.
    marker_deadline=$((SECONDS + 90))
    pressed=0
    while [ $SECONDS -lt $marker_deadline ]; do
        if grep -q 'LANE_E_DISMISS_TEST_READY' "$dismiss_log" 2>/dev/null; then
            activity_deadline=$((SECONDS + 5))
            while [ $SECONDS -lt $activity_deadline ]; do
                # Specifically the RESUMED record, not just any mention —
                # `dumpsys activity activities` keeps a finished Activity's
                # history entry around too, which matched immediately and
                # let this loop send the key press before
                # VpayCheckoutActivity had actually taken focus (measured:
                # the earlier plain `grep -q 'VpayCheckoutActivity'` broke
                # out on the first iteration and the resulting keyevent hit
                # the wrong window).
                if adb -s "$device" shell dumpsys activity activities 2>/dev/null \
                    | grep -qE '(mResumedActivity|ResumedActivity:|topResumedActivity=).*VpayCheckoutActivity'; then
                    break
                fi
                sleep 0.2
            done
            sleep 0.3
            adb -s "$device" shell input keyevent 4
            pressed=1
            break
        fi
        sleep 0.5
    done
    if [ "$pressed" -eq 0 ]; then
        echo "test-flutter-emulator: WARNING — never saw LANE_E_DISMISS_TEST_READY; the dismiss suite will time out and fail on its own" >&2
    fi

    dismiss_status=0
    wait "$dismiss_pid" || dismiss_status=$?
    cat "$dismiss_log"

    echo "test-flutter-emulator: === external browser suite (real Custom Tab, real back press -> real dismissed) ==="
    external_browser_log="$tmp/external_browser.log"
    : > "$external_browser_log"
    (cd "$example_dir" && flutter test integration_test/checkout_external_browser_test.dart -d "$device" --dart-define="VPAY_E2E_FIXTURE_B64=$fixture_b64" > "$external_browser_log" 2>&1) &
    external_browser_pid=$!

    # Same rationale as the dismiss suite above: watched off the suite's
    # own relayed console, not `adb logcat`.
    marker_deadline=$((SECONDS + 90))
    pressed=0
    while [ $SECONDS -lt $marker_deadline ]; do
        if grep -q 'LANE_D8_EXTERNAL_BROWSER_READY' "$external_browser_log" 2>/dev/null; then
            activity_deadline=$((SECONDS + 5))
            while [ $SECONDS -lt $activity_deadline ]; do
                # A Custom Tab is Chrome's own Activity, not
                # VpayCheckoutActivity — the resumed component belongs to
                # `com.android.chrome` once the tab has actually taken
                # focus.
                if adb -s "$device" shell dumpsys activity activities 2>/dev/null \
                    | grep -qE '(mResumedActivity|ResumedActivity:|topResumedActivity=).*com\.android\.chrome'; then
                    break
                fi
                sleep 0.2
            done
            sleep 0.3
            adb -s "$device" shell input keyevent 4
            pressed=1
            break
        fi
        sleep 0.5
    done
    if [ "$pressed" -eq 0 ]; then
        echo "test-flutter-emulator: WARNING — never saw LANE_D8_EXTERNAL_BROWSER_READY; the external browser suite will time out and fail on its own" >&2
    fi

    external_browser_status=0
    wait "$external_browser_pid" || external_browser_status=$?
    cat "$external_browser_log"

    if [ "$dismiss_status" -ne 0 ] || [ "$external_browser_status" -ne 0 ]; then
        echo "test-flutter-emulator: FAIL — dismiss suite exit $dismiss_status, external browser suite exit $external_browser_status" >&2
        exit 1
    fi
    echo "test-flutter-emulator: both suites green"

# ----------------------------------------------------------------- tauri ---
#
# `tauri-plugin-vpay-checkout` (docs/plans/2026-09-22-tauri-plugin.md,
# ADR-0023) — the second payer surface, after the Flutter plugin above, and
# it sits here for the same reason: it is not a merchant SDK.
#
# **NONE OF THE RUST RECIPES BELOW IS IN `just ci` OR `just verify`** (T7),
# and there are two separate reasons, neither of which a comment can fix:
# the `tauri` crate does not build on Linux without `libwebkit2gtk-4.1-dev`,
# which the CI image does not carry, and `check-tauri-mobile` needs an
# Android and an Apple target the CI image has no toolchain for. Adding
# either is a runner-image change — the maintainer's call. `just ci` and
# `just verify` are deliberately untouched by this block, and the gate tally
# in this file's own header is unchanged at sixteen.
#
# The JavaScript half needs no recipe to be gated and has none of its own
# beyond the convenience one below: `pnpm-workspace.yaml` names
# `sdks/tauri/*`, so `just lint-web` (`pnpm -r typecheck`, `pnpm -r lint`),
# `just test-web` (`pnpm -r test`) and `just fmt-check-web`
# (`prettier --check .`) already reach `@vaam-apps/vpay-tauri-checkout`, and
# CI's `web` job filter already names `**/*.ts`. `test-tauri-js` below exists
# only to scope a run to this one package while iterating on it.
#
# `docs/sdks/parity.md`'s Tauri table carries the dated ⛔ that says all of
# this where a reader who trusts a green build will actually look; it is not
# this comment's job to duplicate it.
#
# The crate is its OWN Cargo workspace (T2), which is why every recipe below
# passes `--manifest-path` rather than `-p`: `cargo clippy --workspace`,
# `cargo nextest run --workspace` and `cargo deny` at the repository root
# cannot see this crate at all, by design, so these are the only commands in
# the repository that compile it.
tauri_plugin_dir := "sdks/tauri/tauri-plugin-vpay-checkout"

# Fail clearly, and only once, when the plugin is not there — shared by the
# recipes below so the message is identical everywhere it can occur, exactly
# as `_flutter-preflight` is for the block above.
_tauri-preflight:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ ! -d "{{ tauri_plugin_dir }}" ]; then
        echo "{{ tauri_plugin_dir }}: FAIL — this directory does not exist." >&2
        echo "  docs/plans/2026-09-22-tauri-plugin-brief.md creates it; until it" >&2
        echo "  lands there is nothing here for cargo or pnpm to build, and this" >&2
        echo "  recipe refuses rather than fail several commands deep with an" >&2
        echo "  error naming neither this repository nor the actual problem." >&2
        exit 1
    fi
    if [ ! -f "{{ tauri_plugin_dir }}/Cargo.toml" ]; then
        echo "{{ tauri_plugin_dir }}/Cargo.toml: FAIL — the directory exists and" >&2
        echo "  the crate manifest does not. Every recipe in this block drives" >&2
        echo "  cargo through --manifest-path, because this crate is its own" >&2
        echo "  workspace (ADR-0023, T2)." >&2
        exit 1
    fi

# The crate's own unit suite. `cargo test`, not `cargo nextest run`: this is
# a one-crate workspace of its own and nextest is not worth the second tool
# here — and `cargo test` runs the doctests in the same invocation, which on
# this crate is the `init()` example in `src/lib.rs` that nothing else would
# ever compile.
test-tauri-rust: _tauri-preflight
    cargo test --manifest-path {{ tauri_plugin_dir }}/Cargo.toml

# The native sheet's core: no `tauri`, so (unlike the recipes around it) it
# builds on a plain runner and IS gated in CI. It carries the number rules, the
# config rules, the API calls and the wait.
test-tauri-core: _tauri-preflight
    cargo test --manifest-path {{ tauri_plugin_dir }}/core/Cargo.toml
    cargo clippy --manifest-path {{ tauri_plugin_dir }}/core/Cargo.toml --all-targets -- -D warnings
    cargo fmt --manifest-path {{ tauri_plugin_dir }}/core/Cargo.toml --check

# Rewrite the Kotlin, Swift and TypeScript copies of the plugin's wire types
# from the Rust ones (`core/src/wire.rs`), with specta. Run it after changing a
# wire type, and commit the three generated files.
gen-tauri-wire-types: _tauri-preflight
    {{ tauri_plugin_dir }}/wire-types.sh generate

# Fails when a committed generated copy differs from what the Rust types
# generate now. No `tauri`: it builds on a plain runner, so CI runs it.
check-tauri-wire-types: _tauri-preflight
    {{ tauri_plugin_dir }}/wire-types.sh check

# The Android library of the native sheet, compiled with Compose the way an
# app's Gradle build would, plus its JVM tests. Needs an Android SDK and a JDK;
# `tauri-native.yml` runs the same script.
compile-tauri-android: _tauri-preflight
    {{ tauri_plugin_dir }}/android-ci/compile.sh

# The iOS Swift package of the native sheet, for the simulator. macOS and Xcode.
compile-tauri-ios: _tauri-preflight
    {{ tauri_plugin_dir }}/ios-ci/compile.sh

# The root `just clippy` runs `--workspace`, and this crate is in no
# workspace of the root's (T2), so this is the ONLY thing in the repository
# that lints it. The crate restates ADR-0007's deny list in its own
# `[lints.clippy]` table for the same reason — `lints.workspace = true`
# needs a parent workspace.
clippy-tauri-rust: _tauri-preflight
    cargo clippy --manifest-path {{ tauri_plugin_dir }}/Cargo.toml --all-targets -- -D warnings

# The guest-JS suite, scoped. `just test-web`'s `pnpm -r test` already runs
# this package; the recipe exists so a single-package iteration loop is
# written down once and correctly (the package's own `test` script builds
# `@vaam-apps/vpay-stripe-js` first, because its types resolve through that
# package's `exports` to `dist/`).
test-tauri-js: _tauri-preflight
    pnpm --filter @vaam-apps/vpay-tauri-checkout test

# The two mobile targets, type-checked without an NDK or a device. This is
# the cheapest thing that proves the `#[cfg(mobile)]` half of the crate still
# compiles; it proves NOTHING about the Kotlin or the Swift, which no gate
# and no recipe in this repository builds — that is the example app's
# `cargo tauri android build` / `cargo tauri ios build`.
#
# `rustup target add aarch64-linux-android aarch64-apple-ios` first.
# `IPHONEOS_DEPLOYMENT_TARGET` is NOT set here on purpose: swift-rs defaults
# to iOS 13.0, the Swift host needs 15.0 for `sheetPresentationController`,
# and that is handled by an `if #available(iOS 15.0, *)` guard in
# `VpayCheckoutExternalBrowserSession.swift` rather than by an environment
# variable a caller has to remember. If this stops building with a Swift
# availability error, that guard is what regressed.
check-tauri-mobile: _tauri-preflight
    cargo check --manifest-path {{ tauri_plugin_dir }}/Cargo.toml --target aarch64-linux-android
    cargo check --manifest-path {{ tauri_plugin_dir }}/Cargo.toml --target aarch64-apple-ios

# Vendors `@vaam-apps/vpay-stripe-js`'s build output into
# `examples/checkout-browser/dist/stripe-js/`, which its `index.html` imports
# as a plain relative ESM path (no bundler, no import map). A COPY rather
# than a symlink: the compose/CI environment that eventually serves this
# directory should not need `sdks/` on the same filesystem, and a symlink
# would silently stop working the day that stops being true. The whole
# `dist/index.js` module graph is needed, not just that one file — it
# imports `./client.js`, `./errors.js` and `./types.js` by relative
# specifier, so copying only `index.js` (as this recipe used to be
# documented as doing) would 404 in the browser on the first import.
#
# `examples/checkout-browser/dist/` is covered by the repo-wide `dist/`
# .gitignore entry, same as every other package's build output — nothing new
# to ignore.
build-checkout-browser: build-sdk-browser
    #!/usr/bin/env bash
    set -euo pipefail
    rm -rf examples/checkout-browser/dist/stripe-js
    mkdir -p examples/checkout-browser/dist/stripe-js
    cp sdks/stripe-js/dist/*.js sdks/stripe-js/dist/*.d.ts examples/checkout-browser/dist/stripe-js/
    echo "build-checkout-browser: vendored sdks/stripe-js/dist/ into examples/checkout-browser/dist/stripe-js/"

# Installs the `wasm-bindgen` command-line tool at the version `Cargo.lock` pins
# for the crate, if the one on PATH is not that. CI runs this, not a copy of it,
# so the version has one source. `cargo install` and not a prebuilt download:
# the tool and the crate agree on a private interface, and a download pinned
# anywhere but the lock is a second place for the version to drift from.
wasm-tools:
    #!/usr/bin/env bash
    set -euo pipefail
    wanted="$(awk '/^name = "wasm-bindgen"$/ {getline; gsub(/version = |"/, ""); print; exit}' Cargo.lock)"
    if command -v wasm-bindgen >/dev/null 2>&1 && [ "$(wasm-bindgen --version | awk '{print $2}')" = "$wanted" ]; then
        echo "wasm-tools: wasm-bindgen $wanted is installed"
    else
        cargo install wasm-bindgen-cli --locked --version "$wanted"
    fi
    rustup target add wasm32-unknown-unknown

# The Node SDK's sealing module and the Rust crate it is built from.
#
# `@vaam-apps/vpay-sdk` does not implement the signed transport in TypeScript:
# it calls `sdks/rust/wasm` (the Rust SDK's own sealing path over cratestack's
# envelope), compiled to WebAssembly and wrapped for Node by `wasm-bindgen`.
# So there is no cross-implementation conformance recipe to run — there is one
# implementation — and the old `sdk-conformance-node` (a Node-minted JWT checked
# by the Rust verifier) went with the JWT.
#
# `wasm-bindgen`'s command-line tool has to be exactly the version of the crate
# `Cargo.lock` pins; `scripts/build-wasm.sh` says which to install when it is not.
wasm-build:
    bash sdks/nodejs/scripts/build-wasm.sh

# The same crate with its `responder` feature on: cratestack's server envelope,
# which the Node SDK's vitest suites run against. Not shipped.
wasm-build-test:
    bash sdks/nodejs/scripts/build-wasm.sh --responder

# Cypress against the real stack, from nothing.
#
# CHANGED IN STEP 9 (lane 6), and the change is a correction rather than an
# extension: this recipe used to bring up `compose.yml -f compose.e2e.yml`
# only, which has no registered merchant anybody holds a private key for
# (`config/application.yml`'s `acme-cameroon` carries a placeholder modulus).
# Every spec that mints anything — `checkout.cy.ts` since Step 5c, both shop
# specs now — failed there with `invalid_client`. CI's `e2e` job has always
# added `-f compose.demo.yml` and run `gen-demo-keys` first; this recipe now
# does what that job does, so "green in CI" and "green locally" mean the same
# run.
#
# The three build steps are prerequisites rather than lines in the body so
# that a failure in one names itself. `gen-demo-keys` writes the throwaway key
# pairs and the profile overlay; `build-sdk-node` makes `@vaam-apps/vpay-sdk`'s gitignored
# `dist/` exist for `cy.task('mintCheckoutPaymentIntent')`; `build-checkout-browser`
# vendors `@vaam-apps/vpay-stripe-js`'s into `examples/checkout-browser/`.
#
# Every service, not `demo_services`: the dashboard is in the file set and
# `dashboard.cy.ts` visits it.
# Creates the demo dashboard's staff member against a RUNNING stack, and keeps
# the one-time password it prints.
#
# `vpay-server staff add` is the only way a staff member is made by hand
# ([ADR-0036](docs/adr/0036-the-console-is-a-signed-message-under-a-paired-key.md)).
# It needs the same configuration and the same database the server has, so it
# runs as a one-off container in the stack rather than on the host —
# `--no-deps` because the stack is expected to be up already, and `-T` so
# stdout is the password and nothing else.
#
# **What it prints depends on the overlay** (ADR-0037): where `human_login` is
# served, stdout is a generated one-time password and `must_change` is set; where
# it is not, stdout is the new member's `stf_…` id and there is no credential.
# The generated demo overlay serves `human_login` since VPA-5c (`gen-demo-keys`
# writes `staff_auth` and `dashboard_client`), so this recipe expects a
# password, and says so and fails if it was handed an id: an overlay that
# predates VPA-5c is the usual cause, and `gen-demo-keys` regenerates it.
#
# The password goes to `demo_staff_password_file` (mode 0600, git-ignored under
# `.e2e/`), and nowhere else: `dashboardTasks.ts` reads it in Node, so it is in
# no `Cypress.env`, no argument list and no log. It is printed ONCE and only its
# argon2id hash is stored, so the file is the only copy there will ever be.
#
# Idempotent in the only way it can be: a second run hits the
# `staff_members_email_key` unique index and fails, and if the password file
# from the first run is still there that is a no-op and this says so.
demo-staff:
    #!/usr/bin/env bash
    set -uo pipefail
    export VPAY_DEMO_PROJECT={{demo_project}}
    export VPAY_DEMO_PORT={{demo_port}}
    export VPAY_DEMO_RECEIVER_PORT={{demo_receiver_port}}
    export VPAY_DEMO_ORANGE_PORT={{demo_orange_port}}
    export VPAY_DEMO_CHECKOUT_PORT={{demo_checkout_port}}
    export VPAY_DEMO_SHOP_PORT={{demo_shop_port}}
    export VPAY_DEMO_DASHBOARD_PORT={{demo_dashboard_port}}

    out={{demo_staff_password_file}}
    mkdir -p "$(dirname "$out")"
    stderr=$(mktemp)
    trap 'rm -f "$stderr"' EXIT

    stdout=$(docker compose {{demo_compose}} run --rm --no-deps -T vpay-server \
        staff add \
        --merchant {{demo_staff_merchant}} \
        --email {{demo_staff_email}} \
        --name '{{demo_staff_name}}' 2>"$stderr")
    status=$?

    if [ "$status" -ne 0 ]; then
        # `-f` as well as `-s`, because `-s` is true of a DIRECTORY too and
        # this branch would then report a password kept in something that
        # cannot hold one (exp28 review).
        #
        # AND only for the failure that says so: the unique index on the email
        # (`staff_members_email_key`, which `staff add` reports with the
        # constraint name). Any other failure with a password file lying about
        # (the server not reachable, the database down, a tenant that does not
        # exist) used to be reported as "already exists", which is how a stale
        # file from a previous stack read as success.
        if [ -f "$out" ] && [ -s "$out" ] && grep -q 'staff_members_email_key' "$stderr"; then
            echo "demo-staff: {{demo_staff_email}} already exists; keeping the password in $out"
            exit 0
        fi
        echo "demo-staff: FAIL — \`staff add\` exited $status without reporting that the member already exists; any password in $out is not evidence of one." >&2
        echo "demo-staff: a one-time password is printed ONCE and only its hash is stored, so if" >&2
        echo "demo-staff: the account exists its password cannot be recovered. \`just demo-down\`" >&2
        echo "demo-staff: (which deletes the volumes) and start again." >&2
        cat "$stderr" >&2
        exit 1
    fi

    password=$(printf '%s\n' "$stdout" | grep -v '^[[:space:]]*$' | tail -n 1)
    if [ -z "$password" ]; then
        echo "demo-staff: FAIL — \`staff add\` succeeded but printed nothing on stdout." >&2
        cat "$stderr" >&2
        exit 1
    fi
    # An id is what a deployment that does NOT serve `human_login` prints. It
    # is not a password, and writing it to the password file would make every
    # sign-in the Cypress spec attempts fail at the first step with a message
    # about a credential, which is the one thing that is not wrong. The member
    # exists either way.
    case "$password" in
        stf_*)
            echo "demo-staff: FAIL — {{demo_staff_email}} was created as $password but \`staff add\` printed an id, not a password:" >&2
            echo "demo-staff: this stack does not serve human_login. The generated overlay does since VPA-5c, so" >&2
            echo "demo-staff: it is stale: \`just demo-down\`, \`rm .e2e/application-demo.yml\`, \`just gen-demo-keys\`, start again." >&2
            exit 1
            ;;
    esac
    # CHECKED, because `set -uo pipefail` has no `-e` and a redirect that
    # fails here is silent. Found by the exp28 review, by running this recipe
    # with `demo_project` set to a value that made `$out` name a DIRECTORY:
    # the write failed, `chmod 0600` succeeded — on the directory, which the
    # stack bind-mounts — and this line still said "created". The password is
    # printed once and only its argon2id hash is stored, so a credential that
    # is claimed to be on disk and is not is unrecoverable.
    if ! (umask 077; printf '%s' "$password" > "$out") || [ ! -f "$out" ] || [ ! -s "$out" ]; then
        echo "demo-staff: FAIL — {{demo_staff_email}} was created but the password could not" >&2
        echo "demo-staff: be written to $out, and it is printed once. \`just demo-down\` (which" >&2
        echo "demo-staff: deletes the volumes) and start again." >&2
        exit 1
    fi
    chmod 0600 "$out"
    echo "demo-staff: created {{demo_staff_email}} for {{demo_staff_merchant}}; the one-time password is in $out"

test-e2e: gen-demo-keys build-sdk-node build-checkout-browser
    #!/usr/bin/env bash
    set -uo pipefail
    export VPAY_DEMO_PROJECT={{demo_project}}
    export VPAY_DEMO_PORT={{demo_port}}
    export VPAY_DEMO_RECEIVER_PORT={{demo_receiver_port}}
    export VPAY_DEMO_ORANGE_PORT={{demo_orange_port}}
    export VPAY_DEMO_CHECKOUT_PORT={{demo_checkout_port}}
    export VPAY_DEMO_SHOP_PORT={{demo_shop_port}}
    export VPAY_DEMO_DASHBOARD_PORT={{demo_dashboard_port}}
    export CHECKOUT_BROWSER_PORT={{demo_fixture_port}}
    export VPAY_E2E_FRAME_FIXTURE_PORT=$(({{demo_fixture_port}} + 1))

    set -e
    docker compose {{demo_compose}} down -v
    # The volumes are gone, and with them the member the password in this file
    # belonged to. A file that outlives them makes `demo-staff` report a member
    # that no longer exists, and the spec then signs in with a dead password.
    rm -f {{demo_staff_password_file}}
    docker compose {{demo_compose}} up -d --build --wait
    set +e

    # `vpay-server` is `FROM scratch` and can carry no healthcheck (see
    # compose.e2e.yml), so `--wait` above reports it merely *started*.
    # Readiness is observed from outside, exactly as CI's e2e job does it.
    echo "test-e2e: waiting for http://localhost:{{demo_port}}/healthz"
    deadline=$((SECONDS + 120))
    until curl -fsS -o /dev/null http://localhost:{{demo_port}}/healthz; do
        if [ "$SECONDS" -ge "$deadline" ]; then
            echo "test-e2e: FAIL — /healthz did not answer within 120s" >&2
            docker compose {{demo_compose}} ps >&2
            docker compose {{demo_compose}} logs --tail 80 vpay-server >&2
            docker compose {{demo_compose}} down -v
            exit 1
        fi
        sleep 2
    done

    # The three browser surfaces the specs visit. Polled rather than assumed:
    # a Cypress failure on "cannot verify this server is running" says nothing
    # about which of them is missing.
    for probe in "dashboard http://localhost:{{demo_dashboard_port}}/" \
                 "shop http://localhost:{{demo_shop_port}}/healthz" \
                 "checkout http://localhost:{{demo_checkout_port}}/healthz"; do
        name=${probe%% *}; url=${probe##* }
        echo "test-e2e: waiting for $name on $url"
        deadline=$((SECONDS + 120))
        until curl -fsS -o /dev/null "$url"; do
            if [ "$SECONDS" -ge "$deadline" ]; then
                echo "test-e2e: FAIL — $name never answered $url" >&2
                docker compose {{demo_compose}} logs --tail 60 >&2
                docker compose {{demo_compose}} down -v
                exit 1
            fi
            sleep 2
        done
    done

    # The dashboard's staff member, created against the RUNNING stack
    # (`dashboard-human-login.cy.ts` signs in as them; VPA-5c). `demo-staff` is
    # CALLED rather than copied, and every override is repeated on the
    # sub-invocation because `just` passes the environment on and its variable
    # overrides not at all. `demo_dashboard_merchant` is among them: without
    # it a `just demo_dashboard_merchant=… test-e2e` would create the member in
    # the default tenant while the overlay binds the dashboard to the other,
    # and every sign-in would die at /authorize (the exp35 review's F3).
    just demo_project={{demo_project}} \
         demo_port={{demo_port}} \
         demo_receiver_port={{demo_receiver_port}} \
         demo_orange_port={{demo_orange_port}} \
         demo_checkout_port={{demo_checkout_port}} \
         demo_shop_port={{demo_shop_port}} \
         demo_dashboard_port={{demo_dashboard_port}} \
         demo_dashboard_merchant={{demo_dashboard_merchant}} \
         demo-staff
    if [ $? -ne 0 ] || [ ! -s {{demo_staff_password_file}} ]; then
        echo "test-e2e: FAIL — no staff member for the dashboard spec" >&2
        docker compose {{demo_compose}} down -v
        exit 1
    fi

    # The Cypress run itself is `e2e-specs` below, CALLED rather than spelled
    # here: CI's `e2e (compose)` job does the same things in YAML, and a second
    # copy of this environment is what broke on 2026-09-11. Every override is
    # repeated on the sub-invocation because `just` passes the environment on
    # and its variable overrides not at all.
    just demo_project={{demo_project}} \
         demo_port={{demo_port}} \
         demo_orange_port={{demo_orange_port}} \
         demo_checkout_port={{demo_checkout_port}} \
         demo_shop_port={{demo_shop_port}} \
         demo_dashboard_port={{demo_dashboard_port}} \
         demo_fixture_port={{demo_fixture_port}} \
         demo_dashboard_merchant={{demo_dashboard_merchant}} \
         e2e-specs
    e2e_status=$?

    docker compose {{demo_compose}} down -v
    rm -f {{demo_staff_password_file}}
    exit $e2e_status

# The browser specs against a stack that is ALREADY UP, and the ONE place
# their environment is spelled.
#
# `test-e2e` above brings the stack up, creates the staff member and calls
# this; CI's `e2e (compose)` job does those same three things in YAML and
# calls this too. Until 2026-09-11 that job carried its own copy of the block
# below, and the two went out of step the first time either of them moved:
# exp51 pointed the browser fixture at `shop-merchant` in the recipe, the
# workflow went on saying `demo-merchant`, and run 34555068739 failed two
# specs that had passed locally. CI already calls `just helm-check`,
# `just lint-web`, `just check-schema` and `just demo-staff` for exactly this
# reason; this is one more.
#
# NO dependencies, deliberately: CI runs `gen-demo-keys`,
# `build-checkout-browser` and the SDK build as their own steps, and a
# `just` dependency here would run them a second time against a live stack.
#
# THE MINTED FIXTURE IS THE SHOP'S MERCHANT, not `demo-merchant`, and has been
# since 2026-09-11 (exp51). `cy.task('mintCheckoutPaymentIntent')` creates the
# PaymentIntent `checkout.cy.ts` confirms and the one a dashboard payments
# spec will look up by id once VP-6b restores one, and the dashboard reads exactly one tenant —
# `demo_dashboard_merchant`, the shop's. Minted as `demo-merchant` those two
# specs paid into a tenant the dashboard does not show, which is the same
# invisibility a person hit through the shop by hand. Worse, the publishable
# key the page presents names the SHOP's tenant either way, so the mismatch
# is not merely invisible: `/v1/browser`'s first read answers the uniform
# cross-tenant 404 and `checkout.cy.ts` times out on a status that never
# arrives. That is what run 34555068739 measured, twice.
#
# Fixed here rather than derived from `demo_dashboard_merchant`, on purpose:
# under `just demo_dashboard_merchant=demo-merchant-tenant test-e2e` the
# dashboard spec must FAIL, because that override is exactly the arrangement
# this variable exists to prevent. A recipe that moved the fixture with the
# binding would make the override look harmless.
#
# `examples/checkout-browser/mint.mjs` — the same mint, run by hand — carries
# the same defaults, so a payment minted there is visible on the dashboard
# too. `CHECKOUT_PUBLISHABLE_KEY` is deliberately NOT set: that literal
# already exists in three places this recipe cannot reach (the generated
# overlay, `compose.e2e.yml`'s `vpay-shop`, `cypress.config.ts`) and
# `checkoutTasks.ts` defaults to the same one. A fourth copy would be the
# same kind of bug this recipe was just fixed for.
#
# Everything below is a published host port, a public key, or — for the
# dashboard — a PATH to a credential rather than the credential.
# `dashboardTasks.ts` reads the file in Node; the password never reaches
# `Cypress.env`, a browser or a `cypress run` argument list.
#
# VPAY_DASHBOARD_URL is Cypress's own `baseUrl` — every bare `cy.visit("/…")`
# in `dashboard-human-login.cy.ts` resolves against it. `cypress.config.ts` already read
# it, but nothing ever SET it, so until exp35's review every dashboard spec
# went to the config's `?? "http://localhost:3000"` fallback whatever
# `demo_dashboard_port` said — i.e. at a custom port, straight at whichever
# OTHER stack happened to hold 3000, or at nothing.
e2e-specs:
    #!/usr/bin/env bash
    set -uo pipefail
    VPAY_BASE_URL=http://localhost:{{demo_port}} \
      VPAY_DASHBOARD_URL=http://localhost:{{demo_dashboard_port}} \
      VPAY_SHOP_URL=http://localhost:{{demo_shop_port}} \
      VPAY_CHECKOUT_URL=http://localhost:{{demo_checkout_port}} \
      VPAY_ORANGE_STUB_URL=http://localhost:{{demo_orange_port}} \
      VPAY_MERCHANT_CLIENT_ID=shop-merchant \
      VPAY_MERCHANT_SIGNING_SEED_PATH="$PWD/.e2e/shop-merchant/signing.seed" \
      VPAY_SERVER_KEY_CURRENT_PATH="$PWD/.e2e/envelope/current.pub" \
      VPAY_SERVER_KEY_NEXT_PATH="$PWD/.e2e/envelope/next.pub" \
      VPAY_STAFF_EMAIL={{demo_staff_email}} \
      VPAY_STAFF_PASSWORD_FILE="$PWD/{{demo_staff_password_file}}" \
      CHECKOUT_BROWSER_PORT={{demo_fixture_port}} \
      VPAY_E2E_FRAME_FIXTURE_PORT=$(({{demo_fixture_port}} + 1)) \
      pnpm --filter @vpay/e2e e2e

# ------------------------------------------------------------------ lint ---

lint: fmt-check clippy lint-web

# PRETTIER, AND WHAT IS AND IS NOT ENFORCED.
#
# Until 2026-09-10 `just fmt` reformatted 405 tracked files and then FAILED on
# a deliberately malformed YAML fixture, so nobody ran it; `fmt-check` checked
# Rust only, and prettier's opinion of this repository was enforced in exactly
# one place — `examples/shop`'s own `lint` script, which runs
# `prettier --check` over that package. The rest of the tree was unformatted
# and nothing said so. That is now the other way round: the tree is formatted
# and `fmt-check` fails if it stops being.
#
# `.prettierrc.json` is the authority. It is at the repository root, so
# config resolution finds it from every package including `examples/shop`,
# whose `prettier --check` therefore cannot disagree with `just fmt`. Every
# option in it is prettier's own default written out — so an upgrade cannot
# silently reformat the repository — except `embeddedLanguageFormatting`,
# which is `"off"` and must stay off. With the default `"auto"` prettier
# rewrites the CONTENTS of fenced code blocks in markdown, and this
# repository's markdown is largely transcripts: measured on 2026-09-10 it
# rewrote 40 fences in 22 files, pretty-printing a one-line `tracing` log line
# in `docs/runbooks/demo.md` into ten lines of output the server does not
# emit, and dedenting a workflow fragment in `docs/plans/exp9-notes/opus.md`
# so that it no longer says where it sits. A formatter that edits pasted
# evidence is CLAUDE.md's first failure mode with a config key.
#
# `.prettierignore` carries the four exclusions and the reason for each: the
# Helm Go templates, the malformed fixture, `pnpm-lock.yaml` (pnpm's, and
# pnpm rewrites it), and `backends/migrations/*.sql` (checksummed bytes,
# issue #76). Generated trees are covered by `.gitignore`, which prettier 3
# reads by default.
#
# Two consequences worth knowing before this bites you. `fmt-check-web` needs
# `node_modules`, so `just ci` now fails in its first seconds on a tree where
# `pnpm install` has not been run, rather than at `lint-web` several minutes
# in — the better failure, but a different one. And `prettier --check .` walks
# the working tree, not the index: an UNTRACKED scratch `.ts`, `.md` or
# `.json` left lying about fails it. `.gitignore` it or delete it; do not
# reach for `--write` on a tree you have not looked at.

fmt:
    cargo fmt --all
    pnpm exec prettier --write .

fmt-check: fmt-check-rust fmt-check-web

fmt-check-rust:
    cargo fmt --all -- --check

# It is not in CI's `rust` job, which has no `node_modules`; CI's `web` job
# runs THIS recipe rather than a copy of its command, so the gate and the
# local check cannot drift.
# prettier --check over the whole tree.
fmt-check-web:
    pnpm exec prettier --check .

clippy:
    cargo clippy --workspace --all-targets -- -D warnings

# Depends on `build-sdk-node` because the typecheck does: `sdks/stripe-compat`
# imports `@vaam-apps/vpay-sdk/stripe`, whose types resolve through that package's
# `exports` map to `dist/stripe-http-client.d.ts`, and `dist/` is gitignored. Without
# the build this recipe fails on a clean checkout with `TS2307: Cannot find
# module '@vaam-apps/vpay-sdk/stripe'` — a missing artefact reported as a broken import.
#
# WHAT IS LINTED, AND WHAT IS NOT. Until 2026-09-05 this recipe ran the
# typecheck alone, and `pnpm -r lint` was broken repo-wide: four packages
# declared a `lint` script for a tool no package had installed, so the sweep
# died on the first of them (`@vpay/tokens`, `eslint: not found`) before a
# single rule ran, and the `web` gate claimed a lint it did not perform.
#
# It now runs both, and `pnpm -r lint` is real: ESLint 9.39.5 in flat config,
# one shared rule set exported from `@vpay/config/eslint`, over **all 15**
# TypeScript/JavaScript workspace packages — 214 files, every `.ts`, `.tsx`,
# `.js` and `.mjs` in the tree that is not build output. Each package's
# `lint` script carries `--max-warnings 0`, so a rule configured at `warn`
# cannot pass this gate quietly. The rules: `@eslint/js` recommended — on
# TypeScript as well as `.js`, which is a composition order the config file
# spells out and which the first version of it got wrong,
# `typescript-eslint` recommended-**type-checked** (a real type checker, from
# each package's own tsconfig — so `strict`, `noUncheckedIndexedAccess` and
# `exactOptionalPropertyTypes` are what the rules reason about),
# `eslint-plugin-react-hooks` on the four React packages,
# `@next/eslint-plugin-next` on the three Next apps, `no-console` as an error
# in shipping source, and `no-restricted-imports` refusing `testing/**` from
# shipping code in `frontends/apps/checkout` and `examples/shop` — a second
# lock on the hand-written vitest guards those two already carry.
#
# WHAT KEEPS THAT TRUE. A lint gate reports its own absence as success, so
# `frontends/packages/config/src/eslint.test.js` (run by `just test-web`)
# asserts the gate is still a gate: every package `git ls-files` finds still
# declares `eslint . --max-warnings 0` and still reaches the shared factory,
# each rule family above is still on for the files it is claimed for, and no
# file carries a whole-file disable directive or a suppression with no stated
# reason. Every assertion in it was written against a mutation that had been
# measured to leave `pnpm -r lint` at exit 0 — a deleted `lint` script (pnpm
# skips a missing script in silence, which is how ten packages went unlinted
# before this), an `eslint.config.js` rewritten to `export default []`, a
# dropped `--max-warnings 0`, and a deleted rule block.
#
# NOT linted, and each for a stated reason: build output (`dist/`, `.next/`,
# `storybook-static/`) and the `next-env.d.ts` Next regenerates, because none
# of it is authored here.
#
# `frontends/packages/ui/.storybook/{main,preview}.ts` used to be named here
# too, linted WITHOUT the type-aware rules because `include: [".storybook"]`
# in that package's tsconfig did not actually reach it — TypeScript's
# include-glob expansion skips dot-directories, so `tsc --listFiles` listed
# neither file and `pnpm -r typecheck` never covered them. **Moot, not fixed,
# 2026-09-12**: `@vpay/ui` and its Storybook are deleted (Storybook is a
# real, accepted gap — see `build-storybook`'s old slot above, and the
# 2026-09-12 chip to restore it in `frontends/apps/checkout`); there is no
# `.storybook` anywhere in this tree today for the gap to apply to. Whoever
# lands the restoration should re-measure whether the new location's
# tsconfig actually includes it, rather than assuming this paragraph's
# reasoning still holds for a different directory.
#
# **Re-measured 2026-09-13, as that paragraph asked — the gap carries over
# unchanged, and it is now `frontends/apps/checkout/.storybook/`.** The
# restoration landed on 2026-09-12 and this is the answer to the question
# left open above, measured rather than assumed.
#
# The app's tsconfig `include` is `**/*.ts`, which is broader than
# `@vpay/ui`'s `[".storybook"]` was and still does not reach a
# dot-directory: `tsc -p tsconfig.json --listFiles` lists **76** files under
# `frontends/apps/checkout/` and **0** of them under `.storybook/`. The
# decisive test, not a reading of the glob rules: append
# `const x: number = "s";` to `.storybook/main.ts` and BOTH `tsc --noEmit`
# and `eslint .storybook --max-warnings 0` exit **0**. `eslint.config.js`
# already names `".storybook/**"` in `outsideTsconfig` with this reasoning
# written out, so the two files are linted for syntax and style but have no
# program behind them and the type-aware rules are absent by design, not by
# accident.
#
# What this costs, stated rather than implied: nothing in `just ci` type-checks
# the Storybook config. `just build-storybook` and `just test-storybook` are
# what fail when it breaks, and neither is in `just ci` (the second needs a
# ~115 MB Chromium). CI's `web` job runs both. `src/a11y-gate.test.ts` is the
# piece that does run inside `just ci`, and it asserts the config's
# load-bearing SETTINGS — the addon loaded, a violation failing rather than
# warning, the document shell painted, the theme `@import` ordered first —
# which is the property worth locking, since a config that type-checks and
# configures the wrong thing is the failure this repository actually met.
#
# **`frontends/apps/dashboard/.storybook/` closed 2026-09-13, measured
# rather than assumed to carry the same gap.** Its tsconfig `include` is the
# same shape (`**/*.ts`, plus named paths) and dot-directory expansion skips
# it the same way: `tsc -p tsconfig.json --listFiles` there lists **1713**
# files and **0** of them under `/.storybook/`. Its `eslint.config.js` now
# names `.storybook/**` in `outsideTsconfig` too, same reasoning. The
# dashboard's own config differs from the checkout's in one respect worth
# naming here rather than only in the config file itself: it carries no
# hand-written `@vaam-apps/ui/styles/theme.css` alias, because — also
# measured, not carried over on the checkout's word — this app's build
# defines the theme variable in its stylesheet whether or not that alias is
# present. It carries a `next/navigation` alias instead, which the checkout
# has never needed: `PaymentsTable`/`PaymentsPager` are the first stories in
# either app's Storybook to render `next/link`, and `next/dist/client/
# has-base-path.js` throws `ReferenceError: process is not defined` in a
# real browser without a `define` for the two `process.env.__NEXT_*` flags
# it reads — caught by `test-storybook`, not by `build-storybook`, which
# bundles the reference without executing it.
#
# `no-console` is off in tests, Storybook stories, Cypress specs, `testing/`
# helpers and the command-line examples (`examples/*/index.mjs`,
# `checkout-browser`'s `mint.mjs`/`serve.mjs`, `sdks/nodejs/scripts/`) —
# those print on purpose. It is ON everywhere else, including
# `examples/checkout-browser/checkout.js`, the payer page.
lint-web: build-sdk-node
    pnpm -r typecheck
    pnpm -r lint

deny:
    cargo deny check

# `deny`'s counterpart for the JavaScript half of the repo, and CI's `web`
# job runs THIS recipe rather than a copy of its commands, so the gate and
# the local check cannot drift.
#
# Two runs, not one, and the narrower one first. `--prod` walks only the
# production dependency graph — what a merchant would actually receive from
# `@vaam-apps/vpay-sdk` / `@vaam-apps/vpay-stripe-js`, and what `frontends/Dockerfile` ships —
# so a failure there is a different kind of news from a failure in the build
# tooling, and reporting both under one exit code would flatten that. The
# second run covers everything, dev dependencies included, because every
# advisory this repo has had on the JS side has been in dev tooling
# (vitest/vite/esbuild, Next's pinned postcss, Cypress's request stack,
# Storybook's uuid) — gating only `--prod` would have been a green light
# over all sixteen of them, which is exactly the "suite goes green while
# proving nothing" failure CLAUDE.md names.
#
# `--audit-level=moderate` on both: moderate, high and critical all fail.
#
# This paragraph said `--audit-level=high` until 2026-09-16 and had been
# wrong since 2026-09-11, when issue #103 lowered the ceiling in the same
# commit (96ebd20c) that added this recipe to `just ci`. It argued FOR the
# high ceiling — that a moderate in a transitive dev dependency appears most
# weeks and blocking every merge on one trains people to reach for the
# ignore list. What settled the argument was a measurement: GHSA-82fw-gwwq-j7x9
# (moderate, CVSS 5.9, twelve Dependabot alerts) sat on `master` for two days
# with this recipe green over it. An advisory nothing fails on is an advisory
# nobody reads.
#
# The escape hatch issue #103 asked for alongside the lower ceiling — a
# documented allowlist with a dated reason per entry — lives in
# `pnpm-workspace.yaml` under `auditConfig.ignoreGhsas` (added 2026-10-09,
# vaam-apps/vpay#272; cross-referenced in `docs/status/gates.md`).
# (Until 2026-11-16 this comment said it was NOT BUILT.)
#
# IS part of `just ci`, since 2026-09-11 — and it is the one thing in `just
# ci` that needs the network. See the `ci` recipe's own comment: the
# offline-safe promise the other steps make does not survive this one.
#
# A registry outage is not an advisory. On 2026-09-04 the audit endpoint
# (`/-/npm/v1/security/audits`) timed out or answered 503 for about two hours
# and failed seven consecutive CI runs of a branch whose lockfile had not
# changed; every one of those runs printed `ERR_SOCKET_TIMEOUT`, none printed
# a finding. So each `pnpm audit` below is given a longer fetch timeout than
# pnpm's 60 s default and is retried a bounded number of times, and when it
# still fails the recipe says which of the two things happened: an advisory
# (the audit answered and found something — the exit code is pnpm's own) or
# the registry (no answer at all). Both still fail the job. What this does
# NOT do is pass when the registry is down: an unreachable audit is an audit
# that did not run, and this is a payment system.
audit_attempts := "4"
audit_retry_wait_seconds := "90"
audit_fetch_timeout_ms := "180000"

audit-web:
    #!/usr/bin/env bash
    set -euo pipefail
    export npm_config_fetch_timeout="{{audit_fetch_timeout_ms}}"
    audit() {
        # $1: label; the rest: pnpm audit arguments. Retries only when the
        # output carries the registry's own failure signatures; an advisory
        # fails at once, with pnpm's report already printed.
        local label="$1"; shift
        local attempt out
        for attempt in $(seq 1 {{audit_attempts}}); do
            echo "audit-web: ${label} (attempt ${attempt} of {{audit_attempts}})"
            if out=$(pnpm audit --audit-level=moderate "$@" 2>&1); then
                printf '%s\n' "$out"
                return 0
            fi
            if printf '%s' "$out" | grep -qE 'ERR_SOCKET_TIMEOUT|ERR_PNPM_AUDIT_BAD_RESPONSE|ECONNRESET|EAI_AGAIN|FetchError'; then
                printf '%s\n' "$out" | grep -E 'ERR_|FetchError|WARN' | tail -3
                if [ "$attempt" -lt {{audit_attempts}} ]; then
                    echo "audit-web: the npm registry's audit endpoint did not answer — retrying in {{audit_retry_wait_seconds}}s"
                    sleep {{audit_retry_wait_seconds}}
                    continue
                fi
                echo "audit-web: REGISTRY UNREACHABLE — the audit did not run ({{audit_attempts}} attempts, fetch timeout {{audit_fetch_timeout_ms}} ms). This is not an advisory; re-run when https://status.npmjs.org is clear." >&2
                return 2
            fi
            printf '%s\n' "$out"
            echo "audit-web: ADVISORY — pnpm audit found a moderate, high or critical advisory (${label}); see the report above" >&2
            return 1
        done
    }
    audit "production dependency graph only" --prod
    audit "whole workspace, dev dependencies included"
    echo "audit-web: ok — no moderate, high or critical advisory in the workspace"

# ---------------------------------------------------- self-verification ----

# The checks that keep this repository honest, plus one report. CI's
# `self-checks` job runs exactly this list, in this order:
# verify-no-mocks, verify-status, verify-errors, verify-sdk-parity,
# verify-links, verify-npm-scope, check-schema, verify-serde,
# verify-repositories, verify-toolchain, verify-ui, verify-migrations,
# verify-versions, verify-privacy-inventory, verify-doc-counts,
# verify-security-inventory, verify-mcp-parity, and then verify-docs last.
#
# _(That list named eleven and stopped at `verify-ui` until 2026-09-17. It had
# been three gates short since `verify-versions` (PR #201) and one short since
# `verify-migrations` (2026-09-07) — each of which added its own CI step and
# its own recipe line without re-reading the sentence that claims to enumerate
# them. The workflow beside it is the list; this is a description of it.)_
#
# That sentence was false until 2026-09-04: `verify-sdk-parity` ran here but
# had no step in `.github/workflows/ci.yml`, so ADR-0015's decision 3 ("CI
# enforces parity") was a claim nothing executed on a pull request — and the
# list ran `verify-docs` in the middle rather than last. Both are fixed
# together, and they have to move together, because the only thing that keeps
# this comment honest is someone reading the workflow beside it.
#
# `verify-docs` is NOT a check: it exits 0 whatever it finds, so the
# "verify: ok" below means every gate in the recipe passed and says nothing
# about the numbers `verify-docs` printed. It is last so that the report a
# human reads is the final thing on the terminal, after every gate has had
# its say.
#
# `verify-links` joined the list on 2026-09-05 as the fifth gate. It is here
# rather than only in `docs-check` because a link is a claim like any other
# and `just ci` is where claims get checked; it needs no network and no
# database, so it costs a `git ls-files` and a pass over 113 files.
#
# `verify-npm-scope` joined it the same day as the sixth, for a reason
# measured rather than assumed: deleting `publishConfig.access` from
# `sdks/nodejs/package.json` — the one line between `npm publish` and a
# scoped package's default `restricted` — was caught by nothing. Not the
# lockfile, not `pnpm -r typecheck`, not `lint-web`, not `test-web`, not any
# of the five gates above.
#
# `check-schema` joined on 2026-09-05 as the seventh, and it is the first
# gate here that shells out to a tool this repository does not build. Until
# then `schemas/vpay.cstack` was verified by someone running `cratestack
# check` by hand and pasting the output into docs/status.md — a claim with a
# date on it and nothing re-running it, which is the shape of every claim
# this file exists to replace. See the recipe below for what happens when the
# binary is absent (it fails; it does not skip).
#
# `verify-serde` and `verify-repositories` joined on 2026-09-05 as the eighth
# and ninth, both from ADR-0016 — the ADR that finally wrote down the six
# engineering standards this repository had been applying in prose. They are
# after `check-schema` rather than beside their nearest relative
# (`verify-errors`) because the list is chronological and a reader comparing
# it with `.github/workflows/ci.yml` should be comparing two lists in the same
# order.
#
# What they were worth on the day they landed, measured rather than assumed:
# `verify-serde` found 28 of 64 serialisable types under `backends/crates`
# without the workspace's `rename_all`, of which 13 were fixed and 15 carry a
# reason in the ADR's table; `verify-repositories` found `vpay-api` naming
# `vpay_db::SqlClientAssertionStore`, a concrete implementation that had been
# `pub` since Step 6 and that no gate, lint or compiler error objected to.
#
# `verify-toolchain` joined on the same day as the tenth, during the review
# of the 1.95.0 -> 1.98.0 toolchain bump, and for a reason measured on that
# branch rather than assumed: with `rust-toolchain.toml` moved to 1.98.0 and
# `backends/Dockerfile` left on `FROM rust:1.95.0-alpine3.22`, `just verify`
# and `just fmt-check` both exited 0 — and no other recipe in `just ci` reads
# either file, because nothing here compiles the Dockerfile. The toolchain
# file's own header has said "bump both together" since 2026-09-02; that
# sentence was the whole mechanism until this gate, and the first symptom of
# ignoring it would have been a release binary built by a compiler no local
# run and no CI job had ever used. It is appended after `verify-repositories`
# rather than slotted in beside `check-schema` for the same reason those two
# are where they are: the list is chronological, so every ordinal already
# written down elsewhere — "check-schema is the seventh gate", which four
# other files say — stays true when a gate is added.
#
# `verify-ui` joined on 2026-09-07 as the eleventh, from the exp26 UI
# revamp (docs/plans/2026-09-07-ui-revamp.md §9). It is a `git grep` gate
# rather than a lint rule or a `cargo xtask` for a reason specific to its
# highest-risk check: a daisyUI 4 class daisyUI 5 removed (`form-control`,
# `label-text`, …) still parses and still renders — it just stops styling
# anything, silently, and every test keeps passing. Nothing else in `just
# ci` would notice. It is after `verify-toolchain` rather than beside
# `verify-npm-scope` (its nearest relative in subject, not in date) for the
# same reason every gate above it is where it is: the list is chronological.
#
# `verify-doc-counts` joined on 2026-09-20 as the fifteenth, and it is the
# only gate here that changes a number it is itself responsible for checking:
# the tally in this echo, in this file's header block, in AGENTS.md, in
# CLAUDE.md, in README.md and in docs/status.md all moved from fourteen to
# fifteen with it, and three of those are now annotated
# `<!-- count:verify-gates -->` and read off the recipe line below. It is last
# among the gates rather than slotted in by subject for the same reason every
# gate above it is where it is: the list is chronological, so every ordinal
# already written down elsewhere stays true when a gate is added.
#
# `verify-mcp-parity` joined on 2026-10-26 as the seventeenth (ADR-0033 D8), after
# `verify-security-inventory`:
# every `/v1` route has a row in docs/api/mcp-parity.md saying which MCP tool
# serves it, or a dated gap, and every declared tool is named. Last, for the
# chronological reason above.
#
# `verify-adr-numbers` joined on 2026-11-16 as the eighteenth (issue #170),
# after `verify-mcp-parity`, and left on 2026-12-03 when the ADRs moved to the
# maintainers' private records: there is no `docs/adr/` left to check.
#
# The seventeen self-checks, then the advisory verify-docs report.
verify: verify-no-mocks verify-status verify-errors verify-sdk-parity verify-links verify-npm-scope check-schema verify-serde verify-repositories verify-toolchain verify-ui verify-migrations verify-versions verify-privacy-inventory verify-doc-counts verify-security-inventory verify-mcp-parity verify-docs
    @echo "verify: ok — the seventeen gates above passed; the verify-docs report is advisory"

# ADR-0039: the Grafana dashboards in `deploy/dashboards/` are
# generated by the standard-library Python in `tools/dashboards/`; edit the
# script, never the JSON. Deliberately **not** a dependency of `verify`: that
# would move the machine-checked `count:verify-gates` figure, and the drift
# check is one CI step (`dashboards-check`) that needs only `python3` and `git`.
dashboards:
    sh tools/dashboards/generate.sh

# Regenerates the dashboards and fails on any difference from what is committed,
# or on a file the scripts made that is not committed.
dashboards-check: dashboards
    git diff --exit-code -- deploy/dashboards
    test -z "$(git status --porcelain -- deploy/dashboards)" || { git status --porcelain -- deploy/dashboards; echo "dashboards-check: deploy/dashboards differs from what tools/dashboards generates: run just dashboards and commit" >&2; exit 1; }

# ADR-0033 D8: the merchant MCP endpoint's parity with `/v1` is a gate, not a
# promise. Two-directional: a mounted `/v1` route with no row in
# docs/api/mcp-parity.md fails, and so does a row naming an unmounted route,
# a tool the schema does not declare, an undated gap, or a declared tool no
# row names. See `verify_mcp_parity` in `.xtask/src/main.rs`.
verify-mcp-parity:
    cargo xtask verify-mcp-parity

verify-no-mocks:
    cargo xtask verify-no-mocks

# Feather is the only icon set: no Material icon in the Kotlin, no SF Symbol
# in the Swift, no other icon package and no inline icon `<svg` in the web
# code. Not a `verify` dependency, so `count:verify-gates` is unmoved; CI's
# self-checks job and `just ci` run it as their own step.
verify-icons:
    cargo xtask verify-icons

# Every version release-please owns agrees, and every line it must rewrite
# still carries its `x-release-please-version` comment.
#
# The one that matters is not the obvious one. `deny.toml`'s `[bans]
# wildcards = "deny"` forces every internal Cargo dependency to carry a
# `version = "X.Y.Z"` beside its `path`, a bare "0.1.0" is `^0.1.0`, and a 0.x
# caret range does not cross a minor boundary. There are FOURTEEN such pins —
# eleven in the root manifest and three in member manifests, the latter found
# only by running `cargo metadata`, not by reading. Miss one and the release
# PR fails to resolve rather than merely looking stale. Adding a fifteenth
# internal dependency is an ordinary thing to do and gives no hint that it has
# armed that failure; this is what says so.
verify-versions:
    cargo xtask verify-versions

# AGENTS.md rule 2: every `ProviderError::NotImplemented("…")` token in
# shipping code is declared in docs/status.md, and every token declared there
# is still carried by shipping code. Both directions fail the build —
# `verify_status_reports_both_directions_from_the_gate_itself` in `xtask`
# drives the check itself, not a reimplementation of it, through both.
#
# "In shipping code" is lexical, not textual: since 2026-09-05 the scanner
# lexes rather than greps, so a token mentioned in a comment (`//`, `///`,
# `//!`, `/* */` nested or not, leading or trailing), in a `#[doc = "…"]`
# attribute, or inside a string, raw-string or character literal is prose and
# counts for nothing in either direction. Before that, a trailing comment or a
# raw string carrying the token forced a phantom bullet into docs/status.md —
# and the cheapest way to clear one was to delete the honest sentence from
# the adapter's doc comment that explained the gap.
verify-status:
    cargo xtask verify-status

# ADR-0011: every pub error type in backends/crates implements
# vpay_core::error::Classify, and anyhow stays in backends/apps.
verify-errors:
    cargo xtask verify-errors

# ADR-0015: every ✅ in docs/sdks/parity.md names a test that exists in that
# SDK's sources, and every ⛔ carries a dated, owned gap.
verify-sdk-parity:
    cargo xtask verify-sdk-parity

# Every relative link in every tracked *.md resolves to a tracked file or
# directory. `git ls-files`, not a directory walk: a link satisfied by an
# untracked scratch file resolves on the author's machine and nowhere else.
#
# What it does NOT check, so nobody reads a green run as more than it is:
# `#anchor` fragments (agreeing with GitHub's heading-slug algorithm is a
# guess, and a wrong guess fails correct documents), `http(s)` URLs and
# `mailto:` targets. Fenced code blocks, inline code spans and HTML comments
# are masked out first.
#
# Before 2026-09-05 this did not exist and `docs-check` said so in an echo.
# Fail if a doc links to a file this repository does not track.
verify-links:
    cargo xtask verify-links

# Every publishable npm package under `sdks/` is named `@vaam-apps/vpay-*`,
# declares `publishConfig.access: "public"`, names this repository, carries a
# license, and ships a `files` allowlist with an entry point under `dist/`;
# every private one declares no `publishConfig` at all; and no retired
# `@vpay/*` package name survives outside `docs/plans`, `docs/adr`,
# `docs/status.md` and `docs/status/`.
#
# `docs/status/` joined that list on 2026-09-11 and is the same exemption,
# not a new one: the dated entry that records the `@vpay/*` -> `@vaam-apps/*`
# rename was on `docs/status.md` when the gate was written, and the split
# that turned that page into an archive moved it to `docs/status/gates.md`.
# The allowlist is prefix-matched, so `docs/status.md` did not cover it and
# the gate failed on seven occurrences. `the_same_retired_name_under_the_docs_status_archive_passes`
# and `a_retired_name_in_a_path_that_only_looks_like_the_status_archive_fails`
# in `xtask` pin both halves.
#
# The `files`/`main` half is not tidiness. `sdks/stripe-compat` has no build,
# no `main` and no `files`, so `pnpm pack` on it produces a tarball of five
# `*.compat.test.ts` files and a `vitest.config.ts` — which is exactly why it
# is the one SDK that stays `"private": true`, and why the gate objects to a
# private package that advertises publish-readiness anyway.
#
# What it does NOT check: that `dist/` exists (gitignored — a gate needing a
# build would fail on a clean checkout for a reason that is not its subject;
# `lint-web` and CI's `web` job build it) and the registry (that needs the
# network, which is `verify-citations`' exception and not this one's).
verify-npm-scope:
    cargo xtask verify-npm-scope

# The CrateStack CLI release this repository verifies its schema against, and
# the ONE place that number lives. `.github/workflows/ci.yml` does not repeat
# it: the `self-checks` job reads it back with `just --evaluate
# cratestack_version` and feeds that to the install action, the same trick the
# jobs there already use to read the compiler channel out of
# `rust-toolchain.toml`. Bump it here and CI follows; there is no second copy
# to forget.
cratestack_version := "0.20.4"

# The floor for `check-schema`'s "is there anything here?" assertion: the
# number of top-level `model`/`enum` declarations schemas/vpay.cstack must
# still carry for a `schema OK` to mean anything. Nine models and six enums
# today — 12 until 2026-09-06, when `DisabledClient` became the first model
# in that file a Rust crate actually compiles (`vpay-db`'s private
# `mod schema`), then 13, then 15 later the same day when `model Event` and
# `model WebhookDelivery` landed with the outbox. A FLOOR, deliberately, not
# an exact count — adding a model is not a reason to fail a gate, and this
# exists to catch a file that was emptied or truncated, not one that grew.
# It is raised with the model rather than left behind because the floor is
# only worth what the last person to grow the file was willing to promise.
cratestack_min_declarations := "15"

# The directory where migration files are stored.
migrations_dir := "backends/migrations"

# The manifest file that lists the SHA256 hashes of all migration files.
migrations_manifest := "backends/migrations/MANIFEST.sha256"

# `schemas/vpay.cstack` parses and type-checks against the real CrateStack
# grammar. Seventh gate in `just verify`, new 2026-09-05.
#
# WHY IT IS A GATE AND NOT A NOTE. Before this recipe existed, the evidence
# that this file is valid was a transcript pasted into docs/status.md by
# whoever last ran the tool by hand ("Verified against CrateStack 0.10.1 …
# schema OK"). That is a claim with a date on it and nothing re-running it:
# the grammar moves fast (crates.io published 29 cratestack-cli releases
# between 0.7.8 on 2026-08-08 and the then-pinned 0.11.1 on 2026-09-03; the
# pin is 0.12.0 since 2026-09-07), and the
# first anyone would have learned that the file had stopped parsing is
# whenever somebody next felt like checking. The schema is still EXCLUDED
# FROM THE BUILD GRAPH — no crate depends on it, nothing generates from it —
# so this gate is the only thing in the repository that reads it at all.
#
# WHAT A GREEN RUN PROVES, AND WHAT IT DOES NOT. It proves the file parses
# and type-checks under the pinned CLI. It proves nothing about a migration,
# a generated server or a running database: `cratestack migrate diff` has
# never been run against a vpay Postgres, and `backends/migrations/*.sql` —
# not this file — is the authoritative schema. See docs/status.md, section
# "CrateStack".
#
# HOW FAR APART THOSE TWO ARE IS MEASURED ELSEWHERE, and deliberately not
# here: `cratestack migrate baseline --strict` needs a live, fully migrated
# Postgres, which this recipe has no business starting. That measurement is
# an integration test (`postgres_smoke.rs::the_cstack_schema_drifts_from_the_
# migrations_by_a_measured_amount`, 86 changes across 17 relations as of
# 2026-09-05) and runs under `just test-rust`, not under `just verify`. The
# split matters when reading a green `just verify`: it says this file parses,
# and says nothing at all about whether it still describes the database.
#
# A MISSING BINARY IS A RED GATE. It exits non-zero and prints how to install
# the tool; it never prints "skipped" and exits 0. Same rule as
# `docs-check-citations` without `gh`: a check that downgrades itself reports
# success for a run in which nothing was checked, in a log indistinguishable
# from one in which everything passed. `check-schema` needs no network to
# RUN, but it does need a binary that is not part of this workspace, and
# `just install-rust` does not install it. (This sentence used to describe
# "the offline-safe promise `just ci` makes about the other gates"; that
# promise has not held since `audit-web` joined `just ci` on 2026-09-11 —
# corrected 2026-09-16. The missing binary is the reason that survives.)
# That parenthesis used to give a reason — "installing it needs a newer
# compiler than `rust-toolchain.toml` pins" — and the toolchain bump of
# 2026-09-05 (1.95.0 -> 1.98.0) retired it: `cargo install cratestack-cli
# --locked --version 0.11.1` now succeeds from inside this checkout, which is
# what the message below says. `install-rust` still leaves it out, but that
# is now a choice about what a bootstrap recipe should compile rather than
# something the compiler refuses; whether it should install it is a
# maintainer's call, not this comment's.
#
# THE VERSION IS REPORTED, NOT ENFORCED, LOCALLY. The recipe prints the
# version it actually used on every run, and says so loudly when that is not
# `cratestack_version`, so a log never leaves which grammar answered in
# doubt. It does not refuse to run on a mismatch: CI installs the pin exactly
# and CI is the gate of record, and blocking every contributor whose PATH
# carries a newer release is how a gate acquires a local opt-out. That is the
# same division `helm-check` already draws — presence checked locally,
# version pinned in the workflow.
#
# `schema OK` IS NOT ENOUGH ON ITS OWN, WHICH IS WHY THIS RECIPE ALSO CHECKS
# THE SHAPE OF WHAT IT CHECKED (added 2026-09-05 by review, with the two
# measurements that prompted it):
#
#   $ : > empty.cstack && cratestack check --schema empty.cstack
#   schema OK: empty.cstack                                     # exit 0
#
#   $ # schemas/vpay.cstack with the `datasource` block deleted and
#   $ # `tags String[]` added to PaymentIntent:
#   schema OK: ...                                              # exit 0
#
# Both are the failure this gate exists to prevent, wearing the gate's own
# green: an emptied or truncated schema type-checks vacuously, and deleting
# the `datasource` block turns off every database-backed-model rule —
# including the list-arity refusal that is the mutation this gate is proven
# with, and which the CLI's own error message offers "drop the `datasource`
# block" as a way to silence. `cratestack check` is right to accept both (a
# client-only schema is a real thing) and there is no CLI flag that says
# "and it must be a database-backed schema with content in it", so the
# assertion belongs here, next to the claim it protects. The floor is a
# floor, not an exact count, so adding a model does not fail the gate; it is
# `verify-ignored`'s `min_tests` in miniature.
#
# Fail if schemas/vpay.cstack does not parse against the pinned CrateStack.
check-schema:
    #!/usr/bin/env bash
    set -euo pipefail
    schema="schemas/vpay.cstack"
    pinned="{{ cratestack_version }}"

    if ! command -v cratestack >/dev/null 2>&1; then
        echo "check-schema: FAIL — needs the 'cratestack' CLI on PATH, and it is not there." >&2
        echo "check-schema: this is a failure, not a skip: nothing checked $schema in this run." >&2
        echo >&2
        echo "  Install the pinned release:" >&2
        echo >&2
        echo "      cargo install cratestack-cli --locked --version $pinned" >&2
        echo >&2
        echo "  This works from inside the checkout as of 2026-09-05, and did not" >&2
        echo "  before: cratestack-cli $pinned declares rust-version = 1.98.0, and" >&2
        echo "  rust-toolchain.toml pinned 1.95.0 until that date, so cargo run from" >&2
        echo "  inside the worktree refused with an msrv error and the instruction" >&2
        echo "  here was to cd out of the tree first. The pin is 1.98.0 now — that" >&2
        echo "  bump is why. There is also a prebuilt binary for five target triples" >&2
        echo "  (x86_64/aarch64 linux-gnu and apple-darwin, x86_64-pc-windows-msvc) at" >&2
        echo "  https://github.com/cratestack/cratestack/releases/tag/v$pinned —" >&2
        echo "  linux MUSL has none, per https://cratestack.dev/tooling/cli-install" >&2
        exit 1
    fi

    # `cratestack --version` prints "cratestack <semver>".
    found="$(cratestack --version | awk '{print $2}')"
    if [ "$found" != "$pinned" ]; then
        echo "check-schema: WARNING — cratestack $found on PATH, this repository pins $pinned." >&2
        echo "check-schema: the check below still ran in full, but against the $found grammar." >&2
    fi

    # A schema with nothing in it, or with no `datasource` block, passes
    # `cratestack check` — see the comment above for both transcripts. Assert
    # what was actually checked before reporting a green.
    if ! grep -qE '^datasource [A-Za-z_][A-Za-z0-9_]* \{' "$schema"; then
        echo "check-schema: FAIL — $schema declares no 'datasource' block." >&2
        echo "check-schema: without one, cratestack treats it as a client-only schema and" >&2
        echo "check-schema: stops applying every database-backed-model rule — including the" >&2
        echo "check-schema: list-arity refusal this gate is proven with. It would still say" >&2
        echo "check-schema: 'schema OK'. If dropping the datasource is deliberate, change this" >&2
        echo "check-schema: recipe and docs/status.md in the same commit and say what the gate" >&2
        echo "check-schema: still covers." >&2
        exit 1
    fi

    declarations="$(grep -cE '^(model|enum) [A-Za-z]' "$schema" || true)"
    if [ "$declarations" -lt "{{ cratestack_min_declarations }}" ]; then
        echo "check-schema: FAIL — $schema declares $declarations model/enum(s), fewer than the floor of {{ cratestack_min_declarations }}." >&2
        echo "check-schema: an emptied or truncated .cstack file type-checks vacuously and" >&2
        echo "check-schema: cratestack prints 'schema OK' for it, so a green here would mean" >&2
        echo "check-schema: nothing. If declarations were removed on purpose, lower the floor" >&2
        echo "check-schema: (cratestack_min_declarations in this justfile) in the same commit." >&2
        exit 1
    fi

    echo "check-schema: cratestack $found, schema $schema ($declarations model/enum declarations, datasource present)"
    cratestack check --schema "$schema"
    echo "check-schema: ok — $schema type-checks under cratestack $found"

    # The dashboard's generated client (`frontends/packages/dash-client`) is a
    # second thing this schema produces, and a schema edit that is not
    # regenerated leaves the dashboard compiling against procedure types the
    # server no longer answers with. `--check` regenerates in memory and diffs.
    # Added 2026-10-26 with the package; see `gen-dash-client` for the flags.
    #
    # Against a COPY without `node_modules/`, not the package itself, and
    # that is a measured upstream bug rather than caution (cratestack#1235):
    # cratestack 0.15.0's, 0.16.0's (and, until re-measured, 0.20.4's) drift walker follows pnpm's
    # `node_modules/decimal.js` symlink, asks `git check-ignore` about the
    # files beyond it, gets "fatal: pathspec ... is beyond a symbolic link"
    # (exit 128), and `drift.rs`'s `git_ignored`
    # reads any non-zero exit as "nothing is ignored" — so six files of
    # `decimal.js` reported as drift on a checkout with nothing stale in it.
    # The copy keeps the check's meaning, including the stale-file arm for
    # anything that is not a dependency.
    dash_copy="$(mktemp -d)"
    trap 'rm -rf "$dash_copy"' EXIT
    tar --exclude=./node_modules -C frontends/packages/dash-client -cf - . | tar -C "$dash_copy" -xf -
    if ! cratestack generate-typescript {{ dash_client_flags }} --out "$dash_copy" --check; then
        echo "check-schema: FAIL — frontends/packages/dash-client is stale against $schema." >&2
        echo "check-schema: run 'just gen-dash-client' and commit the result in the same change." >&2
        exit 1
    fi
    echo "check-schema: ok — frontends/packages/dash-client matches $schema"

# The flags `gen-dash-client` and `check-schema` share, so the two can never
# generate different clients.
#
# * No `--refine`. Its manifest maps all twenty-one MODELS to generated CRUD
#   routes, and vpay mounts none of them — only `procedure_router`
#   (`backends/crates/vpay-db/src/schema.rs`). Worse, the generated
#   `PaymentIntentApi.list()` would reach the hand-written
#   `GET /dash/v1/payment_intents` and cast its `ListObject` to an array. The
#   dashboard binds `@cratestack/refine` to the procedures by hand instead
#   (`frontends/apps/dashboard/src/dash/procedure-resources.ts`).
# * `--template-dir schemas/typescript-client` overrides `package.json.j2`
#   alone, so the package is consumed as TypeScript source like every other
#   workspace package — the stock template builds `dist/` with its own
#   `typescript ^7`, a second compiler major in this workspace.
dash_client_flags := "--schema schemas/vpay.cstack --package-name @vpay/dash-client --base-path /dash/v1 --template-dir schemas/typescript-client"

# Regenerate `frontends/packages/dash-client` from schemas/vpay.cstack.
#
# ANY edit to the schema needs this, a comment included: the generated
# `runtime.ts` carries the schema file's SHA-256, which every request sends
# as `x-cratestack-schema-sha` (vpay warns on a mismatch and never refuses).
gen-dash-client:
    cratestack generate-typescript {{ dash_client_flags }} --out frontends/packages/dash-client

# A REPORT, not a gate: doc-comment lines against code lines per crate, the
# production functions of 80 lines or more, every ```ignore doctest fence and
# every #[allow]/#[expect] in production code. It exits 0 whatever it finds.
#
# Step 7's decision (4), and the reasoning is worth keeping where the recipe
# is: the cheapest way to pass a doc-ratio gate is to delete the `# Errors`
# and `# Panics` sections ADR-0011 and rustdoc depend on. A number that is
# read is worth more here than a number that is enforced. Nothing in `just ci`
# can fail because of it.
#
# Report doc volume, long functions, ```ignore fences and #[allow]s.
# ADR-0016 standard 3: every type deriving Serialize/Deserialize under
# backends/crates/*/src carries #[serde(rename_all = "snake_case")], renames
# every field/variant itself, or is listed in the ADR's exemption table with a
# reason. Visibility is deliberately not part of the rule — both adapters'
# wire modules are pub(crate), and a wire does not care what Rust thinks of a
# type's visibility.
#
# Two-directional, like verify-status: an exemption row naming a type that now
# complies, or a type that no longer exists, fails the build too. A stale
# exemption is a decision the code has already reversed, described in the ADR
# as if it were current.
#
# What it does NOT check: whether a reason is a good one. "models MTN's
# camelCase Collections wire" and "too many to fix" are both non-empty
# strings; the gate refuses only a blank reason, and the table exists to put
# the sentence where a reviewer sees it.
verify-serde:
    cargo xtask verify-serde

# ADR-0016 standard 5: repositories are traits, their implementations are
# private to vpay-db, and a handler names the trait. The set of concrete
# implementations is derived from vpay-db's own source — a declaration holding
# a PgPool/Transaction field, or a type on the right of `impl <a vpay-db
# trait> for …` — rather than listed in the gate, so a store nobody has
# written yet is covered the day it is added.
#
# No exemption mechanism, deliberately: there is no exception today, and an
# escape hatch nobody needs is the one that gets used.
verify-repositories:
    cargo xtask verify-repositories

# `backends/Dockerfile`'s `FROM rust:<version>-alpine…` is the compiler
# `rust-toolchain.toml` pins. That `FROM` line is the one place in this
# repository that names a compiler version and cannot read the toolchain file
# — CI's five Rust jobs all `sed` the channel out of it — so it is the one
# place the pin can drift, and until this gate the only thing stopping it was
# a sentence in a comment. The Alpine base is deliberately NOT checked: it
# moves on its own evidence. See `verify_toolchain` in `.xtask/src/main.rs`
# for the mutation that motivated it and for what this does not cover.
verify-toolchain:
    cargo xtask verify-toolchain

# Things ESLint cannot express cheaply — a `git grep` is the honest tool
# here rather than a `cargo xtask verify-ui` matching this repo's other
# gates, which is more ceremony than a dozen greps deserve (plan
# docs/plans/2026-09-07-ui-revamp.md §7, "the class-string rules,
# concretely"). Eleven numbered checks over twelve greps, because 1 and 7b
# each take two: the recipe below is the list, and if this paragraph and the
# recipe disagree the recipe is right. Each has a decisive mutation: add the
# offending line, confirm this exits non-zero, remove it.
#
# It said "four" until 2026-09-11 and had been wrong since the `.js`-import
# regression guard landed as the fifth; the 200-line ceiling on every file in
# `@vpay/ui` is the sixth and the no-class-in-an-app rule the seventh, both
# from the exp53 `@vpay/ui` package. It then said "six" for the rest of that
# day, having counted the two that landed together as one.
#
# Two of these were measured to be DECORATION and fixed on 2026-09-11 by the
# exp53 review, each with the mutation that found it recorded beside the
# check: 5 matched only single-quoted imports, which `.prettierrc` forbids,
# and 7 matched only a double-quoted literal, which `cn(…)` is not.
#
# It said "seven" until 2026-09-12, when `frontends/packages/ui` was deleted
# (both apps now compose the published `@vaam-apps/ui` instead) and this
# recipe changed shape rather than just its pathspecs:
#   - Check 6 (the 200-line ceiling) is GONE. Its input set — `git ls-files`
#     over the package's src directory — is now a pathspec matching no
#     tracked file, which exits 0 with empty output; the loop body never
#     runs; `fail` stays 0. A check that cannot fail reads as coverage it no
#     longer provides, so it is deleted rather than left vacuous. See the
#     dated paragraph where it used to be.
#   - Old check 7a (a single grep banning any `className=` in an app) is
#     replaced by three narrower checks — 7a-i, 7a-ii, 7a-iii — because its
#     own escape hatch ("add the missing primitive to `@vpay/ui`") no longer
#     exists, and `@vaam-apps/ui` ships no layout or typography primitive at
#     all. See 7a-i's comment for the full reasoning.
#   - Old check 5 (the `.js`-suffixed relative import guard) is replaced by
#     5 and 5b: a permanent ban on importing or path-reaching the deleted
#     package, because its own pathspec (`frontends/packages/ui/src`) would
#     otherwise rot the exact same way check 6 did.
#   - Checks 1, 1b and 2 keep their shape but drop `frontends/packages/ui`
#     from scope (and the file-specific exemptions that lived there) —
#     colour and daisyUI-4-class hygiene inside a package on its way out is
#     not worth tracking, and after the deletion the pathspec would rot too.
#   - Check 7b keeps its shape but the daisyUI-component alternation drops
#     `table`, `select`, `mask` and `collapse` (real Tailwind utilities once
#     an app is allowed to write layout classes at all — `select-none`,
#     `table-fixed`, Tailwind 4's `mask-*` family) and gains a second grep
#     (7b-ii) that still catches `table`/`select`/`mask` when daisyUI-
#     modifier-suffixed or bare. `collapse` is dropped outright: daisyUI's
#     `.collapse` and Tailwind's `visibility: collapse` are the same token
#     and a grep cannot tell them apart. See 7b-ii's comment.
verify-ui:
    #!/usr/bin/env bash
    set -euo pipefail
    fail=0
    # 1. No hard-coded colour. Theme tokens only (AGENTS.md's "never inline a
    #    status colour" rule, generalised to every colour a daisyUI theme
    #    already names).
    #
    #    Three holes were measured in the first version of this check on
    #    2026-09-07 and each is closed here, with the mutation that found it:
    #
    #      - It required `className=` earlier on the SAME LINE, so a class
    #        held in a lookup object was invisible — and that is not a
    #        hypothetical shape: `TONE_CLASS` in the checkout's `screens.tsx`
    #        is exactly it, and the plan's own counting script names it as its
    #        one known blind spot (plan §2). Mutation:
    #        `const TONE_CLASS = { failed: 'bg-red-500 text-white' };` in an
    #        app passed the gate. The `className=` prefix is gone; the utility
    #        name is the whole signal.
    #      - The palette list had no `black`/`white`, and required a numeric
    #        suffix. Mutation: `bg-black/40` in an app passed — and one was
    #        live in `@vpay/ui`'s own `Drawer` (fixed in the commit before
    #        this one).
    #      - An arbitrary colour value was not matched at all. Mutation:
    #        `text-[#ff0000]` in an app passed, though plan §3 bans "a colour
    #        literal, a hex value" in as many words.
    #
    #    `frontends/packages/ui/src` was in scope too, and `cn.ts` there was
    #    named-exempted (its doc comment used `bg-red-500 bg-blue-500` in
    #    prose, as the example of a Tailwind conflict group). **Both dropped
    #    2026-09-12**: `@vpay/ui` was deleted from the tree in this change
    #    (both apps now compose the published `@vaam-apps/ui`), and colour
    #    hygiene inside a package on its way out was never the point — left
    #    in place, the pathspec would have rotted exactly the way check 6
    #    did (a dead pathspec exits 1 silently, which is a pass, not a
    #    check). Measured before dropping it: with the pathspec already
    #    narrowed to `frontends/apps` and `examples/shop`, this check exits 1
    #    (no match) against the current tree — the two apps' real classes are
    #    all layout or theme tokens.
    #
    #    A daisyUI theme token (`bg-base-100`, `text-error`) is not a palette
    #    colour and never matches.
    if git grep -nE '\b(bg|text|border|ring|fill|stroke|from|via|to|decoration|outline|shadow|accent|caret|divide|placeholder)-((red|green|blue|amber|yellow|slate|gray|zinc|neutral|stone|emerald|teal|sky|indigo|violet|rose|orange|lime|cyan|fuchsia|pink)-[0-9]{2,3}|black|white)(/[0-9]+)?\b' \
        -- 'frontends/apps' 'examples/shop' ; then
      echo 'verify-ui: a palette colour outside a theme token — use a daisyUI theme token'; fail=1
    fi
    # 1b. No arbitrary colour value either — plan §3 bans "a colour literal, a
    #     hex value" in a component, and a `bg-[#ff0000]` is both.
    #     `frontends/packages/ui/src` dropped from scope 2026-09-12, same
    #     reasoning as check 1.
    if git grep -nE '\b(bg|text|border|ring|fill|stroke|from|via|to|decoration|outline|shadow|accent|caret|divide|placeholder)-\[(#|rgb|hsl|oklch|color-mix)' \
        -- 'frontends/apps' 'examples/shop' ; then
      echo 'verify-ui: a hard-coded colour value — use a daisyUI theme token'; fail=1
    fi
    # 2. No daisyUI 4 class that daisyUI 5 removed. These do not error; they
    #    silently stop styling anything. See
    #    docs/plans/2026-09-07-ui-revamp.md §6.3. This is the subset the
    #    plan measured this repository actually used — not the complete
    #    daisyUI 4→5 delta.
    #
    #    frontends/packages/ui/src/components/field/field.tsx used to be
    #    exempted here: its own doc comment NAMED form-control/label-text, in
    #    prose, to explain why @vpay/ui's Field replaced them — it did not
    #    use either class. **The file-specific exemption is replaced by a
    #    directory exclusion, 2026-09-12**: `@vpay/ui` was deleted from the
    #    tree in this change, and excluding the one file it lived in would
    #    have left the exemption pointing at nothing — the same silent rot
    #    check 6 is deleted for. Measured before landing this: with
    #    `frontends/packages/ui` excluded, this check exits 1 (no match)
    #    against the current tree.
    #
    #    `input-bordered`, `select-bordered` and `textarea-bordered` ADDED
    #    2026-09-12: this recipe's own list was never complete (§ above,
    #    "not the complete daisyUI 4→5 delta"), and it stayed unnoticed only
    #    because until 7a was relaxed no app wrote a daisyUI component class
    #    at all. Found by dogfood, not inspection: `pnpm --filter @vpay/checkout
    #    lint` reported `select-bordered` as an UNKNOWN class the moment
    #    `eslint-plugin-better-tailwindcss` compiled the real
    #    `@vaam-apps/ui` theme — confirmed by reading the installed
    #    `daisyui@5.7.28` package directly: no `-bordered` class exists in
    #    any of `select.css`, `input.css` or `textarea.css`; "bordered"
    #    became each form control's default appearance. `tabs-bordered` was
    #    already here; these three complete the same category.
    if git grep -nE '\b(form-control|label-text|label-text-alt|btn-group|input-group|card-compact|input-bordered|select-bordered|textarea-bordered|tabs-bordered|tabs-lifted|tabs-boxed)\b' \
        -- 'frontends' 'examples' ':!docs' ':!frontends/packages/ui' ; then
      echo 'verify-ui: a daisyUI 4 class removed in daisyUI 5'; fail=1
    fi
    # 3. No !important, with three exemptions — measured against this repo's
    #    actual tree rather than copied from the plan unchecked (plan §7's
    #    own snippet named only the first and would have failed this gate
    #    the moment it landed):
    #      - frontends/apps/checkout/app/globals.css: the
    #        prefers-reduced-motion block, whose own comment explains why it
    #        is load-bearing (plan §3 rule 5).
    #      - frontends/apps/checkout/src/config/theme.ts: a doc comment that
    #        USES the word to explain the code deliberately avoids needing
    #        one ("… so it wins without an `!important`") — prose, not CSS.
    #      - examples/checkout-browser/index.html: `[hidden]{display:none
    #        !important}`, a plain-HTML demo page with no framework and no
    #        Tailwind, explicitly out of scope for this revamp (plan §4.1,
    #        "Out of scope, do not touch") and predating it.
    if git grep -n '!important' -- 'frontends' 'examples' \
        ':!frontends/apps/checkout/app/globals.css' \
        ':!frontends/apps/checkout/src/config/theme.ts' \
        ':!examples/checkout-browser/index.html' ; then
      echo 'verify-ui: !important outside the documented exemptions'; fail=1
    fi
    # 5. `@vpay/ui` was deleted on 2026-09-12 (both apps now compose the
    #    published `@vaam-apps/ui`). Nothing may import it, by any spelling.
    #
    #    This REPLACES the `.js`-suffixed-relative-import guard that used to
    #    be check 5, which was path-scoped to `frontends/packages/ui/src` and
    #    went VACUOUS the moment that directory was deleted — measured rather
    #    than assumed: `git grep` against a pathspec matching no tracked file
    #    exits 1, which inside `if …; then` is indistinguishable from "no
    #    offence found", so the old check would have gone on reporting
    #    success having read nothing. Exactly the failure mode check 6 is
    #    deleted for (§ below), so this slot is spent on a permanent
    #    guarantee instead of a guard for a bug class that left with the
    #    package it protected.
    #
    #    Four spellings, because the package exported `.`, `./testing`,
    #    `./testing/contrast` and `./styles.css`, and the last was reached by
    #    `@import` from an app stylesheet and by `createRequire(...).resolve`
    #    from a test — neither of which is a `from "…"`. `frontends/packages/ui`
    #    itself is excluded: its own prose necessarily still names the
    #    package it used to be, while it is still on disk waiting for Group F
    #    to `git rm` it, and that is not a violation.
    #
    #    The mutations, all four run: `import { Button } from "@vpay/ui";`,
    #    the same line single-quoted, and `@import "@vpay/ui/styles.css";`
    #    each exit non-zero; a clean file exits 0.
    if git grep -nE '(from|import|require\(|resolve\()[[:space:]]*["'"'"']@vpay/ui|@import[[:space:]]+["'"'"']@vpay/ui|"@vpay/ui"[[:space:]]*:' \
        -- 'frontends' 'examples' 'sdks' ':!*.md' ':!frontends/packages/ui' ; then
      echo 'verify-ui: @vpay/ui was deleted on 2026-09-12 — nothing may import it'; fail=1
    fi
    # 5b. And nothing may reach into its directory by path — NOT redundant
    #     with 5: `frontends/packages/config/src/eslint.js` resolved a
    #     `new URL(…)` call whose first argument was the package's own
    #     styles.css, two directories up by a relative path, as the
    #     Tailwind class-universe entry point for three packages (checkout,
    #     dashboard AND `examples/shop`, which never depended on `@vpay/ui`
    #     at all), and no grep for the package NAME would ever have found it.
    #     Fixed in this same change (see `tailwind` in that file); this check
    #     is what stops it, or anything like it, from coming back.
    #
    #     Requires the path to sit right after a quote or apostrophe — a real
    #     string literal, the shape a `new URL(...)`, a `require(...)` or a
    #     bare pathspec string actually takes — rather than matching the bare
    #     words anywhere. Measured before landing this: a naive
    #     `frontends/packages/ui|\.\./ui/src` (no quote requirement, same
    #     pathspec) matched ten lines of legitimate PROSE across nine files —
    #     a doc comment reading `` `frontends/packages/ui/src/styles.css` ``
    #     inside backticks, not a string literal — which would have made
    #     this check impossible to ship.
    #
    #     `frontends/packages/config/src/eslint.test.js` is exempted by path:
    #     line 227 names `frontends/packages/ui/src/components/status-badge.tsx`
    #     as one of four representative files in a table asserting
    #     react-hooks is on for "a React package" — a real double-quoted
    #     string, not prose, so the quote-adjacency fix above does not save
    #     it. Measured before exempting it: `calculateConfigForFile` (read in
    #     `node_modules/eslint/lib/eslint/eslint.js`) resolves a flat config
    #     by matching the given path STRING against each block's `files`
    #     glob — it never reads the file from disk — so this assertion keeps
    #     passing whether or not that path exists. Same shape as the cn.ts
    #     and field.tsx exemptions above: a measured false positive, not a
    #     weakened rule.
    #
    #     Mutation: re-add that `new URL(…)` call, and separately a bare
    #     quoted string naming the package's src directory by its full
    #     workspace-relative path — each exits non-zero; the same path named
    #     in a doc comment, backtick-quoted rather than string-quoted, exits
    #     0 (that is prose, and this check must not fire on prose).
    if git grep -nE "[\"'][.]{1,2}/(\.\./)?ui/src|[\"']frontends/packages/ui" \
        -- 'frontends' 'examples' 'sdks' 'justfile' '.github' ':!*.md' \
        ':!frontends/packages/ui' \
        ':!frontends/packages/config/src/eslint.test.js' ; then
      echo 'verify-ui: a path into the deleted frontends/packages/ui'; fail=1
    fi
    # 4. No cva outside a component — one variant map, not one per app.
    #    Until 2026-09-12 the "shared library" was `@vpay/ui`; now it is
    #    `@vaam-apps/ui`, published from another repository, so an app
    #    cannot add a variant map to it even if it wanted to — the realistic
    #    violation is no longer a `cva(` call (still checked; it costs
    #    nothing and `class-variance-authority` is one import away, being a
    #    runtime dependency of `@vaam-apps/ui`) but a ternary or lookup
    #    object producing the same class string. 7a-i is the check that
    #    actually carries the rule now; this one is kept because a check
    #    whose comment claims a guarantee it no longer fully provides is the
    #    failure mode this recipe's own history is a list of.
    if git grep -n 'cva(' -- 'frontends/apps' 'examples' ; then
      echo 'verify-ui: a cva variant map in an app'; fail=1
    fi
    # 7a. Three narrow rules, replacing the single blanket "no className in
    #     an app" check that stood here until 2026-09-12.
    #
    #     The directive this serves is still the maintainer's, 2026-09-11: "a
    #     @vpay/ui package with all UI primitives that we'll use both for
    #     checkout but also for dashboard". An app that writes a class has
    #     written a primitive of its own, which is the thing the package
    #     existed to stop. **That premise is exactly what 2026-09-12 retires**:
    #     `@vpay/ui` is deleted, both apps now compose the published
    #     `@vaam-apps/ui`, and its own `dist/index.d.ts` ships no `PageShell`,
    #     `Stack`, `Heading`, `Text`, `List`, `Link`, `Section`,
    #     `VisuallyHidden` or `LiveRegion` — no layout or typography
    #     primitive at all. `className` appears on 39 of its 56 declaration
    #     files: the package's own API says "extend me with a class". Under
    #     the old blanket rule both apps would ship structurally faithful,
    #     visually unstyled screens. So the rule changes — not "delete the
    #     check": a narrower rule that still bans what it was written to ban.
    #
    #     Old check 7a banned three things, named in its own comment history:
    #     a palette colour (check 1's job), a hand-rolled variant system
    #     (check 4's job, and now 7a-i's), and a re-implemented primitive
    #     (7b's job, and now also 7a-iii's budget). Layout was collateral,
    #     acceptable only while a package existed to absorb it. It no longer
    #     does, so layout is now permitted and these three are not:
    #
    #     | 7a was written to ban          | covered by            |
    #     | ------------------------------ | ---------------------- |
    #     | a raw palette colour           | checks 1 + 1b          |
    #     | a status colour as a theme token| 7a-ii (new)            |
    #     | a hand-rolled variant system    | check 4 (`cva`) + 7a-i |
    #     | a re-implemented primitive      | 7b + 7a-iii (budget)   |
    #     | a layout class                  | not banned, on purpose |
    #
    #     **The residual hole, stated rather than hidden**: a re-implemented
    #     primitive assembled from several short literal `className`
    #     attributes across a file passes all three of 7a-i/ii/iii and 7b.
    #     There is no grep for that. The mitigation is review and the budget
    #     (7a-iii), not a claim that this is complete.
    #
    #     The `frontends/apps/checkout/app/layout.tsx` exemption that used to
    #     live here is deleted with the blanket rule: its
    #     `<body className="min-h-screen bg-base-100">` (34 characters, a
    #     plain literal, no status colour) is legal on its own merits under
    #     all three rules below, so the exemption was a line that would have
    #     misled the next reader.
    #
    # 7a-i. `className` in an app takes a plain double-quoted literal and
    #       nothing else — no `cn()`, no `clsx()`, no template literal, no
    #       ternary, no bare identifier. The signature of a hand-rolled
    #       variant system is not a class string; it is a COMPUTED one.
    #       `cn` is exported by `@vaam-apps/ui` too, so it is one import away
    #       from any app file, exactly as it was from `@vpay/ui` — this is
    #       what stops that import from mattering.
    #
    #       Known limit, stated rather than hidden: this permits
    #       `className="flex items-center"` and forbids
    #       `className={"flex items-center"}`, which are the same thing.
    #       Acceptable — prettier normalises the second to the first.
    #
    #       The mutations, all four run:
    #         className={cn("flex", loud && "text-state-danger-fg")}   -> non-zero
    #         className={`flex ${extra}`}                              -> non-zero
    #         className={busy ? "opacity-50" : "opacity-100"}          -> non-zero
    #         className={STYLE.row}                                    -> non-zero
    #       negative control: className="flex items-center gap-4"     -> exit 0
    if git grep -nE 'className[[:space:]]*=[[:space:]]*[{]' -- 'frontends/apps' \
        ':!*.test.ts' ':!*.test.tsx' ':!*.stories.tsx' ; then
      echo 'verify-ui: a computed className in an app — a class string assembled at runtime is a variant map; put the variants in a component'; fail=1
    fi
    # 7a-ii. No STATUS colour token in an app. Check 1 bans a palette colour
    #        (`bg-red-500`) and deliberately permits a theme token
    #        (`bg-base-100`, `text-error`) — but `@vaam-apps/ui`'s theme adds
    #        a token family check 1 has never seen:
    #        `text-state-<hue>-fg/bg/border`. Those ARE status colours, and
    #        AGENTS.md's rule — "Never inline a status colour in a component
    #        — a status must not be green in one view and grey in another" —
    #        is exactly about them. Status presentation belongs in a
    #        `defineStatusSystem` table or an `InlineBanner` variant, both of
    #        which carry the hue for the caller.
    #
    #        Mutation: className="text-state-danger-fg" -> non-zero;
    #        negative control: className="text-muted-foreground" -> exit 0
    #        (a non-status text tier is exactly what an app should write).
    if git grep -nE '\b(bg|text|border|ring|fill|stroke|divide|outline|shadow)-(state-[a-z]+-(fg|bg|border)|destructive(-foreground)?)\b' \
        -- 'frontends/apps' ':!*.test.ts' ':!*.test.tsx' ':!*.stories.tsx' ; then
      echo 'verify-ui: a status colour written in an app — use a status system or an InlineBanner variant'; fail=1
    fi
    # 7a-iii. A class attribute in an app is at most 60 characters — the
    #         maintainer's standing directive is "the least class possible",
    #         and the 200-line ceiling that carried its sibling half (the
    #         old check 6) is deleted along with `@vpay/ui` (see below). 60
    #         matches `enforce-consistent-line-wrapping`'s own printWidth
    #         (100, minus `className=""`) in
    #         `@vpay/config/src/eslint.js` — not a number chosen to keep
    #         this check green.
    #
    #         Mutation: a class attribute over 60 characters -> non-zero.
    #         Negative control (the decisive one — any budget fails on
    #         something long enough; what proves 60 honest is that a real
    #         primitive the apps replaced fits under it):
    #         className="mx-auto flex max-w-md flex-col gap-6 p-6" (46
    #         characters — @vpay/ui's own deleted PageShell) -> exit 0.
    if git grep -nE 'className="[^"]{61,}"' -- 'frontends/apps' \
        ':!*.test.ts' ':!*.test.tsx' ':!*.stories.tsx' ; then
      echo 'verify-ui: a className over 60 characters in an app — compose a @vaam-apps/ui component instead of a longer string'; fail=1
    fi
    # 7b. No daisyUI COMPONENT class anywhere under `frontends/apps`. Two
    #     greps, because the alternation used to contain four tokens that
    #     are ALSO real Tailwind utilities, and the collision was invisible
    #     while no app wrote a class — measured 2026-09-12, now that 7a
    #     permits layout: `table` matches inside `table-fixed`/`table-auto`/
    #     `table-cell`/`table-row`/`table-caption` (display utilities),
    #     `select` matches inside `select-none`/`select-text`/`select-all`/
    #     `select-auto` (user-select), `mask` matches Tailwind 4's `mask-*`
    #     family, and `collapse` is the exact same token as daisyUI's
    #     `.collapse` component AND Tailwind's `visibility: collapse` — an
    #     UNDECIDABLE collision, not a modifier-suffix one.
    #
    #     `select-none` in particular is a class a real layout needs (a drag
    #     handle, a badge, a table header) and would have been the first
    #     false positive the moment either app wrote one.
    #
    #     `collapse` is dropped OUTRIGHT rather than special-cased: a grep
    #     cannot tell `<div class="collapse">` (daisyUI's accordion) from
    #     `<div class="collapse">` (`display:none`'s cousin, `visibility:
    #     collapse`) because they are the identical string. Measured before
    #     dropping it: daisyUI's collapse component is not used anywhere in
    #     `frontends/packages/ui/src` today, and the rule is dropped for
    #     undecidability, not for taste — record that here so nobody re-adds
    #     it as a "simple" fix.
    #
    #     `examples/shop` is deliberately NOT in scope: it does not depend on
    #     any vpay design system (its `package.json` takes `@vpay/config` and
    #     nothing else from this repo), because it is a MERCHANT's
    #     storefront — a third party who has vpay's SDK and not vpay's design
    #     system. Holding it to this rule would mean shipping the demo a look
    #     no real merchant would have.
    #
    #     The mutations, all five run against the main list: add
    #     `className="btn btn-primary"`, `className={cn("btn",
    #     "btn-primary")}`, `className={\`btn btn-primary ${extra}\`}`,
    #     `className={'btn btn-primary'}`, or `className={clsx("card",
    #     "bg-base-100")}` to a file under `frontends/apps` and this exits
    #     non-zero; remove it and it exits 0.
    daisy_component_class=$'className=[{]?[^}]*[\'"`][^\'"`]*\\b(btn|card|badge|alert|input|modal|menu|loading|link|fieldset|navbar|drawer|checkbox|radio|tabs|toast|skeleton|join|steps|stat|dropdown|tooltip|progress|range|toggle|kbd|avatar|chat|carousel|diff|swap|indicator|divider|breadcrumbs|pagination|footer|hero|countdown|timeline|mockup)\\b'
    if git grep -nE "$daisy_component_class" -- 'frontends/apps' ; then
      echo 'verify-ui: a daisyUI component class in an app — compose a @vaam-apps/ui primitive instead'; fail=1
    fi
    # 7b-ii. table, select and mask still need catching when they ARE the
    #        daisyUI component: bare, or suffixed with one of daisyUI's own
    #        modifiers (which never overlap Tailwind's `-fixed`/`-auto`/
    #        `-cell`/`-row`/`-none`/`-text`/`-all`). The four mutations, all
    #        run: className="select-none" -> exit 0 (Tailwind utility, must
    #        pass); className="select select-bordered" -> non-zero (daisyUI
    #        component, must fail); className="table-fixed" -> exit 0;
    #        className="table table-zebra" -> non-zero.
    #
    #        ONE exemption, added 2026-09-12: `locale-switch.tsx`. Decision 8
    #        (`<SCRATCHPAD>/dashui-decisions.md`) forces a native `<select>`
    #        there — `@vaam-apps/ui`'s own `Select` cannot be named by a
    #        visible label (`SelectTrigger` destructures `{id, className,
    #        children}` and spreads nothing else, so `aria-labelledby` never
    #        reaches the rendered element) and `checkout-view.test.tsx`
    #        asserts the control's accessible name comes from a visible
    #        French label. With no `@vaam-apps/ui` primitive this can
    #        legally compose into, daisyUI's own `select`/`select-sm` is the
    #        only way left to theme it — a genuine library gap (the same
    #        category `screens.tsx`'s own header names for `Input`'s missing
    #        error variant), not a shortcut around one. Narrowed to this one
    #        file, not to
    #        `frontends/apps` generally: nothing else in either app has this
    #        problem, and a wider exemption would swallow a real regression
    #        the moment one appears.
    daisy_modifier_class=$'className=[{]?[^}]*[\'"`][^\'"`]*\\b(table|select|mask)(-(zebra|pin-rows|pin-cols|xs|sm|md|lg|xl|bordered|ghost|primary|secondary|accent|info|success|warning|error|squircle|hexagon|star|circle|triangle|half-1|half-2))?([\'"`]|[[:space:]]|$)'
    if git grep -nE "$daisy_modifier_class" -- 'frontends/apps' ':!frontends/apps/checkout/src/components/locale-switch.tsx' ; then
      echo 'verify-ui: a daisyUI component class in an app — compose a @vaam-apps/ui primitive instead'; fail=1
    fi
    # Check 6 (the 200-line ceiling on every file in @vpay/ui) is DELETED,
    # 2026-09-12, not narrowed. `@vpay/ui` — the maintainer's 2026-09-11
    # directive, "we MUST have components folder with very few lines, max
    # 200 LoC, including imports and comments", written against
    # `components/layout.tsx` (221 lines holding five primitives) — was
    # deleted from the tree in this change (both apps now compose the
    # published `@vaam-apps/ui`). Its pathspec, `git ls-files -- (the
    # package's src directory)`, now matches no tracked file: `git ls-files`
    # on a dead pathspec exits 0 with EMPTY output, the loop body never
    # runs, `fail` stays 0 — the check would have gone on printing "verify:
    # ok" having measured zero files against a limit. That is worse than no
    # gate, because it reads as coverage it no longer provides, so it is
    # removed rather than left vacuous — the same reasoning check 5 was
    # replaced for above.
    #
    # Re-pointing it at app components instead of deleting it outright was
    # considered and rejected FOR THIS CHANGE: three shipping files already
    # exceed 200 lines while this same migration is still rewriting them —
    # `frontends/apps/checkout/src/components/screens.tsx`,
    # `.../checkout-client.tsx` and `.../checkout-view.tsx`
    # (`wc -l` those three paths for the current count; they were 718, 336
    # and 279 when this paragraph was first measured on 2026-09-12 and had
    # already moved to 839, 336 and 292 by the time this sentence was
    # re-checked the same day — the point is that they are all well over
    # 200 and moving, not the exact figures). Re-pointing the check would
    # not be a re-point; it would be an immediate failure on files this same
    # migration is rewriting, and whether the 200-line directive transfers
    # from a shared primitive package to app screens at all is the
    # maintainer's decision to make, not this migration's to assume.
    exit $fail
# Applied migrations are immutable: an applied migration file cannot be edited.
# This gate verifies that every migration file's SHA256 matches the manifest.
# The manifest is generated by `just migrations-manifest`, which refuses to
# change existing lines (may only append), so the gate cannot be satisfied by
# regenerating after an edit.
# Applied migrations are immutable: a migration file that has shipped is never
# edited. `sqlx::migrate!` stores a SHA-384 of each file's whole bytes in
# `_sqlx_migrations.checksum` and refuses to boot when a file no longer hashes
# to what the database recorded, so a reflowed comment bricks every database
# that applied the original — which is exactly what PR #39 did to migration
# 0028 (issue #76). Twelfth gate in `just verify`, new 2026-09-07 — after
# `verify-ui`, the eleventh, which landed the same day. _(This said "Eleventh"
# from 2026-09-07 until 2026-09-18: whoever wrote it counted the xtask commands
# and skipped `verify-ui`, which is a gate in this recipe like any other.
# `AGENTS.md` and `docs/status/backend.md` already said twelfth.)_
#
# The gate reads `backends/migrations/MANIFEST.sha256` and every `*.sql` beside
# it — `*.sql` and nothing else, because that is what `sqlx::migrate!` reads;
# `backends/migrations/README.md` is not a migration and no database ever
# hashed it.
#
# It does not stop a contributor who edits a migration AND hand-edits its
# manifest line: nothing can, since whoever can edit two files can edit three.
# What it buys is that the edit becomes a one-line diff on a file whose only
# purpose is to be reviewed. `just migrations-manifest` refuses to produce that
# diff, so the honest path never makes one by accident.
verify-migrations:
    cargo xtask verify-migrations

# Issue #144 / ADR-0020 / RFC-0002: every database column the migrations create
# is classified in schemas/privacy-inventory.yaml, and every classification
# names a live column, in both directions — plus element-field and
# non-database-surface validation. The authoritative DB surface is derived by
# parsing the migrations themselves (schemas/vpay.cstack models less than the
# whole database), so a privacy-relevant column cannot land unclassified and a
# stale inventory row cannot survive the column it named.
verify-privacy-inventory:
    cargo xtask verify-privacy-inventory

# Code-grounded security assets, trust boundaries and ISO/IEC 27001 control
# evidence map (issue #150, EPIC #155, ADR-0034).
verify-security-inventory:
    cargo xtask verify-security-inventory

# Every number a document marks `<!-- count:KIND ARG... -->` still equals what
# the tree measures. Fifteenth gate, new 2026-09-20.
#
# The motivating measurement: a documentation survey that day found 35
# checkably-false claims in the live docs, thirteen of them numbers that were
# right when someone measured them and drifted after. None was a claim a gate
# reads — every GATED claim came through the same survey clean, including
# ADR-0016's exemption table (`verify-serde`) and the 662 test citations
# `verify-sdk-parity` resolves.
#
# Four things it refuses rather than tolerates, because each would leave it
# green while checking less than it looks: an unknown KIND, a path that has
# gone, a marker with no digits on its line, and finding NO marker at all.
# The last is the one that matters most here — a gate in this list that
# protects nothing is the exact defect it was written to catch.
#
# The `verify-gates` measurer reads the `verify:` recipe line above, which is
# the number this repository has got wrong more often than any other: it has
# read "three", "ten", "thirteen" and "fourteen", and was wrong for days on
# every move. See `verify_doc_counts` in `.xtask/src/main.rs`.
verify-doc-counts:
    cargo xtask verify-doc-counts

# Append the current migration files' SHA-256 lines to the manifest.
#
# NOT "regenerate": this recipe REFUSES to rewrite a line that already exists
# with a different hash, and refuses to drop a line whose file has gone. If it
# rewrote lines, `just verify-migrations` would be a gate anyone could silence
# by running one command — and the command's name would make that look like the
# fix rather than the mistake.
#
# To correct an applied migration, write a NEW migration. See
# backends/migrations/README.md and docs/runbooks/migrations.md.
migrations-manifest:
    #!/usr/bin/env bash
    set -euo pipefail
    manifest="{{ migrations_manifest }}"
    migrations_dir="{{ migrations_dir }}"

    workdir=$(mktemp -d)
    trap 'rm -rf "$workdir"' EXIT
    current="$workdir/current"
    header="$workdir/header"

    # Portable across GNU (Linux, CI) and BSD (macOS) userlands. Until
    # 2026-09-23 this listed files with GNU-only `find -printf '%f\n'`, which
    # macOS's `find` rejects (`find: -printf: unknown primary or operator`),
    # so the `0049` line was appended by hand that day. `-exec basename` keeps
    # the same selection `-type f` made — regular files only, dotfiles
    # included — and `-maxdepth` is in both finds. The digest comes from
    # `sha256sum` where it exists (every Linux; `/sbin/sha256sum` on recent
    # macOS) and from `shasum -a 256` otherwise; both write the same hex, and
    # each reads the file on stdin so a filename can never change the output
    # (GNU prefixes a line with `\` when a name holds a backslash).
    if command -v sha256sum >/dev/null 2>&1; then
        digest() { sha256sum < "$1" | cut -d' ' -f1; }
    elif command -v shasum >/dev/null 2>&1; then
        digest() { shasum -a 256 < "$1" | cut -d' ' -f1; }
    else
        echo "migrations-manifest: neither sha256sum nor shasum is on PATH." >&2
        exit 1
    fi

    # `LC_ALL=C` so the order does not depend on the developer's locale. The
    # gate does not care about order, but a manifest that reshuffles itself on
    # someone else's machine makes every diff unreadable.
    find "$migrations_dir" -maxdepth 1 -type f -name '*.sql' -exec basename {} \; \
        | LC_ALL=C sort \
        | while IFS= read -r filename; do
            hash=$(digest "$migrations_dir/$filename")
            # A digest tool that printed anything but 64 lowercase hex digits
            # would otherwise be written into the manifest verbatim.
            case "$hash" in
                *[!0-9a-f]* | '')
                    echo "migrations-manifest: unexpected digest for $filename: '$hash'" >&2
                    exit 1
                    ;;
            esac
            if [ "${#hash}" -ne 64 ]; then
                echo "migrations-manifest: unexpected digest for $filename: '$hash'" >&2
                exit 1
            fi
            printf '%s  %s\n' "$hash" "$filename"
        done > "$current"

    # The `#` header carries the immutability rule to whoever opens the file to
    # add a line; it is preserved verbatim rather than regenerated.
    : > "$header"
    if [ -f "$manifest" ]; then
        sed -n '/^[^#]/q;p' "$manifest" > "$header"

        refused=0
        while IFS= read -r line; do
            case "$line" in ''|'#'*) continue ;; esac
            existing_filename=${line#*"  "}
            existing_hash=${line%%  *}
            current_line=$(grep -F -- "  $existing_filename" "$current" || true)
            if [ -z "$current_line" ]; then
                echo "migrations-manifest: REFUSED — $existing_filename is in the manifest but not on disk." >&2
                echo "  A migration that has shipped is never deleted. If it never shipped, remove" >&2
                echo "  its line by hand, in the same commit that removes the file." >&2
                refused=1
                continue
            fi
            current_hash=${current_line%%  *}
            if [ "$existing_hash" != "$current_hash" ]; then
                echo "migrations-manifest: REFUSED — $existing_filename has been edited." >&2
                echo "  Applied migrations are immutable: every database that applied the original" >&2
                echo "  refuses to boot once the bytes change (issue #76)." >&2
                echo "  Revert the file and write a NEW migration that corrects it." >&2
                echo "  See docs/runbooks/migrations.md." >&2
                refused=1
            fi
        done < "$manifest"
        [ "$refused" -eq 0 ] || exit 1
    fi

    # `tr -d ' '`: BSD `wc -l` pads its count with leading spaces.
    added=$(LC_ALL=C comm -13 <(grep -v '^#' "$manifest" 2>/dev/null | grep -v '^$' | LC_ALL=C sort) <(LC_ALL=C sort "$current") | wc -l | tr -d ' ')
    cat "$header" "$current" > "$manifest"
    chmod 644 "$manifest"
    echo "migrations-manifest: ok — $added line(s) appended to $manifest"

verify-docs:
    cargo xtask verify-docs

# Pins how much of the suite is `#[ignore]`d, how many test binaries exist,
# and how big the suite is, so a new `#[ignore]` cannot quietly shrink
# coverage and a test binary dropping out of the workspace cannot read as
# "fewer tests, still green". The binary count is the one that actually
# catches a dropped binary: many binaries hold only a handful of tests, so a
# global floor alone would let one vanish unnoticed. All three numbers are
# deliberate and must be bumped in the same commit that legitimately changes
# them.
#
# History: 3 ignored (the not-implemented conformance cases) from 2026-09-02;
# 18 for a few hours on 2026-09-03 while the rewritten conformance suite was
# a failing spec ahead of the adapters; 0 since both adapters landed the same
# day and all 26 cases run live against WireMock containers. A test is
# ignored only while its behaviour is unbuilt (AGENTS.md rule 2).
#
# Binaries, all on 2026-09-03: 35 -> 37 (Step 4) for
# `backends/tests/integration/tests/worker_{recovery,e2e}.rs`, the two suites
# that are the *only* proof any job handler works (vpay_worker::handlers' own
# module comment says why it has no unit tests); 37 -> 38 (Step 5) for
# `backends/tests/integration/tests/webhooks.rs`. Step 5b added **no** binary:
# its Rust tests land in files that already existed (`vpay-api`'s own units,
# `backends/tests/integration/tests/payment_intents.rs`,
# `vpay-db`'s `repositories.rs`), and its new suite is TypeScript — see
# `sdks/stripe-compat`, which cargo does not run and this count does not
# cover. `min_tests` is a floor that catches a binary vanishing, not a running
# total — it is set a little under the measured count rather than to it, so it
# is not a number people bump reflexively.
#
# 38 -> 39 (Step 5c) for
# `backends/tests/integration/tests/browser_checkout.rs`, which is the only
# proof the payer-facing `/v1/browser` surface exists at all — and, more to
# the point, the only place the uniform-404 property can be asserted, since
# it is a property of rendered response *bodies* rather than of a function.
#
# Measured 2026-09-03 after Step 5b was rebased onto Steps 4 and 5:
# `886 tests run: 886 passed, 0 skipped`, 38 binaries.
#
# Re-measured 2026-09-03 after Step 6 was squashed and rebased onto that tree
# (Steps 4, 5 and 5b) and Step 6's own webhook-delivery metric assertions
# landed: `just verify-ignored` lists 927 total, still 38 binaries — no new
# binary, because both new assertions (`the_ladder_walks_delivery_delay_and_
# then_succeeds`, `a_delivery_past_the_last_rung_is_exhausted_and_not_
# rescheduled`) extend existing tests in `webhooks.rs` rather than adding
# one.
#
# Re-measured again 2026-09-03 after Step 5c (`browser_checkout.rs`, the
# `@vaam-apps/vpay-stripe-js` unit suite which cargo does not run and this count does
# not cover, and the `track_http_metrics`-on-the-browser-nest test added
# while rebasing 5c onto Step 6) was rebased onto that tree:
# `cargo nextest list --workspace` lists **969 total, 39 test binaries, 0
# ignored** — 39 binaries because `browser_checkout.rs` is a new binary
# (38 -> 39, as the paragraph above already anticipated); 969 rather than
# 927 for the sum of Step 5c's own new tests (including
# `a_browser_get_is_counted_under_its_own_route_pattern`, added while
# resolving this rebase) landing on top of Step 6's 927.
#
# Step 7 Phase A (the `vpay-db` repository seam and the `ProviderError` source
# chain) measured **976** on the same 39 binaries — 969 plus four tests from
# the review remediation and three from the pass itself. That figure lived
# only in docs/status.md and never reached this comment, which is why the
# sequence below is written out in full rather than continued from 969.
#
# Re-measured 2026-09-03 with all five Step 7 lanes landed (doctests, the
# doc externalisation, the shared rail token cache, the tooling in this file):
# `just verify-ignored` lists **999 total, 39 test binaries, 0
# ignored**. Still 39: every test the lanes added landed in a file that
# already existed, and none of them added a `#[ignore]`. The doctests Step 7
# built are **not** in that number and cannot be — `cargo nextest list` does
# not see doctests at all, which is the whole reason `just test-doc` exists as
# a separate recipe and a separate CI step. Their count is in docs/status.md.
#
# 39 -> 40 (Step 8, lane D) for
# `backends/tests/integration/tests/worker_kill9.rs` — the real-`SIGKILL`
# crash test named in `docs/plans/2026-09-03-step8-production-gate.md`
# (`docs/plans/step8-notes/lane-d.md` has the full account). It spawns the
# shipping binary as real OS processes (`vpay-server` and, since issue #77,
# `vpay-server worker` — it was `vpay-worker-bin` when this note was written) and
# `Child::kill()`s them mid-request, so it is a new binary rather than a
# case added to an existing one — its own `mod support;` and its own
# process-spawning harness would not belong inside `worker_recovery.rs`,
# which proves the same recovery table without ever causing a signal.
#
# Re-measured 2026-09-04 on the Step 8 gate branch, with Step 7 merged and
# lanes B and D on top of it: `just verify-ignored` lists **1016
# total, 40 test binaries, 0 ignored** — the 999 above, plus lane D's two
# `worker_kill9` cases (the fortieth binary) and lane B's fifteen (nine
# `vpay_worker::ssrf` unit cases, three `vpay-config` cases, one
# `vpay-provider` pin case and two container-backed `webhooks` cases), all of
# which landed in files that already existed.
#
# 40 -> 41 (Step 8, lane C, the rail callback route), merged onto lanes B and
# D above: `just verify-ignored` on the gate branch lists **1054 total, 41 test
# binaries, 0 ignored**. 41 because `backends/tests/integration/tests/provider_callback.rs`
# is a new binary — the first suite whose subject is a request a *rail* makes
# — and the counts below move with it, in this commit and not a follow-up.
# The 17 new cases are 9 in that binary, 2 conformance cases
# (`the_submit_tells_the_rail_where_to_call_back`, once per rail), 2
# `vpay-api` router cases (a third asserts the 405 a payer's GET now gets), 2
# `vpay-db` repository cases and one unit test in
# `vpay_api::provider_callback`. The rest of the way from 1033 to 1054 is lane
# G (four `vpay-worker` unit cases for the age guard and three
# `worker_recovery` cases, one of them the confirm/worker race run without a
# seam) and lane F (the fourteen `sdk_parity_tests` in `xtask`); lane A adds
# no test, and none of these is a new binary.
#
# Re-measured 2026-09-04 after Step 8's correctness-review remediation (lane
# H): **1059 total, still 41 test binaries, 0 ignored**. Neither counter
# below moves. The five new cases all landed in files that already existed —
# two `vpay-worker` units (the age is the database's, and a `Wait` carries the
# rest of the window), one `vpay-db` unit (the charge read carries Postgres'
# clock), and two `provider_callback` integration cases (the pull-forward
# floor is the ladder's first rung, and a poll already about to run is not
# accelerated) — so `expected_suites` stays 41, and `min_tests` is a floor
# that 1059 clears with the same margin 1054 did.
#
# Re-measured 2026-09-04 on Step 9's lane 2 (the payer's return trip through
# the port): **1068 total, still 41 test binaries, 0 ignored**. Neither
# counter below moves. The nine new cases all landed in files that already
# existed — one `vpay-adapter-mtn-momo` wire unit (a push rail's body carries
# no return URL), two `vpay-adapter-orange-money` units of which one replaced
# the deployment-settings-fallback case it retired, three
# `vpay_api::v1::return_trip` units, two conformance cases
# (`the_submit_tells_the_rail_where_to_send_the_payer_back`, once per rail)
# and two `confirm_rails` integration cases — so `expected_suites` stays 41,
# and `min_tests` is a floor that 1068 clears with the same margin 1059 did.
#
# 41 -> 42 (Step 9, lane 1, the Checkout Session object) for
# `backends/tests/integration/tests/checkout_sessions.rs`. A new binary rather
# than cases added to `browser_checkout.rs`, and deliberately: that suite's
# subject is the two payer routes for a *payment intent*, and its harness
# registers no checkout app and no embedding origins. Folding a second object,
# a second pair of credentials and a `checkout.public_base_url`-less
# deployment into it would have made every one of its existing cases run
# against a configuration none of them is about.
#
# Measured 2026-09-04 on the lane-1 branch: `cargo nextest list --workspace`
# lists **1098 total, 42 test binaries, 0 ignored** — the 1059 above plus
# lane 1's 39 (13 in the new binary, 10 `vpay-api` units across
# `v1::checkout_sessions`/`browser::checkout_sessions`, 4 in `model`, 8
# `vpay-config` units, 2 `vpay-core` `ids` units and 2 `vpay-db` units). The
# four new doctests (`CheckoutConfig` twice, `ids::return_token`,
# `CheckoutSessionRow::return_page_url`) are **not** in that number and cannot
# be — `cargo nextest list` does not see doctests, which is why
# `just test-doc` is a separate recipe. `just test-doc` measures **82**.
#
# Merged 2026-09-04 on the Step 9 gate branch (lanes 5, 2, 3, 2b and 1 in):
# lane 2b's three digits-only MTN steering cases joined lane 2's nine and lane
# 1's thirty-nine: `just verify-ignored` on the merged gate measures **1121
# total, 42 test binaries, 0 ignored**; `expected_suites` is 42 (lane 1's
# `checkout_sessions` binary) and the 1050 floor stands under it.
#
# Re-measured 2026-09-05 landing the session-driven confirm refusal (a confirm
# on a Checkout Session that is no longer `open`): `just verify-ignored` lists
# **1159 total, 42 test binaries, 0 ignored**. Neither counter below moves and
# the 1080 floor stands. The twelve new cases all landed in files that already
# existed — seven `checkout_sessions` integration cases, one `postgres_smoke`
# case for migration `0030`'s index, three `vpay_api::v1::return_trip` units
# and one `vpay_api::error` unit — so no binary was added or dropped. 1159 is
# what `cargo nextest list --workspace` printed on this branch, not a figure
# derived from the 1121 above: that number was measured on the Step 9 gate
# branch and the lanes and follow-ups that landed on `master` after it were
# never added to this comment.
#
# Re-measured 2026-09-05 adding the `schemas/vpay.cstack` drift measurement
# (`postgres_smoke.rs::the_cstack_schema_drifts_from_the_migrations_by_a_
# measured_amount`): `just verify-ignored` lists **1271 total, 42 test
# binaries, 0 ignored**. Neither counter below moves and the 1080 floor
# stands. One case, in a file that already existed — deliberately, since a new
# binary would have cost a bump here for a test whose subject (what the
# database looks like) is exactly this suite's. It shells out to the
# `cratestack` CLI and fails, rather than skipping, when that binary is
# absent; `just test-rust` therefore needs it on PATH, the same way
# `check-schema` does.
#
# **42 -> 41 on 2026-09-05**, and this is the one entry below that records a
# test binary being *deleted* rather than added, so it is worth spelling out.
# `backends/tests/integration/tests/authkestra_op_smoke.rs` drove
# `authkestra_op::sqlx_store::SqlxOpStore` against migrations 0006/0013 to
# prove that transcription faithful. That store was the last thing in the
# workspace pinning `sqlx ^0.8`; `vpay_api::op::refusing_stores` replaced the
# three slots that used it, the `sqlx-postgres` feature came off both
# manifests, and the file could no longer compile — nor describe anything this
# system does. `just verify-ignored` lists **1272 total, 41 test binaries, 0
# ignored**: 1270 minus that file's 3 cases, plus `merchant_token_flow`'s new
# case (i) (the three unserved grants are refused before any store) and
# `vpay_api::op::refusing_stores`' 4 units. The floor stays 1080 — a deleted
# binary is what the floor exists to catch, and 1272 clears it by the same
# margin 1270 did, which is precisely why the *suite count* and not the floor
# is what makes this a deliberate edit. `just test-doc` measures **90 passed,
# 1 ignored** (86 + the four examples on `refusing_stores`).
#
# Re-measured the same day after the sqlx 0.8 -> 0.9 bump that change unblocked:
# **1277 total, 41 test binaries, 0 ignored** — 1272 plus `vpay_db::sql_audit`'s
# five, the test-only module that enforces the `AssertSqlSafe` injection audit
# sqlx 0.9 demands. No new binary (it is a `#[cfg(test)] mod` inside the
# `vpay-db` lib target), so `expected_suites` stays 41 and the floor stays
# 1080. `just test-doc` is unchanged at **90 passed, 1 ignored**: the audit
# module is `#[cfg(test)]` and rustdoc does not reach it.
#
# **1277 -> 1278 on 2026-09-05**, from the sabotage review of that same branch:
# `vpay_db::sql_audit` gained
# `a_positional_capture_is_reported_and_is_neither_a_constant_nor_allowed`,
# the regression test for a hole the module had on the day it was written —
# `format!("… = '{{}}'", payment_intent_id)` interpolated a caller's value into
# a statement and passed all five of the tests whose whole purpose is to catch
# exactly that, because the scanner discarded a capture with no name. Same
# binary again, so `expected_suites` stays 41; `just test-doc` unchanged at
# **90 passed, 1 ignored**.
#
# **Rebased onto `8d907f9` on 2026-09-05, and re-measured on that tree rather
# than recomputed from the three entries above.** Each of those names the base
# it was measured on and each is left as written; none of them had seen PR
# #44, which added the `schemas/vpay.cstack` drift case to `postgres_smoke`.
# On the rebased tree `cargo nextest list --workspace` lists **1279 total, 41
# test binaries, 0 ignored** — 1271/42 on `8d907f9`, minus
# `authkestra_op_smoke.rs`'s 3 cases and its binary, plus
# `merchant_token_flow` case (i), `vpay_api::op::refusing_stores`' 4 units and
# `vpay_db::sql_audit`'s 6. **1279/41 is the pair this file now asserts**; the
# 1272/1277/1278 above are history, not arithmetic to continue.
# `expected_suites` stays 41 across the rebase, and that is the point worth
# checking rather than assuming: #44's case joined a binary that already
# existed, so it added a test and not a suite, while this branch deleted a
# whole binary. `just test-doc` is unchanged again at **90 passed, 1 ignored**.
#
# **1279 -> 1319, and 41 -> 42 test binaries, on 2026-09-05** (issue #47,
# account-holder lookup). Measured on this tree, not computed: `cargo nextest
# list --workspace` reports **1319 total, 42 test binaries, 0 ignored**. The
# forty new cases are 13 units in `vpay_api::v1::account_holders`, 8 in
# `vpay-adapter-mtn-momo` (`wire` and the outcome table), 1 in
# `vpay_provider::measured`, 10 in the conformance suite (5 cases
# parameterised over both rails), 4 in `vpay-sdk`'s `resources`, and 6 in the
# **new binary** — `backends/tests/integration/tests/account_holders.rs`,
# which is the whole of the 41 -> 42 move and the reason this number is edited
# rather than left alone. Still **0 ignored**: nothing here describes unbuilt
# behaviour. The floor stays 1080 — 40 tests is not a reason to move a floor.
#
# `just test-doc` **moved too, 90 -> 94 passed (1 ignored, unchanged)**, and
# is called out here because every entry above it says "unchanged at 90" and
# a reader would otherwise carry that number forward. The four are
# `AccountHolder::name`, `vpay_provider::http::path_segment`,
# `vpay_api::model::AccountHolderObject` and
# `vpay_core::metrics::account_holder_outcome`. Measured on this tree with
# `cargo test --doc --workspace`, not computed. It is not a gate — no recipe
# asserts a doctest count — which is exactly why the number has to be true
# in the prose or it is true nowhere.
#
# **41 -> 42 on 2026-09-05 (issue #45), and it is a new file rather than an
# accounting change.** `GET /v1/refunds/{id}` became a served route, and
# `backends/tests/integration/tests/refunds.rs` is its proof: five
# container-backed cases (the read through the shipping SDK, the
# byte-identical `resource_missing` 404 across a tenancy boundary, the
# API-response-versus-event-payload byte identity, the `re_` short-circuit
# refusing a row that really exists, and `POST /v1/refunds` still answering
# the honest 404). A file, not cases added to
# `payment_intents.rs`, because none of the five is about a payment intent
# and the suite has its own harness fixture — a `refunds` row this repository
# has no code to create. `cargo nextest list --workspace` lists **1294 total,
# 42 test binaries, 0 ignored** on this branch: 1279 plus those 5, plus 2
# `sdks/rust/tests/resources.rs` cases for the SDK's new
# `refunds().retrieve()`, plus 5 `vpay_api::model` cases for `RefundObject`,
# plus 2 `vpay_api::v1::refunds` units and 1 in `vpay_api::v1`. The 1080 floor
# stands untouched. (**1293 -> 1294 on review the same day**: the fifth
# integration case was added because deleting the `re_` short-circuit left
# the other four, and every unit test, green.) `just test-doc` is unchanged at **90 passed, 1 ignored**:
# nothing added carries a doctest.
#
# **42 -> 43, and 1319/1294 -> 1334, on 2026-09-06 — the rebase of issue #45
# onto issue #47, and the number neither branch could have known.** The two
# entries directly above were each measured on a tree without the other, and
# **both moved `expected_suites` 41 -> 42**: #47 for the new binary
# `backends/tests/integration/tests/account_holders.rs`, #45 for the new
# binary `backends/tests/integration/tests/refunds.rs`. Two different new
# binaries, the same edited line — so git took one "42" and reported no
# conflict, and the merged tree would have failed `verify-ignored` with 43
# listed against 42 expected. Re-measured on the rebased tree the way
# `verify-ignored` measures it (`cargo nextest list --workspace
# --message-format json`, `."rust-suites" | length`): **1334 total, 43 test
# binaries, 0 ignored**. 1334 is #47's 1319 plus #45's own 15 (the 1293 ->
# 1294 review case included); 43 is 41 plus one binary each. The 1080 floor
# stands untouched. The lesson worth keeping: when two branches each bump a
# count by one, the merged count is not either branch's number, and only
# re-running the measurement finds that.
#
# **Re-measured and UNCHANGED at 43 on 2026-09-06**, when the first CrateStack
# read (`vpay-db`'s private `mod schema`, `disabled_clients` through the port)
# was rebased onto `c456f24`. Recorded even though the number did not move,
# because the entry above is the reason to check rather than assume: that
# branch adds **ten** tests and **no** test binary — one parity case and five
# `persistence::tests` in `vpay-db`, four `repository_tests` in `xtask` — all
# of them into files that already existed. Measured the way `verify-ignored`
# measures it, on the rebased tree: **1361 total, 43 test binaries, 0
# ignored**. 1361 is the rebase's own number and neither branch's: master's
# total had already moved past the 1334 recorded above when #52 landed
# `verify-sdk-parity`'s SDK-reading tests. The 1080 floor stands untouched.
#
# **43 -> 44 on 2026-09-06 (exp23), the `/dash/v1` read surface.** One new
# test binary, `backends/tests/integration/tests/dashboard_read_surface.rs`
# — a suite that needs its own binary rather than cases in `payment_intents.rs`
# because its configuration is different in the one way that matters (it
# registers a `dashboard_client`, and every other suite must keep registering
# none, so that `/dash/v1` stays a 404 in all of them). Measured the way
# `verify-ignored` measures it, on this branch: **1421 total, 44 test
# binaries, 0 ignored**. The 1080 floor stands untouched — thirteen new tests
# is not a reason to move a floor whose job is catching a binary that
# vanished.
#
# 1418 -> 1421 later the same day, in the sabotage review of that branch: the
# suite went from ten cases to thirteen and nothing else moved, so the binary
# count is unchanged and this line is the only number that had to. The three
# are the ones that made three mutations observable — the detail timeline and
# refunds actually rendering, a list cursor from another tenant positioning
# nothing, and a write method refused by the boundary rather than by the
# route table. `expected_suites` is deliberately NOT touched by any of them;
# a new case is not a new binary.
expected_ignored := "0"
# 44 -> 45 on 2026-09-06 (S4a, rebased over exp23's 44): `backends/tests/integration/tests/customers.rs`
# is a new test binary. It is the first new one since issue #47's
# `account_holders.rs`, and it earns its own file for that file's reason: the
# privacy rules that apply to `/v1/customers` — hard delete, no cross-merchant
# identity, a twelve-month retention sweep that erases a merchant's records on
# a timer — apply only there, and the suite that proves them belongs beside
# them rather than folded into `payment_intents.rs`.
# 45 -> 46 on 2026-09-07 (ADR-0017): `backends/tests/integration/tests/staff_sign_in.rs`
# is a new test binary, and it earns its own file for a stronger reason than
# `customers.rs` did. `dashboard_read_surface.rs` mints every token it
# presents, because until this branch nothing could issue one; this suite
# mints none — every token in it came out of `POST /dash/v1/oauth/token` after
# a password, a TOTP code and a PKCE exchange. Folding the two together would
# put "the resource server refuses the wrong credential" and "a human can
# obtain the right one" in one file, and the first is the claim that has to
# keep holding if the second is ever removed.
# 46 -> 44 on 2026-09-07 (issue #77): `backends/apps/vpay-worker-bin` was
# folded into `vpay-server` as the `worker` subcommand and deleted, and it
# contributed **two** test binaries, not one — `vpay-worker-bin::cli` (its ten
# subprocess cases) and `vpay-worker-bin::bin/vpay-worker-bin` (the two unit
# tests in its `main.rs`). The ten cases moved to `vpay-server`'s
# `tests/cli.rs` under a `worker` module, keeping their names, so they are
# reported as `vpay-server::cli worker::<name>` and add no binary — that file
# already existed. The two unit tests did NOT move: they tested that binary's
# own copies of `adapters`/`adapter_codes`/`install_crypto_provider`, the
# copies are gone, and `vpay-server`'s tests of the same names cover the
# originals the worker mode now calls. Net on `cargo nextest list
# --workspace`: **1550 -> 1548 total, 46 -> 44 test binaries, 0 ignored**.
#
# **44 -> 45 on 2026-09-07** (S4b, invoices): one new binary,
# `backends/tests/integration/tests/invoices.rs`. It is raw HTTP against the
# shipping router rather than SDK-driven, unlike `customers.rs`, because
# neither merchant SDK has invoice methods yet — `docs/sdks/parity.md` carries
# the dated gap row, and a suite written against a client that does not exist
# would be the "test asserts the implementation back to itself" failure
# `CLAUDE.md` names.
#
# **Still 45 on 2026-09-08 (the exp33 review), and that is the interesting
# case.** `sdks/rust/tests/live_invoices.rs` is a new test binary, and it does
# not appear here: `sdks/rust/Cargo.toml` declares it with
# `required-features = ["live-stack"]`, so `cargo nextest list --workspace`
# neither builds nor lists it (measured: 45 before and after) and `just
# sdk-live` is what turns the feature on. That is deliberate and is the only
# arrangement that satisfies both rules at once — the suite needs a running
# vpay, which this workspace's default test run has no business assuming, and
# AGENTS.md forbids `#[ignore]` for it because an ignored test reports `ok`.
# `sdks/stripe-compat` is the same shape in the TypeScript half of the tree.
# If that feature is ever switched on by default, this number becomes 46 in
# the same commit.
#
# **45 -> 46 on 2026-09-10 (issue #61)**: one new binary,
# `backends/tests/integration/tests/boot_coherence.rs`. Its own file rather
# than a case in `postgres_smoke.rs`, whose module header says in the first
# paragraph that no test double is used anywhere in it — that suite drives raw
# SQL against the schema, and the new one has to *declare* an incoherent
# capability set through the real `ProviderAdapter` port to ask which layer
# refuses it first. It is one test and it starts one container.
#
# **46 -> 47 on 2026-09-12 (issue #100)**: one new binary,
# `backends/tests/integration/tests/worker_claim_latency.rs`, which measures
# what `vpay_worker::run_loop` costs a job that is waiting to be claimed and
# pins an upper bound on it. Its own file rather than a case in
# `worker_recovery.rs` or `worker_e2e.rs` because it is the only suite here
# whose subject is *time*: it boots a loop with no rail at all (empty adapter
# and rail maps, which is a tripwire and not a stand-in — see its header) and
# reads the clock, and a latency case sharing a binary with a rail-driven one
# would be measuring whatever that one left running. Two tests, one container
# each, about 23 s together. Measured after adding it: `cargo nextest list
# --workspace` gives **47** binaries, **1753** total, **0** ignored.
#
# **47 -> 48 on 2026-09-13 (nav plan Lane C)**: one new binary,
# `backends/tests/integration/tests/dashboard_procedure_transport.rs`, the end
# of CrateStack's read-only procedure transport over HTTP. Its own file rather
# than cases in `dashboard_read_surface.rs` because that suite is about
# `/dash/v1`'s hand-written `GET` routes, and this one is about the transport
# mounted beside them — a different envelope layer, a `POST` carrying a JSON
# body, and a router assembled a different way. (When it was added the two sat
# behind `require_dashboard_token` and `require_dashboard_procedure_token`;
# VP-6a replaced both with the signed envelope and `dash_scope`.)
#
# **This bump is the whole reason to run the gate rather than reason about
# it.** The binary was added by the commit that mounted the transport
# (`9d384d13`) and this number was not moved with it, so `just ci` on that
# branch exits 1 at `verify-ignored` — which nothing noticed, because that
# branch's `just ci` was never run. It is not a count anyone can bump
# reflexively for the same reason: the recipe prints the listing when it
# fails, so a binary that vanished and a binary that was added are told apart
# by reading it. Measured after adding it: `cargo nextest list --workspace`
# gives **48** binaries, **1772** total, **0** ignored.
#
# **48 -> 50 on 2026-10-20 (ADR-0030)**: two new binaries,
# `backends/tests/integration/tests/staff_sso.rs` (the real router over a real
# Postgres against an identity provider simulated over HTTP) and
# `staff_sso_keycloak.rs` (one test, a real Keycloak 26.6.1 container). Each is
# its own file because each boots its own stack and the second needs a JVM and
# a pulled image the first does not. Measured after adding them: `cargo nextest
# list --workspace` gives **50** binaries, **2198** total, **0** ignored.
#
# **50 -> 51 on 2026-10-20 (RFC-0012 step 1b)**: one new binary, the unit tests
# of `backends/crates/vpay-notchpay`'s library — the crate's only target, so
# `cargo metadata --no-deps` against `master` differs by exactly
# `vpay-notchpay::lib::vpay_notchpay`. This number was not moved with the
# crate, and CI's `rust` job failed here on `f219b0d` with the new name in its
# listing: **51** binaries, **2232** total, **0** ignored — 2198 plus the
# crate's 34. Measured by that CI run, not locally: a full test build of the
# workspace did not fit the disk where this was written.
#
# **51 -> 52 on 2026-10-20 (RFC-0012 steps 2-4, ADR-0031)**: one new binary,
# the unit tests of `backends/crates/vpay-adapter-notchpay`'s library. Counted
# before building, by diffing `cargo metadata --no-deps` target lists against
# `master` at `b8be107`: the only new target is
# `vpay-adapter-notchpay::lib::vpay_adapter_notchpay`. Everything else this
# change tests went into binaries that already existed (the conformance
# suite's `notchpay` row, `vpay-server`'s `cli.rs`, `vpay-config`,
# `vpay-api`, `vpay-provider`, `vpay-notchpay`, both SDKs).
#
# **52 -> 53 on 2026-10-20 (RFC-0012 step 1, `--ca-bundle`)**: one new binary,
# the unit tests of `backends/crates/vpay-notchpay/examples/sandbox_probe.rs`,
# now that its `[[example]]` entry says `test = true`. An example is not a test
# binary until it does. Its five tests pin the cloud-only `--ca-bundle` flag:
# off by default, a bad path refused before any request, redirects still not
# followed. No other target changed.
#
# **53 -> 54 on 2026-10-22 (RFC-0013 steps 2-4)**: one new binary,
# `backends/tests/integration/tests/callback_registration.rs` (the
# `ensure_callbacks` pass against a real Postgres and a WireMock Notch Pay; its
# own file because each case boots both containers). Everything else the change
# tests went into binaries that already existed. Measured by CI's `rust` job on
# `f25930e5`, which failed here with the new name in its listing: **54**
# binaries, **2382** total, **0** ignored. Not run locally first: `just` is not
# installed where this was written, and this recipe is not one `verify` names.
#
# **54 -> 55 on 2026-10-26 (VP-2, merchant keys and the `/v1` contract
# table)**: one new binary, the unit tests of the new crate
# `backends/crates/vpay-wire` (`V1_OPERATIONS`, `contract_digest` and its golden
# test, `V1_CONTRACTS`). Every other VP-2 test went into binaries that already
# existed. Measured by CI's `rust` job on `3d2152b0`, which failed here with
# `vpay-wire` in its listing: **55** binaries, **2516** total, **0** ignored.
#
# **55 -> 56 on 2026-10-26 (VP-3 + VP-5 + VP-7, the signed `/v1`)**: net one
# binary, from four moves. `backends/tests/integration/tests/signed_transport.rs`
# is new (the `EnvelopeLayer` against a real Postgres and the shipping router;
# its own file because each case boots a container), the new crate
# `sdks/rust/wasm` has native tests of its sealing core, and
# `sdks/rust/tests/signing.rs` is new (the SDK's seal against a verifier it does
# not share code with). Two binaries left: `sdks/rust/tests/op_conformance.rs`
# and `token_exchange.rs`, whose subject (an OAuth token exchange and the
# bearer-token conformance walk) no longer exists. Measured 2026-10-26 with
# `cargo nextest list -p <package>` over every workspace package in turn (the
# one-shot `--workspace` link does not fit the disk this was written on, and the
# per-package listings sum to the same thing): **56** binaries, **2536** tests,
# **0** ignored. `merchant-demo` is one of the 56 with no tests in it, as before.
#
# **56 -> 54 on 2026-10-27 (VP-6a, ADR-0036)**, from four moves.
# `backends/tests/integration/tests/staff_sign_in.rs`, `staff_sso.rs` and
# `staff_sso_keycloak.rs` are deleted with the sign-in they drove (password,
# TOTP, session, authorization code, OIDC SSO; the last needed a Keycloak
# container), and `console_pairing.rs` is new (`/svc/v1` against a real Postgres
# and the shipping router; its own file because each case boots a container).
# `dashboard_read_surface.rs` and `dashboard_procedure_transport.rs` stay, now
# driving the signed console. Measured the way `verify-ignored` measures it:
# **54** binaries, **2413** tests, **0** ignored (the total fell with the 27 + SSO
# cases of the deleted suites and rose with the new ones; the 1080 floor is
# untouched).
#
# **54 -> 55 on 2026-10-27 (ADR-0033 step 3, merged onto VP-6a)**: one new binary,
# `backends/tests/integration/tests/mcp_merchant.rs` (the merchant MCP
# endpoint against a real Postgres and the real OP; its own file because
# every case boots a server with `surfaces: [business, mcp]`), on top of
# VP-6a's 54.
#
# **55 -> 56 on 2026-10-29 (VPA-3, the staff sign-in restored)**: one new binary,
# `backends/tests/integration/tests/staff_sign_in.rs`, the suite VP-6a deleted
# (password, TOTP, session, authorization code and the two-door `/dash/v1` against
# a real Postgres and the shipping router; its own file because every case boots a
# container). CI's `rust` job on `d8c357b` failed here with "56 test binaries
# listed, expected 55": this recipe is in `just ci` and not in `just verify`'s
# seventeen, so the PR's local run never reached it. The review round's serve
# test went into the existing `vpay-server` `tests/cli.rs`, so it adds none.
#
# **56 -> 58 on 2026-10-30 (VPA-4, staff SSO restored)**: two binaries, the two
# VP-6a deleted with the sign-in they drove: `staff_sso.rs` (the real router over a
# real Postgres against an identity provider simulated over HTTP) and
# `staff_sso_keycloak.rs` (one test, a real Keycloak container). Counted before
# running the gate, the way the 55 -> 56 note above says to: `staff_sign_in.rs` was
# the previous bump and these are two more files under `tests/`, each its own
# binary because each boots its own stack. Measured by `just verify-ignored`
# below.
#
# 58 -> 59 on 2026-11-19 (issue #412): `sdks/rust/tests/wire_golden.rs`, the
# 0.16.0 envelope vector, is one more binary.
#
# 59 -> 63 on 2026-11-28 (#426, the OpenTelemetry export, 48a520e): four
# binaries, all in the new `vpay-telemetry` crate: its lib target
# (`vpay-telemetry`, the unit tests of `filter`, `meter` and `pipeline_tests`)
# and the three files under its `tests/`, `dashboards.rs`, `export.rs` and
# `hang.rs`, each its own binary. #426 added them without moving this number,
# so `just verify-ignored` has been red on master since (CI's `rust` job: "63 test
# binaries listed, expected 59"). `vpay-server::cli` is not among them: it
# was already counted. Measured the way the recipe measures it, read from CI run
# 46079302465 (job 140774430782, master at aacb1b5, the merge-ready head of #428):
# **2859 total, 63 test binaries, 0 ignored**. `min_tests` is a floor and stays.
# 63 -> 64 on 2026-12-05 (#443): `vpay-telemetry/tests/no_os_trust_store.rs`, the
# start of the exporter with no OS trust store, is one more binary. #443 did not move
# this number, so `just verify-ignored` has been red on master since (CI's `rust` job
# on 7bfb57c: "64 test binaries listed, expected 63"). It also first spelled the child
# process as an `#[ignore]`d test, which made the ignored count 1; the test is now one
# test that re-runs itself as the child, so `expected_ignored` stays 0.
# 64 -> 68 on 2026-12-17 (#460, #462): four binaries from the checkout core that the
# Tauri plugin's native sheet runs on, which `vpay-tests-integration` depends on by path:
# `vpay-checkout-core` (its lib target), its `tests/flow.rs` and `tests/screens.rs`, and
# `backends/tests/integration/tests/checkout_core.rs`. Neither PR moved this number: the
# core lives under `sdks/tauri/`, which the `changes` job's `rust` filter did not list, so
# their `rust` job was skipped. The filter now lists the core. Measured the way the recipe
# measures it, read from CI run 49929204705 (job 153888113675, the release PR at 28b86e0):
# **2963 total, 68 test binaries, 0 ignored**.
expected_suites := "68"
# A floor, not a target — set a little under the measured 1059
# rather than to it, so it is not a number people bump reflexively. Bump it in
# the same commit that legitimately adds tests, never to make a red run green.
#
# 900 -> 950 on 2026-09-03 (Step 7): 900 was set against Step 5c's 969
# and the suite has grown by 30 since, so the old floor had drifted
# far enough below the count that a whole crate's unit tests could vanish
# under it.
#
# 950 -> 990 on 2026-09-04 (Step 8, lanes B and D): 950 was set against Step
# 7's 999 and the suite has grown by 17 since, so the floor is moved with it
# rather than being left to drift far enough below the count that a whole
# crate's unit tests could vanish under it.
# 990 -> 1000 on 2026-09-04 (Step 8, lane C merged), against the measured
# 1054 and on the same terms: still a floor set under the count, not at it.
# Left at 1000 on 2026-09-04 (lane H, measured 1059): five tests is not a
# reason to move a floor, and moving it every time one is added is how a
# floor becomes a number nobody reads.
#
# 1000 -> 1050 on 2026-09-04 (Step 9, lane 1), against the measured 1098 and
# on the same terms: still a floor set under the count, not at it. 1000 was
# set against Step 8's 1059 and the suite has grown by 39 since, so the floor
# is moved with it rather than being left to drift far enough below the count
# that a whole crate's unit tests could vanish under it.
#
# 1050 -> 1080 on 2026-09-04 (Step 9, lane 1b — the integration seams and the
# correctness-review findings F2-F5), against the measured **1129** on the
# gate branch with this lane's eight net cases in it: eleven added (two
# `vpay-config` units for the canonical-origin and display-name rules, one
# `vpay_api::v1::return_trip` unit, one `payer_instrument` unit, three
# `confirm_rails` integration cases and four `checkout_sessions` ones) and
# three retired — `return_url_for_charge`'s precedence units, whose subject
# moved into `payer_instrument` and is tested there against the shipping
# function rather than a stand-in. `expected_suites` does **not** move: every
# case landed in a binary that already existed. Same terms as every bump
# above: a floor set under the count, never at it. Lane E should re-measure
# after the merge.
#
# Re-measured by lane E on the merged gate (`e57e7ff`, every lane in):
# `just verify-ignored` reports **1137 total, 42 test binaries, 0 ignored** —
# 1129 plus lane 5b's eight `sdks/rust` cases for the client-assertion
# audience (three builder units, two wire tests and three `op_conformance`
# ones against the real pinned verifier). The floor **stays at 1080**: eight
# tests is not a reason to move a floor, on the same terms as lane H's
# "left at 1000" above. `expected_suites` stays 42 — lanes 3b, 4, 1b, 5b, r2
# and 6 added no test binary — and `just test-doc` measures **84 passed, 1
# ignored** (the ignored one is `sdks/rust`'s README block and is
# pre-existing).
#
# Re-measured 2026-09-04 for `checkout.session.expired` (the event and webhook
# a Checkout Session emits when the sweep expires it): `just verify-ignored`
# reports **1146 total, 42 test binaries, 0 ignored** — 1137 plus nine cases,
# every one of them in a file that already existed. Six in
# `backends/tests/integration/tests/checkout_sessions.rs` (the event and its
# deliveries, the second sweep, a live charge, a settled session, the
# `/v1/events` read with its tenant boundary, and the transactionality proof),
# one `vpay-api` `model` unit for the rendered snapshot, and two `sdks/rust`
# `resources` cases for the event-type vocabulary. `expected_suites` stays 42:
# no test binary was added, so the checkout suite is where the sweep's own
# case already lives and where a reader looks for it.
#
# The floor **stays at 1080**, on lane E's and lane H's terms: nine tests is
# not a reason to move a floor, and moving it every time one is added is how a
# floor becomes a number nobody reads. `just test-doc` measures **86 passed, 1
# ignored** — 84 plus the two examples this change added
# (`CheckoutSessionObject::expired_snapshot` and `vpay_sdk::KnownEventType`);
# the ignored one is still `sdks/rust`'s README block and still pre-existing.
#
# Re-measured 2026-09-04 after the sabotage review of that change
# (`docs/plans/step9-notes/session-expired-review.md`): **1147 total, 42 test binaries, 0
# ignored**, and `just test-doc` still **86 passed, 1 ignored**. One case
# added — `a_payer_confirming_between_the_read_and_the_write_keeps_the_session`
# — because deleting the live-charge `NOT EXISTS` from `expire_due`'s write
# half left all 23 cases in the checkout suite green. Still no new test
# binary, so `expected_suites` stays 42, and the floor stays 1080.
#
# Re-measured 2026-09-05 on the tree rebased onto `master` for landing:
# `just verify-ignored` reports **1147 total, 42 test binaries, 0 ignored**
# and `just test-doc` **86 passed, 1 ignored** — both unchanged. The rebase
# brought in `61bce45` (assertion messages, test-only) and this pass changed
# four more of the same shape; neither adds or removes a case.
# Re-measured 2026-09-05 for the session-driven confirm refusal (a confirm on
# an intent whose Checkout Session is not `open` is a `409`): `just
# verify-ignored` reports **1158 total, 42 test binaries, 0 ignored** — 1147
# plus eleven cases, every one of them in a file that already existed. Seven
# in `backends/tests/integration/tests/checkout_sessions.rs` (the sweep-expired
# refusal, the merchant-expired one, the unswept horizon with the session row
# proved untouched, the `complete` code, an intent with no session confirming
# as before, the merchant `/v1` refusal with its `Idempotency-Key` replay, and
# a second session after an expiry making the intent payable again) and four
# `vpay-api` units (three in `v1::return_trip` for the verdict, the horizon's
# boundary and an unknown `status`; one in `error` for the two codes).
# `expected_suites` stays 42: no test binary was added.
#
# The floor **stays at 1080**, on the same terms as every bump above: eleven
# tests is not a reason to move a floor. `just test-doc` measures **86 passed,
# 1 ignored** — unchanged, because this change added no example; the ignored
# one is still `sdks/rust`'s README block and still pre-existing.
#
# Re-measured 2026-09-05 during the review of the session-driven confirm
# refusal: **1159 total, 42 test binaries, 0 ignored** — 1158 plus
# `postgres_smoke::the_confirm_paths_session_lookup_is_served_by_an_index`,
# the guard for migration `0030`'s `checkout_sessions_intent_seq_idx`. Still
# no new binary, and the floor still stays at 1080.
#
# Re-measured 2026-09-05 rebasing `claude/exp3-verify-status-opus` (the
# `verify-status` lexer) onto that landed confirm refusal: `just
# verify-ignored` reports **1166 total, 42 test binaries, 0 ignored** — 1159
# plus seven cases, all in `xtask` (83 → 90): the characterising test for the
# defect, five for the lexer's own edge cases, and one — added during this
# branch's own review — that drives `verify_status` itself through both
# directions of the check so neither can go missing unnoticed. Two more
# shapes (a nested block comment and a comment carrying an odd `"`) went into
# an existing case rather than a new one, so they move no counter. No new
# test binary, so `expected_suites` stays 42 and the floor stays 1080.
#
# Re-measured 2026-09-05 with `verify-links` and `verify-citations`: `just
# verify-ignored` reports **1202 total, 42 test binaries, 0 ignored** — 1166
# plus thirty-six, all in `xtask` (90 → 126). Twenty-three for the link
# parser and the gate (nine of them driving `verify_links` end to end over a
# throwaway `git init`ed tree, because "tracked, not merely present" is the
# rule that makes a green run mean anything and only a real index proves it),
# thirteen for the citation patterns offline. No new test binary — both
# commands live in `.xtask/src/main.rs` — so `expected_suites` stays 42, and
# the floor stays 1080: thirty-six tests is not a reason to move a floor.
#
# Re-measured 2026-09-05 after this branch's review, which added four more to
# `xtask` (126 -> 130) and no test binary: **1206 total, 42 test binaries, 0
# ignored**. Three of the four are guards for properties that were prose:
# `verify-citations` fails rather than skips when `gh` is missing, a 403/429
# stops the run instead of reporting the batch missing, and a zero-padded
# eleven-digit number is a timestamp rather than a run id. The fourth is a
# link to the repository root. `expected_suites` stays 42; the floor stays
# 1080.
# Re-measured 2026-09-05 for ADR-0016's two gates (`verify-serde`,
# `verify-repositories`): `just verify-ignored` reports **1260 total, 42 test
# binaries, 0 ignored**, of which 40 are this change's, all in `xtask`
# (144 → 184): 13 driving `verify_serde` and its scanner, 15 driving
# `verify_repositories` and the three signals it unions, 8 on the declaration
# scanner the two share, and 4 on the report lines `verify-docs` gained. Four
# of the 40 are the mutations recorded in `docs/plans/exp10-notes/opus.md`,
# and 3 are the review's: the alias evasion that cleared the first draft of
# `verify_repositories` (see that function's third signal).
#
# The 1206 above was measured on an older base, and the paragraphs between
# were written on branches that did not see each other. `xtask` on this
# branch's base (`master` `2ce13d0`) was measured directly at **144**
# (`cargo test -p xtask` before any of this landed), so the base total is
# 1260 - 40 = 1220 — derived from that one measurement rather than listed
# separately, and stated as derived. No new test binary
# either way, so `expected_suites` stays 42 and the floor stays 1080: 40 tests
# is not a reason to move a floor. `just test-doc` measures **86 passed, 1
# ignored** — unchanged; this change added no example, and the 13
# `#[serde(rename_all)]` attributes it did add appear in no doctest.
#
# Re-measured 2026-09-05 rebasing the toolchain bump (`verify-toolchain`, the
# tenth gate) onto that: `just verify-ignored` reports **1270 total, 42 test
# binaries, 0 ignored** — 1260 plus ten, all in `xtask` (184 → 194), all
# driving `verify_toolchain`: the two files' agreement, a `FROM` line left
# behind, an unreadable `channel`, a `channel` line CI's anchored `sed` could
# not parse, the Alpine suffix being deliberately outside the subject, and the
# repository's own two files. Four of the ten came from mutations of the gate
# itself. The two branches did not see each other — ADR-0016's two gates and
# this one both landed on 2026-09-05 — so the 1260 above and the 1270 here are
# two measurements, not a contradiction. No new test binary, so
# `expected_suites` stays 42 and the floor stays 1080. `just test-doc` measures
# **86 passed, 1 ignored** — unchanged; a toolchain pin appears in no doctest.
min_tests := "1080"

verify-ignored:
    #!/usr/bin/env bash
    set -euo pipefail
    ignored=$(cargo nextest list --workspace --run-ignored ignored-only --message-format json \
        | jq '[."rust-suites"[]."testcases" | to_entries[] | select(.value.ignored)] | length')
    listing=$(cargo nextest list --workspace --message-format json)
    total=$(printf '%s' "$listing" | jq '[."rust-suites"[]."testcases" | to_entries[]] | length')
    suites=$(printf '%s' "$listing" | jq '."rust-suites" | length')
    echo "verify-ignored: $ignored ignored (expected {{expected_ignored}}), $suites test binaries (expected {{expected_suites}}), $total total (minimum {{min_tests}})"
    if [ "$suites" -ne "{{expected_suites}}" ]; then
        echo "verify-ignored: FAIL — $suites test binaries listed, expected {{expected_suites}}; a test binary was added or dropped out of the workspace" >&2
        printf '%s' "$listing" | jq -r '."rust-suites" | keys[]' >&2
        exit 1
    fi
    if [ "$ignored" -ne "{{expected_ignored}}" ]; then
        echo "verify-ignored: FAIL — expected exactly {{expected_ignored}} ignored tests; update docs/status.md and this recipe together" >&2
        cargo nextest list --workspace --run-ignored ignored-only >&2
        exit 1
    fi
    if [ "$total" -lt "{{min_tests}}" ]; then
        echo "verify-ignored: FAIL — only $total tests listed, fewer than the {{min_tests}} floor; did a test binary drop out of the workspace?" >&2
        exit 1
    fi

# What CI runs, in CI's order, MINUS two jobs — and the difference is the
# point of this comment, because it used to say "everything".
#
# Covered: `self-checks` (`verify`), `rust` (`fmt-check`, `clippy`,
# `test-rust`, `test-doc`, `verify-ignored`), `web` (`lint-web`, `test-web`,
# `audit-web`) and `supply chain` (`deny`). NOT covered, both by design and
# both needing more than a checkout: `e2e (compose)` — that is
# `just test-e2e`, which builds images and boots a stack — and
# `deploy (helm chart)` — that is `just helm-check`, which downloads schemas
# over HTTPS (see its own comment for why it is out).
#
# `audit-web` was added on 2026-09-11 by issue #103, and this list did not
# mention it until 2026-09-16. **`just ci` therefore needs the network.**
# That is a real change to what this recipe promises, and it is worth saying
# plainly rather than leaving three other comments asserting the opposite:
# `test-storybook`, `helm-check` and `check-schema` are each excluded from
# `just ci` on the grounds that it must run offline, and that reason no
# longer holds on its own. Reconciling the four — restore the promise by
# taking `audit-web` out, or drop it and revisit the other three — is a
# maintainer decision this comment does not take.
#
# `test-doc` sits between `test-rust` and `verify-ignored` here and in the
# `rust` job, because nextest runs no doctests and `verify-ignored`'s counts
# do not cover them: three different questions, three steps.
ci: fmt-check clippy verify verify-icons test-rust test-doc verify-ignored lint-web test-web audit-web deny

# ------------------------------------------------------------------ helm ---

chart := "deploy/helm/vpay"

# A parent chart whose only dependency is `chart`, by `file://` path. It is a
# fixture for `helm-check`, not something that ships: `release.yml` packages
# `chart` alone. See the "wrapper chart" step in `helm-check`.
wrapper := "deploy/helm/fixtures/wrapper"

# Everything CI's `deploy` job runs, in the same order, by calling this recipe.
# CI runs `just helm-check` rather than a copy of these commands, so the gate
# and the local check cannot drift.
#
# NOT part of `just ci`, and that is deliberate: `kubeconform` fetches its
# schemas over HTTPS (the upstream JSON-schema mirror, plus the CRD catalog
# for ServiceMonitor/PrometheusRule, which no `-schema-location default` can
# know about), and it needs two binaries this workspace does not build.
# Run it by hand before opening a PR that touches the chart; CI runs it on
# every PR regardless.
#
# The sentence that used to carry this — "`just ci` is expected to run on a
# machine with no network, so adding this to it would turn offline into
# failing" — had been wrong since 2026-09-11, when `audit-web` joined
# `just ci`; corrected 2026-09-16. The missing binaries still justify the
# exclusion; the offline argument no longer does on its own.
#
# What it proves: the chart lints, all FOUR value sets render, the twenty-five
# named guards are exactly the twenty-five `ci/guards/` names on disk and each
# of the twenty-seven fixtures there fires its own guard (the envelope-keys guard
# has a fixture per direction, as `connection-budget` does) with a non-zero exit
# (twenty-five because `connection-budget` has a fixture per direction — see
# the `.<n>` note at the guard loop), the default render templates no checkout
# page and `ci/values-full.yaml`'s does, the dashboard's four sign-in variables
# (`dashboard.clientId`, `redirectUri`, `scope`, `ssoIssuer`) are in its
# Deployment's env when set and absent when not (VPA-5c), the Ingress path carries its
# `limit-rps` annotations and the Gateway API path says what rate-limits its
# token rule, BOTH mechanisms route the rail callback prefix `/provider`, the
# HTTPRoute templates render NOTHING without the Gateway API
# CRDs, the `/dash/v1` HTTPRoute rule and the `-management` NetworkPolicy
# agree with each other when both are rendered, the chart still lints, renders
# and renders byte-for-byte the same objects as a SUBCHART of a parent that sets
# `global` (and still refuses an unknown key there), and every rendered object
# validates against the upstream schemas. What it does not prove: anything at
# all about a cluster. Nothing here has ever been applied to one.
#
# CORRECTED 2026-09-16, in review: this said "three value sets" and
# "twenty-two named guards" while `expected_guards` below already listed
# twenty-three and `ci/guards/` already held twenty-three files. The list is
# the gate — it is compared against the directory on every run — so the count
# in this sentence was decoration that had gone stale, not a check that had
# been weakened. It is twenty-five now (with "networkpolicy-service-ingress"), and four value sets: `ci/values-
# route-networkpolicy.yaml` is the fourth, and it exists because the Gateway
# API half and the NetworkPolicy half were each covered while the COMBINATION
# of them was not.
helm-check:
    #!/usr/bin/env bash
    set -euo pipefail
    for tool in helm kubeconform; do
        command -v "$tool" >/dev/null 2>&1 || { echo "helm-check: needs '$tool' on PATH" >&2; exit 1; }
    done

    chart="{{ chart }}"
    wrapper="{{ wrapper }}"
    out="$(mktemp -d)"
    # `helm dependency build` writes `charts/` and `Chart.lock` into the
    # fixture; neither is committed, so neither outlives the run.
    trap 'rm -rf "$out" "$wrapper/charts" "$wrapper/Chart.lock"' EXIT

    echo "==> helm lint (defaults, ci/values-full.yaml, ci/values-route.yaml, ci/values-route-networkpolicy.yaml)"
    helm lint "$chart"
    helm lint "$chart" -f "$chart/ci/values-full.yaml"
    helm lint "$chart" -f "$chart/ci/values-route.yaml"
    helm lint "$chart" -f "$chart/ci/values-route-networkpolicy.yaml"

    echo "==> helm template"
    helm template vpay "$chart" > "$out/default.yaml"
    helm template vpay "$chart" -f "$chart/ci/values-full.yaml" > "$out/full.yaml"
    # The third render is the Gateway API one, and it needs `--api-versions`
    # because `httproute.yaml` and `httproute-checkout.yaml` are guarded by
    # `.Capabilities.APIVersions.Has "gateway.networking.k8s.io/v1"`. Under a
    # plain `helm template` that predicate is false — there is no cluster to
    # ask — so without the flag the two templates render nothing at all and
    # everything below would pass over an empty file.
    gwapi="gateway.networking.k8s.io/v1"
    helm template vpay "$chart" -f "$chart/ci/values-route.yaml" --api-versions "$gwapi" > "$out/route.yaml"
    # The fourth render, and the only one in which the `/dash/v1` HTTPRoute
    # rule and the `-management` NetworkPolicy are both produced. Same
    # `--api-versions` for the same reason. See its own file header.
    helm template vpay "$chart" -f "$chart/ci/values-route-networkpolicy.yaml" --api-versions "$gwapi" > "$out/route-np.yaml"

    # Each file under ci/guards/ violates exactly one guard, and the file's
    # basename IS the guard's name. A guard that stops firing — or one whose
    # message stops naming itself — fails here, which is the only thing that
    # keeps these from rotting into decoration.
    #
    # SECOND AND LATER DIRECTIONS: `<guard>.<n>.yaml`. Some guards refuse
    # more than one shape — "connection-budget" refuses both an unset
    # `database.maxConnections` and an arithmetic overrun, and ADR-0022's own
    # acceptance checklist asks for a fixture in BOTH directions. Before
    # 2026-09-16 the harness mapped one file to one guard and a second
    # fixture could not exist, so the arithmetic direction had been checked
    # by hand once and by nothing since. A `.<n>` suffix is stripped to get
    # the guard name, so `connection-budget.2.yaml` must still fail with
    # `guard "connection-budget"` — the suffix buys a second fixture, never
    # a second name.
    #
    # The expected set is written out rather than counted, because "24 files
    # were found and 24 fired" is also what deleting a guard *and* its values
    # file looks like. Adding a guard means adding its name here, its values
    # file under ci/guards/, and the `fail` in templates/_validate.tpl — in
    # one commit.
    expected_guards=(
        checkout-not-templated-by-default
        checkout-templated-when-enabled
        connection-budget
        dashboard-public-origin
        database-secret
        envelope-keys-secret
        extra-env-collision
        grace-period
        image-digest-format
        ingress-host
        networkpolicy-database
        networkpolicy-management-ingress
        networkpolicy-management-route
        networkpolicy-service-ingress
        observability-port
        overlay-empty
        pdb-minavailable
        provider-callback-routable
        rails-egress-except
        rails-secret
        rate-limit-ordering
        route-attachment
        route-rate-limit
        signing-key-secret
        worker-concurrency-pool
        worker-replicas
    )
    echo "==> template guards (each fixture must FAIL, by its own guard's name)"
    # LC_ALL=C so the comparison does not depend on the runner's collation
    # rules for the hyphens in these names. `sed` strips a `.<n>` variant
    # suffix and `sort -u` folds the variants back onto one guard, so the
    # set compared here stays the set of GUARDS, not of files.
    found=($(cd "$chart/ci/guards" && for f in *.yaml; do basename "$f" .yaml; done | sed 's/\.[0-9][0-9]*$//' | LC_ALL=C sort -u))
    if [ "${expected_guards[*]}" != "${found[*]}" ]; then
        echo "helm-check: FAIL — ci/guards/ holds a different set of guards than this recipe expects." >&2
        echo "  expected: ${expected_guards[*]}" >&2
        echo "  found:    ${found[*]}" >&2
        exit 1
    fi

    fixtures=0
    fired=()
    for f in $(cd "$chart/ci/guards" && ls *.yaml | LC_ALL=C sort); do
        base="${f%.yaml}"
        name="$(printf '%s' "$base" | sed 's/\.[0-9][0-9]*$//')"
        path="$chart/ci/guards/$f"
        if message="$(helm template vpay "$chart" -f "$path" 2>&1)"; then
            echo "helm-check: FAIL — fixture '$base' did not fire; $path rendered successfully" >&2
            exit 1
        fi
        if ! printf '%s' "$message" | grep -qF "guard \"$name\""; then
            echo "helm-check: FAIL — $path failed, but not with guard '$name':" >&2
            printf '%s\n' "$message" >&2
            exit 1
        fi
        if [ "$base" = "$name" ]; then
            echo "    guard \"$name\" fired"
        else
            echo "    guard \"$name\" fired (variant $base)"
        fi
        fired+=("$name")
        fixtures=$((fixtures + 1))
    done
    guards=$(printf '%s\n' "${fired[@]}" | LC_ALL=C sort -u | wc -l | tr -d ' ')
    # Belt and braces: the per-file loop above proves every FIXTURE fires,
    # and the set comparison proves every expected guard has at least one
    # file. This proves the two agree on the count, so a variant suffix
    # cannot quietly stand in for a missing guard.
    if [ "$guards" -ne "${#expected_guards[@]}" ]; then
        echo "helm-check: FAIL — $fixtures fixtures fired only $guards distinct guards, expected ${#expected_guards[@]}" >&2
        exit 1
    fi
    echo "    $fixtures fixtures, $guards guards, all fired by name (${#expected_guards[@]} expected)"

    # The checkout page, in BOTH directions, over the RENDERED yaml rather
    # than over the values — because "checkout.enabled: false renders nothing"
    # is an absence, and a `fail` guard cannot assert an absence. The
    # "checkout-not-templated-by-default" guard covers the one well-typed way
    # to get half of it; this covers the other half.
    #
    # A payment page templated by default would be a Deployment nobody asked
    # for pulling an image they may not have; a page that stayed absent when
    # enabled would be an Ingress routing to nothing, found by a payer.
    echo "==> checkout page: absent by default, present when enabled"
    if grep -q -- '-checkout' "$out/default.yaml"; then
        echo "helm-check: FAIL — the default render names a checkout object, but checkout.enabled defaults to false:" >&2
        grep -n -- '-checkout' "$out/default.yaml" >&2
        exit 1
    fi
    # Captured, not piped — see the management block below for the pipefail
    # race this avoids.
    checkout_window="$(grep -B20 "^  name: vpay-checkout$" "$out/full.yaml" || true)"
    for kind in Deployment Service Ingress; do
        if ! printf '%s' "$checkout_window" | grep -q "^kind: $kind$"; then
            echo "helm-check: FAIL — ci/values-full.yaml enables the checkout page but rendered no $kind for it" >&2
            exit 1
        fi
    done
    echo "    default: no checkout object; ci/values-full.yaml: Deployment + Service + Ingress"

    # The page's runtime files: `checkout.branding` / `checkout.config` in
    # ci/values-full.yaml must reach the pod as a ConfigMap, a mount at the
    # page's default path and a checksum that rolls it. Each half alone is a
    # page that silently keeps its defaults.
    echo "==> checkout page: branding.yaml and config.yaml mounted when set"
    if ! printf '%s' "$checkout_window" | grep -q "^kind: ConfigMap$"; then
        echo "helm-check: FAIL — ci/values-full.yaml sets checkout.branding but rendered no ConfigMap vpay-checkout" >&2
        exit 1
    fi
    for needle in "branding.yaml: |" "config.yaml: |" "checksum/checkout-files: " "mountPath: /etc/vpay/checkout"; do
        if ! grep -qF -- "$needle" "$out/full.yaml"; then
            echo "helm-check: FAIL — ci/values-full.yaml sets the checkout files but the render has no '$needle'" >&2
            exit 1
        fi
    done
    echo "    ci/values-full.yaml: ConfigMap with both files, mounted at /etc/vpay/checkout, checksum annotation"

    # ADR-0022's two new workloads, same absence-cannot-be-a-fail-guard
    # reasoning as the checkout block above: management.enabled and
    # dashboard.enabled both default to false, so no existing release gets
    # either object on upgrade, and that is an absence — not a `fail`.
    echo "==> management tier and dashboard: absent by default, present when enabled"
    for name in -management -dashboard; do
        if grep -q -- "$name" "$out/default.yaml"; then
            echo "helm-check: FAIL — the default render names a $name object, but management.enabled and dashboard.enabled both default to false:" >&2
            grep -n -- "$name" "$out/default.yaml" >&2
            exit 1
        fi
    done
    # The producer's output is captured BEFORE it is searched, not piped into
    # `grep -q`. Under `set -o pipefail` — which this recipe sets — `grep -q`
    # exits on its first match and SIGPIPEs the producer, and the pipeline
    # then reports 141 for a search that SUCCEEDED. It is a race on how much
    # fits in the pipe buffer, so it passed for as long as the render was
    # short: adding the third ServiceMonitor below lengthened the `-B20`
    # window and it failed once, claiming `ci/values-full.yaml` "rendered no
    # Deployment for vpay-management" against a file that plainly contained
    # one (measured 2026-09-16). Same shape as the checkout block above,
    # which has the same latent race and the same fix applied.
    for name in vpay-management vpay-dashboard; do
        for kind in Deployment Service; do
            window="$(grep -B20 "^  name: $name$" "$out/full.yaml" || true)"
            if ! printf '%s' "$window" | grep -q "^kind: $kind$"; then
                echo "helm-check: FAIL — ci/values-full.yaml enables management and dashboard but rendered no $kind for $name" >&2
                exit 1
            fi
        done
    done
    if ! grep -q "^kind: HorizontalPodAutoscaler$" "$out/full.yaml"; then
        echo "helm-check: FAIL — ci/values-full.yaml enables server.autoscaling but rendered no HorizontalPodAutoscaler" >&2
        exit 1
    fi
    # The management tier's metrics, which nothing else here would notice.
    # `deployment-management.yaml` gives that Service a `metrics` port and
    # `networkpolicy.yaml` opens the monitoring namespace to it; until
    # 2026-09-16 `servicemonitor.yaml` selected `component: server` and
    # `component: worker` only, so the port existed, was reachable, and was
    # scraped by nobody. An absence again — no `fail` guard can assert it.
    #
    # `-dashboard` is asserted ABSENT in the same breath, deliberately: that
    # workload is a Next.js app exporting no Prometheus metrics, so a
    # ServiceMonitor for it would select a target that answers nothing. The
    # gap is a decision, and this is where it is written down as one.
    sm="$(helm template vpay "$chart" -f "$chart/ci/values-full.yaml" --show-only templates/servicemonitor.yaml)"
    for component in server worker management; do
        printf '%s' "$sm" | grep -q "^  name: vpay-$component$" \
            || { echo "helm-check: FAIL — ci/values-full.yaml rendered no ServiceMonitor for vpay-$component; its /metrics port would be scraped by nothing" >&2; exit 1; }
    done
    # Anchored on an indented YAML line, not a bare substring: the template's
    # own comment explains why the dashboard has no ServiceMonitor, and a
    # plain grep for "-dashboard" matched that comment (found here, 2026-09-16
    # — the check failed on the prose that documented it).
    if printf '%s' "$sm" | grep -qE '^[[:space:]]+(name: vpay-dashboard|app\.kubernetes\.io/component: dashboard)$'; then
        echo "helm-check: FAIL — a ServiceMonitor names -dashboard, but that workload exports no Prometheus metrics and its Service carries no metrics port; the scrape would error rather than return nothing" >&2
        exit 1
    fi
    echo "    ServiceMonitors: server, worker, management (not dashboard — it exports no metrics)"
    echo "    default: no -management or -dashboard object, no HPA; ci/values-full.yaml: both Deployments + Services, HPA"

    # The dashboard's sign-in registration (VPA-5c): four optional values, each
    # rendered into the Deployment's env ONLY when set. Both directions, over the
    # rendered yaml, because "an unset value renders no variable" is an absence
    # and a `fail` guard cannot assert one. The saving is that a release setting
    # none of them keeps rendering the Deployment it rendered before (the app
    # itself treats an empty value as absent, so this is about the diff, not the
    # behaviour).
    echo "==> dashboard sign-in env: written when set, absent when not"
    dash_env="$(helm template vpay "$chart" -f "$chart/ci/values-full.yaml" --show-only templates/deployment-dashboard.yaml)"
    for pair in \
        "VPAY_DASHBOARD_CLIENT_ID=vpay-dashboard" \
        "VPAY_DASHBOARD_REDIRECT_URI=https://dash.example/dash/v1/callback" \
        "VPAY_DASHBOARD_SCOPE=dashboard:read" \
        "VPAY_DASHBOARD_SSO_ISSUER=https://idp.example/realms/vpay"; do
        var="${pair%%=*}"; want="${pair#*=}"
        if ! printf '%s' "$dash_env" | grep -A1 -- "- name: $var\$" | grep -qF -- "value: \"$want\""; then
            echo "helm-check: FAIL — ci/values-full.yaml sets the value behind $var but the dashboard Deployment does not carry $var=$want" >&2
            exit 1
        fi
    done
    dash_bare="$(helm template vpay "$chart" --set dashboard.enabled=true --set dashboard.publicOrigin=https://dash.example --show-only templates/deployment-dashboard.yaml)"
    printf '%s' "$dash_bare" | grep -q -- '- name: VPAY_DASHBOARD_PUBLIC_ORIGIN$' \
        || { echo "helm-check: FAIL — the bare dashboard render lost VPAY_DASHBOARD_PUBLIC_ORIGIN, the one variable it must always carry" >&2; exit 1; }
    for var in VPAY_DASHBOARD_CLIENT_ID VPAY_DASHBOARD_REDIRECT_URI VPAY_DASHBOARD_SCOPE VPAY_DASHBOARD_SSO_ISSUER; do
        if printf '%s' "$dash_bare" | grep -q -- "$var"; then
            echo "helm-check: FAIL — the dashboard Deployment carries $var although dashboard.clientId, redirectUri, scope and ssoIssuer are all unset; an absent variable is how the app learns no sign-in is configured" >&2
            exit 1
        fi
    done
    echo "    ci/values-full.yaml: client id, redirect URI, scope and SSO issuer written; enabled with none set: none rendered"

    # `/svc/v1` (VP-6a, ADR-0036) is the business surface's: the service that
    # pairs console keys dials the `vpay` Service it already dials for nothing
    # else (`http://vpay:8080`), so a split release must (a) let that caller past
    # `-server`'s default-deny policy, (b) NOT admit it to `-management`, and (c)
    # publish `/svc/v1` at no Gateway or Ingress — a service reaches it inside
    # the cluster. An absence and a presence a `fail` guard cannot assert, so the
    # rendered yaml is read. Before this the split release served `/svc/v1` from
    # nowhere a caller could reach: `-server` mounted none of it and
    # `-management` admitted only the dashboard.
    echo "==> /svc/v1: reachable on -server, not on -management, published to nothing"
    np="$(helm template vpay "$chart" -f "$chart/ci/values-full.yaml" --show-only templates/networkpolicy.yaml)"
    server_np="$(printf '%s\n' "$np" | sed -n '/^  name: vpay-server$/,/^---$/p')"
    management_np="$(printf '%s\n' "$np" | sed -n '/^  name: vpay-management$/,/^---$/p')"
    printf '%s' "$server_np" | grep -q 'app.kubernetes.io/name: vaam-api' \
        || { echo "helm-check: FAIL — ci/values-full.yaml sets networkPolicy.serviceIngress.peers but the -server NetworkPolicy admits no such peer; the service that calls /svc/v1 would be dropped by the CNI" >&2; exit 1; }
    if printf '%s' "$management_np" | grep -q 'app.kubernetes.io/name: vaam-api'; then
        echo "helm-check: FAIL — the -management NetworkPolicy admits the /svc/v1 caller; /svc/v1 is on -server, and the management tier admits the dashboard alone" >&2
        exit 1
    fi
    for values in values-route.yaml values-route-networkpolicy.yaml; do
        published="$(helm template vpay "$chart" -f "$chart/ci/$values" --api-versions gateway.networking.k8s.io/v1 --show-only templates/httproute.yaml)"
        if printf '%s' "$published" | grep -q '/svc'; then
            echo "helm-check: FAIL — ci/$values publishes /svc/v1 at the Gateway; it is a service-to-service route and has no business on a public listener" >&2
            exit 1
        fi
    done
    ingress_paths="$(helm template vpay "$chart" -f "$chart/ci/values-full.yaml" --show-only templates/ingress.yaml)"
    if printf '%s' "$ingress_paths" | grep -q '/svc'; then
        echo "helm-check: FAIL — ci/values-full.yaml publishes /svc/v1 on the Ingress; it is a service-to-service route and has no business on a public listener" >&2
        exit 1
    fi
    echo "    -server admits the /svc/v1 caller; -management does not; no HTTPRoute or Ingress carries /svc"

    # ADR-0009 assumes a rate limit exists in front of the token endpoint.
    # This is the only thing in the repository that checks one is configured,
    # and it checks the RENDERED yaml, not the values — a template that stops
    # emitting the annotation would otherwise pass every other step here.
    echo "==> ingress rate limit"
    token_only="$(helm template vpay "$chart" -f "$chart/ci/values-full.yaml" --show-only templates/ingress.yaml)"
    printf '%s' "$token_only" | grep -q 'nginx.ingress.kubernetes.io/limit-rps' \
        || { echo "helm-check: FAIL — no limit-rps annotation in the rendered Ingress" >&2; exit 1; }
    rps=($(printf '%s\n' "$token_only" | sed -n 's/.*nginx.ingress.kubernetes.io\/limit-rps: "\([0-9]*\)".*/\1/p'))
    if [ "${#rps[@]}" -ne 2 ]; then
        echo "helm-check: FAIL — expected two Ingress objects each carrying limit-rps, found ${#rps[@]}" >&2
        exit 1
    fi
    # Rendered in template order: the /v1 Ingress first, the token one second.
    if [ "${rps[1]}" -gt "${rps[0]}" ]; then
        echo "helm-check: FAIL — the token Ingress limit-rps (${rps[1]}) is looser than /v1's (${rps[0]})" >&2
        exit 1
    fi
    echo "    /v1 limit-rps=${rps[0]}, /v1/oauth/token limit-rps=${rps[1]} (tighter, as intended)"

    # The rail callback's own object, which is a THIRD Ingress and therefore a
    # separate render. `/provider/{code}/callback` is mounted at the root of
    # vpay's router, not under `/v1`, and the URL each rail is handed is
    # derived in a crate that does not compile against the one holding the
    # route — so nothing but this check and the "provider-callback-routable"
    # guard joins the two halves. Until 2026-09-11 no shape of this chart
    # routed it at all, and the symptom was a rail's 404 with no vpay log line.
    provider_only="$(helm template vpay "$chart" -f "$chart/ci/values-full.yaml" --show-only templates/ingress-provider.yaml)"
    printf '%s' "$provider_only" | grep -q 'path: /provider' \
        || { echo "helm-check: FAIL — the rendered provider Ingress does not carry a /provider path" >&2; exit 1; }
    prps=($(printf '%s\n' "$provider_only" | sed -n 's/.*nginx.ingress.kubernetes.io\/limit-rps: "\([0-9]*\)".*/\1/p'))
    if [ "${#prps[@]}" -ne 1 ]; then
        echo "helm-check: FAIL — expected exactly one provider Ingress carrying limit-rps, found ${#prps[@]}" >&2
        exit 1
    fi
    if [ "${prps[0]}" -gt "${rps[0]}" ]; then
        echo "helm-check: FAIL — the provider Ingress limit-rps (${prps[0]}) is looser than /v1's (${rps[0]}), on the one UNAUTHENTICATED route" >&2
        exit 1
    fi
    echo "    /provider limit-rps=${prps[0]} (no looser than /v1's, on the unauthenticated route)"

    # The same question on the Gateway API side, which cannot be the same
    # check: there is no annotation to grep for, because Gateway API has no
    # portable rate-limit primitive. What the chart insists on instead — the
    # "route-rate-limit" guard — is that the token rule either carries an
    # `ExtensionRef` filter (the controller's own rate-limit object) or the
    # route carries a `vpay/rate-limited-by` annotation saying what else does.
    # This asserts the rendered YAML actually shows one of the two, so a
    # template that stopped emitting the filter or the annotation fails here
    # rather than quietly shipping an unmetered token endpoint.
    echo "==> httproute rate limit"
    route_only="$(helm template vpay "$chart" -f "$chart/ci/values-route.yaml" --api-versions "$gwapi" --show-only templates/httproute.yaml)"
    if printf '%s' "$route_only" | grep -q 'type: ExtensionRef'; then
        echo "    /v1/oauth/token carries an ExtensionRef filter (the controller's own rate-limit object)"
    elif printf '%s' "$route_only" | grep -q 'vpay/rate-limited-by:'; then
        echo "    the route declares vpay/rate-limited-by (enforced outside the chart)"
    else
        echo "helm-check: FAIL — the rendered HTTPRoute neither carries an ExtensionRef filter on the token rule nor declares vpay/rate-limited-by; ADR-0009 assumes a rate limit that nothing here would apply" >&2
        exit 1
    fi

    # The capability gate, checked rather than assumed. `httproute.yaml` and
    # `httproute-checkout.yaml` must render NOTHING on a cluster without the
    # Gateway API CRDs — a chart that emitted them regardless would fail at
    # `helm install` on every ingress-nginx cluster that set `route.enabled`
    # by mistake, which is a worse failure than rendering nothing.
    echo "==> httproute renders nothing without the Gateway API CRDs"
    if helm template vpay "$chart" -f "$chart/ci/values-route.yaml" | grep -q 'kind: HTTPRoute'; then
        echo "helm-check: FAIL — an HTTPRoute rendered without --api-versions $gwapi, so the .Capabilities guard is not doing its job" >&2
        exit 1
    fi
    echo "    no HTTPRoute without --api-versions $gwapi"

    # The same question on the Gateway API side, where the callback is a third
    # RULE rather than a fourth object. Asserted over the rendered YAML for the
    # same reason the Ingress half is: the guard checks the values, this checks
    # that the template actually emitted them.
    echo "==> httproute routes the rail callback"
    printf '%s' "$route_only" | grep -q 'value: "/provider"' \
        || { echo "helm-check: FAIL — the rendered HTTPRoute carries no /provider rule; every MTN MoMo and Orange Money callback would be dropped at the Gateway" >&2; exit 1; }
    echo "    /provider is a rule on the rendered HTTPRoute"

    # The two ADR-0022 §5 halves, in the one render that produces both, and
    # checked against each other rather than each on its own — which is the
    # whole reason the fourth values file exists.
    #
    # The "networkpolicy-management-route" guard refuses the INCOHERENT
    # combination (a published /dash/v1 with a -management policy that admits
    # only this namespace's pods, so the Gateway is denied and every request
    # is dropped by the CNI while helm reports success). A guard cannot assert
    # the coherent one: it is an absence of failure plus a presence of two
    # objects, and `fail` can only refuse. So it is asserted here, over the
    # rendered YAML, the same way the checkout page's two directions are.
    echo "==> management tier: the /dash/v1 route and its NetworkPolicy agree"
    grep -q 'value: /dash/v1' "$out/route-np.yaml" \
        || { echo "helm-check: FAIL — ci/values-route-networkpolicy.yaml enables management and route but rendered no /dash/v1 HTTPRoute rule" >&2; exit 1; }
    grep -q '^  name: vpay-management$' "$out/route-np.yaml" \
        || { echo "helm-check: FAIL — ci/values-route-networkpolicy.yaml rendered no -management object at all" >&2; exit 1; }
    # The peer that admits the Gateway's namespace. Asserted by its LABEL
    # value rather than by the key alone: `-server`'s policy and the
    # monitoring rule both carry `namespaceSelector`, so a grep for the key
    # would pass on a render in which the management policy had none.
    np_management="$(helm template vpay "$chart" -f "$chart/ci/values-route-networkpolicy.yaml" --api-versions "$gwapi" --show-only templates/networkpolicy.yaml | awk '/name: vpay-management$/,0')"
    printf '%s' "$np_management" | grep -q 'kubernetes.io/metadata.name: traefik' \
        || { echo "helm-check: FAIL — the -management NetworkPolicy does not admit the Gateway's namespace, but the HTTPRoute publishes /dash/v1 at a Gateway in it. Every /dash/v1 request would be dropped by the CNI with every object reporting healthy." >&2; exit 1; }
    echo "    /dash/v1 is published AND the -management policy admits the Gateway's namespace"

    # The chart as a SUBCHART, which every render above is not: they all use it
    # as the root. Helm passes a parent chart's `global` values to every
    # dependency and validates them against that dependency's own
    # `values.schema.json`, which is `additionalProperties: false`. Until
    # `global` was listed there, any chart that depended on this one failed
    # `helm lint` and `helm template` with "additional properties 'global' not
    # allowed" (#269) while all four renders above stayed green.
    #
    # `$wrapper` is a real parent chart that sets `global`, with this chart
    # as its dependency, so Helm itself does the passing. Three things are
    # asserted: it lints and renders; what it renders is the root render's
    # objects exactly (only the `# Source:` comments differ, because the paths
    # do) — `global` is accepted, not read; and the schema is still closed
    # below `global`, because the fix for a rejected key must not be a schema
    # that accepts every key.
    echo "==> wrapper chart (vpay as a subchart of a parent that sets global)"
    helm dependency build "$wrapper" >/dev/null
    helm lint "$wrapper"
    helm template vpay "$wrapper" > "$out/wrapper.yaml"
    grep -q '^kind: Deployment$' "$out/wrapper.yaml" \
        || { echo "helm-check: FAIL — the wrapper rendered no Deployment; the dependency contributed nothing" >&2; exit 1; }
    if ! diff <(grep -v '^# Source:' "$out/default.yaml") <(grep -v '^# Source:' "$out/wrapper.yaml") >/dev/null; then
        echo "helm-check: FAIL — vpay rendered under a parent chart is not what it renders as the root; \`global\` changed something" >&2
        exit 1
    fi
    if closed="$(helm template vpay "$wrapper" --set vpay.bogus=1 2>&1)"; then
        echo "helm-check: FAIL — an unknown key under vpay: was accepted; the schema is no longer closed" >&2
        exit 1
    fi
    printf '%s' "$closed" | grep -qiE "additional propert(y|ies) '?bogus'?" \
        || { echo "helm-check: FAIL — an unknown key under vpay: was refused, but not by the schema:" >&2; printf '%s\n' "$closed" >&2; exit 1; }
    echo "    global accepted, same objects as the root render, unknown keys still refused"

    echo "==> kubeconform (downloads schemas — needs network)"
    kubeconform -strict -summary \
        -schema-location default \
        -schema-location 'https://raw.githubusercontent.com/datreeio/CRDs-catalog/main/{{{{.Group}}/{{{{.ResourceKind}}_{{{{.ResourceAPIVersion}}.json' \
        "$out/default.yaml" "$out/full.yaml" "$out/route.yaml" "$out/route-np.yaml"

    echo "helm-check: ok — lint, 4 renders, $guards guards, dashboard sign-in env (both shapes), rate limit (both paths), rail callback (both paths), management route/policy coherence, wrapper chart (global), kubeconform. No cluster was involved."

# Unit tests for every alert in the chart's PrometheusRule, against the rules
# AS RENDERED: `helm template` with `metrics.prometheusRule.enabled=true` and
# the default thresholds, the PrometheusRule's `spec.groups` copied into a
# plain rule file, then `promtool check rules` and `promtool test rules` over
# `ci/prometheusrule.test.yaml`. Added 2026-10-23 with
# `VpayCallbackEndpointUnconfirmed`, the sixth rule; until then no rule here
# had ever been evaluated by anything, real series or synthetic.
#
# It also refuses a rule without tests, in both directions: every alert the
# chart renders must appear in the test file with at least one case that
# expects it to fire and one that expects silence, and the test file may name
# no alert the chart does not render. A new rule fails here until it is
# tested; a deleted one fails until its tests go too.
#
# What it proves: each expression fires on the series it is written for and
# stays quiet on its neighbours, with the `for:`, labels and annotation text
# the chart renders. What it does not prove: that vpay's real series look like
# the synthetic ones. No Prometheus has ever scraped a vpay process.
#
# Needs `helm` and `promtool` on PATH. CI's `deploy (helm chart)` job installs
# promtool from the Prometheus release tarball, pinned by version and SHA-256.
# NOT part of `just ci`, for helm-check's reason: two binaries this workspace
# does not build.
test-alert-rules:
    #!/usr/bin/env bash
    set -euo pipefail
    for tool in helm promtool; do
        command -v "$tool" >/dev/null 2>&1 || { echo "test-alert-rules: needs '$tool' on PATH" >&2; exit 1; }
    done

    chart="{{ chart }}"
    tests="$chart/ci/prometheusrule.test.yaml"
    out="$(mktemp -d)"
    trap 'rm -rf "$out"' EXIT

    helm template vpay "$chart" --set metrics.prometheusRule.enabled=true \
        --show-only templates/prometheusrule.yaml > "$out/prometheusrule.yaml"
    # `spec:` is a plain Prometheus rule file one level down: everything after
    # it, dedented by the two spaces `spec:` puts in front. No YAML tool is
    # needed, and the grep below refuses a render this did not understand.
    sed -n '/^spec:$/,$p' "$out/prometheusrule.yaml" | sed '1d; s/^  //' > "$out/rules.yaml"
    grep -q '^groups:$' "$out/rules.yaml" \
        || { echo "test-alert-rules: FAIL — no spec.groups in the rendered PrometheusRule" >&2; exit 1; }
    promtool check rules "$out/rules.yaml"

    rendered=($(sed -n 's/^ *- alert: *//p' "$out/rules.yaml" | LC_ALL=C sort))
    tested=($(sed -n 's/^ *alertname: *//p' "$tests" | LC_ALL=C sort -u))
    if [ "${rendered[*]}" != "${tested[*]}" ]; then
        echo "test-alert-rules: FAIL — the chart renders different alerts than $tests tests." >&2
        echo "  rendered: ${rendered[*]}" >&2
        echo "  tested:   ${tested[*]}" >&2
        exit 1
    fi
    # Per alert: one case expecting it to fire (`exp_labels`) and one expecting
    # silence (`exp_alerts: []`).
    for alert in "${rendered[@]}"; do
        cases="$(awk -v a="$alert" '
            /^ *alertname: / { current = $2; next }
            current == a && /exp_alerts: \[\]/ { quiet = 1 }
            current == a && /exp_labels:/ { fires = 1 }
            END { print (fires ? "fires" : "") " " (quiet ? "quiet" : "") }' "$tests")"
        [ "$cases" = "fires quiet" ] \
            || { echo "test-alert-rules: FAIL — $alert needs a firing case and a silent case in $tests (has: $cases)" >&2; exit 1; }
    done

    cp "$tests" "$out/"
    promtool test rules "$out/$(basename "$tests")"
    echo "test-alert-rules: ok — ${#rendered[@]} rules, each with a firing and a silent case, against synthetic series. No real Prometheus has ever scraped vpay."

# --------------------------------------------------------------- release ---

# The GHCR namespace `release-dry-run` tags into. `release.yml` derives this
# from `github.repository_owner` at run time (its `namespace` job); a local
# recipe has no such context, so it is a variable instead, defaulting to the
# current owner. It was `vaam-store` until the organisation was renamed
# 2026-09-04. `--push=false` below means this default only ever labels a
# local, unpushed image — override with `just --set image_namespace <ns>
# release-dry-run` if that ever stops being true.
image_namespace := "vaam-apps"

# What `.github/workflows/release.yml` does, minus everything that needs a
# registry — and minus one thing that needs a runner it cannot have here.
#
# Builds all three images for the HOST platform ONLY (four until issue #77
# retired `vpay-worker`). The published images are
# multi-arch (amd64 + arm64, step-6 decision (8)), but the workflow builds each
# architecture on a NATIVE runner — `ubuntu-latest` and `ubuntu-24.04-arm` —
# because `backends/Dockerfile` compiles the builder's own host triple and the
# whole point of decision (8) is not paying for `ring`'s asm and mimalloc's C
# build under emulation. Reproducing that locally would mean QEMU, i.e. the
# exact path the workflow was designed to avoid, at 10-30x the wall clock. So
# this recipe does not try: a green run here says the Dockerfiles build on
# THIS machine's architecture, and says nothing whatsoever about the other one.
#
# `--provenance=false --sbom=false` for the same class of reason: the
# attestations the workflow attaches need an exporter that can carry them, and
# the local `docker` driver cannot. They are unexercised here by construction.
#
# Also NOT covered, and it is most of the workflow: `push-by-digest`, the
# `imagetools create` manifest merge, the tag set from `docker/metadata-action`,
# GHCR authentication, and `cosign sign`. Nothing local can stand in for those.
# The first evidence for any of them is a real run — see docs/runbooks/release.md.
#
# The same division applies to the chart. `release.yml`'s `publish-chart` job
# packages `deploy/helm/vpay` and pushes it to `ghcr.io/<owner>/charts/vpay`;
# the packaging runs here, and the already-published guard, the push and the
# signature do not, because all three need a registry to answer.
#
# Build the three release images for the host platform, then check and package
# the chart.
release-dry-run:
    #!/usr/bin/env bash
    set -euo pipefail
    image_namespace="{{ image_namespace }}"
    for tool in docker helm kubeconform; do
        command -v "$tool" >/dev/null 2>&1 || { echo "release-dry-run: needs '$tool' on PATH" >&2; exit 1; }
    done
    docker buildx version >/dev/null 2>&1 \
        || { echo "release-dry-run: needs 'docker buildx' (the workflow uses it for every build)" >&2; exit 1; }

    # The host platform, spelled the way buildx spells it. Not read from
    # `docker version --format` because a Go template's braces collide with
    # just's own interpolation syntax.
    case "$(uname -m)" in
        x86_64|amd64)  platform=linux/amd64 ;;
        aarch64|arm64) platform=linux/arm64 ;;
        *) echo "release-dry-run: unknown host arch '$(uname -m)'; the release images are amd64 and arm64 only" >&2; exit 1 ;;
    esac
    echo "==> building for $platform only (see this recipe's comment for why not both)"

    # name:dockerfile:target — the same three the release matrix builds, from
    # the repository root, which is the context BOTH Dockerfiles require:
    # `backends/Dockerfile` COPYs `sdks/rust` and `examples/merchant-demo`
    # because cargo refuses to load a workspace whose `members` list names a
    # missing directory, and `frontends/Dockerfile`'s `checkout` target COPYs
    # `sdks/` so `@vaam-apps/vpay-stripe-js` resolves.
    #
    # No `--build-arg VPAY_GIT_SHA` here, deliberately, and that is a
    # difference from the workflow rather than an omission: a dry run is not
    # a release, its images are never pushed, and stamping one with a real
    # commit would produce a `vpay_build_info` label for an artefact nobody
    # can pull. The default (`unknown`) is the true answer for these.
    for spec in vpay-server:backends/Dockerfile:server \
                vpay-dashboard:frontends/Dockerfile:runner \
                vpay-checkout:frontends/Dockerfile:checkout; do
        IFS=: read -r name file target <<<"$spec"
        echo "==> $name ($file, target $target)"
        docker buildx build \
            --platform "$platform" \
            --file "$file" \
            --target "$target" \
            --tag "ghcr.io/$image_namespace/$name:dry-run" \
            --provenance=false \
            --sbom=false \
            --push=false \
            .
    done

    echo "==> helm-check"
    just helm-check

    # The chart is a release artefact too since `release.yml` grew its
    # `publish-chart` job: a `v*` tag pushes `deploy/helm/vpay` to
    # `ghcr.io/<owner>/charts/vpay` as an OCI artefact, tagged with
    # `Chart.yaml`'s `version:`. Exactly one step of that is reproducible
    # without a registry — the packaging — so exactly that one runs here.
    # It is not merely a lint: `helm package` is what fails on a chart
    # whose `version:` is not valid semver, and that failure in the
    # workflow would land AFTER the three images are pushed and signed.
    #
    # The tarball goes to a scratch directory that is removed on the way
    # out. Writing it into the tree would leave an untracked `.tgz` beside
    # the chart that `helm` itself would then try to package on the next
    # run.
    echo "==> helm package (the one step of publish-chart that needs no registry)"
    chart_out="$(mktemp -d)"
    trap 'rm -rf "$chart_out"' EXIT
    helm package deploy/helm/vpay --destination "$chart_out"
    chart_version="$(sed -n 's/^version: *\([^ #]*\).*$/\1/p' deploy/helm/vpay/Chart.yaml | head -1)"
    test -f "$chart_out/vpay-$chart_version.tgz" \
        || { echo "release-dry-run: helm package produced no vpay-$chart_version.tgz; the workflow pushes that exact filename" >&2; exit 1; }
    echo "release-dry-run: chart packages as vpay-$chart_version.tgz"

    echo "release-dry-run: ok — three images built for $platform, chart checked and packaged."
    echo "release-dry-run: NOT covered: the other architecture, provenance/SBOM,"
    echo "release-dry-run: push-by-digest, the manifest merge, and cosign signing —"
    echo "release-dry-run: nor, for the chart, the already-published guard, the"
    echo "release-dry-run: helm push or its signature. All of those need a registry."


# -------------------------------------------------------------- dev loop ---

up:
    docker compose up -d
    @echo "postgres :5432 · wiremock-mtn :8081 · wiremock-orange :8082"

# A throwaway RS256 key for the merchant OP in the compose e2e stack
# (compose.e2e.yml mounts it at /secrets/oauth-signing-key.pem). Uses
# openssl rather than `cargo xtask gen-signing-key` so the CI e2e job needs
# no Rust toolchain; the two produce interchangeable PKCS#8 PEMs. 0644 on
# purpose: the scratch image runs as UID 65532 and must read the bind
# mount. Never use this recipe for a real deployment key — `.e2e/` is
# git-ignored and the file is meant to be discarded with the stack.
gen-e2e-signing-key:
    #!/usr/bin/env bash
    set -euo pipefail
    # Checked up front: with `2>/dev/null` on the openssl call below, bash's
    # own "command not found" would be swallowed and this recipe would exit
    # 127 with no output at all (found in review, 2026-09-02).
    for tool in openssl; do
        command -v "$tool" >/dev/null 2>&1 || { echo "gen-e2e-signing-key: needs '$tool' on PATH" >&2; exit 1; }
    done
    mkdir -p .e2e
    if [ -e .e2e/oauth-signing-key.pem ]; then
        echo "gen-e2e-signing-key: .e2e/oauth-signing-key.pem already exists, keeping it"
        exit 0
    fi
    openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:3072 -out .e2e/oauth-signing-key.pem 2>/dev/null
    chmod 0644 .e2e/oauth-signing-key.pem
    echo "gen-e2e-signing-key: wrote .e2e/oauth-signing-key.pem (throwaway, 3072-bit RSA, PKCS#8)"

down:
    docker compose down -v

# ------------------------------------------------------------------ demo ---

# The three files, in the order that makes the last one win. Spelled once so a
# `demo` and a `demo-down` can never disagree about which stack they mean —
# `down -v` against a different file set leaves volumes behind.
demo_compose := "-f compose.yml -f compose.e2e.yml -f compose.demo.yml"

# The NINE services `just demo-up` starts, named rather than left to compose's
# "everything in the file set".
#
# `dashboard` was the one deliberately left out, and the reason was recorded
# here as "a statement, not an optimisation": it rendered a static scaffold
# notice and made no call to `vpay-server`, so there was no data source that
# could show the payments the walkthrough makes. **That stopped being true on
# 2026-09-07 (exp28)** — the dashboard signs a staff member in and lists this
# merchant's payment intents — so it joins the list, and
# `docs/runbooks/demo.md` §6 is how to sign in to it.
#
# **That consequence is closed as of 2026-09-10 (exp35, issue #78).** This
# paragraph used to read "`compose.e2e.yml` publishes the dashboard on host
# port **3000** and that port is NOT one of the `demo_*` variables — the
# dashboard client's registered `redirect_uri` names it, and a redirect URI is
# matched byte for byte. So two demo stacks cannot both serve a dashboard, and
# the second `demo-up` fails on the port bind."
#
# The byte-for-byte matching was true and was the reason this was hard. What
# changed is that the redirect URI stopped being a fixed string, and since VP-6a
# (ADR-0036) there is no redirect URI at all: `compose.demo.yml` publishes the
# container on `demo_dashboard_port` and `compose.e2e.yml` builds the app's
# public origin from the same variable. Two stacks can each serve a dashboard;
# see `demo_dashboard_port` below and `docs/runbooks/demo.md` §7.
#
# `vpay-checkout` and `vpay-shop` joined the list in Step 9 and had to: a
# service that is in the file set but not in this list does not start, and the
# hosted session `demo-walk` now prints a URL for is served by the first of
# them.
#
# `just stripe-compat` still brings up its own SIX — it drives `/v1` and needs
# no browser surface, and building two Next.js images for it would cost
# minutes it does not buy anything with.
demo_services := "postgres wiremock-mtn wiremock-orange wiremock-webhook vpay-server vpay-worker vpay-checkout vpay-shop dashboard"

# The six `just stripe-compat` brings up. Spelled separately from
# `demo_services` above rather than derived from it, because the difference is
# a decision (no browser surface in a `/v1` conformance run) and not an
# accident of ordering.
compat_services := "postgres wiremock-mtn wiremock-orange wiremock-webhook vpay-server vpay-worker"

# The COMPOSE PROJECT NAME the demo stack lives under, and the variable that
# makes two demos on one machine possible:
#
#     just demo_project=vpay-demo-b demo_port=18088 demo_receiver_port=18089 demo
#
# `compose.demo.yml` reads it as `${VPAY_DEMO_PROJECT}` (that file's `name:`),
# and EVERY recipe below exports it, so `demo-up`, `demo-walk`, `demo-status`
# and `demo-down` all address the same stack — a `demo-down` that derived a
# different project would leave the containers and the volumes of the one you
# started, and report success.
#
# It is a project name, not a port: compose matches containers by project and
# label, so `just demo_project=vpay-demo-b demo-down` needs no port to tear
# down what the line above brought up.
#
# The default is `vpay-demo` and not `vpay`, which is what compose.demo.yml
# hardcoded until Step 8. `vpay` is `just up`'s and CI's e2e project, and
# sharing it meant `just demo` adopted a running development stack and `just
# demo-down` deleted its volumes.
demo_project := "vpay-demo"

# The host port `just demo` publishes `vpay-server` on. Override it per
# invocation when 8080 is taken on your machine:
#
#     just demo_port=18080 demo
#
# `just demo-down` needs no port — see `demo_project` above and that recipe.
#
# Three things have to agree about this number or the demo fails in a way that
# does not name the port, which is why it is one variable and not three:
#
#   1. the published port (`compose.demo.yml` reads `$VPAY_DEMO_PORT`, which
#      the recipes below export). Only the DEMO stack is remapped —
#      `compose.e2e.yml` still publishes 8080:8080 for CI, and compose.demo.yml
#      overrides that mapping rather than adding to it;
#   2. `deployment.public_base_url` in the generated `.e2e/application-demo.yml`
#      overlay. The OP's `issuer` is derived from it (`vpay_api::op::issuer_for`),
#      it is what every access token carries as `iss`, and the SDK derives the
#      same string from its own base URL — a mismatch is an `invalid_client`
#      at the token endpoint with nothing in it pointing at a port;
#   3. `VPAY_BASE_URL` for `examples/merchant-demo`, which runs on the host.
#
# `gen-demo-keys` regenerates the overlay when this changes (its shape check
# covers the URL), so switching ports needs no manual cleanup.
demo_port := "8080"

# The host port `just demo` publishes the merchant webhook receiver
# (`wiremock-webhook`) on. Override it the same way when 8083 is taken:
#
#     just demo_receiver_port=18083 demo
#
# Only two things have to agree about this one, and neither is inside the
# stack: the published port (`compose.demo.yml` reads `$VPAY_DEMO_RECEIVER_PORT`),
# and `VPAY_RECEIVER_URL` for `examples/merchant-demo`'s step 7, which reads
# the receiver's `/__admin/requests` journal from the host. The CONTAINER port
# stays 8080 — that is what `.e2e/application-demo.yml`'s `webhooks[0].url`
# names over the compose network — so unlike `demo_port` this one is not
# baked into any generated file and changing it needs no regeneration.
demo_receiver_port := "8083"

# The host port `just demo` publishes the ORANGE rail stub (`wiremock-orange`)
# on, so a payer's browser can reach the rail's hosted page.
#
#     just demo_orange_port=18082 demo
#
# Orange is a redirect rail. `vpay-server` answers a confirm with
# `next_action.redirect_to_url.url`, that URL is on this container
# (`/stub-hosted-page/{pay_token}`, served by
# `backends/tests/conformance/wiremock/orange/mappings/stub-hosted-page.json`
# since Step 9), and following it is the demo's redirect leg. Until Step 9
# `compose.demo.yml` reset this publication, so the URL the demo printed could
# not be opened at all.
#
# **Any value works, and until Step 9 lane 4 only 8082 did.** The rail's
# `payment_url` comes from a WireMock mapping that spells a literal
# `http://localhost:8082`: WireMock renders a response from the current
# request alone, and vpay's submit reaches the stub over the compose network
# as `wiremock-orange:8080`, so the stub cannot learn what the host published
# it on. Two things therefore have to agree about this number:
#
#   1. the published port (`compose.demo.yml` reads `$VPAY_DEMO_ORANGE_PORT`,
#      which the recipes below export);
#   2. the `payment_url` literal in the mappings that stub is serving.
#
# Lane 2 made (2) a *check*: `gen-demo-keys` read the port out of the
# committed mapping and refused the pair when they disagreed, because that
# file is shared with `compose.yml`, CI's e2e stack and both Rust suites and
# is not a per-run artefact. The honest consequence, which lane 2 wrote down:
# two concurrent demos then collided on 8082 unless one of them edited a
# committed file.
#
# `gen-demo-keys` now COPIES the committed mappings into
# `.e2e/<demo_project>/wiremock-orange/mappings/` with that literal
# substituted, and `compose.demo.yml` mounts the copy. The committed tree is
# untouched and stays the CI/e2e default; the check is gone because the
# substitution makes it unnecessary. `.e2e/` is git-ignored throwaway state,
# and the copy is keyed on `demo_project`, so two demos on two ports have two
# stubs and neither rewrites the other's.
demo_orange_port := "8082"

# The host port `just demo` publishes vpay's own CHECKOUT PAGE
# (`vpay-checkout`, `frontends/apps/checkout`) on — the page a payer is sent
# to by a hosted Checkout Session, and the page a merchant frames for an
# embedded one.
#
#     just demo_checkout_port=13080 demo
#
# Three things have to agree about it, and unlike the Orange stub's port all
# three are things this recipe set can write:
#
#   1. the published port (`compose.demo.yml` reads `$VPAY_DEMO_CHECKOUT_PORT`);
#   2. `checkout.public_base_url` in the generated `.e2e/application-demo.yml`
#      — the origin EVERY payer link vpay mints is built on
#      (`{base}/c/{cs_id}#…`, `{base}/e/{cs_id}?key=…`, and the return page a
#      redirect rail sends the payer back to). A stale value here is a
#      `session.url` that resolves to nothing, and no message names a port;
#   3. `VPAY_CHECKOUT_URL` on `vpay-shop`, which is the iframe `src` of the
#      shop's embedded page.
#
# `gen-demo-keys` regenerates the overlay when this changes.
#
# 3080 and not 3000 or 3001: `compose.e2e.yml` publishes the dashboard on
# 3000 and this stack publishes the shop on 3001.
demo_checkout_port := "3080"

# The host port `just demo` publishes the demo SHOP (`vpay-shop`,
# `examples/shop`) on — the merchant site the end-to-end demo is.
#
#     just demo_shop_port=13001 demo
#
# Three things have to agree about it:
#
#   1. the published port (`compose.demo.yml` reads `$VPAY_DEMO_SHOP_PORT`);
#   2. `SHOP_PUBLIC_URL` on the service, which is what the shop puts in the
#      `success_url`/`cancel_url` it sends vpay — i.e. where a payer lands
#      after paying;
#   3. `shop-merchant`'s `checkout_origins` in the generated overlay, which is
#      what becomes `Content-Security-Policy: frame-ancestors` on vpay's
#      embedded page. Wrong, and the browser refuses to render the iframe with
#      nothing in any server log saying why.
#
# `gen-demo-keys` regenerates the overlay when this changes, and its shape
# check is keyed on this port for exactly reason (3).
#
# 3001, not 3000: the shop's CONTAINER listens on 3000 and so does the
# dashboard's, which `compose.e2e.yml` already publishes on 3000. (It is also
# the port `pnpm --filter @vpay/checkout dev` uses for its own dev server, so
# do not run both at once without moving one.)
demo_shop_port := "3001"

# The host port `just demo` publishes the DASHBOARD (`frontends/apps/dashboard`)
# on — the staff sign-in surface `docs/runbooks/demo.md` §6 walks.
#
#     just demo_dashboard_port=13000 demo
#
# Added 2026-09-10 (exp35, issue #78). Two things have to agree about it: the
# published port (`compose.demo.yml` reads `$VPAY_DEMO_DASHBOARD_PORT`, on a
# `!override` so compose.e2e.yml's literal does not survive beside it) and
# Cypress's `baseUrl` (`VPAY_DASHBOARD_URL`, set by `test-e2e`). The OAuth
# redirect URI the generated overlay used to register on this port is gone with
# the sign-in (VP-6a, ADR-0036), and `gen-demo-keys` no longer keys on it.
#
# 3000 is the default because that is what `compose.e2e.yml` publishes and what
# CI's e2e job polls; nothing outside a `demo_dashboard_port=…` invocation sees
# a different one.
demo_dashboard_port := "3000"

# The base port for Cypress fixture servers (`examples/checkout-browser` and the
# embedded checkout frame fixture). Two Cypress fixture servers run during
# `just test-e2e`, and they need consecutive ports: `checkoutBrowserServer` on
# this port, and `frameFixtureServer` on `demo_fixture_port + 1`.
#
# Until 2026-09-11 these were hardcoded to 4180 and 4181, so concurrent
# `just test-e2e` runs collided (issue #106). Now they derive from this variable,
# and two concurrent runs can use separate pools (e.g. `just demo_fixture_port=4180 test-e2e`
# and `just demo_fixture_port=5000 test-e2e`).
#
# The env vars `CHECKOUT_BROWSER_PORT` and `VPAY_E2E_FRAME_FIXTURE_PORT` are
# derived from this and exported to the e2e suite; the TypeScript defaults (also
# 4180/4181) are kept for backward compatibility when these env vars are not set.
demo_fixture_port := "4180"

# THE ONE TENANT THE DEMO DASHBOARD SHOWS, and the variable that decides it.
#
# Added 2026-09-11 (exp51). This stack registers TWO merchant clients, and
# `just gen-demo-keys`'s generated overlay is where you can read both:
#
#     demo-merchant  -> demo-merchant-tenant   what `just demo-walk` pays as
#     shop-merchant  -> shop-merchant-tenant   what `examples/shop` pays as
#
# A `/dash/v1` request reads exactly one tenant's rows — the one
# `dashboard.merchant_id` names, checked at boot and filtered on in
# every repository call (`vpay_api::dash`'s module doc). So the dashboard can
# show one of those two and not both, and the two cannot be merged into one
# tenant either: `ConfigError::DuplicateMerchantId` refuses a config where two
# `merchant_clients` share a `merchant_id`, deliberately, because two
# credentials on one tenant could read each other's objects.
#
# **It is the SHOP's tenant, and that is a choice about who is looking.** The
# shop is the clickable surface — the thing a person opens in a browser, buys
# a tote bag on, and then goes looking for on the dashboard. Until this
# variable existed the binding was `demo-merchant-tenant`, so a payment made
# by hand through the shop was invisible on the dashboard and looking it up by
# id answered the uniform cross-tenant `404`. Nothing was broken: the
# dashboard was showing its tenant, correctly, and its tenant was the one
# nobody had clicked anything in. Reported by the maintainer on 2026-09-11.
#
# `just demo-walk`'s payments therefore land in a tenant this dashboard does
# NOT show. That is stated where a reader signs in
# (`docs/runbooks/demo.md` §6), and this is the override that points it the
# other way:
#
#     just demo_dashboard_merchant=demo-merchant-tenant demo-up
#     just demo_dashboard_merchant=demo-merchant-tenant demo-staff
#
# Both halves move together because `demo_staff_merchant` below is this
# variable: the staff member must be created in the tenant the dashboard is
# bound to. `gen-demo-keys` regenerates an overlay whose binding no longer
# matches, and refuses a value that names neither registered tenant rather than
# letting the server exit 78 in a restart loop.
demo_dashboard_merchant := "shop-merchant-tenant"

# The demo dashboard's one staff member.
#
# There is no self-service sign-up and no HTTP endpoint that creates a staff
# member: `vpay-server staff add` inserts the row and, where the overlay serves
# `human_login` (the generated one does since VPA-5c), prints a one-time
# password; `just demo-staff` runs it against the running stack and writes that
# password to a git-ignored file. The member replaces it at the first sign-in
# (`must_change`) and enrols an authenticator then. A console key is the other
# way in, attached with `staff pair-key` or vaam's pairing (ADR-0036).
#
# `demo_staff_merchant` must be a `merchant_id` some `merchant_clients` entry
# registers — `staff add` refuses otherwise, before it opens the database —
# AND the one `dashboard.merchant_id` is bound to, or the member would read a
# tenant this dashboard does not serve. It is therefore `demo_dashboard_merchant`
# itself rather than a second literal: two literals is how the two went out of
# step in the first place.
demo_staff_email := "ada@example.test"
demo_staff_name := "Ada Demo"
demo_staff_merchant := demo_dashboard_merchant

# Where the member's one-time password lands. Under `.e2e/<project>/` so two
# concurrent demo stacks do not overwrite each other's, and git-ignored like
# everything else in there. It is a throwaway credential for a throwaway stack
# (the volumes go with `down -v`), and the Cypress spec is given this PATH, never
# the value.
demo_staff_password_file := ".e2e/" + demo_project + "/staff-password.txt"



# The signed transport's throwaway server keys for the compose stacks: the two
# Ed25519 response keys `vpay-server` seals every `/v1` answer with
# (`VPAY_ENVELOPE_SIGNING_KEY_FILE` / `..._NEXT_FILE`, mounted by
# compose.e2e.yml), and their public halves, which every client pins
# (`serverKeys` / `ServerKeys`). Written under `.e2e/envelope/`, git-ignored.
#
# Idempotent as a SET: all four files present, keep them; anything else,
# regenerate all four — a `current.pub` that is not the public half of
# `current.seed` is a client that refuses every answer as unverified. 0644
# because the scratch image runs as UID 65532 (`--world-readable`); these are
# generated per stack and thrown away, and a real deployment generates its own
# with the same `cargo xtask gen-envelope-key` and keeps the seeds in a Secret.
# Merchant signing keys are `gen-demo-keys`', beside the overlay that registers
# their public halves.
gen-envelope-keys:
    #!/usr/bin/env bash
    set -euo pipefail
    command -v cargo >/dev/null 2>&1 || { echo "gen-envelope-keys: needs 'cargo' on PATH" >&2; exit 1; }
    dir=.e2e/envelope
    if [ -e "$dir/current.seed" ] && [ -e "$dir/current.pub" ] && [ -e "$dir/next.seed" ] && [ -e "$dir/next.pub" ]; then
        echo "gen-envelope-keys: $dir already holds the server's current and next keys, keeping them"
        exit 0
    fi
    rm -rf "$dir"
    mkdir -p "$dir"
    cargo xtask gen-envelope-key --out "$dir" --name current --world-readable >/dev/null
    cargo xtask gen-envelope-key --out "$dir" --name next --world-readable >/dev/null
    echo "gen-envelope-keys: wrote $dir/current.{seed,pub} and $dir/next.{seed,pub} (throwaway Ed25519, mode 0644)"

# Everything `just demo` needs on disk before a container starts: the server's
# own OP signing key (the `gen-e2e-signing-key` dependency above) and the demo
# merchant's key pair plus the profile overlay that registers its PUBLIC half.
#
# Idempotent, and deliberately treats the key and the overlay as ONE artefact.
# The overlay carries the public JWK of that exact private key; a leftover key
# with no overlay (or the reverse) authenticates nothing, and the failure is an
# `invalid_client` with nothing in it pointing at a stale file. So: both
# present, keep both; anything else, regenerate both. That is safe because
# `.e2e/` is git-ignored throwaway state by construction — never point this
# recipe at a directory holding a key you cannot lose.
#
# `cargo xtask gen-signing-key` rather than the `openssl` call
# `gen-e2e-signing-key` uses: the JWK has to be extracted, and xtask already
# prints the RFC 7638 `kid` and the JWK JSON that `vpay-api` will compute for
# itself. Reproducing that in shell would be a second implementation of a
# thumbprint. The cost is that this recipe needs the Rust toolchain — fine, so
# does the demo binary it exists to feed.
#
# Generate the demo's throwaway keys and its profile overlay (idempotent).
gen-demo-keys: gen-e2e-signing-key gen-envelope-keys
    #!/usr/bin/env bash
    set -euo pipefail
    for tool in cargo jq; do
        command -v "$tool" >/dev/null 2>&1 || { echo "gen-demo-keys: needs '$tool' on PATH" >&2; exit 1; }
    done

    # `demo_dashboard_merchant` has to name a tenant this overlay actually
    # registers, and there are exactly two of them — the heredoc below writes
    # both and nothing else. Checked HERE, before a key is generated, because
    # the failure it pre-empts is silent at this end and loud in the wrong
    # place at the other: an unregistered tenant is
    # `ConfigError::DashboardUnknownMerchant` and exit 78 on every restart,
    # i.e. a `just demo-up` that spends its whole readiness budget on a crash
    # loop while this recipe reports success. `vpay-server staff add` refuses
    # it too, one recipe later, with a message about staff rather than about
    # this variable.
    case "{{demo_dashboard_merchant}}" in
        demo-merchant-tenant|shop-merchant-tenant) ;;
        *)
            echo "gen-demo-keys: FAIL — demo_dashboard_merchant is '{{demo_dashboard_merchant}}', which is neither" >&2
            echo "gen-demo-keys: tenant this overlay registers. It must be one of:" >&2
            echo "gen-demo-keys:   shop-merchant-tenant  what examples/shop pays as (the default)" >&2
            echo "gen-demo-keys:   demo-merchant-tenant  what \`just demo-walk\` pays as" >&2
            exit 1
            ;;
    esac

    # The Orange stub's mappings, COPIED into `.e2e/<demo_project>/` with the
    # payer-facing port substituted — BEFORE the overlay's early exit below,
    # because this is not about `.e2e/application-demo.yml` and a stack whose
    # keys are fine can still print a redirect URL nothing serves.
    #
    # Why a copy rather than an edit: `webpayment.json` templates
    # `payment_url` on a literal `http://localhost:8082`, because WireMock
    # renders a response from the current request alone and vpay's submit
    # arrives over the compose network as `wiremock-orange:8080` — the stub
    # cannot learn what the host published it on. That file is committed and
    # shared with `compose.yml`, CI's e2e stack and both Rust suites, so it is
    # not this recipe's to rewrite. `compose.demo.yml` mounts the copy over
    # `/home/wiremock` instead (compose merges `volumes:` by target path), and
    # the copy is keyed on `demo_project` so two concurrent demos have two
    # stubs on two ports. See the `demo_orange_port` variable.
    #
    # Regenerated unconditionally: it is derived, it is cheap (five JSON
    # files), and a staleness check on a directory is more code than the copy
    # it would be guarding.
    orange_src=backends/tests/conformance/wiremock/orange
    orange_gen=.e2e/{{demo_project}}/wiremock-orange
    if ! grep -q 'localhost:[0-9]\{1,\}/stub-hosted-page' "$orange_src/mappings/webpayment.json"; then
        echo "gen-demo-keys: FAIL — no /stub-hosted-page payment_url found in" >&2
        echo "gen-demo-keys:   $orange_src/mappings/webpayment.json" >&2
        echo "gen-demo-keys: the demo's redirect leg would have nothing to point a browser at," >&2
        echo "gen-demo-keys: and this recipe would have nothing to substitute a port into." >&2
        exit 1
    fi
    rm -rf "$orange_gen"
    mkdir -p "$orange_gen"
    cp -R "$orange_src/." "$orange_gen/"
    # Only `localhost:<port>/stub-hosted-page` is rewritten, and nothing else:
    # the rail's own host inside the mappings is `wiremock-orange:8080` and
    # must stay that, and `8080`/`8082` appear in prose in the `metadata`
    # blocks. Anchoring on the path segment is what keeps this from being a
    # blind port substitution over a JSON document.
    # `perl -pi -e`, not `sed -i`: BSD sed (every macOS) reads `-i`'s next
    # argument as a backup suffix, so the GNU-portable-looking
    # `sed -i 's|…|…|g' FILE` took the script as the suffix and the FILE as
    # the script, and failed with `sed: 1: ".e2e/…": invalid command code .`
    # — which meant `just demo-up` could not run on macOS at all (found
    # 2026-09-16, on the first attempt to bring the demo stack up on a Mac).
    # `sed -i ''` would fix it here and break Linux; `perl -pi -e` is the
    # same on both, and perl is present on macOS and on this repo's CI image.
    find "$orange_gen" -name '*.json' -print0 \
        | xargs -0 perl -pi -e 's|localhost:[0-9]+/stub-hosted-page|localhost:{{demo_orange_port}}/stub-hosted-page|g'
    # The post-condition, checked rather than assumed: no OTHER port survives
    # in a payer-facing URL. A `sed` that silently matched nothing would
    # otherwise leave the demo pointing at 8082 with this recipe reporting
    # success.
    if grep -rn 'localhost:[0-9]\{1,\}/stub-hosted-page' "$orange_gen" \
        | grep -v 'localhost:{{demo_orange_port}}/stub-hosted-page' >&2; then
        echo "gen-demo-keys: FAIL — the lines above still name a port other than" >&2
        echo "gen-demo-keys: {{demo_orange_port}} in a payer-facing URL under $orange_gen." >&2
        exit 1
    fi
    substituted=$(grep -rc 'localhost:{{demo_orange_port}}/stub-hosted-page' "$orange_gen" \
        | awk -F: '{n += $2} END {print n + 0}')
    if [ "$substituted" -eq 0 ]; then
        echo "gen-demo-keys: FAIL — wrote $orange_gen with no payer-facing URL in it." >&2
        exit 1
    fi
    # WireMock's container reads this tree; the demo's is throwaway and holds
    # nothing secret.
    chmod -R a+rX "$orange_gen"
    echo "gen-demo-keys: wrote $orange_gen — $substituted payer-facing URLs on localhost:{{demo_orange_port}}"

    key=.e2e/demo-merchant/oauth-signing-key.pem
    # The SHOP's own key pair (D12: `examples/shop` is its own merchant, not
    # `demo-merchant`). Treated as part of the same one artefact as the demo
    # merchant's key and the overlay — all three are written by one heredoc's
    # worth of state, and two of three present is a stack that authenticates
    # one merchant and answers `invalid_client` to the other.
    shop_key=.e2e/shop-merchant/oauth-signing-key.pem
    overlay=.e2e/application-demo.yml
    # VPA-5c. The two secrets `staff_auth` needs, as an `env_file` for compose
    # (`compose.e2e.yml`'s `vpay-server` and `vpay-worker`). Generated per
    # checkout, mode 0600, git-ignored with the rest of `.e2e/`, and treated as
    # part of the same one artefact as the overlay that names them: a password
    # hashed under one pepper never verifies under another, so regenerating one
    # without the other is a stack whose staff cannot sign in.
    staff_env=.e2e/staff-auth.env
    # The merchants' Ed25519 signing seeds (VP-3): what the SDKs sign `/v1`
    # with. The RSA pairs above are no longer registered anywhere: the overlay
    # runs `auth.methods: [keypair, hmac_webhooks]`, which refuses a `jwks`
    # (ADR-0037), and no client signs with them. They are still generated, as
    # one artefact with the overlay, only because `ci.yml` and the runbook still
    # name the files; deleting them is a follow-up that touches both. The
    # overlay carries the Ed25519 public halves in `cose_keys`.
    demo_seed=.e2e/demo-merchant/signing.seed
    shop_seed=.e2e/shop-merchant/signing.seed

    # The MERCHANT's endpoint list, which is a different thing from the
    # top-level `webhooks:` block and lives at a different indentation:
    #
    #     webhooks:                 <- top level, Step 8's allow_private_targets
    #       allow_private_targets: true
    #     merchant_clients:
    #       - client_id: demo-merchant
    #         webhooks:             <- THIS one, the endpoint list
    #           - id: demo
    #             url: http://wiremock-webhook:8080/webhooks
    #
    # A bare `grep -q '^\s*webhooks:'` matches both, so from the moment Step 8
    # added the top-level block the merchant check could no longer fail.
    # Reproduced by the Step 8 review: delete the indented block, keep the
    # top-level one, and `just gen-demo-keys` answered "already exist, keeping
    # them" — after which the demo's webhook step fails against a receiver
    # nothing points at, which is exactly the failure this check exists to
    # pre-empt. Anchored on the endpoint URL as well as on the indentation,
    # because the URL line cannot appear anywhere but inside that list.
    merchant_webhooks_present() {
        grep -qE '^[[:space:]]+webhooks:[[:space:]]*$' "$overlay" \
            && grep -qE '^[[:space:]]+url: http://wiremock-webhook' "$overlay"
    }

    # ADR-0037. The demo is the keypair showcase: without
    # `auth.methods: [keypair, hmac_webhooks]` the overlay permits the default
    # four, `/v1` runs `Optional` and `examples/merchant-demo`'s steps 2 and 3
    # (a bearer token, then no signature) are answered by the token path
    # instead of the layer's coarse 401, so a stale overlay fails the demo
    # naming neither the file nor the setting. The anchored form is the block
    # header and its one line, for the trap `checkout_base_present` documents.
    auth_methods_present() {
        grep -A1 '^auth:$' "$overlay" \
            | grep -qE '^  methods: \[keypair, hmac_webhooks, human_login\]$'
    }

    # VPA-5c. The dashboard's staff sign-in is the `human_login` method, and it
    # is served only where BOTH of its blocks are written (one without the
    # other is a boot refusal, `AuthMethodNotConfigured`). A stale overlay
    # lacking them is not fatal at boot, which is the worst way to be wrong: the
    # stack comes up, `/.well-known/vpay-auth` omits `human_login`, `/login`
    # says "paired key" and the Cypress spec fails on a sentence rather than on
    # a missing block. Keyed on the redirect URI's port and on the tenant, the
    # two things that go stale when `demo_dashboard_port` or
    # `demo_dashboard_merchant` moves, and read from inside the block rather
    # than by a bare grep, for the reason `checkout_base_present` states:
    # `merchant_id:` appears elsewhere in this file.
    block_of() {
        awk -v header="$1:" '$0 == header { in_b = 1; next } in_b && /^[^[:space:]]/ { in_b = 0 } in_b' "$overlay"
    }
    dashboard_client_present() {
        local block
        block=$(block_of dashboard_client)
        printf '%s\n' "$block" | grep -qE '^  client_id: vpay-dashboard$' \
            && printf '%s\n' "$block" | grep -qE '^  merchant_id: {{demo_dashboard_merchant}}$' \
            && printf '%s\n' "$block" | grep -qE '^    - http://localhost:{{demo_dashboard_port}}/dash/v1/callback$' \
            && printf '%s\n' "$block" | grep -qE '^  scope: dashboard:read$'
    }

    # The two secrets `staff_auth` names are `${VAR}` placeholders resolved from
    # the environment of every process that loads the config (server, worker
    # and the one-off `staff add`), supplied by compose.e2e.yml's `env_file:` of
    # `$staff_env`. Both halves have to be there: a placeholder with no value
    # is a boot refusal naming the variable, and a file with no placeholder is a
    # pepper nobody uses.
    staff_auth_present() {
        local block
        block=$(block_of staff_auth)
        printf '%s\n' "$block" | grep -qF '  password_pepper: ${VPAY_STAFF_PEPPER}' \
            && printf '%s\n' "$block" | grep -qF '  totp_encryption_key: ${VPAY_STAFF_TOTP_KEY}' \
            && [ -s "$staff_env" ] \
            && grep -qE '^VPAY_STAFF_PEPPER=.{32,}$' "$staff_env" \
            && grep -qE '^VPAY_STAFF_TOTP_KEY=[A-Za-z0-9_-]{43}$' "$staff_env"
    }

    # VP-3. A signed `/v1` call finds its merchant by the key that verified, so
    # a registration without `cose_keys` (or with the public half of a seed
    # that is no longer on disk) is a merchant nobody can call: every request
    # is the coarse unsigned 401, naming nothing. Keyed on the public halves
    # the seed files currently hold, so a regenerated seed regenerates the
    # overlay.
    cose_keys_present() {
        [ -e "$demo_seed" ] && [ -e "$shop_seed" ] || return 1
        grep -qF "cose_keys: [{ public_key: \"$(cat .e2e/demo-merchant/signing.pub)\", label: demo }]" "$overlay" \
            && grep -qF "cose_keys: [{ public_key: \"$(cat .e2e/shop-merchant/signing.pub)\", label: shop }]" "$overlay"
    }

    # Step 9. `checkout.public_base_url` is a TOP-LEVEL block whose one key is
    # spelled exactly like `deployment.public_base_url`, so a bare
    # `grep -q '^\s*public_base_url: …'` cannot tell the two apart — the same
    # trap `merchant_webhooks_present` above documents for `webhooks:`. This
    # one is anchored on the block header and the two lines after it.
    checkout_base_present() {
        grep -A2 '^checkout:$' "$overlay" \
            | grep -qE '^  public_base_url: http://localhost:{{demo_checkout_port}}$'
    }

    # The origin that becomes `Content-Security-Policy: frame-ancestors` on
    # vpay's embedded page for the shop. It has to name the port the shop was
    # actually published on, and it is checked separately from
    # `client_id: shop-merchant` because the two go stale for different
    # reasons: the entry is missing on an overlay generated before Step 9, and
    # the port is wrong the moment somebody passes `demo_shop_port=`.
    # `merchant_clients` is a list, so this entry's key is the FIRST line of a
    # YAML sequence item: `  - client_id: shop-merchant`, not
    # `    client_id: …`. A `^\s*client_id:` pattern misses it entirely — it
    # did, on the first run of this recipe, which reported "regenerating"
    # forever on an overlay that was perfectly fresh.
    shop_client_present() {
        grep -qE '^[[:space:]]*-[[:space:]]+client_id: shop-merchant$' "$overlay"
    }

    shop_origin_present() {
        grep -qF 'checkout_origins: ["http://localhost:{{demo_shop_port}}"]' "$overlay"
    }

    # Step 9, and NARROWED 2026-09-04 (r2 review, finding 6). This used to be
    # a bare `grep -q '^\s*- code: mtn_momo$'` — a PRESENCE proxy, not a
    # currency check. Every overlay that has a `providers:` block at all
    # carries that line, INCLUDING one whose `mtn_momo` entry has been edited
    # back to `currency: EUR`, which is the one state the check exists to
    # catch. Measured before the change: flip the generated overlay's line to
    # EUR and `just gen-demo-keys` answered "already exist, keeping them",
    # after which every confirm of the shop's XAF orders on MTN is refused
    # with `rail 'mtn_momo' settles in EUR; this PaymentIntent is XAF` — true,
    # and naming no file anyone could fix. Keyed on the currency INSIDE the
    # `mtn_momo` sequence item now, the way `merchant_webhooks_present` and
    # `checkout_base_present` above are keyed on shape rather than on a name.
    #
    # The awk range runs from the `- code: mtn_momo` line to the next sequence
    # item or the next top-level key, whichever comes first, so a
    # `currency: XAF` belonging to `orange_money` (which has one) cannot
    # satisfy it.
    mtn_settles_xaf() {
        awk '
            /^[[:space:]]*-[[:space:]]+code:[[:space:]]*mtn_momo[[:space:]]*$/ { in_mtn = 1; next }
            in_mtn && /^[^[:space:]]/ { in_mtn = 0 }
            in_mtn && /^[[:space:]]*-[[:space:]]+code:/ { in_mtn = 0 }
            in_mtn && /^[[:space:]]*currency:[[:space:]]*XAF[[:space:]]*$/ { found = 1 }
            END { exit found ? 0 : 1 }
        ' "$overlay"
    }

    # Added 2026-09-07 (exp23 → PR #69). The base config binds its dashboard
    # client to `acme-cameroon`, a merchant this overlay replaces wholesale,
    # so an overlay without its own `dashboard.merchant_id` line makes
    # the merged document name a tenant no `merchant_clients` entry registers
    # and the server exits 78 on every restart with
    # `DashboardUnknownMerchant`. Measured on the maintainer's own demo stack
    # the morning after the binding landed: this recipe answered "already
    # exist, keeping them" and `just demo-up` left server and worker in a
    # restart loop. Keyed on the top-level block header and the one line it
    # carries, so a `merchant_id:` under `merchant_clients` cannot satisfy it.
    #
    # Keyed on the CURRENT `demo_dashboard_merchant` since 2026-09-11 (exp51),
    # so this is also what regenerates a stale overlay after
    # `just demo_dashboard_merchant=… demo`. Without
    # that the override would keep an overlay bound to the other tenant while
    # `just demo-staff` created the staff member in the one asked for, and
    # every sign-in would die at /authorize rather than at anything naming a
    # tenant.
    #
    # Anchored at both ends and not a `grep -F`, for the reason
    # the demo's other freshness checks: a merchant id is a bare token and one
    # legal value can be a prefix of another.
    dashboard_binding_present() {
        grep -A1 '^dashboard:$' "$overlay" \
            | grep -qE '^  merchant_id: {{demo_dashboard_merchant}}$'
    }

    # Privacy scope for account holder lookup (RFC-0002 D5 provisional).
    demo_scopes_present() {
        grep -q 'account_holders:read' "$overlay"
    }

    # RFC-0009 Phase A1: two merchants require deployment.legal_entity and
    # matching merchant_clients[].legal_entity.
    legal_entity_present() {
        local block
        block=$(block_of deployment)
        printf '%s\n' "$block" | grep -qE '^  legal_entity:$' \
            && printf '%s\n' "$block" | grep -qE '^    id: vpay-demo-company$' \
            && [ "$(grep -cE '^[[:space:]]+legal_entity: vpay-demo-company$' "$overlay")" -eq 2 ]
    }

    if [ -e "$key" ] && [ -e "$shop_key" ] && [ -e "$overlay" ] && [ -e "$demo_seed" ] && [ -e "$shop_seed" ] && [ -e "$staff_env" ]; then
        # ...unless the overlay predates a required field. `merchant_id`
        # became required on `merchant_clients` in Step 2, and an overlay
        # generated before that makes the server exit 78 on every restart
        # with `missing field \`merchant_id\`` — while this recipe cheerfully
        # says it kept a file that no longer loads. Measured: `just demo`
        # spent its whole 120 s readiness budget on a crash loop. The check is
        # on the *shape* rather than a version stamp because the overlay is
        # generated, git-ignored, and cheap to rebuild.
        #
        # The same check now covers `deployment.public_base_url`, for the
        # same class of failure: `just demo_port=18080 demo` against an
        # overlay generated for 8080 mints tokens whose `iss` is
        # `http://localhost:8080/v1/oauth` while the SDK, reading its own
        # base URL, signs assertions for `http://localhost:18080/v1/oauth`.
        # The OP answers `invalid_client` and neither message mentions a
        # port. The overlay is generated and git-ignored, so it is rebuilt
        # rather than patched.
        if grep -q '^\s*merchant_id:' "$overlay" \
            && merchant_webhooks_present \
            && grep -q '^\s*publishable_keys:' "$overlay" \
            && grep -q '^\s*allow_private_targets:' "$overlay" \
            && grep -q "^\s*public_base_url: http://localhost:{{demo_port}}$" "$overlay" \
            && shop_client_present \
            && shop_origin_present \
            && checkout_base_present \
            && mtn_settles_xaf \
            && dashboard_binding_present \
            && auth_methods_present \
            && dashboard_client_present \
            && staff_auth_present \
            && cose_keys_present \
            && demo_scopes_present \
            && legal_entity_present; then
            echo "gen-demo-keys: $key, $shop_key, $demo_seed, $shop_seed, $staff_env and $overlay already exist, keeping them"
            exit 0
        fi
        if ! grep -q '^\s*merchant_id:' "$overlay"; then
            echo "gen-demo-keys: $overlay predates the required \`merchant_id\` field — regenerating the pair"
        elif ! merchant_webhooks_present; then
            # Added 2026-09-03 (Step 5). Not fatal the way a missing
            # `merchant_id` is — the overlay still loads — but the demo's
            # webhook step would then poll a receiver no endpoint points at
            # and fail for a reason that has nothing to do with the worker.
            # Same class of stale-generated-file failure, so the same shape
            # check. Narrowed 2026-09-04: see `merchant_webhooks_present`.
            echo "gen-demo-keys: $overlay is missing the merchant's \`webhooks\` endpoint list — regenerating the pair"
        elif ! grep -q '^\s*allow_private_targets:' "$overlay"; then
            # Added 2026-09-03 (Step 8). The worst of the three to inherit
            # silently: an overlay without it gets the shipping default —
            # private targets refused — and `wiremock-webhook` is a compose
            # service, so every delivery would be recorded `ssrf_blocked` and
            # the demo's webhook step would fail naming a receiver that is
            # working perfectly.
            echo "gen-demo-keys: $overlay predates the \`webhooks.allow_private_targets\` flag — regenerating the pair"
        elif ! grep -q '^\s*publishable_keys:' "$overlay"; then
            # Added 2026-09-03 (Step 5c). Same class again: the overlay still
            # loads without it, but `examples/checkout-browser` and the
            # Cypress spec would then present a key `merchant_id_for_publishable_key`
            # resolves to nothing, and every browser call would be the
            # surface's uniform 404 — a refusal that deliberately names
            # neither the key nor the reason.
            echo "gen-demo-keys: $overlay predates the \`publishable_keys\` block — regenerating the pair"
        elif ! grep -q "^\s*public_base_url: http://localhost:{{demo_port}}$" "$overlay"; then
            echo "gen-demo-keys: $overlay was generated for a different demo_port than {{demo_port}} — regenerating the pair"
        elif ! shop_client_present; then
            # Added 2026-09-04 (Step 9, D12). An overlay generated before this
            # step registers `demo-merchant` and nobody else, so the shop's
            # very first token request answers `invalid_client` — with nothing
            # in it pointing at a stale file, which is the whole class of
            # failure the `merchant_id` and `publishable_keys` checks above
            # exist for.
            echo "gen-demo-keys: $overlay has no \`shop-merchant\` registration — regenerating the pair"
        elif ! shop_origin_present; then
            # Added 2026-09-04 (Step 9, D4/D12). Not fatal at boot: the
            # overlay loads and hosted checkout is unaffected. What breaks is
            # the EMBEDDED page — vpay serves
            # `Content-Security-Policy: frame-ancestors <the old origin>` and
            # the browser refuses to render the iframe, silently, with a
            # console message on the payer's machine and nothing at all in any
            # server log.
            echo "gen-demo-keys: $overlay does not allow http://localhost:{{demo_shop_port}} to frame the checkout page — regenerating the pair"
        elif ! dashboard_binding_present; then
            # Since exp51 this also fires when `demo_dashboard_merchant`
            # MOVED rather than only when the line is absent altogether.
            echo "gen-demo-keys: $overlay does not bind the dashboard to {{demo_dashboard_merchant}} — regenerating the pair"
        elif ! auth_methods_present; then
            echo "gen-demo-keys: $overlay does not run auth.methods [keypair, hmac_webhooks, human_login] (ADR-0037) — regenerating the pair"
        elif ! dashboard_client_present; then
            # VPA-5c. Also fires when `demo_dashboard_port` or
            # `demo_dashboard_merchant` MOVED: the redirect URI and the tenant
            # are in this block and both have to equal what the dashboard
            # container is told (compose.e2e.yml).
            echo "gen-demo-keys: $overlay has no dashboard_client for {{demo_dashboard_merchant}} on port {{demo_dashboard_port}} — regenerating the pair"
        elif ! staff_auth_present; then
            echo "gen-demo-keys: $overlay or $staff_env does not carry the staff_auth secrets — regenerating the pair"
        elif ! cose_keys_present; then
            echo "gen-demo-keys: $overlay does not register the merchants' current Ed25519 signing keys (cose_keys) — regenerating the pair"
        elif ! demo_scopes_present; then
            echo "gen-demo-keys: $overlay is missing account_holders:read scope for demo-merchant — regenerating the pair"
        elif ! checkout_base_present; then
            # Added 2026-09-04 (Step 9, D3/D6). `checkout.public_base_url` is
            # the origin every payer link vpay mints is built on. Stale, and
            # `POST /v1/checkout/sessions` answers a `url` on a port this
            # stack does not publish — the payer's browser gets a connection
            # refused and no log anywhere names a port.
            echo "gen-demo-keys: $overlay was generated for a different demo_checkout_port than {{demo_checkout_port}} — regenerating the pair"
        elif ! legal_entity_present; then
            echo "gen-demo-keys: $overlay predates RFC-0009 Phase A1 \`legal_entity\` — regenerating the pair"
        else
            # Added 2026-09-04 (Step 9, lane 7 addendum A); keyed on the
            # currency rather than on the block's presence 2026-09-04 (r2
            # review, finding 6 — see `mtn_settles_xaf`). Two overlays land
            # here: one generated before that step, which carries no
            # `providers:` block at all so the base file's stands and
            # `mtn_momo` settles EUR, and one whose `mtn_momo` entry has been
            # edited to EUR by hand. Either way `vpay_api`'s
            # `currencies_agree` refuses every confirm of the shop's XAF
            # orders on MTN with `rail 'mtn_momo' settles in EUR; this
            # PaymentIntent is XAF`. Which is true, and names no file anyone
            # could fix.
            echo "gen-demo-keys: $overlay does not settle \`mtn_momo\` in XAF — regenerating the pair"
        fi
    elif [ -e "$key" ] || [ -e "$shop_key" ] || [ -e "$overlay" ] || [ -e "$demo_seed" ] || [ -e "$shop_seed" ] || [ -e "$staff_env" ]; then
        echo "gen-demo-keys: $key, $shop_key, $demo_seed, $shop_seed, $staff_env and $overlay are out of sync — regenerating all of them"
    fi
    rm -f "$key" "$shop_key" "$overlay" "$demo_seed" "$shop_seed" "$staff_env" .e2e/demo-merchant/signing.pub .e2e/shop-merchant/signing.pub
    # A password `demo-staff` kept is the one-time password of a member hashed
    # under the pepper this run is about to replace, so it can never verify
    # again, and a file that outlives its pepper is how a spec signs in with a
    # dead credential. The members themselves are in the database of whatever
    # stack is up, still holding the OLD pepper's hashes: this recipe cannot
    # reach them, so it says so.
    for stale_password in .e2e/*/staff-password.txt; do
        if [ -e "$stale_password" ]; then
            rm -f "$stale_password"
            echo "gen-demo-keys: removed $stale_password — it belonged to the staff_auth pepper this run replaces" >&2
            echo "gen-demo-keys: a stack that is already up still holds members hashed under the old pepper; \`just demo-down\` before bringing it up again" >&2
        fi
    done

    generated=$(cargo xtask gen-signing-key --out .e2e/demo-merchant)
    jwk=$(printf '%s\n' "$generated" | grep -m1 '^{"kty"' || true)
    if [ -z "$jwk" ]; then
        echo "gen-demo-keys: FAIL — could not find the public JWK in xtask's output:" >&2
        printf '%s\n' "$generated" >&2
        exit 1
    fi
    n=$(printf '%s' "$jwk" | jq -er .n)
    e=$(printf '%s' "$jwk" | jq -er .e)
    kid=$(printf '%s' "$jwk" | jq -er .kid)

    # The shop's pair (D12). A second `merchant_clients` entry, not a second
    # overlay: `merchant_clients` is a LIST, and a list in a profile overlay
    # replaces the base list wholesale, so both entries have to be in the one
    # generated document.
    shop_generated=$(cargo xtask gen-signing-key --out .e2e/shop-merchant)
    shop_jwk=$(printf '%s\n' "$shop_generated" | grep -m1 '^{"kty"' || true)
    if [ -z "$shop_jwk" ]; then
        echo "gen-demo-keys: FAIL — could not find the shop's public JWK in xtask's output:" >&2
        printf '%s\n' "$shop_generated" >&2
        exit 1
    fi
    shop_n=$(printf '%s' "$shop_jwk" | jq -er .n)
    shop_e=$(printf '%s' "$shop_jwk" | jq -er .e)
    shop_kid=$(printf '%s' "$shop_jwk" | jq -er .kid)

    # The merchants' signing seeds. The demo merchant's stays on the host (0600,
    # the demo binary runs outside the stack as a merchant's own process would);
    # the shop's is mounted into the shop container, which runs as uid 1000, so
    # it is world-readable like its RSA sibling below.
    cargo xtask gen-envelope-key --out .e2e/demo-merchant --name signing >/dev/null
    cargo xtask gen-envelope-key --out .e2e/shop-merchant --name signing --world-readable >/dev/null
    cose_demo=$(cat .e2e/demo-merchant/signing.pub)
    cose_shop=$(cat .e2e/shop-merchant/signing.pub)

    # VPA-5c: `staff_auth`'s two secrets, fresh for this checkout and never
    # committed. The pepper is argon2id's secret input (any string; 32 random
    # bytes as hex here); the TOTP key encrypts each member's authenticator
    # seed at rest and must be exactly 32 bytes, unpadded base64url (43
    # characters), which is the shape `vpay_api::staff_auth` decodes. `openssl`
    # is already this recipe's dependency (`gen-e2e-signing-key`), and the pipe
    # is checked: an empty value would be a placeholder that resolves to nothing
    # and a boot refusal naming it.
    staff_pepper=$(openssl rand -hex 32)
    staff_totp_key=$(openssl rand -base64 32 | tr '+/' '-_' | tr -d '=\n')
    if [ "${#staff_pepper}" -ne 64 ] || [ "${#staff_totp_key}" -ne 43 ]; then
        echo "gen-demo-keys: FAIL — could not generate the staff_auth secrets (pepper ${#staff_pepper} chars, TOTP key ${#staff_totp_key} chars; expected 64 and 43)" >&2
        exit 1
    fi
    # A subshell, so the 0077 mask is the write's alone and nothing after it
    # has to remember to put the shell's own back.
    (umask 077; printf 'VPAY_STAFF_PEPPER=%s\nVPAY_STAFF_TOTP_KEY=%s\n' "$staff_pepper" "$staff_totp_key" > "$staff_env")
    chmod 0600 "$staff_env"
    unset staff_pepper staff_totp_key

    # 0644, NOT the 0600 `demo-merchant`'s key gets, and the difference is the
    # whole point: unlike the demo binary — which runs on the HOST, as a
    # merchant's own process would — the shop runs INSIDE compose, so its
    # private key is bind-mounted into a container that runs as uid 1000.
    # Throwaway, git-ignored, regenerated per checkout; never point this
    # recipe at a directory holding a key you cannot lose.
    chmod 0644 "$shop_key"

    # `merchant_clients` is a LIST, and a list in a profile overlay replaces
    # the base list outright (figment merges maps, not sequences). So this one
    # entry is the whole registry under the `demo` profile — `acme-cameroon`
    # from config/application.yml is deliberately gone; its modulus is a
    # placeholder nobody holds a key for.
    cat > "$overlay" <<YAML
    # GENERATED by \`just gen-demo-keys\` — do not edit, do not commit.
    #
    # The \`demo\` profile overlay (VPAY_PROFILE=demo, mounted at
    # /config/application-demo.yml by compose.demo.yml). It registers the
    # merchants \`examples/merchant-demo\` and the shop authenticate as, by the
    # Ed25519 PUBLIC keys in \`cose_keys\`; the private seeds stay in
    # $demo_seed (mode 0600, host-only) and $shop_seed (the shop's, mounted
    # into its container).
    #
    # Regenerate with: rm -rf .e2e/demo-merchant .e2e/application-demo.yml && just gen-demo-keys

    deployment:
      name: vpay-demo
      # The port \`just demo\` publishes on ({{demo_port}}), which the OP turns
      # into its \`issuer\` and the SDK independently derives from
      # VPAY_BASE_URL. See the \`demo_port\` variable in the justfile for what
      # goes wrong when the two disagree.
      public_base_url: http://localhost:{{demo_port}}
      legal_entity:
        id: vpay-demo-company
        name: vPay Demo Company

    # The demo is the KEYPAIR showcase (ADR-0037): every \`/v1\` call is a signed
    # message, a bearer token is not a credential, and \`/v1/oauth/token\` is not
    # mounted. That is what \`examples/merchant-demo\`'s steps 2 and 3 show (a
    # bearer and an unsigned request are both the layer's coarse 401), which
    # only holds under this block: the default, with the key absent, permits
    # \`machine_tokens\` too and answers those two requests from the token path
    # instead. \`hmac_webhooks\` stays because the merchants below have
    # webhook endpoints with a shared secret.
    #
    # \`human_login\` is the third method since VPA-5c, and it is NOT a way into
    # \`/v1\`: it is the staff password and authenticator sign-in on \`/dash/v1\`
    # that the dashboard application drives, and \`dashboard-human-login.cy.ts\`
    # proves. It does not mount \`/v1/oauth/token\` and a bearer is still not a
    # merchant credential. The two blocks it needs, \`dashboard_client\` and
    # \`staff_auth\`, are below, and boot refuses one without the other.
    #
    # A block for a method that is off is a boot refusal
    # (ConfigError::AuthMethodDisabled), so the merchants below carry no
    # \`jwks\`, \`grant_types\` or \`allowed_audiences\`.
    auth:
      methods: [keypair, hmac_webhooks, human_login]

    # BOTH RAILS SETTLE XAF IN THIS STACK, AND ONLY IN THIS STACK.
    #
    # \`config/application.yml\` puts \`mtn_momo\` on EUR because **MTN's real
    # sandbox rejects XAF** (docs/flows/money.md) — that is the sandbox truth
    # and it is unchanged; the base file still says EUR and so does
    # \`application-sandbox.yml\`. What this stack talks to is not the sandbox:
    # it is a WireMock host that accepts whatever currency the body carries,
    # because none of its mappings matches on one.
    #
    # Why change it at all: the demo shop (\`examples/shop\`) prices its
    # catalogue in XAF, which is Cameroon's currency and docs/flows/money.md's
    # worked example, and offers a payer both rails.
    # \`vpay_api::v1::payment_intents::currencies_agree\` refuses a confirm
    # whose rail settles in a different currency from the intent — so with
    # \`mtn_momo\` on EUR the shop's MTN button is a 400 the payer cannot get
    # past. Configuration, never a code branch (ADR-0003).
    #
    # \`providers\` is a LIST, so this block replaces the base file's outright
    # and both rails have to be written out even though only one line differs
    # from it. The \`\$\` escapes keep the credential placeholders literal in
    # the generated file: they are resolved from compose.e2e.yml's
    # environment at boot, and a literal here would be a secret in a file.
    #
    # **Do not read this block as "MTN takes XAF".** It does not. See
    # docs/flows/money.md and this stack's own README of a mapping,
    # backends/tests/conformance/wiremock/mtn/mappings/requesttopay-status.json.
    providers:
      - code: mtn_momo
        host:
          url: http://wiremock-mtn:8080
          label: mtn-sandbox-wiremock
        # XAF here, EUR in config/application.yml. Read the block comment
        # above before copying this line anywhere.
        currency: XAF
        settings:
          subscription_key_header: Ocp-Apim-Subscription-Key
          target_environment: sandbox
          api_user: \${MTN_API_USER}
          # The Disbursements API user, added 2026-09-16. NOTE FOR ANY
          # FUTURE EDIT OF THIS HEREDOC: it is UNQUOTED, so a backtick here
          # is command substitution and the word between a pair of them
          # vanishes from the generated file. These comments therefore carry
          # no backticks; that is not a style choice.
          #
          # providers is a LIST, so this block REPLACES
          # config/application.yml's outright -- which means a key the base
          # file carries and this one omits is simply absent from the demo
          # stack, with no merge to fall back on. These three were omitted
          # until the refund routes were mounted, and the consequence was
          # exact: mtn_momo::refund answered ProviderError::Config --
          # "credentials.disbursement_subscription_key is required" -- so a
          # refund on this stack was a 500 before it ever reached the rail
          # stub. Found by the SDKs' live refund suites, which is what
          # driving a real server over HTTP is for.
          disbursement_api_user: \${MTN_DISBURSEMENT_API_USER}
        credentials:
          subscription_key: \${MTN_SUBSCRIPTION_KEY}
          api_key: \${MTN_API_KEY}
          # See the note above. compose.e2e.yml sets the subscription key to
          # the exact value wiremock/mtn/mappings/transfer.json matches on,
          # so a transfer from this stack reaches the 202 rather than a 404.
          # It is a STUB: MTN's Disbursements product has never been called
          # from this repository, in sandbox or anywhere else.
          disbursement_subscription_key: \${MTN_DISBURSEMENT_SUBSCRIPTION_KEY}
          disbursement_api_key: \${MTN_DISBURSEMENT_API_KEY}
      - code: orange_money
        host:
          # The \`/orange-money-webpay/{env}\` path prefix is part of the base
          # URL by design (docs/flows/adapter-orange-money.md); the stub's
          # mappings match only under it.
          url: http://wiremock-orange:8080/orange-money-webpay/dev
          label: orange-sandbox-wiremock
        currency: XAF
        settings:
          env: dev
          lang: en
        credentials:
          merchant_key: \${ORANGE_MERCHANT_KEY}
          client_id: \${ORANGE_CLIENT_ID}
          client_secret: \${ORANGE_CLIENT_SECRET}

    # Where vpay's own checkout page is served from (Step 9, D3/D6) — the
    # origin every payer link vpay mints is built on:
    #
    #   hosted    {base}/c/{cs_id}?key={pk}#{client_secret}
    #   embedded  {base}/e/{cs_id}?key={pk}#{client_secret}
    #   return    {base}/c/{cs_id}/return?t={return_token}&key={pk}
    #
    # The port \`just demo\` published \`vpay-checkout\` on
    # ({{demo_checkout_port}}). A value that disagrees with the publication is
    # a \`session.url\` a browser cannot open, and nothing in any log names a
    # port — which is why this recipe's shape check covers it.
    #
    # \`http://\` is legal only because this overlay does not set
    # \`livemode\`, so the base file's \`false\` stands
    # (ConfigError::InsecureCheckoutBaseUrl otherwise).
    checkout:
      public_base_url: http://localhost:{{demo_checkout_port}}

    # The demo's receiver is \`wiremock-webhook\`, a service on the compose
    # network, so every delivery resolves to a private address — and
    # \`vpay_worker::ssrf\` refuses those by default. This one value changes the
    # verdict and nothing else: the guard still resolves the host once and
    # still pins the connection to what it resolved (ADR-0003 — a profile
    # selects a file, never a code path).
    #
    # This overlay does not set \`livemode\`, so the base file's \`false\` stands.
    # It has to: \`livemode: true\` with this flag is a refusal to boot
    # (ConfigError::PrivateWebhookTargetsInLivemode).
    webhooks:
      allow_private_targets: true

    # The base file binds its dashboard to \`acme-cameroon\`, a merchant this
    # overlay replaces wholesale below, so the overlay names the demo tenant
    # itself or boot refuses with ConfigError::DashboardUnknownMerchant (it did,
    # in PR #69's e2e job, when the merchant_id line was missing). There is
    # nothing else to say about \`dashboard:\` itself since VP-6a (ADR-0036): a
    # person reads \`/dash/v1\` with a paired console key. The staff sign-in is
    # the two blocks that follow (VPA-5c).
    dashboard:
      merchant_id: {{demo_dashboard_merchant}}

    # The dashboard application's OAuth client (\`human_login\`, ADR-0037): a
    # PUBLIC client, so there is no secret to write and boot refuses one.
    # \`merchant_id\` must equal \`dashboard.merchant_id\` above
    # (ConfigError::DashboardTenantMismatch) because \`/dash/v1\` reads exactly
    # one tenant.
    #
    # THE REDIRECT URI IS AN IDENTIFIER, NOT A PAGE. No browser visits it: the
    # dashboard's own server follows the authorize redirect, so nothing is
    # served at that path. It has to be one of these byte for byte (no prefix,
    # no wildcard) and it is the same string compose.e2e.yml gives the
    # dashboard container as VPAY_DASHBOARD_REDIRECT_URI. The port is the one
    # \`just demo\` publishes the dashboard on ({{demo_dashboard_port}}), for the
    # reason exp35 recorded: it is written here, in that file and in the
    # publication, so it is a variable and the freshness check above keys on it.
    # \`http://\` is legal only because this overlay does not set livemode.
    dashboard_client:
      client_id: vpay-dashboard
      merchant_id: {{demo_dashboard_merchant}}
      redirect_uris:
        - http://localhost:{{demo_dashboard_port}}/dash/v1/callback
      scope: dashboard:read

    # The staff password sign-in's two secrets, as \`\${VAR}\` placeholders:
    # argon2id's pepper and the key that encrypts each authenticator seed. The
    # values are generated per checkout into .e2e/staff-auth.env by this recipe
    # and reach every process that loads this file (server, worker, \`staff add\`)
    # through compose.e2e.yml's env_file. A literal here would be a secret in a
    # file, and under livemode a boot refusal (ConfigError::LiteralSecret).
    #
    # The sign-in rate limit is raised from the shipping ten attempts per five
    # minutes: one Cypress run signs in from a single address several times, and
    # a second attempt at the same stack (a re-run of the spec, or a retried
    # case, should the spec's retries ever be lifted from 0) would spend the
    # budget and then fail with a refusal that looks exactly like a wrong
    # password. THIS OVERLAY IS SHARED: \`just demo\` loads it too, so a person
    # typing passwords into the demo dashboard also gets a hundred attempts per
    # five minutes per email and per address, not ten. That is acceptable for a
    # throwaway stack with one member and is a ratified choice, not an
    # oversight. It is a profile value, never a code path (ADR-0003); the
    # shipping default is untouched in config/application.yml.
    staff_auth:
      password_pepper: \${VPAY_STAFF_PEPPER}
      totp_encryption_key: \${VPAY_STAFF_TOTP_KEY}
      rate_limits:
        sign_in: { attempts: 100, window_seconds: 300 }

    merchant_clients:
      - client_id: demo-merchant
        # The tenant, separate from the credential: every payment intent the
        # demo creates carries this as its merchant_id and every query it
        # makes is filtered by it (vpay_config::MerchantClient::merchant_id).
        merchant_id: demo-merchant-tenant
        legal_entity: vpay-demo-company
        # VP-3: the key \`/v1\` calls are signed with. The server finds this
        # merchant by the key that verified, so this line, not \`client_id\`, is
        # what makes a signed request \`demo-merchant\`'s. It is the merchant's
        # only credential: under \`auth.methods: [keypair, hmac_webhooks]\` a
        # \`jwks\`, \`grant_types\` or \`allowed_audiences\` is refused at boot.
        cose_keys: [{ public_key: "$cose_demo", label: demo }]
        # What the demo is authorised to do: \`payments:write\` is what /v1
        # requires on the demo's POST /v1/payment_intents, and the signed path
        # checks it against this list on every request. \`account_holders:read\`
        # is required for lookups and nominated payee refunds (RFC-0002 D5 provisional).
        scopes: ["payments:write", "account_holders:read"]
        # What a payer's browser presents on /v1/browser alongside the payment
        # intent's own client_secret (Step 5c, @vaam-apps/vpay-stripe-js). Not secret:
        # it is rendered into the checkout page, it names this tenant, and it
        # authorises nothing on its own.
        #
        # A FIXED value, not generated like the key pair above, and
        # deliberately so: examples/checkout-browser and the Cypress spec
        # both hardcode it, and a per-run value would mean a demo page that
        # has to be regenerated with the overlay. It is a sandbox label for a
        # throwaway stack; there is nothing here to keep secret.
        #
        # \`pk_test_\` because this overlay does not set livemode, so the base
        # config's \`false\` stands — Config::validate_all refuses a \`pk_live_\`
        # key under it (ConfigError::PublishableKeyLivemodeMismatch).
        #
        # Those three backticks are ESCAPED, like every other backtick in this
        # heredoc. The delimiter is unquoted (\`<<YAML\`, so that "\$kid" and
        # "\$n" expand), which means an unescaped backtick pair is COMMAND
        # SUBSTITUTION: until 2026-09-03 these three lines ran \`pk_test_\`,
        # \`false\` and \`pk_live_\` as commands, printed two "command not found"
        # lines into the middle of \`just demo\`, and wrote the comment into the
        # overlay with the backticked words deleted. Harmless as it stood and
        # not harmless as a pattern — a word between backticks here is a
        # command this recipe runs.
        publishable_keys: ["pk_test_demomerchantsandbox01"]
        # Where this merchant's events are POSTed once the worker's job loop
        # delivers them (docs/flows/webhooks.md). \`wiremock-webhook\` is the
        # compose service compose.e2e.yml adds, on its port as seen INSIDE
        # the compose network — the demo binary reads the same container's
        # request journal from the host on \${VPAY_DEMO_RECEIVER_PORT}.
        #
        # The secret is the placeholder both binaries already resolve from
        # compose.e2e.yml's MERCHANT_WEBHOOK_SECRET. The \`\$\` escape is what
        # keeps THIS heredoc from expanding it: the value has to stay a
        # placeholder in the file, or the config would carry a literal and a
        # livemode overlay copied from it would be refused at boot for a
        # reason nobody would connect to this recipe.
        webhooks:
          - id: demo
            url: http://wiremock-webhook:8080/webhooks
            secrets: ["\${MERCHANT_WEBHOOK_SECRET}"]

      # The SHOP is its own merchant (D12), with its own key pair, its own
      # publishable key and its own webhook endpoint. \`demo-merchant\` above
      # and its WireMock receiver are untouched: \`examples/merchant-demo\`'s
      # walkthrough is a different thing from the shop's, and neither should
      # be able to break the other by sharing a credential.
      - client_id: shop-merchant
        merchant_id: shop-merchant-tenant
        legal_entity: vpay-demo-company
        cose_keys: [{ public_key: "$cose_shop", label: shop }]
        # \`payments:write\` covers both POST /v1/payment_intents and
        # POST /v1/checkout/sessions, which is the pair the shop makes per
        # order.
        scopes: ["payments:write"]
        # Fixed, like demo-merchant's, and for the same reason: the shop's
        # compose environment names it literally (VPAY_PUBLISHABLE_KEY).
        publishable_keys: ["pk_test_shopmerchantsandbox1"]
        # D4 / D12. The shop's own origin, as a BROWSER sees it — this is what
        # becomes \`Content-Security-Policy: frame-ancestors\` on vpay's
        # embedded page. It must name the port \`just demo\` published the shop
        # on ({{demo_shop_port}}); wrong, and the iframe is refused by the
        # browser with nothing in any server log about it.
        #
        # \`http://\` is permitted only because this overlay does not set
        # \`livemode\`, so the base file's \`false\` stands.
        checkout_origins: ["http://localhost:{{demo_shop_port}}"]
        # The shop's own handler, on the compose network. \`vpay-shop\` is a
        # compose service, so this resolves to a private address and rides on
        # the same \`webhooks.allow_private_targets\` flag above that
        # \`wiremock-webhook\` does.
        #
        # The secret must be the SAME BYTES as the shop's own
        # \`VPAY_WEBHOOK_SECRET\` (compose.e2e.yml), or every delivery it
        # verifies is a 400 and no order ever reaches \`paid\`. Left as a
        # placeholder in the file for the reason MERCHANT_WEBHOOK_SECRET is:
        # a literal here would be refused outright by a livemode overlay
        # copied from this one (ConfigError::LiteralSecret).
        webhooks:
          - id: shop
            url: http://vpay-shop:3000/api/vpay/webhook
            secrets: ["\${SHOP_WEBHOOK_SECRET}"]
    YAML
    # The scratch image runs as UID 65532 and must read the bind mount. This
    # file is a public key and a client id; there is nothing secret in it.
    chmod 0644 "$overlay"

    echo "gen-demo-keys: wrote $key (3072-bit RSA, mode 0600, host-only)"
    echo "gen-demo-keys: wrote $shop_key (3072-bit RSA, mode 0644, mounted into vpay-shop)"
    echo "gen-demo-keys: wrote $demo_seed (Ed25519, mode 0600, host-only) and $shop_seed (mode 0644, mounted into vpay-shop)"
    echo "gen-demo-keys: wrote $staff_env (the staff_auth pepper and TOTP key, mode 0600, host-only)"
    echo "gen-demo-keys: wrote $overlay — client_id=demo-merchant, client_id=shop-merchant; auth.methods [keypair, hmac_webhooks, human_login]"
    echo "gen-demo-keys: both rails settle XAF in this overlay (config/application.yml keeps mtn_momo on EUR — the sandbox's own currency)"

# Keys, stack, walkthrough — the one command issue #11 asks for.
#
# It is a composition and holds no body of its own, which is the point: `just
# demo` and `just demo-up && just demo-walk` are the SAME two commands, so a
# reader of docs/runbooks/demo.md is never running a path the one-liner does
# not. `demo-walk` prints the URLs and exits with the walkthrough's own
# status, so `just demo` failing still means the demo failed.
#
# Boot the demo stack and run the merchant walkthrough against it.
demo: demo-up demo-walk

# Generate the keys, build the images, bring the NINE services of
# `demo_services` up, and return only once the server answers: postgres, both
# WireMock rails, the merchant webhook receiver, `vpay-server`, `vpay-worker`,
# vpay's own checkout page, the demo shop and the dashboard. (It said six
# until 2026-09-04; lane 3 added `vpay-checkout` and lane 7 `vpay-shop` to
# `demo_services` without the sentence following. It then said EIGHT until
# 2026-09-07, when exp28 added `dashboard` — and left both this sentence and
# compose.demo.yml's "`just demo-up` does not start it" behind, which is the
# same drift twice. docs/runbooks/demo.md §6 is how to sign in to it.)
#
# Split out of `demo` so the walkthrough is re-runnable against a stack that
# is already up (`just demo-walk`), which is what you want while reading its
# output — and so a stack that will not boot fails HERE, with compose's own
# diagnostics, rather than inside a demo that would blame `/healthz`.
#
# Generate keys, build the images and bring the demo stack up.
demo-up: gen-demo-keys
    #!/usr/bin/env bash
    set -euo pipefail
    # Fail fast with a named tool rather than a 120 s readiness timeout whose
    # message blames /healthz (review finding, 2026-09-02).
    for tool in docker curl; do
        command -v "$tool" >/dev/null 2>&1 || { echo "demo-up: needs '$tool' on PATH" >&2; exit 1; }
    done
    # Read by compose.demo.yml: `${VPAY_DEMO_PROJECT}` is its `name:`, and the
    # five ports are `vpay-server`'s, `wiremock-webhook`'s,
    # `wiremock-orange`'s, `vpay-checkout`'s and `vpay-shop`'s `ports:`.
    # Exported rather than passed per command, because `docker compose`
    # interpolates each file from its own environment.
    export VPAY_DEMO_PROJECT={{demo_project}}
    export VPAY_DEMO_PORT={{demo_port}}
    export VPAY_DEMO_RECEIVER_PORT={{demo_receiver_port}}
    export VPAY_DEMO_ORANGE_PORT={{demo_orange_port}}
    export VPAY_DEMO_CHECKOUT_PORT={{demo_checkout_port}}
    export VPAY_DEMO_SHOP_PORT={{demo_shop_port}}
    export VPAY_DEMO_DASHBOARD_PORT={{demo_dashboard_port}}
    echo "demo-up: project {{demo_project}}, server :{{demo_port}}, receiver :{{demo_receiver_port}}, orange stub :{{demo_orange_port}}"
    echo "demo-up: checkout page :{{demo_checkout_port}}, dashboard :{{demo_dashboard_port}}, shop :{{demo_shop_port}}"

    # `--wait`, not a sleep. Postgres and all three WireMock containers carry
    # healthchecks (compose.yml, compose.e2e.yml), so this returns when the
    # database is accepting connections and each stub has LOADED ITS MAPPINGS
    # — which a TCP probe cannot tell from a JVM that has merely bound its
    # port. Readiness is then a property of the containers, checkable with
    # `docker compose ps`, rather than a number in this file.
    docker compose {{demo_compose}} up -d --build --wait {{demo_services}}

    # The two services `--wait` can only report as *started*: `vpay-server`
    # and `vpay-worker` are `FROM scratch` (ADR-0004) and hold no shell to run
    # a healthcheck in, so neither can have one until the binary grows a
    # `--healthcheck` self-check mode (compose.e2e.yml's own note; not this
    # lane's change). Readiness is therefore observed from outside for the
    # server, exactly as .github/workflows/ci.yml's e2e job does it. This is a
    # poll of a real endpoint, not a fixed wait — it returns as soon as the
    # server answers.
    echo "demo-up: waiting for http://localhost:{{demo_port}}/healthz"
    deadline=$((SECONDS + 120))
    until curl -fsS -o /dev/null http://localhost:{{demo_port}}/healthz; do
        if [ "$SECONDS" -ge "$deadline" ]; then
            echo "demo-up: FAIL — /healthz did not answer within 120s. Last 80 log lines:" >&2
            docker compose {{demo_compose}} ps >&2
            docker compose {{demo_compose}} logs --tail 80 vpay-server >&2
            echo "demo-up: (exit 78 in that log means a config/CLI prerequisite is missing)" >&2
            exit 1
        fi
        sleep 2
    done
    echo "demo-up: /healthz answered"

# Run `examples/merchant-demo` against a stack that is already up.
#
# On the HOST, as a merchant's own process would be, so it needs the
# *published* ports — `demo_port` is the same number the generated overlay's
# `public_base_url` names, or the token exchange is an `invalid_client` that
# mentions no port (see `demo_port`).
#
# Prints the URLs whether or not the walkthrough passed: a failed run is
# exactly when you want to go and read the receiver's journal yourself.
#
# Run the merchant walkthrough against a demo stack that is already up.
demo-walk:
    #!/usr/bin/env bash
    set -uo pipefail
    for tool in cargo curl; do
        command -v "$tool" >/dev/null 2>&1 || { echo "demo-walk: needs '$tool' on PATH" >&2; exit 1; }
    done
    if ! curl -fsS -o /dev/null --max-time 5 http://localhost:{{demo_port}}/healthz; then
        echo "demo-walk: FAIL — nothing answers http://localhost:{{demo_port}}/healthz." >&2
        echo "demo-walk: bring the stack up first: just demo_project={{demo_project}} demo_port={{demo_port}} demo_receiver_port={{demo_receiver_port}} demo-up" >&2
        exit 1
    fi

    VPAY_BASE_URL=http://localhost:{{demo_port}} \
      VPAY_RECEIVER_URL=http://localhost:{{demo_receiver_port}} \
      cargo run -q -p merchant-demo
    status=$?

    echo
    echo "  server      http://localhost:{{demo_port}}"
    echo "  discovery   http://localhost:{{demo_port}}/v1/oauth/.well-known/openid-configuration"
    echo "  receiver    http://localhost:{{demo_receiver_port}}/__admin/requests"
    echo "  checkout    http://localhost:{{demo_checkout_port}}/healthz  (vpay's own payment page)"
    echo "  shop        http://localhost:{{demo_shop_port}}                (the demo merchant's storefront)"
    echo "  orange stub http://localhost:{{demo_orange_port}}/__admin/requests"
    echo "  (an orange_money confirm answers next_action.redirect_to_url.url on that host:"
    echo "   open it for the RAIL's stub hosted page, with a Pay link and a Cancel link)"
    echo "  rail journal  docker compose {{demo_compose}} exec wiremock-mtn curl -s localhost:8080/__admin/requests"
    echo "  dashboard   http://localhost:{{demo_dashboard_port}}  (staff sign-in; reads no /dash/v1 until VP-6b — docs/runbooks/demo.md)"
    echo
    echo "  tear down with: just demo_project={{demo_project}} demo-down"
    exit $status

# What is running, under which project, on which host ports.
#
# The answer to "is anything of mine still up, and whose is that other stack"
# — which is the question two concurrent demos create. `docker compose ps`
# reports the project this variable set addresses; the `docker ps` line below
# it reports EVERY vpay-ish project on the machine, because a collision is by
# definition something the current variables do not name.
#
# Show what the demo stack is running, and every vpay-ish container.
demo-status:
    #!/usr/bin/env bash
    set -uo pipefail
    export VPAY_DEMO_PROJECT={{demo_project}}
    export VPAY_DEMO_PORT={{demo_port}}
    export VPAY_DEMO_RECEIVER_PORT={{demo_receiver_port}}
    export VPAY_DEMO_ORANGE_PORT={{demo_orange_port}}
    export VPAY_DEMO_CHECKOUT_PORT={{demo_checkout_port}}
    export VPAY_DEMO_SHOP_PORT={{demo_shop_port}}
    export VPAY_DEMO_DASHBOARD_PORT={{demo_dashboard_port}}
    echo "demo-status: project {{demo_project}}, server :{{demo_port}}, receiver :{{demo_receiver_port}}, orange stub :{{demo_orange_port}}"
    echo "demo-status: checkout page :{{demo_checkout_port}}, dashboard :{{demo_dashboard_port}}, shop :{{demo_shop_port}}"
    docker compose {{demo_compose}} ps
    echo
    echo "demo-status: every vpay-ish container on this machine —"
    docker ps -a --filter name=vpay --format 'table {{{{.Names}}\t{{{{.Status}}\t{{{{.Ports}}'

# Removes the containers AND the volumes, so the next `just demo` starts on a
# freshly migrated database rather than one carrying a previous run's rows.
#
# Takes no port, and does not need one whatever `just demo` was run with:
# compose matches containers by project name and label, not by published port,
# and `compose.demo.yml`'s `${VPAY_DEMO_PORT:-8080}` has a default, so an unset
# variable is not even a warning. Measured, not assumed — brought up on 18080,
# torn down with the variable unset, container and volume both gone.
#
# It DOES need the project name, and that is the one thing this recipe cannot
# guess: `just demo_project=vpay-demo-b demo` must be torn down with `just
# demo_project=vpay-demo-b demo-down`, or it tears down the default project
# instead — which is either nothing at all or, worse, somebody else's demo.
# `just demo-status` prints every vpay-ish project on the machine for exactly
# this moment.
#
# Stop the demo stack and delete its volumes.
demo-down:
    #!/usr/bin/env bash
    set -euo pipefail
    export VPAY_DEMO_PROJECT={{demo_project}}
    export VPAY_DEMO_PORT={{demo_port}}
    export VPAY_DEMO_RECEIVER_PORT={{demo_receiver_port}}
    export VPAY_DEMO_ORANGE_PORT={{demo_orange_port}}
    export VPAY_DEMO_CHECKOUT_PORT={{demo_checkout_port}}
    export VPAY_DEMO_SHOP_PORT={{demo_shop_port}}
    export VPAY_DEMO_DASHBOARD_PORT={{demo_dashboard_port}}
    docker compose {{demo_compose}} down -v
    # The member went with the volumes; so does the password that was theirs.
    rm -f {{demo_staff_password_file}}
    echo "demo-down: project {{demo_project}} is gone (containers and volumes)"

# Print the demo shop's URL — the end-to-end demo a human clicks through.
#
# A recipe rather than a line in the runbook because the port is a variable:
# `just demo_shop_port=13001 demo-shop` prints the URL that run actually
# published, and a copy in prose would be right only for the default.
#
# It does NOT check that anything is listening. `just demo-status` is the
# question "is it up"; this one is "where is it".
#
# Print the demo shop's URL for the current demo_shop_port.
demo-shop:
    @echo "http://localhost:{{demo_shop_port}}"

# Print vpay's own checkout page's origin — the value the generated overlay's
# `checkout.public_base_url` carries, and the origin every payer link vpay
# mints for this stack is built on.
#
# You do not open this URL directly: `/` is not a route this app serves. A
# payer arrives at `/c/{cs_id}?key=…#{client_secret}`, which is the `url` a
# hosted Checkout Session answers with — `just demo-walk`'s step 5 prints one.
#
# Print vpay's checkout page origin for the current demo_checkout_port.
demo-checkout:
    @echo "http://localhost:{{demo_checkout_port}}"

# Print the demo dashboard's origin, for the CURRENT `demo_dashboard_port` —
# the same origin `VPAY_DASHBOARD_PUBLIC_ORIGIN` is built from. `localhost`
# rather than the host's LAN address on purpose: `compose.demo.yml` binds this
# publication to `127.0.0.1`.
demo-dashboard:
    @echo "http://localhost:{{demo_dashboard_port}}"

# ------------------------------------------------------- stripe compat ----

# Run `sdks/stripe-compat` — the official `stripe` package driven against a
# REAL vpay — on the demo stack.
#
# Same stack, same overlay and same `demo_port` as `just demo`, deliberately:
# the suite needs a merchant whose PUBLIC JWK the server actually holds, and
# `gen-demo-keys` is the only thing in this repository that produces one
# (`config/application.yml`'s `acme-cameroon` modulus is a placeholder nobody
# has a key for). So `just demo_port=18080 stripe-compat` and `just
# demo_port=18080 demo` share a stack, and `just demo-down` tears down either.
#
# It brings up SIX services rather than the whole stack: postgres, both
# WireMock rails, the merchant webhook receiver, the server and the worker.
# Neither the dashboard nor vpay's own checkout page nor the demo shop plays
# any part in a `/v1` conformance run, and building three Next.js images for
# it costs minutes. CI's `e2e` job builds them because Cypress needs them.
#
# `vpay-worker` and `wiremock-webhook` are not optional and were added for two
# specific cases: the worker is what drives a confirmed intent to `succeeded`
# (`lifecycle.compat.test.ts`), and the receiver is what records the delivery
# `webhooks.compat.test.ts` hands to the real `stripe` package's
# `constructEvent`. Without either, those two cases fail — deliberately, since
# a suite that skipped them would report a green that proves less than it
# looks like.
#
# `build-sdk-node` is not optional: the suite imports `@vaam-apps/vpay-sdk/stripe`,
# which resolves to `sdks/nodejs/dist/stripe-http-client.js`.
#
# The stack is left UP on purpose, exactly as `just demo` leaves it — a failed
# conformance run is when you most want to go and read
# `docker compose logs vpay-server`. Tear down with `just demo-down`.
stripe-compat: gen-demo-keys build-sdk-node
    #!/usr/bin/env bash
    set -euo pipefail
    for tool in docker curl pnpm cargo jq; do
        command -v "$tool" >/dev/null 2>&1 || { echo "stripe-compat: needs '$tool' on PATH" >&2; exit 1; }
    done
    # Same six variables as `just demo-up`, so this recipe addresses the
    # same project and `just demo-down` tears down either. Without the project
    # export it would run under compose.demo.yml's `${VPAY_DEMO_PROJECT:-…}`
    # default while a `just demo_project=… demo-down` addressed another one.
    export VPAY_DEMO_PROJECT={{demo_project}}
    export VPAY_DEMO_PORT={{demo_port}}
    export VPAY_DEMO_RECEIVER_PORT={{demo_receiver_port}}
    export VPAY_DEMO_ORANGE_PORT={{demo_orange_port}}
    export VPAY_DEMO_CHECKOUT_PORT={{demo_checkout_port}}
    export VPAY_DEMO_SHOP_PORT={{demo_shop_port}}
    export VPAY_DEMO_DASHBOARD_PORT={{demo_dashboard_port}}
    # Six services, not the eight `demo_services` names: this suite drives
    # `/v1` and never opens a browser, so building two Next.js images for it
    # would cost minutes it does not buy anything with. `compat_services` is
    # spelled out beside `demo_services` for exactly that reason.
    docker compose {{demo_compose}} up -d --build --wait {{compat_services}}

    # `vpay-server`'s image is FROM scratch and carries no healthcheck, so
    # readiness is observed from outside — the same way `just demo` and CI do
    # it. The suite's own preflight would fail with a good message anyway;
    # this loop exists so that "the stack is still booting" does not read as
    # "the stack is broken".
    echo "stripe-compat: waiting for http://localhost:{{demo_port}}/healthz"
    deadline=$((SECONDS + 120))
    until curl -fsS -o /dev/null http://localhost:{{demo_port}}/healthz; do
        if [ "$SECONDS" -ge "$deadline" ]; then
            echo "stripe-compat: FAIL — /healthz did not answer within 120s. Last 80 log lines:" >&2
            docker compose {{demo_compose}} ps >&2
            docker compose {{demo_compose}} logs --tail 80 vpay-server >&2
            exit 1
        fi
        sleep 2
    done
    echo "stripe-compat: /healthz answered"
    echo

    set +e
    # VPAY_RECEIVER_URL is the webhook case's view of the merchant side: it
    # reads the receiver's own request journal rather than vpay's tables. The
    # secret is left to the suite's default, which is the placeholder
    # compose.e2e.yml gives both binaries — set MERCHANT_WEBHOOK_SECRET here
    # too if you have changed it there.
    VPAY_BASE_URL=http://localhost:{{demo_port}} \
    VPAY_RECEIVER_URL=http://localhost:{{demo_receiver_port}} \
    VPAY_MERCHANT_CLIENT_ID=demo-merchant \
    VPAY_MERCHANT_SIGNING_SEED_PATH="$PWD/.e2e/demo-merchant/signing.seed" \
    VPAY_SERVER_KEY_CURRENT_PATH="$PWD/.e2e/envelope/current.pub" \
    VPAY_SERVER_KEY_NEXT_PATH="$PWD/.e2e/envelope/next.pub" \
      pnpm --filter @vaam-apps/vpay-stripe-compat compat
    status=$?
    set -e

    echo
    echo "  tear down with: just demo_project={{demo_project}} demo-down"
    exit $status

# The two merchant SDKs' own invoice cases against a running vpay.
#
# The other half of `just stripe-compat`. That recipe drives the real `stripe`
# package through `@vaam-apps/vpay-sdk/stripe`; this one drives `sdks/rust`
# and `sdks/nodejs` **directly**, which is the thing
# `docs/sdks/parity.md`'s "Invoices exercised against a running vpay" row was
# written on 2026-09-07 to ask for and which nothing did until 2026-09-08.
#
# Same six services, same overlay and same `demo_port` as `just
# stripe-compat`, for the same reason: the suites need a merchant whose public
# JWK the server holds, and `gen-demo-keys` is the only thing that produces
# one. `just demo-down` tears down either.
#
# **Neither suite skips.** The Rust one is a separate cargo test target behind
# the `live-stack` feature (`sdks/rust/Cargo.toml`) and the Node one is a
# separate vitest project (`sdks/nodejs/vitest.live.config.ts`); with no stack
# reachable, both FAIL with a message naming what is missing. That is checked
# by running them: `cargo nextest … --features live-stack` with no
# `VPAY_BASE_URL` reports "2 tests run: 0 passed, 2 failed", never "0 tests
# run". An `#[ignore]`/`it.skip` would report `ok` instead, which is what
# AGENTS.md rule 2 forbids.
#
# Both suites run even if the first fails (`set +e` around each), because
# "Rust passes and Node does not" is the answer a parity run exists to give,
# and a `set -e` would hide half of it.
#
# The stack is left UP on purpose, as `just demo` and `just stripe-compat`
# leave it. Tear down with `just demo-down`.
sdk-live: gen-demo-keys
    #!/usr/bin/env bash
    set -euo pipefail
    for tool in docker curl pnpm cargo jq; do
        command -v "$tool" >/dev/null 2>&1 || { echo "sdk-live: needs '$tool' on PATH" >&2; exit 1; }
    done
    export VPAY_DEMO_PROJECT={{demo_project}}
    export VPAY_DEMO_PORT={{demo_port}}
    export VPAY_DEMO_RECEIVER_PORT={{demo_receiver_port}}
    export VPAY_DEMO_ORANGE_PORT={{demo_orange_port}}
    export VPAY_DEMO_CHECKOUT_PORT={{demo_checkout_port}}
    export VPAY_DEMO_SHOP_PORT={{demo_shop_port}}
    docker compose {{demo_compose}} up -d --build --wait {{compat_services}}

    echo "sdk-live: waiting for http://localhost:{{demo_port}}/healthz"
    deadline=$((SECONDS + 120))
    until curl -fsS -o /dev/null http://localhost:{{demo_port}}/healthz; do
        if [ "$SECONDS" -ge "$deadline" ]; then
            echo "sdk-live: FAIL — /healthz did not answer within 120s. Last 80 log lines:" >&2
            docker compose {{demo_compose}} ps >&2
            docker compose {{demo_compose}} logs --tail 80 vpay-server >&2
            exit 1
        fi
        sleep 2
    done
    echo "sdk-live: /healthz answered"
    echo

    export VPAY_BASE_URL=http://localhost:{{demo_port}}
    export VPAY_MERCHANT_CLIENT_ID=demo-merchant
    export VPAY_MERCHANT_SIGNING_SEED_PATH="$PWD/.e2e/demo-merchant/signing.seed"
    export VPAY_SERVER_KEY_CURRENT_PATH="$PWD/.e2e/envelope/current.pub"
    export VPAY_SERVER_KEY_NEXT_PATH="$PWD/.e2e/envelope/next.pub"

    set +e
    # Both live binaries, named rather than left to `--features live-stack`
    # alone: that would also compile and run every non-live target in the
    # crate against this stack, which is a slower way to run tests that need
    # no stack at all. A third live suite is a third `--test` here.
    cargo nextest run -p vpay-sdk --features live-stack \
        --test live_invoices --test live_refunds
    rust=$?
    pnpm --filter @vaam-apps/vpay-sdk test:live
    node=$?
    set -e

    echo
    echo "sdk-live: sdks/rust exit $rust, sdks/nodejs exit $node"
    echo "  tear down with: just demo_project={{demo_project}} demo-down"
    [ "$rust" -eq 0 ] && [ "$node" -eq 0 ]

dev-dashboard:
    pnpm --filter @vpay/dashboard dev

# ------------------------------------------------------------------ docs ---

# The docs gates that need nothing but the checkout. Both are also in
# `just verify`, so `just ci` runs them; this recipe is the short way to run
# only the documentation ones while editing.
#
# Fail if a doc claims an unimplemented item wrongly, or links to a dead path.
docs-check: verify-status verify-links

# NOT part of `just ci`, and deliberately: it needs the network and a GitHub
# token. It resolves every workflow-run id, pull request and issue that a
# tracked *.md cites as evidence — `run 33929374661`, `PR #31`, `Issue #11` —
# against this repository, and fails on one that does not exist. A cited id
# that resolves to nothing is a false claim; fix it with a struck-through,
# dated correction rather than by substituting an id you have not checked.
#
# It FAILS when `gh` is missing or unauthenticated. It does not print
# "skipped" and exit 0, because a check that downgrades itself reports
# success for a run in which nothing was checked, and in a log that is
# indistinguishable from a run in which everything passed.
#
# Fail if a doc cites a CI run, PR or issue id that does not exist (network).
docs-check-citations:
    cargo xtask verify-citations
