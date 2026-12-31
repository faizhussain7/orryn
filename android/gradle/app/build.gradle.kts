plugins {
    id("com.android.application")
}

android {
    namespace = "com.mfhapps.orryn"
    compileSdk = 36

    defaultConfig {
        applicationId = "com.mfhapps.orryn"
        minSdk = 31
        targetSdk = 36
        versionCode = 49
        versionName = "7.5.0"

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
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
    }

    sourceSets {
        getByName("main").assets.srcDir("../../../browser/web")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation("com.google.mlkit:text-recognition:16.0.1")
    implementation("androidx.webkit:webkit:1.14.0")
}

tasks.matching { it.name == "minifyReleaseWithR8" }.configureEach {
    doLast {
        val kept = layout.buildDirectory.file("outputs/mapping/release/seeds.txt").get().asFile.readLines().toSet()
        listOf(
            "com.google.mlkit.common.internal.CommonComponentRegistrar",
            "com.google.mlkit.vision.common.internal.VisionCommonRegistrar",
            "com.google.mlkit.vision.text.internal.TextRegistrar"
        ).forEach {
            check("$it: ${it.substringAfterLast('.')}()" in kept) { "$it cannot be started in this build, so scans could not be read" }
        }
    }
}

tasks.named("preBuild") {
    doFirst {
        check(file("src/main/java/dev/rune/RuneActivity.kt").exists()) {
            "Run scripts/package-android-libs.sh first: it copies the Rune host and builds the native library."
        }
    }
}
