import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

val tauriProperties = Properties().apply {
    val propFile = file("tauri.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

android {
    compileSdk = 36
    namespace = "com.dubba.ai.usage.tracker"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "com.dubba.ai.usage.tracker"
        minSdk = 24
        targetSdk = 36
        versionCode = tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")
        ndk {
            abiFilters.add("arm64-v8a")
        }
    }
    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "false"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
            packaging {
                jniLibs.keepDebugSymbols.add("*/arm64-v8a/*.so")
            }
        }
        getByName("release") {
            isMinifyEnabled = true
            proguardFiles(
                *fileTree(".") { include("**/*.pro") }
                    .plus(getDefaultProguardFile("proguard-android-optimize.txt"))
                    .toList().toTypedArray()
            )
        }
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
    buildFeatures {
        buildConfig = true
    }
}

rust {
    rootDirRel = "../../../"
}

// The build script (src-tauri/build/android_patches.rs) patches the Kotlin that wry generates: the
// app's commands and the camera answer the app's own page only, not a sign-in page in the same
// WebView. wry writes its original text back when it is compiled again, so an app is never built
// from files without the patches.
tasks.withType<org.jetbrains.kotlin.gradle.tasks.KotlinCompile>().configureEach {
    val generated = file("src/main/java/com/dubba/ai/usage/tracker/generated")
    doFirst {
        for ((name, patch) in listOf(
            "RustWebView.kt" to "installIpcListener()",
            "RustWebChromeClient.kt" to "isAppPermissionOrigin(request.origin)",
        )) {
            val source = File(generated, name)
            if (source.exists() && !source.readText().contains(patch)) {
                throw GradleException("$name is missing its security patch ($patch). Run the build again.")
            }
        }
    }
}

dependencies {
    implementation("androidx.webkit:webkit:1.14.0")
    // Custom Tabs for the Claude, ChatGPT and Antigravity sign-in (SignInTab.kt).
    implementation("androidx.browser:browser:1.9.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    // Periodic refresh while the app is closed (BackgroundRefreshWorker.kt).
    implementation("androidx.work:work-runtime:2.10.2")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = "tauri.build.gradle.kts")