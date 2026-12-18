# `examples/tauri-checkout`

The smallest real Tauri v2 application that consumes
[`tauri-plugin-vpay-checkout`](../../sdks/tauri/tauri-plugin-vpay-checkout/)
and its guest-JS half, `@vaam-apps/vpay-tauri-checkout`.

One screen: three fields (API base URL, publishable key, checkout session
URL), an "allow insecure base" opt-in, a **Pay** button that calls
`new VpayCheckout({ … }).start(sessionUrl)` and renders the result's `kind`
and ids, and a **Dismiss** button that closes the window. Plain DOM, no
framework, one TypeScript file.

**Its purpose is evidence.** The plugin ships a Rust crate, a Kotlin host
and a Swift host, and none of those three can be compiled by anything inside
`sdks/tauri/`: the Kotlin needs a consuming app's Gradle project, the Swift
needs a consuming app's Xcode project, and the Rust `staticlib`/`cdylib`
needs something to link it. This app is that something — and since
2026-09-22 it is also the only thing that has ever driven the plugin against
a running vpay, on an iOS Simulator and an Android emulator, to two real
`succeeded` results. What was actually run, and what was not, is in
**Status** at the bottom, ending with the addendum that records those runs —
read it before trusting anything here.

## Running it

```bash
pnpm install                       # from the repository root, once
```

### Desktop (macOS, Windows, Linux)

```bash
pnpm --filter @vpay/example-tauri-checkout exec tauri dev
```

The checkout page opens in the payer's **default browser**. The desktop host
has no dismissal signal at all — it learns nothing when the payer closes that
browser tab — so a desktop `start()` resolves only when the app itself calls
`dismiss()`, and then polls. That is a stated property of the plugin, not a
gap in this example; see the plugin's README.

### Android

```bash
export ANDROID_HOME="$HOME/Library/Android/sdk"     # or your SDK location
export NDK_HOME="$ANDROID_HOME/ndk/<version>"
export JAVA_HOME="$(/usr/libexec/java_home -v 21)"  # JDK 17+ (AGP 8.11)
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android

cd examples/tauri-checkout
pnpm exec tauri android init          # regenerates src-tauri/gen/android
pnpm exec tauri android dev           # or: android build --debug --target aarch64 --apk
```

The checkout page opens in a Custom Tab. The plugin asks for a **partial**
one (90 % height, adjustable); measured 2026-09-22 (Lane D2), Chrome on an
API 36 emulator ignored that and presented it **full-height**. The requested
bounds are in the task record; honouring them is the browser's choice.

### iOS

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim

cd examples/tauri-checkout
pnpm exec tauri ios init              # regenerates src-tauri/gen/apple; needs CocoaPods
pnpm exec tauri ios dev               # or: ios build --debug --target aarch64-sim
```

The checkout page opens in a detented `SFSafariViewController`.

### A plain browser (no Tauri)

```bash
pnpm --filter @vpay/example-tauri-checkout dev     # http://localhost:1420
```

The same screen, the same code. `defaultHost()` sees it is not inside Tauri
and returns the **web host**, which opens a `window.open` popup and listens
for the origin-and-source-pinned `vpay:complete` message. `stopUrls` and the
insecure opt-in do not apply there.

## Environment variables

All three are optional prefills for the form, read by vite at **build** time
and inlined into the bundle. Put them in a `.env.local` next to this file.

| Variable                    | Fills in             |
| --------------------------- | -------------------- |
| `VITE_VPAY_BASE_URL`        | API base URL         |
| `VITE_VPAY_PUBLISHABLE_KEY` | Publishable key      |
| `VITE_VPAY_SESSION_URL`     | Checkout session URL |

> **Quote `VITE_VPAY_SESSION_URL`. Every time.** The session URL ends in
> `#<session secret>`, and vite's dotenv parser treats an **unquoted `#` as
> the start of a comment** — so an unquoted value is silently truncated at
> the `#` and the app is handed a URL with no fragment. Nothing warns you.
> Found the hard way on 2026-09-22 (Lane D2): the first iOS run against a
> real stack rendered `unresolved … invalid_request_error / invalid_request`
> with **nothing having reached `vpay-server` at all**, because the session
> secret the pre-flight needs had been eaten by a comment marker.
>
> ```bash
> # WRONG — everything from the # onwards is discarded
> VITE_VPAY_SESSION_URL=http://localhost:3080/c/cs_123?key=pk_test_x#cs_123_secret_abc
>
> # RIGHT
> VITE_VPAY_SESSION_URL="http://localhost:3080/c/cs_123?key=pk_test_x#cs_123_secret_abc"
> ```
>
> The other two variables have no `#` in them and are unaffected; quoting
> them anyway costs nothing.

A `VITE_` variable ends up in the shipped JavaScript, so nothing secret
belongs in one — and this is exactly why the paragraph above is a warning
about **truncation** and not permission to be casual. The session URL's
fragment **is** a payer credential. It is acceptable in this example's
`.env.local` because `.env.local` is gitignored, the session is a
throwaway, and the alternative is typing 67 characters into a simulator by
hand; it is **not** acceptable in anything you ship. A publishable key is
not secret; a secret key, an API token and a session secret all are, and the
session URL is minted **server-side** and handed to the app.

## Two things about the configuration that are not obvious

- **`src-tauri/tauri.conf.json`'s `version` is `0.0.1`, not `0.0.0`.** The
  Android build refuses the default outright: _"You must change the `version`
  in `tauri.conf.json`. The default value `0.0.0` is not allowed for Android
  package and must be at least `0.0.1`."_ Everything else about this example
  is version `0.0.0`, because it is a private example that is never released.
