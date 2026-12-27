package app.audiophile.bancada

import android.content.ComponentName
import android.content.Intent
import android.os.Looper
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaSessionService
import app.audiophile.Registro
import app.audiophile.Aplicacao
import app.audiophile.Principal
import app.audiophile.estado
import app.audiophile.tocar.ServicoTocador
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.io.File
import java.util.concurrent.TimeUnit

/** O trabalho de um processo: o cenário (a tela, o idioma, os dados) e os casos. Quem escreve é `tools/dev/bancada-celular.py`. */
private val trabalho by lazy { JSONObject(File(System.getProperty("bancada.trabalho")!!).readText()) }

/** No aparelho o provedor do androidx.startup liga o WorkManager antes do app; o Robolectric só o liga depois. */
class AplicacaoDeTeste : Aplicacao() {
    override fun onCreate() {
        androidx.work.WorkManager.initialize(this, androidx.work.Configuration.Builder().build())
        trabalho.optString("perfil").takeIf { it.isNotEmpty() }?.let { File(it, "files").copyRecursively(filesDir, overwrite = true) }
        val e = getSharedPreferences("configuracoes", MODE_PRIVATE).edit()
        val p = trabalho.optJSONObject("prefs") ?: JSONObject()
        for (k in p.keys()) when (val v = p.get(k)) {
            is Boolean -> e.putBoolean(k, v)
            is Int -> e.putInt(k, v)
            is Double -> e.putFloat(k, v.toFloat())
            else -> e.putString(k, v.toString())
        }
        // a primeira pasta recebe o que chega do PC, e é só deste processo; a música do perfil é de todos
        val minha = File(dataDir, "musica").apply { mkdirs() }
        e.putString("pastas", listOf(minha.absolutePath, File(trabalho.getString("perfil"), "musica").absolutePath).joinToString("\n"))
        e.commit()
        // a parte nativa do Robolectric se inicia na primeira vez que alguém a usa: em duas linhas de uma vez, ela aborta
        android.graphics.Bitmap.createBitmap(1, 1, android.graphics.Bitmap.Config.ARGB_8888).copyPixelsToBuffer(java.nio.ByteBuffer.allocateDirect(4))
        val fora = File(dataDir, "fora").apply { mkdirs() }
        org.robolectric.shadows.ShadowEnvironment.addExternalDir(fora.absolutePath)
        shadowOf(this).grantPermissions(android.Manifest.permission.READ_MEDIA_AUDIO, android.Manifest.permission.POST_NOTIFICATIONS)
        app.audiophile.tocar.ganchosDoSom = object : app.audiophile.tocar.GanchosDoSom {
            override val semLeitores = true
            override fun fabrica(dentro: androidx.media3.exoplayer.mediacodec.MediaCodecAdapter.Factory) = dentro
            override fun saida(dentro: androidx.media3.exoplayer.audio.AudioSink) = dentro
        }
        app.audiophile.redeDoAparelho = uniffi.audiophile_nucleo.RedeAparelho.LOOPBACK
        super.onCreate()
    }
}

class PalcoJvm(override val saida: File, private val tela: org.robolectric.android.controller.ActivityController<Principal>) : Palco {
    private val fios = Thread.getAllStackTraces().keys

    override fun <T> naTela(f: () -> T): T = f()

    override fun andar(ms: Long) {
        var falta = ms
        while (falta > 0) {
            val t = minOf(falta, 16)
            shadowOf(Looper.getMainLooper()).idleFor(t, TimeUnit.MILLISECONDS)
            falta -= t
        }
    }

    /** O relógio da tela é da bancada, o das tarefas em segundo plano não: enquanto uma trabalha, dá tempo de verdade a ela. */
    private var folha: android.graphics.Bitmap? = null

    override fun desenhar() {
        for (v in Olho.janelas()) {
            val f = folha?.takeIf { it.width >= v.width && it.height >= v.height } ?: android.graphics.Bitmap.createBitmap(v.width, v.height, android.graphics.Bitmap.Config.ARGB_8888).also { folha = it }
            v.draw(android.graphics.Canvas(f))
        }
    }

    override fun imagem(): android.graphics.Bitmap? {
        desenhar()
        return folha
    }

    private var deitado = false

    override fun girar() {
        deitado = !deitado
        RuntimeEnvironment.setQualifiers(if (deitado) "+land" else "+port")
        tela.configurationChange(RuntimeEnvironment.getApplication().resources.configuration)
        andar(200)
    }

    override fun foto(f: File) {
        val v = Olho.janelas().last()
        val b = android.graphics.Bitmap.createBitmap(v.width, v.height, android.graphics.Bitmap.Config.ARGB_8888)
        v.draw(android.graphics.Canvas(b))
        f.outputStream().use { b.compress(android.graphics.Bitmap.CompressFormat.PNG, 90, it) }
    }

