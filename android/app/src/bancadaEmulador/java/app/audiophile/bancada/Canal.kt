package app.audiophile.bancada

import android.app.Activity
import android.app.Application
import android.content.ContentProvider
import android.content.ContentValues
import android.content.pm.ActivityInfo
import android.database.Cursor
import android.graphics.Bitmap
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.net.LocalServerSocket
import android.net.LocalSocket
import android.net.Uri
import android.os.Bundle
import android.os.Debug
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import androidx.media3.common.util.UnstableApi
import app.audiophile.Diagnostico
import app.audiophile.Principal
import app.audiophile.estado
import app.audiophile.enderecosDoPc
import app.audiophile.redeDoAparelho
import app.audiophile.tocar.ganchosDoSom
import app.audiophile.ui.Ui
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * O canal da bancada dentro do app, só no pacote `app.audiophile.bancada` (docs/BANCADA-CELULAR.md). O PC fala por
 * `adb forward tcp:N localabstract:audiophile-bancada`: uma linha de JSON vai, uma volta. Fora deste tipo de build
 * este arquivo não existe.
 */
@UnstableApi
class Canal : ContentProvider() {
    override fun onCreate(): Boolean {
        val app = context!!.applicationContext as Application
        redeDoAparelho = uniffi.audiophile_nucleo.RedeAparelho.LOOPBACK
        val pasta = File(app.filesDir, "bancada").apply { mkdirs() }
        val palco = PalcoAparelho(pasta, app)
        cabo = Cabo(File(pasta, "cabo.json"))
        ganchosDoSom = Som
        app.registerActivityLifecycleCallbacks(palco)
        Thread({ servir(palco) }, "bancada-canal").apply { isDaemon = true }.start()
        return true
    }

    private lateinit var cabo: Cabo

    /** O processo de antes pode ainda estar saindo, com a porta na mão. */
    private fun abrirPorta(nome: String): LocalServerSocket {
        repeat(50) {
            try { return LocalServerSocket(nome) } catch (_: java.io.IOException) { Thread.sleep(100) }
        }
        return LocalServerSocket(nome)
    }

    private fun servir(palco: PalcoAparelho) {
        val s = abrirPorta("audiophile-bancada")
        val m = Motor(palco)
        while (true) runCatching { atender(s.accept(), palco, m) }
    }

    private fun atender(c: LocalSocket, palco: PalcoAparelho, m: Motor) = c.use {
        val sai = c.outputStream.bufferedWriter()
        for (l in c.inputStream.bufferedReader().lineSequence()) {
            palco.pedir = {
                sai.write(JSONObject().put("pede", it).toString() + "\n")
                sai.flush()
            }
            val r = try {
                responder(JSONObject(l), palco, m)
            } catch (x: Throwable) {
                JSONObject().put("erro", "${x.javaClass.simpleName}: ${x.message}").put("pilha_java", x.stackTraceToString().take(3_000))
            }
            sai.write(r.toString() + "\n")
            sai.flush()
        }
    }

