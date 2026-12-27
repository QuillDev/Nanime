plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.serialization)
}

android {
    namespace = "dev.nanime.android"
    compileSdk = 37

    val abi = providers.gradleProperty("nanimeAbi").getOrElse("arm64-v8a")
    defaultConfig {
        applicationId = "dev.nanime.android"
        minSdk = if (abi == "armeabi-v7a") 30 else 29
        targetSdk = 37
        versionCode = 1
        versionName = "0.0.0"
        ndk { abiFilters += abi }
    }

    buildFeatures { buildConfig = true }

    buildTypes {
        debug { applicationIdSuffix = ".blood" }
    }

    sourceSets {
        named("main") {
            // Sign-in, pairing, updates and the startup sign are the ones the Rune app uses.
            kotlin.directories.add("build/shared")
            java.directories.add("../../blood/nako-native/android-view/src")
            java.directories.add("../../blood/nako-native/platform/android/stream/src")
            jniLibs.directories.add("../../blood/android/build/lib")
            res.directories.add("../../android/app/src/main/res")
            assets.directories.add("../../clients/assets/startup")
            assets.directories.add("../../blood/android/fonts")
        }
        named("debug") { assets.directories.add("build/sample") }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

val shared = tasks.register<Sync>("shareSources") {
    from("../../android/app/src/main/kotlin") {
        include("**/update/*.kt", "**/LocalPairing.kt", "**/ServerOrigin.kt", "**/Session.kt", "**/Startup.kt")
    }
    into(layout.buildDirectory.dir("shared"))
}
tasks.named("preBuild") { dependsOn(shared) }

kotlin { jvmToolchain(21) }

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.media3.exoplayer)
    implementation(libs.androidx.media3.exoplayer.hls)
    implementation(libs.androidx.media3.datasource.okhttp)
    implementation(libs.okhttp)
    implementation(libs.ass.kt)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.kotlinx.serialization.json)
}
