// A throwaway Gradle build whose only job is to compile this plugin's Android
// library (Kotlin and Compose included) in CI, the way a Tauri app would.
//
// A real app's Gradle build includes `../android` as a subproject and gets the
// `:tauri-android` runtime from the Tauri CLI's `.tauri/tauri-api` symlink. This
// build does the same by hand: `:tauri-android` is the `mobile/android` directory
// of the `tauri` crate in the cargo registry, handed in by
// `tools/ci/compile-tauri-android.sh` as `-Ptauri.android.dir=<path>`.
rootProject.name = "vpay-tauri-checkout-ci"

val tauriAndroid =
    providers.gradleProperty("tauri.android.dir").orNull
        ?: error("pass -Ptauri.android.dir=<tauri crate>/mobile/android (tools/ci/compile-tauri-android.sh does)")

include(":tauri-android")
project(":tauri-android").projectDir = file(tauriAndroid)

include(":tauri-plugin-vpay-checkout")
project(":tauri-plugin-vpay-checkout").projectDir = file("../android")
