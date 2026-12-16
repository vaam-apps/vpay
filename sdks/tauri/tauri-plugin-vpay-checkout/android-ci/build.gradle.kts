// The shape of the root build the Tauri CLI generates for an app: the Android
// Gradle Plugin and the Kotlin plugin come from the buildscript classpath, which
// is where the plugin's own `build.gradle.kts` reads the app's Kotlin version
// from to pick a matching Compose compiler. Versions here are the newest this
// plugin is built and tested against; an app may be on others.
buildscript {
    repositories {
        google()
        mavenCentral()
    }
    dependencies {
        classpath("com.android.tools.build:gradle:8.13.0")
        classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:2.1.21")
    }
}

allprojects {
    repositories {
        google()
        mavenCentral()
    }
}