    private fun responder(j: JSONObject, palco: PalcoAparelho, m: Motor): JSONObject =
        when (val o = j.getString("o")) {
            "caso" -> m.caso(j.getString("caso"))
            "estado" -> palco.naTela { estadoDeAgora(palco) }
            "abrir" -> {
                palco.naTela { Lugares.todos.first { it.nome == j.getString("lugar") }.abrir(estado.colecao!!, Ui.nav!!) }
                m.assentar()
                palco.naTela { estadoDeAgora(palco) }
            }
            "olhar" -> {
                val q = m.assentar()
                JSONObject().put("escritos", JSONArray(q.escritos.map { it.texto })).put("pecas", JSONArray(q.pecas.map { it.rotulo }))
                    .put("problemas", JSONArray(palco.naTela { Olho.problemas(q) }.map { "${it.tipo}: ${it.onde}: ${it.texto}" }))
            }
            "medir" -> medir()
            "girar" -> { palco.girar(); m.assentar(); palco.naTela { estadoDeAgora(palco) } }
            "voltar" -> { m.voltar(); m.assentar(); palco.naTela { estadoDeAgora(palco) } }
            "tocar_em" -> { m.tocarEm(j.getString("rotulo")); m.assentar(); palco.naTela { estadoDeAgora(palco) } }
            // as faixas que estão no aparelho, e a tela do player se pedida
            "tocar" -> palco.naTela {
                val v = estado.colecao!!.faixas.filter { estado.streaming.noCelular(it) && it.duracaoMs.toLong() > j.optLong("mais_de_ms", 0) }.map { it.caminho }.take(j.optInt("quantas", 6))
                estado.tocador.tocarCaminhos(v, j.optInt("inicio", 0), false)
                Ui.player = j.optBoolean("player")
                estadoDeAgora(palco)
            }
            "ir" -> palco.naTela { estado.tocador.irPara(j.getLong("ms")); estadoDeAgora(palco) }
            "pausar" -> palco.naTela { estado.tocador.player.pause(); estadoDeAgora(palco) }
            // outro app tomando o som: "ganho" fica com ele, "instante" devolve, "baixar" só pede para abaixar
            "foco" -> { foco(j.getString("como")); JSONObject().put("ok", true) }
            "larguras" -> palco.naTela { larguras(j.getJSONArray("textos"), context!!.applicationContext) }
            "cabo" -> cabo.mudar(j)
            "som" -> som(j, palco)
            "tem" -> palco.naTela { JSONObject().put("quantas", estado.colecao?.faixas.orEmpty().count { j.getString("pasta") in it.caminho }) }
            "pc" -> palco.naTela { pcDeAgora() }
            // o que as telas do PC mandam, sem procurar o botão: a rede é que está em prova
            "pc_pedir" -> palco.naTela { estado.pc.pedir(j.getString("consulta"), "faixa"); pcDeAgora() }
            "pc_album" -> palco.naTela { estado.pc.receberAlbum(j.getString("artista"), j.getString("album")); pcDeAgora() }
            "pc_esquecer" -> palco.naTela { estado.pc.esquecer(); pcDeAgora() }
            "pc_parear" -> {
                val fim = CountDownLatch(1)
                var erro: String? = null
                enderecosDoPc = listOf("127.0.0.1:${j.getInt("porta")}")
                palco.naTela { estado.pc.parear(j.getString("link")) { erro = it; fim.countDown() } }
                val a = fim.await(60, TimeUnit.SECONDS)
                palco.naTela { pcDeAgora() }.put("acabou", a).put("erro_parear", erro ?: "")
            }
            // as faixas que só o PC tem
            "tocar_do_pc" -> palco.naTela {
                val v = estado.colecao!!.faixas.filter { it.doPc && it.local == null && it.duracaoMs.toLong() > 30_000 }.map { it.caminho }.take(j.optInt("quantas", 5))
                estado.tocador.tocarCaminhos(v, 0, false)
                estadoDeAgora(palco)
            }
            "gravar" -> { Diagnostico.gravar(); JSONObject().put("ok", true) }
            else -> throw Falhou("não conheço $o")
        }

    private fun estadoDeAgora(palco: PalcoAparelho): JSONObject {
        val t = estado.tocador
        val nav = Ui.nav
        return JSONObject().put("pronto", estado.colecao != null && palco.tela != null).put("faixas", estado.colecao?.faixas?.size ?: -1)
            .put("aba", nav?.aba?.name ?: "").put("pilha", nav?.pilha?.size ?: 0).put("tela", nav?.let { app.audiophile.ui.nomeDaTela(it.topo, it.aba) } ?: "")
            .put("player", Ui.player).put("folhas", app.audiophile.ui.folhas.size)
            .put("fila", JSONArray(t.caminhos)).put("pos", t.pos).put("titulo", t.atual?.let { estado.colecao!!.faixas[it].titulo } ?: "").put("ms", t.player.currentPosition).put("tocando", t.player.isPlaying).put("quer", t.player.playWhenReady)
            .put("embaralhado", t.embaralhado).put("repetir", t.repetir).put("erro", t.erro ?: "").put("permissao", estado.permissao)
    }

