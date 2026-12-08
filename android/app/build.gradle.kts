plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "app.audiophile"
    compileSdk = 37

    defaultConfig {
        applicationId = "app.audiophile"
        minSdk = 26
        targetSdk = 37
        versionCode = 1
        versionName = "0.6.1"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }

    buildFeatures { compose = true }

    buildTypes {
        // R6.8: o build de medida (partida a frio, rolagem) assinado com a chave de depuração
        release {
            // R7.14: R8 encolhe e ofusca o Kotlin; as regras de JNA/UniFFI e Tasker ficam em proguard-rules.pro
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    // UnstableApi do Media3 é só um aviso do lint; o lint de release não barra o build
    lint { checkReleaseBuilds = false }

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
    // R6.2: o player (as mesmas versões do Auxio Plus, já no cache do Gradle)
    implementation("androidx.media3:media3-exoplayer:1.11.1")
    implementation("androidx.media3:media3-session:1.11.1")
    // R6.5: ler o QR do PC e sincronizar em segundo plano com restrições
    implementation("androidx.camera:camera-camera2:1.4.2")
    implementation("androidx.camera:camera-lifecycle:1.4.2")
    implementation("androidx.camera:camera-view:1.4.2")
    implementation("com.google.zxing:core:3.5.3")
    implementation("androidx.work:work-runtime-ktx:2.10.1")
    // R6.6: ações do Tasker (a mesma biblioteca do Auxio Plus)
    implementation("com.joaomgcd:taskerpluginlibrary:0.4.10")
}
