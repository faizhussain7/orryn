plugins {
    id("com.android.application")
}

android {
    namespace = "com.mfhapps.orryn"
    compileSdk = 36

    defaultConfig {
        applicationId = "com.mfhapps.orryn"
        minSdk = 26
        targetSdk = 36
        versionCode = 11
        versionName = "0.5.0"

        ndk {
            abiFilters += listOf("arm64-v8a")
        }
    }

    val keystore = System.getenv("ANDROID_KEYSTORE_PATH")
    signingConfigs {
        if (keystore != null) {
            create("release") {
                storeFile = file(keystore)
                storePassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("ANDROID_KEY_ALIAS")
                keyPassword = System.getenv("ANDROID_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            signingConfig = signingConfigs.findByName("release")
            isMinifyEnabled = false
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

tasks.named("preBuild") {
    doFirst {
        check(file("src/main/java/dev/rune/RuneActivity.kt").exists()) {
            "Run scripts/package-android-libs.sh first: it copies the Rune host and builds the native library."
        }
    }
}

dependencies {
    implementation("androidx.browser:browser:1.9.0")
}