    /** Toca os arquivos dados, com a mentira dada, por `ms`, e conta o que a saída recebeu e quanto o relógio da música andou. */
    private fun som(j: JSONObject, palco: PalcoAparelho): JSONObject {
        val t = palco.naTela { estado.tocador }
        val arquivos = j.getJSONArray("arquivos").let { a -> List(a.length()) { a.getString(it) } }
        palco.naTela {
            t.parar()
            Som.mentira = j.optString("mentira")
            Som.trechos.clear()
            t.tocarCaminhos(arquivos, 0, false)
            if (j.optBoolean("repetir")) t.player.repeatMode = androidx.media3.common.Player.REPEAT_MODE_ALL
        }
        val r = JSONObject()
        try {
            var tocou = false
            for (i in 0 until j.optInt("espera", 80)) {
                if (palco.naTela { t.player.isPlaying }) { tocou = true; break }
                Thread.sleep(100)
            }
            // o começo inclui a pista de áudio abrindo; o que vale é o tempo já em andamento
            Thread.sleep(j.optLong("antes", 1_000))
            // a hora e a posição lidas juntas, na mesma volta da tela; os pontos dizem se andou depressa o tempo todo ou deu um salto
            val pontos = ArrayList<Pair<Long, Long>>()
            fun ponto() = palco.naTela { System.nanoTime() / 1_000_000 to t.player.currentPosition }
            pontos += ponto()
            val (t0, p0) = pontos[0]
            // o Android atualiza a posição aos saltos (200 ms no emulador): numa janela curta isso parece velocidade errada.
            // Na dúvida, olha por 8 s, e quem mede usa só trechos longos
            var ate = j.getLong("ms")
            while (pontos.last().first - t0 < ate) {
                Thread.sleep(minOf(100, maxOf(1, ate - (pontos.last().first - t0))))
                pontos += ponto()
                val (t, p) = pontos.last()
                if (t - t0 >= ate && ate < 8_000 && kotlin.math.abs((p - p0) - (t - t0)) > (t - t0) * 0.03) ate = 8_000
            }
            val (t1, p1) = pontos.last()
            val onde = palco.naTela { t.player.currentMediaItemIndex }
            r.put("pontos", org.json.JSONArray(pontos.map { org.json.JSONArray(listOf(it.first - t0, it.second - p0)) }))
            r.put("tocou", tocou).put("andou", p1 - p0).put("passou", t1 - t0).put("item", onde).put("erro", palco.naTela { t.erro ?: "" })
                .put("estado", palco.naTela { t.player.playbackState }).put("em_float", android.os.Build.VERSION.SDK_INT >= 34).put("ganho_db", palco.naTela { t.ganhoDb?.toDouble() ?: 0.0 })
        } finally {
            Som.mentira = ""
            palco.naTela { t.parar(); if (j.optBoolean("repetir")) t.player.repeatMode = androidx.media3.common.Player.REPEAT_MODE_OFF }
        }
        return r.put("trechos", Som.relatorio())
    }

    private fun pcDeAgora(): JSONObject {
        val p = estado.pc
        val faixas = estado.colecao?.faixas.orEmpty()
        return JSONObject().put("pareado", p.info != null).put("ligacao", p.ligacao.name).put("caminho", p.caminho).put("sumiu", p.sumiu).put("na_fila", p.naFila).put("aviso", app.audiophile.ui.Ui.aviso ?: "").put("motivo_fila", p.motivoFila ?: "")
            .put("sincronizando", p.sincronizando).put("erro_sync", p.erroSync ?: "").put("erro", p.erro ?: "").put("pedidos", p.pedidos.size)
            .put("do_pc", faixas.count { it.doPc }).put("aqui", faixas.count { it.local != null || !it.doPc })
    }

