plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.serialization)
}

// CI passes a monotonically increasing build number so every published APK is
// an upgrade over the last; local builds stay at 1.
val releaseVersionCode = providers.environmentVariable("NANIME_ANDROID_VERSION_CODE").orElse("1").get().toInt()
// The release tag (android-v1.2.3) names the version; local builds are 0.0.0.
val releaseVersionName = providers.environmentVariable("NANIME_ANDROID_VERSION_NAME").orElse("0.0.0").get()
val keystorePath = providers.environmentVariable("NANIME_ANDROID_KEYSTORE").orNull
val debugAbi = providers.gradleProperty("nanimeAbi").getOrElse("arm64-v8a")

android {
    namespace = "dev.nanime.android"
    compileSdk = 37

    defaultConfig {
        applicationId = "dev.nanime.android"
        minSdk = 30
        targetSdk = 37
        versionCode = releaseVersionCode
        versionName = releaseVersionName
    }

    buildFeatures {
        buildConfig = true
    }

    signingConfigs {
        if (keystorePath != null) {
            create("release") {
                storeFile = file(keystorePath)
                storePassword = providers.environmentVariable("NANIME_ANDROID_KEYSTORE_PASSWORD").get()
                keyAlias = providers.environmentVariable("NANIME_ANDROID_KEY_ALIAS").get()
                keyPassword = providers.environmentVariable("NANIME_ANDROID_KEY_PASSWORD").get()
            }
        }
    }

    buildTypes {
        release {
            ndk { abiFilters += setOf("arm64-v8a", "armeabi-v7a") }
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release")
        }
        debug {
            ndk { abiFilters += debugAbi }
            applicationIdSuffix = ".debug"
        }
    }

    sourceSets {
        named("main") {
            java.directories.add("../../blood/nako-native/platform/android/view/src")
            java.directories.add("../../blood/nako-native/platform/android/stream/src")
            jniLibs.directories.add("../../blood/android/build/lib")
            assets.directories.add("../../blood/assets/startup")
            assets.directories.add("../../blood/android/fonts")
        }
        named("debug") { assets.directories.add("build/sample") }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin {
    jvmToolchain(21)
}

dependencies {
    implementation(libs.androidx.activity)
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.media3.exoplayer)
    implementation(libs.androidx.media3.exoplayer.hls)
    implementation(libs.androidx.media3.datasource.okhttp)
    implementation(libs.okhttp)
    implementation(libs.ass.kt)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.kotlinx.serialization.json)

    testImplementation(libs.junit)
    testImplementation(libs.okhttp.mockwebserver)
}

// A missing ABI would otherwise produce a valid APK that can't start on some TVs.
val checkReleaseLibraries = tasks.register("checkReleaseLibraries") {
    val lib = project.file("../../blood/android/build/lib")
    doLast {
        for (abi in listOf("arm64-v8a", "armeabi-v7a")) {
            for (name in listOf("libnako_host.so", "libnako_native.so")) {
                check(lib.resolve("$abi/$name").length() > 0) {
                    "Missing $abi/$name. Run android/build.sh --release --native-only first."
                }
            }
        }
    }
}
tasks.matching { it.name == "preReleaseBuild" }.configureEach { dependsOn(checkReleaseLibraries) }
