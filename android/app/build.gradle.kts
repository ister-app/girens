plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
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
        // A build for a store counts on by itself (`GIRENS_VERSION_CODE`).
        versionCode = System.getenv("GIRENS_VERSION_CODE")?.toInt()
            ?: girensVersion.split('.').fold(0) { code, part -> code * 100 + part.toInt() }
        versionName = girensVersion
        ndk { abiFilters += (System.getenv("GIRENS_ABIS") ?: "arm64-v8a").split(' ') }
    }

    // The key a release is signed with is not in the repository: the
    // pipeline hands it over. Without it the build is installable, not
    // publishable.
    val keystore: String? = System.getenv("GIRENS_KEYSTORE")
    signingConfigs {
        if (keystore != null) {
            create("release") {
                storeFile = file(keystore)
                storePassword = System.getenv("GIRENS_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("GIRENS_KEY_ALIAS")
                keyPassword = System.getenv("GIRENS_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            // Smaller and a good deal faster: what is not used goes, the rest is optimised.
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.getByName(if (keystore != null) "release" else "debug")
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
    // Runs the backup of photos when the app is not on screen.
    implementation("androidx.work:work-runtime-ktx:2.12.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")
    // The generated bindings call the core through JNA.
    implementation("net.java.dev.jna:jna:5.19.1@aar")
    // Draws the code a television shows to sign in with on a phone.
    implementation("com.google.zxing:core:3.6.0")
    // The player of Android, beside mpv: it hands the video of the decoder
    // of the device straight to the screen.
    implementation("androidx.media3:media3-exoplayer:1.11.2")
    implementation("androidx.media3:media3-exoplayer-hls:1.11.2")
    implementation("androidx.media3:media3-exoplayer-dash:1.11.2")
    // libmpv and FFmpeg; the same version as in `build-core.sh`.
    implementation("dev.jdtech.mpv:libmpv:1.1.0")
}
