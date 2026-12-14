plugins {
    id("com.android.application") version "9.4.1"
}

android {
    namespace = "dev.nanime.rune.preview"
    compileSdk = 37
    ndkVersion = "29.0.14206865"

    defaultConfig {
        applicationId = "dev.nanime.rune.preview"
        minSdk = 29
        targetSdk = 37
        versionCode = 1
        versionName = "0.1.0-preview"
        ndk { abiFilters += providers.gradleProperty("abi").get() }
    }
    buildFeatures { buildConfig = true }
    sourceSets.named("main") {
        kotlin.directories.add(providers.gradleProperty("runeSources").get())
        jniLibs.directories.add("build/native")
        assets.directories.add("build/sample")
        assets.directories.add("../assets/startup")
        res.directories.add("../../android/app/src/main/res")
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.19.1")
    val media3 = "1.11.1"
    implementation("androidx.media3:media3-exoplayer:$media3")
    implementation("androidx.media3:media3-exoplayer-hls:$media3")
    implementation("androidx.media3:media3-datasource-okhttp:$media3")
    implementation("com.squareup.okhttp3:okhttp:5.5.0")
}
