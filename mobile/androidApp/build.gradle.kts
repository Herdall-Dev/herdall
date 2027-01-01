import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.androidApplication)
    alias(libs.plugins.kotlinAndroid)
    alias(libs.plugins.kotlinCompose)
}

android {
    namespace = "dev.herdall.android"
    compileSdk = 36

    defaultConfig {
        applicationId = "dev.herdall.android"
        minSdk = 29
        targetSdk = 36
        versionCode = (System.getenv("HERDALL_ANDROID_VERSION_CODE")?.toIntOrNull()) ?: 24
        versionName = System.getenv("HERDALL_VERSION")?.removePrefix("v")?.ifBlank { null } ?: "1.6.0"
    }

    val keystorePath = System.getenv("HERDALL_ANDROID_KEYSTORE_PATH")?.takeIf { it.isNotBlank() }
    val keystoreFile = keystorePath?.let { file(it) }?.takeIf { it.exists() }

    signingConfigs {
        if (keystoreFile != null) {
            create("release") {
                storeFile = keystoreFile
                storePassword = System.getenv("HERDALL_ANDROID_KEYSTORE_PASSWORD") ?: ""
                keyAlias = System.getenv("HERDALL_ANDROID_KEY_ALIAS") ?: ""
                keyPassword = System.getenv("HERDALL_ANDROID_KEY_PASSWORD") ?: ""
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
            if (keystoreFile != null) {
                signingConfig = signingConfigs.getByName("release")
            }
        }
    }

    buildFeatures {
        compose = true
    }

    lint {
        disable += "NullSafeMutableLiveData"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

dependencies {
    implementation(project(":shared"))

    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.navigation.compose)
    implementation(libs.kotlinx.coroutines.android)

    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.graphics)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.material.icons.extended)
    debugImplementation(libs.androidx.compose.ui.tooling)

    implementation(libs.androidx.camera.core)
    implementation(libs.androidx.camera.camera2)
    implementation(libs.androidx.camera.lifecycle)
    implementation(libs.androidx.camera.view)
    implementation(libs.mlkit.barcode.scanning)
    implementation(libs.firebase.messaging)
    implementation(libs.firebase.crashlytics)

    testImplementation(kotlin("test-junit"))
}

if (file("google-services.json").exists()) {
    apply(plugin = "com.google.gms.google-services")
    // Names the build, and uploads the R8 mapping of release builds so crash reports are readable.
    apply(plugin = "com.google.firebase.crashlytics")
}
