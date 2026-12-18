# Run it

From the repository root, once: `pnpm install`.

## Desktop (macOS, Windows, Linux)

```bash
pnpm --filter @vpay/example-tauri-checkout exec tauri dev
```

The page opens in the payer's default browser. The desktop host has no dismissal signal, so `start()` resolves only when
the app calls `dismiss()`, and then polls. That is a property of the plugin, not a gap here.

## Android

```bash
export ANDROID_HOME="$HOME/Library/Android/sdk"     # or your SDK location
export NDK_HOME="$ANDROID_HOME/ndk/<version>"
export JAVA_HOME="$(/usr/libexec/java_home -v 21)"  # JDK 17+ (AGP 8.11)
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android

cd examples/tauri-checkout
pnpm exec tauri android init          # regenerates src-tauri/gen/android
pnpm exec tauri android dev           # or: android build --debug --target aarch64 --apk
```

The page opens in a Custom Tab. The plugin asks for a partial one (90 % height); Chrome on an API 36 emulator presented
it full-height. Honouring the request is the browser's choice.

## iOS

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim

cd examples/tauri-checkout
pnpm exec tauri ios init              # regenerates src-tauri/gen/apple; needs CocoaPods
pnpm exec tauri ios dev               # or: ios build --debug --target aarch64-sim
```

The page opens in a detented `SFSafariViewController`.

A plain browser needs no Tauri: see [browser](browser.md). Back to the [example](../README.md).