    /** O relógio da tela é da bancada, o das tarefas em segundo plano não: enquanto uma trabalha, dá tempo de verdade a ela. */
    override fun ocupado(): Boolean {
        for (i in 0 until 40) {
            val b = Thread.getAllStackTraces().any { (t, s) ->
                t !in fios && t.name.startsWith("DefaultDispatcher") && t.state == Thread.State.RUNNABLE && s.any { it.className.startsWith("app.audiophile") || it.className.startsWith("uniffi") }
            }
            if (!b) return i > 0
            Thread.sleep(3)
        }
        return true
    }
}

@UnstableApi
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], application = AplicacaoDeTeste::class)
class Rodar {
    @Test
    fun casos() {
        val t = trabalho
        val saida = File(t.getString("saida")).apply { mkdirs() }
        val fora = File(saida, "casos.jsonl")
        fun dizer(j: JSONObject) = fora.appendText(j.toString() + "\n")
        val t0 = System.nanoTime()
        RuntimeEnvironment.setQualifiers(t.getString("tela"))
        RuntimeEnvironment.setFontScale(t.optDouble("letra", 1.0).toFloat())
        // um quadro a cada 16 ms, só quando a bancada anda: uma animação sem fim não pode prender o relógio
        org.robolectric.shadows.ShadowChoreographer.setPaused(true)
        org.robolectric.shadows.ShadowChoreographer.setFrameDelay(java.time.Duration.ofMillis(16))
        val app = RuntimeEnvironment.getApplication()
        val servico = Robolectric.buildService(ServicoTocador::class.java).create().get()
        shadowOf(app).setComponentNameAndServiceForBindService(ComponentName(app, ServicoTocador::class.java), servico.onBind(Intent(MediaSessionService.SERVICE_INTERFACE)))
        val tela = Robolectric.buildActivity(Principal::class.java).setup()
        val palco = PalcoJvm(saida, tela)
        val m = Motor(palco)
        var espera = 0
        while (estado.colecao == null && espera++ < 600) {
            palco.andar(16)
            Thread.sleep(10)
        }
        m.assentar()
        dizer(JSONObject().put("pronto", (System.nanoTime() - t0) / 1_000_000).put("faixas", estado.colecao?.faixas?.size ?: -1))
        t.optJSONArray("textos")?.let { dizer(larguras(it, app)) }
        val casos: JSONArray = t.getJSONArray("casos")
        val registro = Colhedor(File(app.filesDir, "logs"), File(saida, "registro.txt"))
        for (i in 0 until casos.length()) {
            val c = casos.getString(i)
            dizer(JSONObject().put("comecou", c))
            val r = m.caso(c)
            registro.colher()
            dizer(r)
            // depois de uma queda o Compose não se recompõe mais: o resto fica para outro processo
            if (r.has("panico")) break
            if (estado.pc.info == null && t.optBoolean("pareado")) {
                dizer(JSONObject().put("recomecar", "o PC foi esquecido"))
                break
            }
        }
        // o que a última tela deixou andando tem 10 s de verdade para acabar; o que sobrar, o juiz reprova
        registro.colher()
        for (i in 0 until 100) {
            if (registro.andando().isEmpty()) break
            palco.andar(100)
            Thread.sleep(100)
            registro.colher()
        }
        Registro.i("bancada.acabou")
        registro.colher()
        dizer(JSONObject().put("fim", true))
        Runtime.getRuntime().halt(0)
    }
}

/** O registro do app gira em dois arquivos: guarda tudo num só, na ordem. */
class Colhedor(private val logs: File, private val fora: File) {
    private var li = 0L
    private var cabeca = ""

    /** As ações que disseram "andando" e ainda não disseram no que deram. */
    fun andando(): Set<String> {
        val abertas = LinkedHashSet<String>()
        if (fora.exists()) fora.forEachLine { l ->
            val op = OP.find(l)?.value
            if (op != null && RES.containsMatchIn(l)) if ("res=andando" in l) abertas += op else abertas -= op
        }
        return abertas
    }

    private companion object {
        val OP = Regex(" op=\\d+")
        val RES = Regex(" res=")
    }

    fun colher() {
        // as linhas esperam um pouco na memória antes de ir ao disco
        uniffi.audiophile_nucleo.trilhaGravar()
        val f = File(logs, "trilha.txt")
        if (!f.exists()) return
        val b = f.readBytes()
        val c = String(b, 0, minOf(b.size, 120))
        // o começo mudou: o arquivo girou, e o resto do anterior está no .1
        if (cabeca.isNotEmpty() && !c.startsWith(cabeca)) {
            File(logs, "trilha.1.txt").takeIf { it.exists() }?.readBytes()?.let { if (it.size > li) fora.appendBytes(it.copyOfRange(li.toInt(), it.size)) }
            li = 0
        }
        cabeca = c
        fora.appendBytes(b.copyOfRange(li.toInt(), b.size))
        li = b.size.toLong()
    }
}