- **`app.security.csp` allows `connect-src` to `https:` and `http:`.** The
  page fetches vpay's API from whatever base URL the payer typed, so it
  cannot know the origin at build time; `http:` is there because the demo
  stack is plain HTTP. Everything else in the policy is `'self'`, and there
  is no `'unsafe-eval'`. A real merchant app should narrow `connect-src` to
  its own API origin.

## `src-tauri/gen/` is not tracked

`cargo tauri android init` and `cargo tauri ios init` write a full Gradle
project and a full Xcode project under `src-tauri/gen/`. Both carry absolute
paths to this machine (`local.properties`, `tauri.settings.gradle`, the
`.xcodeproj`'s file references), both hold build output (`jniLibs/**/*.so`,
`Externals/`), and both are reproduced in their entirety by re-running
`init`. The whole tree is therefore gitignored, and the commands above are
how you get it back. `create-tauri-app`'s own templates track the generated
projects and then ignore a dozen paths inside them; this example ignores the
tree instead, on the grounds that the only thing tracking it would add is a
diff nobody reads.

`src-tauri/Cargo.lock` **is** tracked. It is an application, and the plugin
crate deliberately does not carry one of its own.

**And it is a trap, written down 2026-09-23 because it has already bitten
once.** The lock records `tauri-plugin-vpay-checkout` **by version** —

```toml
[[package]]
name = "tauri-plugin-vpay-checkout"
version = "0.4.1"
```

— even though the dependency in `src-tauri/Cargo.toml` is by **path**. So a
hand-edit of the crate's `version` leaves this file stale, and **no gate in
this repository catches it**:

- `--locked` appears here only on `cargo install` lines (`.xtask:92-93`,
  and the `cratestack-cli` message at `.xtask:1920`);
  `.github/workflows/release-please.yml`'s own comment says as much.
- `cargo xtask verify-versions` reads manifests and
  `release-please-config.json`. It never opens a lockfile.
- `src-tauri/Cargo.toml` carries its **own `[workspace]`** (see its header),
  so no root cargo command — `cargo nextest run --workspace`, `cargo xtask clippy`,
  `cargo deny`, `verify-no-mocks`'s `cargo metadata` — ever resolves it.

vpay #240 did exactly this: it moved the plugin to `0.4.1` and left this
lock at `0.4.0`. #241 had to repair it, and the maintainer found it by
building on real hardware.

**The gap is narrower than it sounds, and the narrow part is worth
knowing.** The **release** path self-heals:
`.github/workflows/release-please.yml`'s "Refresh Cargo.lock" step walks
`git ls-files '*Cargo.lock'` — which is now **two** files, this one and the
root's — and runs `cargo metadata --format-version 1` in each directory, so
a release-please bump updates this lock on the release branch. The exposure
is the **manual** bump only. If you edit
`sdks/tauri/tauri-plugin-vpay-checkout/Cargo.toml`'s `version` by hand, do
this in the same change:

```bash
cd examples/tauri-checkout/src-tauri
cargo metadata --format-version 1 > /dev/null   # rewrites Cargo.lock
git add Cargo.lock
```

## What `cargo xtask ci` does and does not cover here

Written down 2026-09-23, because it had been written down nowhere and the
plugin crate's equivalent is written down five times. This is the more
important of the two: **this example is the only thing in the repository
that can compile the plugin's Kotlin and its Swift.**

- **Covered.** `pnpm-workspace.yaml` globs `examples/*`, so this package is
  an ordinary pnpm workspace member. `cargo xtask ci` runs `lint-web`
  (`pnpm -r typecheck`, `pnpm -r lint`) and `test-web` (`pnpm -r test`), so
  this package's `typecheck` and `lint` really do run in CI — and each of
  them chains `pnpm run deps` first, which builds
  `@vaam-apps/vpay-tauri-checkout`, so the guest-JS is built in CI too.
  `fmt-check-web`'s `prettier --check .` reaches every file here.
- **Not covered, and it is exactly two things.** `src-tauri/` — the Rust,
  and with it every route to the plugin's `android/**/*.kt` and
  `ios/**/*.swift` — plus any script `pnpm -r` never calls, which today is
  **`dev`**. Both halves of #241 sat in that slice: a stale
  `src-tauri/Cargo.lock`, and a `dev` script that did not build its own
  dependency.
- **Why.** `src-tauri/Cargo.toml` carries its own `[workspace]` table, so
  ADR-0023's T2 isolation applies a second time and no root cargo command
  sees this crate. Measured on `dd1a48b`: `examples/tauri-checkout` appears
  in **0** .xtask recipes, **0** files under `.github/workflows/` and
  **0** places in `.xtask/src/`.

No gate is proposed here. Adding one (`cargo check --locked` in
`src-tauri/`) would move the machine-checked `count:verify-gates` figure,
and the xtask jobs is explicit that putting Tauri Rust into CI is a
runner-image change and the maintainer's call.

## No unit tests

There is no `test` script here, and that is deliberate rather than an
omission. Everything worth asserting about the checkout state machine is
already asserted by the plugin's own 71 vitest cases and 19 Rust unit tests;
what this package adds is a **compile and a link on three platforms**, which
a unit test cannot express. `pnpm -r test` skips a package with no `test`
script, so nothing is silently green.

## More

The guide for people is at
[vpay-oss.vaam.store](https://vpay-oss.vaam.store).
