// The Gradle module for `tauri-plugin-vpay-checkout`'s Android host.
//
// This is a `com.android.library` module that is never built on its own:
// the Tauri CLI includes it into the *consuming app's* Gradle build (the
// app's generated `tauri.settings.gradle` adds an `include` + `projectDir`
// for every `android/` directory a plugin's `build.rs` declares), and
// symlinks the `:tauri-android` project into `./.tauri/tauri-api`. So the
// versions that actually apply to `com.android.library` and
// `org.jetbrains.kotlin.android` come from the app's own root
// `build.gradle.kts` buildscript classpath, not from here — see
// `settings.gradle` next to this file.
//
// Shape copied from the upstream v2 plugin template
// (tauri-apps/tauri@tauri-v2.11.6
// `crates/tauri-cli/templates/plugin/android/build.gradle.kts`) and from
// tauri-apps/plugins-workspace@v2 `plugins/opener/android/build.gradle.kts`
// and `plugins/dialog/android/build.gradle.kts`, which are the maintained
// real-world instances of that template.
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

// The native sheet is Jetpack Compose Material 3 Expressive, so this module
// needs the Compose compiler plugin, which exists from Kotlin 2.0 on and must
// be the same version as the Kotlin Gradle plugin the app already uses. The
// Tauri CLI's generated root build puts that plugin on the classpath, so its
// version is read from there; when it cannot be (the app declares Kotlin in
// `plugins {}` instead), the fallback below is used. An app on Kotlin 1.x
// cannot build this module: it needs Kotlin 2.0 or newer.
buildscript {
    repositories {
        google()
        mavenCentral()
    }
    val appKotlin: String =
        rootProject.buildscript.configurations
            .getByName("classpath")
            .resolvedConfiguration
            .lenientConfiguration
            .allModuleDependencies
            .firstOrNull { it.moduleGroup == "org.jetbrains.kotlin" && it.moduleName == "kotlin-gradle-plugin" }
            ?.moduleVersion
            ?: "2.1.21"
    dependencies {
        classpath("org.jetbrains.kotlin:compose-compiler-gradle-plugin:$appKotlin")
        // The generated wire types (`generateWireTypes` below) are
        // `@Serializable`: same version rule as the Compose compiler above.
        classpath("org.jetbrains.kotlin:kotlin-serialization:$appKotlin")
    }
}

plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

apply(plugin = "org.jetbrains.kotlin.plugin.compose")
apply(plugin = "org.jetbrains.kotlin.plugin.serialization")

