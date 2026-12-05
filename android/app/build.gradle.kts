plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "app.audiophile.prova5"
    compileSdk = 37

    defaultConfig {
        applicationId = "app.audiophile.prova5"
        minSdk = 26
        targetSdk = 37
        versionCode = 1
        versionName = "0.0.1-prova5"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }

    buildFeatures { compose = true }

    // As bibliotecas do núcleo já vêm sem símbolos (tools/android/dentro.sh).
    packaging { jniLibs { keepDebugSymbols += "**/libaudiophile_nucleo.so" } }
}

dependencies {
    val bom = platform("androidx.compose:compose-bom:2026.09.00")
    implementation(bom)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")
    // UniFFI fala com o Rust por JNA
    implementation("net.java.dev.jna:jna:5.19.1@aar")
}
