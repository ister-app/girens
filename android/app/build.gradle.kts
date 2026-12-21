plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

/** The version of a crate as `Cargo.lock` has it. */
fun lockedVersion(crate: String): String {
    val lines = rootProject.file("../Cargo.lock").readLines()
    val at = lines.indexOf("name = \"$crate\"")
    check(at >= 0) { "$crate is not in Cargo.lock" }
    return lines[at + 1].substringAfter('"').substringBefore('"')
}

/** The version of Girens, which the workspace keeps. */
val girensVersion: String = rootProject.file("../Cargo.toml").readLines()
    .first { it.startsWith("version = ") }
    .substringAfter('"').substringBefore('"')

android {
    namespace = "nl.g4d.girens"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        applicationId = "nl.g4d.girens"
        // The same as `api` in `build-core.sh`.
        minSdk = 26
        targetSdk = 37
        versionCode = girensVersion.split('.').fold(0) { code, part -> code * 100 + part.toInt() }
        versionName = girensVersion
        ndk { abiFilters += (System.getenv("GIRENS_ABIS") ?: "arm64-v8a").split(' ') }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            // Until there is a key of its own: installable, not publishable.
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures { compose = true }

    sourceSets["main"].kotlin.directories += "src/generated/kotlin"

    packaging {
        // libmpv and the core both come with the C++ runtime.
        jniLibs.pickFirsts += "**/libc++_shared.so"
    }
}

// The Rust core and its Kotlin face, before anything is compiled.
val buildCore = tasks.register<Exec>("buildCore") {
    workingDir = rootProject.projectDir
    commandLine("sh", "build-core.sh")
}
tasks.named("preBuild") { dependsOn(buildCore) }

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-core")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.11.1")
    implementation("androidx.browser:browser:1.10.0")
    implementation("androidx.core:core-ktx:1.20.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")
    // The generated bindings call the core through JNA.
    implementation("net.java.dev.jna:jna:5.19.1@aar")
    // libmpv and FFmpeg; the same version as in `build-core.sh`.
    implementation("dev.jdtech.mpv:libmpv:1.1.0")
    implementation("org.rustls:rustls-platform-verifier:${lockedVersion("rustls-platform-verifier-android")}")
}