android {
    // Matches the Kotlin package of the three source files in this module,
    // and the `identifier`/class name pair the Rust side registers with
    // `register_android_plugin("dev.vpay.tauri.checkout", "VpayCheckoutPlugin")`.
    namespace = "dev.vpay.tauri.checkout"

    // 36 is what both `:tauri-android` itself
    // (tauri-apps/tauri@tauri-v2.11.6 `crates/tauri/mobile/android/build.gradle.kts`)
    // and the generated app module compile against, so this module matches
    // them rather than pinning a lower floor of its own. It is also the
    // floor `androidx.browser:browser:1.8.0` and `androidx.activity:activity`
    // need (both require compileSdk 34+).
    compileSdk = 36

    defaultConfig {
        // D-M4 (docs/plans/2026-09-13-flutter-plugin.md, inherited unchanged
        // by docs/plans/2026-09-22-tauri-plugin-brief.md): the widest reach,
        // not the newest API — the low-end Android handset is the payer this
        // repository is actually for. 23, not the template's 21: material3
        // 1.5 declares minSdk 23, so the sheet could never run below it and the
        // manifest merger refuses the lower floor (Tauri's own default is 24).
        minSdk = 23

        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        // `:tauri-android` names its own `proguard-rules.pro` as the consumer
        // file; the plugin template names a `consumer-rules.pro` it does not
        // ship. This module follows `:tauri-android` so the file named here
        // is the file that exists.
        consumerProguardFiles("proguard-rules.pro")
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    // NOTE FOR LANE D, stated rather than hidden: `:tauri-android`, the
    // upstream plugin template and the generated app module all compile at
    // Java/JVM 1.8. This module compiles at 17, matching
    // `sdks/flutter/vpay_checkout_flutter/android/build.gradle.kts` (the host
    // this is a port of) and the JDK 21 the brief's build instructions
    // assume. Kotlin and AGP compile modules independently, so a higher
    // target in one library module is ordinarily fine — but this has been
    // compiled by nobody in this lane. If a Tauri Android build fails with
    // "Cannot inline bytecode built with JVM target 17 into bytecode that is
    // being built with JVM target 1.8", or an equivalent jvmTarget
    // complaint, the fix is to drop these three values to 1.8; nothing in
    // this module's source uses a post-8 language feature.
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }

    testOptions {
        unitTests.isReturnDefaultValues = true
        // Robolectric reads the merged manifest and resources, which the
        // screenshot tests of every page need.
        unitTests.isIncludeAndroidResources = true
        unitTests.all {
            // Roborazzi writes a PNG per page when `-Proborazzi.record=true`
            // is passed, and compares against the committed ones otherwise.
            it.systemProperty("roborazzi.test.record", providers.gradleProperty("roborazzi.record").orElse("false").get())
            it.systemProperty("roborazzi.test.verify", providers.gradleProperty("roborazzi.record").map { r -> (r != "true").toString() }.orElse("true").get())
            it.systemProperty("vpay.shots.dir", providers.gradleProperty("vpay.shots.dir").orElse("").get())
            // The pages as the Rust core emits them (`core/tests/screens`): what the tests draw.
            it.systemProperty("vpay.screens.dir", file("../core/tests/screens").absolutePath)
            it.maxHeapSize = "2g"
        }
    }
}

// The Kotlin copy of the wire types is not in version control. Rust writes it
// (`core/src/wire.rs`, through specta) and this task runs that before any
// Kotlin compiles, in this module's own build directory. A Tauri build always
// has `cargo`, which is why the task can lean on it. `cargo` runs from `../core`
// with its own target directory under `build/`, so nothing is written next to
// the plugin's sources, which may be a read-only checkout.
//
// Declared inputs and outputs make it incremental: it runs again only when the
// Rust sources of the core change or the output is gone.
val wireTypesOut = layout.buildDirectory.dir("generated/wire-types/kotlin")
val generateWireTypes =
    tasks.register<Exec>("generateWireTypes") {
        val core = file("../core")
        val outFile = wireTypesOut.get().file("dev/vpay/tauri/checkout/WireTypes.kt").asFile
        inputs.files(
            fileTree(core) {
                include("src/**", "examples/**", "Cargo.toml")
            },
            file("../Cargo.toml"),
        )
        outputs.dir(wireTypesOut)
        workingDir = core
        environment("CARGO_TARGET_DIR", layout.buildDirectory.dir("wire-types-cargo").get().asFile.absolutePath)
        commandLine(
            "cargo", "run", "--quiet", "--example", "wire_types",
            "--no-default-features", "--features", "wire-types",
            "--", "kotlin", outFile.absolutePath,
        )
    }