    private var pedido: AudioFocusRequest? = null

    private fun foco(como: String) {
        val am = context!!.getSystemService(AudioManager::class.java)
        pedido?.let { am.abandonAudioFocusRequest(it) }
        pedido = null
        val g = when (como) {
            "solta" -> return
            "ganho" -> AudioManager.AUDIOFOCUS_GAIN
            "instante" -> AudioManager.AUDIOFOCUS_GAIN_TRANSIENT
            else -> AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK
        }
        val r = AudioFocusRequest.Builder(g).setOnAudioFocusChangeListener({}, Handler(Looper.getMainLooper())).build()
        if (am.requestAudioFocus(r) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) throw Falhou("o Android não deu o foco")
        pedido = r
    }

    /** O que cresce quando algo vaza. */
    private fun medir(): JSONObject {
        repeat(2) { Runtime.getRuntime().gc(); System.runFinalization(); Thread.sleep(150) }
        val mem = Debug.MemoryInfo().also { Debug.getMemoryInfo(it) }
        val r = Runtime.getRuntime()
        return JSONObject().put("pss_kb", mem.totalPss).put("java_kb", (r.totalMemory() - r.freeMemory()) / 1024).put("nativo_kb", Debug.getNativeHeapAllocatedSize() / 1024)
            .put("fios", File("/proc/self/task").list()?.size ?: -1).put("arquivos", File("/proc/self/fd").list()?.size ?: -1).put("telas", PalcoAparelho.vivas())
    }

    override fun query(uri: Uri, p: Array<out String>?, s: String?, a: Array<out String>?, o: String?): Cursor? = null
    override fun getType(uri: Uri): String? = null
    override fun insert(uri: Uri, v: ContentValues?): Uri? = null
    override fun delete(uri: Uri, s: String?, a: Array<out String>?) = 0
    override fun update(uri: Uri, v: ContentValues?, s: String?, a: Array<out String>?) = 0
}

/** O aparelho de verdade: o tempo corre sozinho e a tela se desenha sozinha. */
class PalcoAparelho(override val saida: File, private val c: android.content.Context) : Palco, Application.ActivityLifecycleCallbacks {
    private val mao = Handler(Looper.getMainLooper())

    override val folego: Long get() = if (android.os.Build.VERSION.SDK_INT < 29) 700 else 0

    @Volatile var tela: Activity? = null

    override fun <T> naTela(f: () -> T): T {
        if (Looper.myLooper() == Looper.getMainLooper()) return f()
        val fim = CountDownLatch(1)
        var r: Result<T>? = null
        mao.post {
            r = runCatching(f)
            fim.countDown()
        }
        // o Android dá a tela por travada aos 5 s
        if (!fim.await(5, TimeUnit.SECONDS)) {
            val onde = Looper.getMainLooper().thread.stackTrace.take(40).joinToString("\n")
            if (!fim.await(20, TimeUnit.SECONDS)) throw Falhou("a tela travou por mais de 25 s em:\n$onde")
            throw Falhou("a tela ficou mais de 5 s sem responder em:\n$onde")
        }
        return r!!.getOrThrow()
    }

    /** Espera, e exige dois quadros novos: numa tela travada, três olhadas seguidas veriam o mesmo quadro e a diriam parada. */
    override fun andar(ms: Long) {
        Thread.sleep(ms)
        val quadros = java.util.concurrent.CountDownLatch(2)
        naTela {
            val c = android.view.Choreographer.getInstance()
            c.postFrameCallback { quadros.countDown(); c.postFrameCallback { quadros.countDown() } }
        }
        quadros.await(3, java.util.concurrent.TimeUnit.SECONDS)
    }

