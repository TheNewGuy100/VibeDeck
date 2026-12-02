plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    compileSdk = 36
    namespace = "com.vibedeck.devicelinklab"
    defaultConfig {
        // Another app to Android, beside VibeDeck and VibeDeck Dev.
        applicationId = "com.vibedeck.devicelinklab"
        minSdk = 24
        targetSdk = 36
        versionCode = 1
        versionName = "0.0.0"
    }
    buildTypes {
        getByName("debug") {
            isDebuggable = true
        }
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
}

// No dependencies on purpose: only what Android itself offers (NsdManager, sockets), so the lab measures that.