kotlin {
    sourceSets.getByName("main").kotlin.srcDir(files(wireTypesOut).builtBy(generateWireTypes))

    // `kotlinOptions { jvmTarget }` is deprecated in Kotlin 2.x and removed in
    // later ones; `compilerOptions` is what both `:tauri-android` and current
    // plugin templates use.
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

dependencies {
    // The Tauri Android runtime: `app.tauri.plugin.Plugin`, `Invoke`,
    // `Channel`, `JSObject` and the `app.tauri.annotation.*` annotations this
    // module's `VpayCheckoutPlugin` is built on. Resolved from
    // `./.tauri/tauri-api`, which the Tauri CLI creates — see
    // `settings.gradle`.
    implementation(project(":tauri-android"))

    // D5/D8, revised 2026-09-16 ("browser, not WebView"): every checkout
    // window is a partial (bottom sheet) Custom Tab —
    // `VpayCheckoutActivity.launchCustomTab` uses `setInitialActivityHeightPx`
    // (androidx.browser 1.6+), `setToolbarCornerRadiusDp` and
    // `setCloseButtonPosition`, all present in 1.8.0. No custom URL scheme
    // anywhere in this plugin (ADR-0021/D8). This is the same version and the
    // same three calls the Flutter Android host already depends on.
    implementation("androidx.browser:browser:1.8.0")

    // `VpayCheckoutActivity` is a `ComponentActivity`, for
    // `onBackPressedDispatcher` (D5: a back press is always a dismissal), and
    // `androidx.activity.result.ActivityResult` is the type Tauri's
    // `@ActivityCallback` methods receive.
    implementation("androidx.activity:activity:1.9.3")

    // `app.tauri.plugin.Plugin`'s own overridable members mention
    // `androidx.appcompat.app.AppCompatActivity` (`onDestroy(activity:)`,
    // `onRestart(activity:)`) and `androidx.core.app.ActivityCompat`, so both
    // have to be resolvable to subclass it. Every upstream plugin module
    // carries the same two lines for the same reason.

    implementation("androidx.appcompat:appcompat:1.6.0")
    implementation("androidx.core:core-ktx:1.9.0")

    // The native sheet: Compose with Material 3 Expressive. The expressive APIs
    // (`MaterialExpressiveTheme`, `LoadingIndicator`, the button shapes and
    // sizes, `MotionScheme.expressive()`) are public only from material3
    // 1.5.0-alpha: the stable 1.4.0 keeps them internal, and 1.5.0 stable (and
    // 1.5.0-alpha20 on) needs compileSdk 37 and Android Gradle Plugin 9.1,
    // which the apps this plugin serves (AGP 8.x, compileSdk 36) do not have.
    // 1.5.0-alpha16 is the newest that builds on AGP 8.13 / compileSdk 36, so it
    // is pinned exactly; move it with the Compose BOM when apps move to AGP 9.
    // The BOM pins the rest of the Compose set together.
    implementation(platform("androidx.compose:compose-bom:2025.10.00"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3:1.5.0-alpha16")
    implementation("androidx.activity:activity-compose:1.10.1")

    // Reads the core's views and writes the sheet's taps: the wire types are
    // generated from the Rust ones and use kotlinx.serialization's JSON.
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.7.3")

    // JVM unit tests of what the sheet reads out of a view (`./gradlew testReleaseUnitTest`).
    // `org.json` is a stub on the Android jar a unit test sees, so the real one is added.
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")

    // Screenshot tests of every page: Robolectric draws the Compose sheet on
    // the JVM and Roborazzi writes and compares the PNGs. Test-only, so no app
    // that adopts the plugin ever sees them.
    testImplementation("org.robolectric:robolectric:4.18.1")
    testImplementation("androidx.compose.ui:ui-test-junit4")
    testImplementation("androidx.compose.ui:ui-test-manifest")
    testImplementation("io.github.takahirom.roborazzi:roborazzi:1.43.1")
    testImplementation("io.github.takahirom.roborazzi:roborazzi-compose:1.43.1")

    // Deliberately NOT here, and the omission is the point:
    //  - no `androidx.coordinatorlayout` — Chrome's own partial Custom Tab is
    //    the bottom sheet for the browser path, and the native sheet is its own
    //    Compose surface (no `BottomSheetDialog`);
    //  - no image loader (Coil, Glide): the sheet fetches its few PNG icons
    //    with a ~60 line loader and keeps them in memory;
    //  - no `androidx.webkit`: the one `WebView` is the bank's page inside the
    //    sheet (`BankWebView.kt`, ADR 0041), held to what the core allows, with nothing of
    //    the host app in it. No other page of the payment path has one.
}
