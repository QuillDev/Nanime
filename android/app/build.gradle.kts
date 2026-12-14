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
val requestedAbi = providers.gradleProperty("abi").orNull

// Resolve Rune's locked Android Kotlin host from Cargo metadata when -PruneSources is not passed.
val runeSources = providers.gradleProperty("runeSources").orElse(
    providers.exec {
        workingDir = rootProject.projectDir.resolve("../clients")
        commandLine("cargo", "metadata", "--locked", "--format-version", "1")
    }.standardOutput.asText.map { metadata ->
        val root = groovy.json.JsonSlurper().parseText(metadata) as Map<*, *>
        val packages = root["packages"] as List<*>
        val manifest = packages
            .filterIsInstance<Map<*, *>>()
            .firstOrNull { it["name"] == "rune" }
            ?.get("manifest_path") as? String
            ?: error("Could not locate the locked rune crate in clients/Cargo.lock. Pass -PruneSources=<path>.")
        file(manifest).parentFile.resolve("android/src/main/java").absolutePath
    },
).get()

android {
    namespace = "dev.nanime.android"
    compileSdk = 37

    defaultConfig {
        applicationId = "dev.nanime.android"
        minSdk = 29
        targetSdk = 37
        versionCode = releaseVersionCode
        versionName = releaseVersionName
        if (!requestedAbi.isNullOrBlank()) {
            ndk { abiFilters += requestedAbi }
        }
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
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release")
        }
        debug {
            applicationIdSuffix = ".debug"
        }
    }

    sourceSets {
        named("main") {
            kotlin.directories.add(runeSources)
            assets.directories.add("../../clients/assets/startup")
        }
        named("debug") {
            jniLibs.directories.add("build/native/debug")
            assets.directories.add("build/sample")
        }
        named("release") {
            jniLibs.directories.add("build/native/release")
        }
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
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.media3.exoplayer)
    implementation(libs.androidx.media3.exoplayer.hls)
    implementation(libs.androidx.media3.datasource.okhttp)
    implementation(libs.okhttp)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.kotlinx.serialization.json)

    testImplementation(libs.junit)
    testImplementation(libs.okhttp.mockwebserver)
}
