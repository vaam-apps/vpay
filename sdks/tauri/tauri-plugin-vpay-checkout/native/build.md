# Build, generated types and proof

# Build the Android library and iOS package

Needs Kotlin 2.0 or newer in the app's Gradle build (the plugin adds the Compose compiler plugin at the app's Kotlin
version), `compileSdk` 36 and Android Gradle Plugin 8.x. `minSdk` is 23. The Compose set is pinned in
`android/build.gradle.kts`: BOM 2025.10.00 and `material3:1.5.0-alpha16`, because Material 3 Expressive is public only in
the 1.5 alphas (1.5.0 stable needs `compileSdk` 37 and AGP 9.1). CI compiles it with `cargo xtask compile-tauri-android`
(Gradle in `android-ci/`) and the Swift package with `cargo xtask compile-tauri-ios` on macOS.

See [generated types and proof](types.md). Back to [the sheet](../NATIVE.md).
