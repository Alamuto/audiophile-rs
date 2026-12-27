import java.util.concurrent.Callable
import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// L2 (docs/SHIP.md): a chave de lançamento mora fora do repositório. No Docker ela entra em /assinatura
// (tools/android/docker.sh); fora dele, AUDIOPHILE_ASSINATURA aponta a pasta. Sem ela o release falha: assinado
// com a de depuração, ele não atualiza por cima do oficial. Só para medir, -Pmedida aceita a de depuração.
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
        versionCode = 20602
        versionName = "2.6.2"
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
            signingConfig = signingConfigs.getByName(if (assinatura.isNotEmpty()) "lancamento" else "debug")
            // nenhum celular usa a x86_64, e ela é metade do APK. O emulador precisa dela: -Pemulador
            // (tools/android/docker.sh release-emulador), num APK que não se distribui
            ndk { abiFilters += if (project.hasProperty("emulador")) listOf("arm64-v8a", "x86_64") else listOf("arm64-v8a") }
        }
    }

    // A bancada no aparelho (docs/BANCADA-CELULAR.md): outro pacote, ao lado do app, com o canal dentro. Só existe com
    // -Pbancada; o build do app publicado não conhece este tipo (tools/dev/sem-bancada-no-pacote.py)
    if (project.hasProperty("bancada")) {
        buildTypes.create("bancada") {
            initWith(buildTypes.getByName("debug"))
            applicationIdSuffix = ".bancada"
            matchingFallbacks += "debug"
        }
        sourceSets.getByName("bancada") {
            kotlin.directories += listOf("src/bancada/java", "src/bancadaEmulador/java")
            manifest.srcFile("src/bancadaEmulador/AndroidManifest.xml")
        }
        // a prova de som que a pessoa instala no celular dela: os sons gerados vão dentro (-Psons=PASTA)
        buildTypes.create("prova") {
            initWith(buildTypes.getByName("debug"))
            applicationIdSuffix = ".prova"
            matchingFallbacks += "debug"
        }
        sourceSets.getByName("prova") {
            kotlin.directories += listOf("src/bancada/java", "src/bancadaEmulador/java", "src/bancadaProva/java")
            manifest.srcFile("src/bancadaProva/AndroidManifest.xml")
            project.findProperty("sons")?.let { assets.directories += it.toString() }
        }
    }

    // UnstableApi do Media3 é só um aviso do lint; o lint de release não barra o build
    lint { checkReleaseBuilds = false }

    testOptions {
        unitTests {
            // a bancada na JVM desenha as telas de verdade
            isIncludeAndroidResources = project.hasProperty("bancada")
        }
    }

    // As bibliotecas do núcleo já vêm sem símbolos (tools/android/dentro.sh).
    packaging { jniLibs { keepDebugSymbols += "**/libaudiophile_nucleo.so" } }
}

gradle.taskGraph.whenReady {
    if (assinatura.isEmpty() && !project.hasProperty("medida") && allTasks.any { it.project == project && it.name == "packageRelease" }) {
        throw GradleException("Sem a chave de lançamento em $pastaAssinatura: o release não sai com a de depuração (só para medir: -Pmedida)")
    }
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
    testImplementation("junit:junit:4.13.2")
    // a bancada do celular na JVM (docs/BANCADA-CELULAR.md): nada disto vai no APK
    if (project.hasProperty("bancada")) {
        testImplementation("org.robolectric:robolectric:4.18.1")
        testImplementation("androidx.media3:media3-test-utils-robolectric:1.11.1")
        testImplementation("net.java.dev.jna:jna:5.19.1")
    }
}

// A bancada na JVM (docs/BANCADA-CELULAR.md) roda o JUnit direto, um processo por fatia: aqui só se compila e se diz o classpath.
if (project.hasProperty("bancada")) {
    android.sourceSets.getByName("test").kotlin.directories += listOf("src/bancada/java", "src/bancadaJvm/java")
    tasks.register("classpathDaBancada") {
        val t = tasks.named<Test>("testDebugUnitTest")
        dependsOn("generateDebugUnitTestConfig", Callable { t.get().classpath })
        doLast { File("/saida/classpath.txt").writeText(t.get().classpath.asPath) }
    }
}
