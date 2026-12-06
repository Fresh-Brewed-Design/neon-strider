import java.util.Properties

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

// Where scripts/build-android-core.sh writes libneon_core.so per ABI (its
// default out-dir). Pass -PneonCoreJniLibs=<dir> to use another build.
val neonCoreJniLibs: String = providers.gradleProperty("neonCoreJniLibs")
    .getOrElse(rootDir.resolve("../src-tauri/target/android/jniLibs").path)

// The built-in Firebase project for DATA_HAVEN (#556), from build-time config
// like the desktop's NEON_STRIDER_* variables: a Gradle property (-P or
// ~/.gradle/gradle.properties), else android/local.properties, else the
// environment. Never committed; with none set the app builds and DATA_HAVEN
// offers only a project of your own (docs/android.md).
val localProps = Properties().apply {
    rootDir.resolve("local.properties").takeIf { it.exists() }?.reader()?.use { load(it) }
}

fun buildValue(name: String): String =
    providers.gradleProperty(name).orNull
        ?: localProps.getProperty(name)
        ?: providers.environmentVariable(name).orNull
        ?: ""

// The release version (#562): release.yml passes -PneonVersion=<the tag without
// its v>. versionCode is major * 1,000,000 + minor * 1,000 + patch, so each
// release installs over the one before. Without it, local builds stay 0.1.0 (1).
val neonVersion: String? = providers.gradleProperty("neonVersion").orNull
val neonVersionCode: Int? = neonVersion?.let { version ->
    val parts = Regex("""(\d+)\.(\d+)\.(\d+)""").matchEntire(version)?.destructured?.toList()?.map { it.toInt() }
    if (parts == null || parts[0] > 2000 || parts[1] > 999 || parts[2] > 999) {
        throw GradleException("neonVersion must be MAJOR.MINOR.PATCH (minor and patch under 1000), not '$version'")
    }
    parts[0] * 1_000_000 + parts[1] * 1_000 + parts[2]
}

// The upload key that signs release APKs (#562), read like the build values
// below: the keystore's path in NEON_STRIDER_KEYSTORE, its alias and password in
// ANDROID_KEY_ALIAS and ANDROID_KEY_PASSWORD (ANDROID_KEYSTORE_PASSWORD only when
// the store's password differs from the key's). Without a keystore a release
// build comes out unsigned. Never committed.
val releaseKeystore: String = buildValue("NEON_STRIDER_KEYSTORE")

/** A Kotlin string literal for BuildConfig. */
fun quoted(value: String): String = "\"" + value.replace("\\", "\\\\").replace("\"", "\\\"") + "\""

