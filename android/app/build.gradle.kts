plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

// Where scripts/build-android-core.sh writes libneon_core.so per ABI (its
// default out-dir). Pass -PneonCoreJniLibs=<dir> to use another build.
val neonCoreJniLibs: String = providers.gradleProperty("neonCoreJniLibs")
    .getOrElse(rootDir.resolve("../src-tauri/target/android/jniLibs").path)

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
        versionCode = 1
        versionName = "0.1.0"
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

    buildTypes {
        release {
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

    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.material.icons.core)
    debugImplementation(libs.androidx.compose.ui.tooling)

    implementation(libs.kotlinx.coroutines.android)

    // The UniFFI bindings load libneon_core.so through JNA (its Android AAR
    // carries JNA's own native part).
    "realImplementation"(variantOf(libs.jna) { artifactType("aar") })

    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
}