    override fun ocupado(): Boolean = false

    // no Android 13+ o voltar não chega à janela como tecla: é o sistema que chama quem o espera
    override fun voltar(): Boolean {
        if (tela == null) trazer()
        // injetar tecla pede permissão de sistema: entra na fila de entrada da janela, por onde a de verdade passa
        // (API interna; o bancada-emulador.py a libera no emulador)
        naTela {
            val raiz = android.view.View::class.java.getMethod("getViewRootImpl").invoke(Olho.janelas().last())!!
            val manda = raiz.javaClass.getMethod("dispatchInputEvent", android.view.InputEvent::class.java)
            val t = android.os.SystemClock.uptimeMillis()
            for (a in intArrayOf(android.view.KeyEvent.ACTION_DOWN, android.view.KeyEvent.ACTION_UP)) manda.invoke(raiz, android.view.KeyEvent(t, t, a, android.view.KeyEvent.KEYCODE_BACK, 0))
        }
        Thread.sleep(60)
        return true
    }

    /** Pede a quem dirige, do lado de fora, o que só o adb pode: fechar o que não é do app. */
    @Volatile var pedir: ((String) -> Unit)? = null

    override fun liberarAFrente() {
        fun nosso() = tela == null || naTela { Olho.janelas().any { it.hasWindowFocus() } }
        for (vez in 0 until 3) {
            // uma janela que abre ou fecha fica um instante sem foco nenhum
            for (i in 0 until 8) {
                if (nosso()) return
                Thread.sleep(100)
            }
            pedir?.invoke("voltar_do_sistema")
        }
    }

    override fun trazer() {
        c.startActivity(android.content.Intent(c, Principal::class.java).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK or android.content.Intent.FLAG_ACTIVITY_CLEAR_TOP or android.content.Intent.FLAG_ACTIVITY_SINGLE_TOP))
        for (i in 0 until 50) {
            Thread.sleep(100)
            // a tela volta antes de ter o que mostrar
            if (tela != null && naTela { Olho.olhar() } != null) return
        }
    }

    override fun girar() {
        val a = tela ?: throw Falhou("não há tela para girar")
        val deitar = a.resources.configuration.orientation != android.content.res.Configuration.ORIENTATION_LANDSCAPE
        naTela { a.requestedOrientation = if (deitar) ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE else ActivityInfo.SCREEN_ORIENTATION_PORTRAIT }
        for (i in 0 until 60) {
            Thread.sleep(100)
            if (tela != null && tela !== a) break
        }
        if (tela === a) throw Falhou("girar não criou a tela de novo")
        Thread.sleep(400)
    }

    override fun foto(f: File) {
        val w = tela?.window ?: return
        val b = Bitmap.createBitmap(w.decorView.width, w.decorView.height, Bitmap.Config.ARGB_8888)
        val h = Handler(android.os.HandlerThread("bancada-foto").apply { start() }.looper)
        PixelCopy.request(w, b, { r ->
            if (r == PixelCopy.SUCCESS) f.outputStream().use { b.compress(Bitmap.CompressFormat.PNG, 90, it) }
            h.looper.quit()
        }, h)
    }

    override fun onActivityCreated(a: Activity, s: Bundle?) { todas += java.lang.ref.WeakReference(a) }
    override fun onActivityStarted(a: Activity) {}
    override fun onActivityResumed(a: Activity) { if (a is Principal) tela = a }
    override fun onActivityPaused(a: Activity) { if (tela === a) tela = null }
    override fun onActivityStopped(a: Activity) {}
    override fun onActivitySaveInstanceState(a: Activity, s: Bundle) {}
    override fun onActivityDestroyed(a: Activity) {}

    companion object {
        private val todas = java.util.concurrent.CopyOnWriteArrayList<java.lang.ref.WeakReference<Activity>>()

        fun vivas(): Int = todas.count { it.get() != null }
    }
}