android {
    namespace = "com.freshbreweddesign.neonstrider"
    // API 37.2, the newest stable SDK (AGP 9.5 supports up to 37). Compose
    // 1.13 needs 37.1 or later to compile against.
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        applicationId = "com.freshbreweddesign.neonstrider"
        // Health Connect, a later step, needs API 28 or later.
        minSdk = 28
        targetSdk = 37
        versionCode = neonVersionCode ?: 1
        versionName = neonVersion ?: "0.1.0"

        buildConfigField("String", "FIREBASE_PROJECT_ID", quoted(buildValue("NEON_STRIDER_FIREBASE_PROJECT_ID")))
        buildConfigField("String", "FIREBASE_API_KEY", quoted(buildValue("NEON_STRIDER_FIREBASE_API_KEY")))
        buildConfigField("String", "FIRESTORE_DATABASE_ID", quoted(buildValue("NEON_STRIDER_FIRESTORE_DATABASE_ID")))
        // The built-in project's Web OAuth client: Credential Manager's
        // serverClientId, the audience of the Google ID token Firebase takes.
        buildConfigField("String", "GOOGLE_WEB_CLIENT_ID", quoted(buildValue("NEON_STRIDER_GOOGLE_WEB_CLIENT_ID")))
    }

    flavorDimensions += "engine"
    productFlavors {
        // Fake snapshots in Kotlin: no native library, no treadmill. For Compose
        // previews and tools that can't build Rust. Installs beside the real app.
        create("mock") {
            dimension = "engine"
            applicationIdSuffix = ".mock"
            versionNameSuffix = "-mock"
        }
        // The shared Rust engine (neon-core) through its UniFFI Kotlin bindings.
        create("real") {
            dimension = "engine"
        }
    }

    sourceSets {
        getByName("real") {
            jniLibs.directories.add(neonCoreJniLibs)
        }
    }

    signingConfigs {
        if (releaseKeystore.isNotEmpty()) {
            create("release") {
                storeFile = file(releaseKeystore)
                keyAlias = buildValue("ANDROID_KEY_ALIAS")
                keyPassword = buildValue("ANDROID_KEY_PASSWORD")
                storePassword = buildValue("ANDROID_KEYSTORE_PASSWORD").ifEmpty { buildValue("ANDROID_KEY_PASSWORD") }
            }
        }
    }

    buildTypes {
        release {
            signingConfig = signingConfigs.findByName("release")
            isMinifyEnabled = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    testOptions {
        // Robolectric renders the previews with the app's fonts and resources.
        unitTests.isIncludeAndroidResources = true
    }
}

// Screenshots of the Compose previews (#563): `-Pscreenshots` renders them to
// app/build/screenshots with Robolectric and Roborazzi. Without it the
// screenshot tests skip, so a plain test run stays quick.
tasks.withType<Test>().configureEach {
    val record = providers.gradleProperty("screenshots").isPresent
    systemProperty("roborazzi.test.record", record.toString())
    systemProperty("neonstrider.screenshots", record.toString())
    systemProperty("neonstrider.screenshotDir", layout.buildDirectory.dir("screenshots").get().asFile.path)
}

// A real build without the native library compiles, but the app stops at
// launch. Say so early rather than leave it to the phone.
if (!file(neonCoreJniLibs).resolve("arm64-v8a/libneon_core.so").exists()) {
    logger.warn(
        "neon-core: no libneon_core.so under $neonCoreJniLibs. " +
            "Run scripts/build-android-core.sh before installing a real build.",
    )
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.activity.compose)
    // Raises the Fragment a dependency brings in to one the ActivityResult
    // permission requests work with (lint's InvalidFragmentVersionForActivityResult).
    implementation(libs.androidx.fragment)

    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.material.icons.core)
    // Window size classes: the navigation rail and two-pane Live on wide windows.
    implementation(libs.androidx.compose.material3.adaptive)
    // The Android 12 splash screen, on every supported version.
    implementation(libs.androidx.core.splashscreen)
    debugImplementation(libs.androidx.compose.ui.tooling)

    implementation(libs.kotlinx.coroutines.android)

    // DATA_HAVEN (#556): Google sign-in and the PC's QR code. BIO_FEED (#557):
    // Health Connect. The mock flavor carries them too but fakes what they do.
    implementation(libs.androidx.credentials)
    implementation(libs.androidx.credentials.play.services)
    implementation(libs.googleid)
    implementation(libs.play.services.code.scanner)
    implementation(libs.androidx.health.connect)
    // The home screen widgets (#564).
    implementation(libs.androidx.glance.appwidget)
    implementation(libs.androidx.glance.material3)
    // Strava's pass after a walk with the app closed (#582); the mock fakes it.
    "realImplementation"(libs.androidx.work.runtime)

    // The UniFFI bindings load libneon_core.so through JNA (its Android AAR
    // carries JNA's own native part).
    "realImplementation"(variantOf(libs.jna) { artifactType("aar") })

    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    // Rendering the previews to PNG (mock flavor, tests only).
    "testMockImplementation"(libs.robolectric)
    "testMockImplementation"(libs.roborazzi)
    "testMockImplementation"(libs.roborazzi.compose)
    "testMockImplementation"(platform(libs.androidx.compose.bom))
    "testMockImplementation"(libs.androidx.compose.ui.test.junit4)
    debugImplementation(libs.androidx.compose.ui.test.manifest)
}
