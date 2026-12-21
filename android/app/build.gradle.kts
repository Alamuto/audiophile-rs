import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// L2 (docs/SHIP.md): a chave de lançamento mora fora do repositório. No Docker ela entra em /assinatura
// (tools/android/docker.sh); fora dele, AUDIOPHILE_ASSINATURA aponta a pasta. Sem ela, o release sai com a
// chave de depuração (serve para medir, não para distribuir).
val pastaAssinatura = file(System.getenv("AUDIOPHILE_ASSINATURA") ?: "/assinatura")
val propsAssinatura = File(pastaAssinatura, "assinatura.properties")
val assinatura = Properties().apply { if (propsAssinatura.isFile) propsAssinatura.inputStream().use { load(it) } }

android {
    namespace = "app.audiophile"
    compileSdk = 37

    defaultConfig {
        applicationId = "app.audiophile"
        minSdk = 26
        targetSdk = 37
        versionCode = 19991
        versionName = "2.0.0-previa.1"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }

    buildFeatures { compose = true }

    signingConfigs {
        if (assinatura.isNotEmpty()) {
            create("lancamento") {
                storeFile = File(pastaAssinatura, assinatura.getProperty("arquivo"))
                storePassword = assinatura.getProperty("senha")
                keyAlias = assinatura.getProperty("alias")
                keyPassword = assinatura.getProperty("senha")
            }
        }
    }

    buildTypes {
        // R6.8: o build de medida (partida a frio, rolagem) assinado com a chave de depuração
        release {
            // R7.14: R8 encolhe e ofusca o Kotlin; as regras de JNA/UniFFI e Tasker ficam em proguard-rules.pro
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = if (assinatura.isNotEmpty()) {
                signingConfigs.getByName("lancamento")
            } else {
                logger.warn("Audiophile: sem a chave de lançamento; o release sai com a chave de depuração")
                signingConfigs.getByName("debug")
            }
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
