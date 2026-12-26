package app.audiophile

import android.app.Activity
import android.app.ActivityManager
import android.app.Application
import android.content.BroadcastReceiver
import android.content.ComponentCallbacks2
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.Configuration
import android.os.BatteryManager
import android.os.Build
import android.os.Bundle
import android.os.Debug
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.view.FrameMetrics
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.Window
import app.audiophile.ui.onde
import kotlin.math.abs
import kotlin.math.hypot

/**
 * O que o Android faz com o app, num lugar só: as telas do sistema, a memória, a bateria, a energia, os toques
 * crus, os quadros atrasados e a linha da tela parada.
 */
object Sistema {
    private lateinit var app: Application
    private var abertas = 0

    fun seguir(a: Application) {
        app = a
        a.registerActivityLifecycleCallbacks(
            object : Application.ActivityLifecycleCallbacks {
                private fun diz(x: Activity, fase: Dado, vararg mais: Campo) =
                    Registro.i("janela.fase", "qual" vale Dado("f", x.javaClass.simpleName), "fase" vale fase, *mais)

                override fun onActivityCreated(x: Activity, b: Bundle?) {
                    diz(x, fixo("criada"), "volta" vale (b != null), "ha_ms" vale desdeOProcesso())
                    quadros(x.window)
                }

                override fun onActivityStarted(x: Activity) {
                    if (abertas++ == 0) vigiar(true)
                    diz(x, fixo("visivel"))
                }

                override fun onActivityResumed(x: Activity) = diz(x, fixo("em_uso"))

                override fun onActivityPaused(x: Activity) = diz(x, fixo("em_pausa"))

                override fun onActivityStopped(x: Activity) {
                    if (--abertas <= 0) vigiar(false)
                    diz(x, fixo("escondida"))
                }

                override fun onActivitySaveInstanceState(x: Activity, b: Bundle) = Unit

                override fun onActivityDestroyed(x: Activity) = diz(x, fixo("fechada"), "de_vez" vale x.isFinishing)
            }
        )
        a.registerComponentCallbacks(
            object : ComponentCallbacks2 {
                override fun onTrimMemory(nivel: Int) = Registro.i("memoria.android_pediu", "nivel" vale nivel, *memoria())

                @Deprecated("o Android antigo ainda chama")
                override fun onLowMemory() = Registro.w("memoria.acabando", null, *memoria())

                override fun onConfigurationChanged(c: Configuration) =
                    Registro.i(
                        "tela.configuracao",
                        "deitada" vale (c.orientation == Configuration.ORIENTATION_LANDSCAPE),
                        "largura_dp" vale c.screenWidthDp,
                        "altura_dp" vale c.screenHeightDp,
                        "letra" vale c.fontScale,
                        "escuro" vale (c.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES),
                    )
            }
        )
        val f = IntentFilter()
        for (x in listOf(Intent.ACTION_SCREEN_ON, Intent.ACTION_SCREEN_OFF, Intent.ACTION_POWER_CONNECTED, Intent.ACTION_POWER_DISCONNECTED, Intent.ACTION_BATTERY_LOW, Intent.ACTION_BATTERY_OKAY, PowerManager.ACTION_POWER_SAVE_MODE_CHANGED, PowerManager.ACTION_DEVICE_IDLE_MODE_CHANGED, Intent.ACTION_AIRPLANE_MODE_CHANGED, Intent.ACTION_TIMEZONE_CHANGED)) f.addAction(x)
        val r =
            object : BroadcastReceiver() {
                override fun onReceive(c: Context, i: Intent) =
                    Registro.i("sistema.aviso", "qual" vale qual(i.action), *energia())
            }
        runCatching { if (Build.VERSION.SDK_INT >= 33) a.registerReceiver(r, f, Context.RECEIVER_NOT_EXPORTED) else a.registerReceiver(r, f) }
        Registro.i("sistema.estado", *energia(), *memoria())
    }

    private fun qual(a: String?): Dado =
        when (a) {
            Intent.ACTION_SCREEN_ON -> fixo("tela_ligou")
            Intent.ACTION_SCREEN_OFF -> fixo("tela_apagou")
            Intent.ACTION_POWER_CONNECTED -> fixo("carregador_ligado")
            Intent.ACTION_POWER_DISCONNECTED -> fixo("carregador_tirado")
            Intent.ACTION_BATTERY_LOW -> fixo("bateria_fraca")
            Intent.ACTION_BATTERY_OKAY -> fixo("bateria_boa")
            PowerManager.ACTION_POWER_SAVE_MODE_CHANGED -> fixo("economia_mudou")
            PowerManager.ACTION_DEVICE_IDLE_MODE_CHANGED -> fixo("soneca_mudou")
            Intent.ACTION_AIRPLANE_MODE_CHANGED -> fixo("modo_aviao_mudou")
            else -> fixo("fuso_mudou")
        }

    private fun desdeOProcesso() = SystemClock.elapsedRealtime() - android.os.Process.getStartElapsedRealtime()

    fun energia(): Array<Campo> {
        val b = app.getSystemService(BatteryManager::class.java)
        val p = app.getSystemService(PowerManager::class.java)
        return arrayOf(
            "bateria" vale (b?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY) ?: -1),
            "carregando" vale (b?.isCharging == true),
            "economia" vale (p?.isPowerSaveMode == true),
            "soneca" vale (p?.isDeviceIdleMode == true),
            "calor" vale (if (Build.VERSION.SDK_INT >= 29) p?.currentThermalStatus ?: -1 else -1),
        )
    }

    fun memoria(): Array<Campo> {
        val m = ActivityManager.MemoryInfo()
        app.getSystemService(ActivityManager::class.java)?.getMemoryInfo(m)
        val r = Runtime.getRuntime()
        return arrayOf(
            "livre_mb" vale (m.availMem shr 20),
            "total_mb" vale (m.totalMem shr 20),
            "pouca" vale m.lowMemory,
            "java_mb" vale ((r.totalMemory() - r.freeMemory()) shr 20),
            "nativa_mb" vale (Debug.getNativeHeapAllocatedSize() shr 20),
            "disco_livre_mb" vale (app.filesDir.usableSpace shr 20),
        )
    }

    // ── a linha da tela: parada, e quadros atrasados ──

    private const val PARADA = 1_000L
    private val tela = Handler(Looper.getMainLooper())
    private val fora by lazy { Handler(HandlerThread("vigia").apply { start() }.looper) }

    @Volatile private var vigiando = false

    @Volatile private var respondeu = 0L

    private fun vigiar(liga: Boolean) {
        fora.removeCallbacksAndMessages(null)
        if (!liga) contarQuadros()
        vigiando = liga
        if (liga) fora.post(::pulso)
    }

    /** Só com o app na tela: pergunta à linha dela a cada segundo se está viva, e diz o que ela fazia se não. */
    private fun pulso() {
        val saiu = SystemClock.elapsedRealtime()
        respondeu = 0
        tela.post { respondeu = SystemClock.elapsedRealtime() }
        fora.postDelayed({
            if (respondeu == 0L && vigiando) {
                Registro.w("tela.parada", null, "ha_ms" vale PARADA, "pilha" vale Registro.pilha(Looper.getMainLooper().thread.stackTrace))
                esperar(saiu)
            } else if (vigiando) fora.post(::pulso)
        }, PARADA)
        if (++voltas % 10 == 0) contarQuadros()
        if (voltas % 30 == 0) tela.post(::momento)
    }

    private var voltas = 0

    private fun esperar(saiu: Long) {
        fora.postDelayed({
            val r = respondeu
            if (r == 0L && vigiando) esperar(saiu)
            else {
                if (r != 0L) Registro.w("tela.voltou", null, "parada_ms" vale (r - saiu))
                if (vigiando) fora.post(::pulso)
            }
        }, 250)
    }

    private var total = 0
    private var lentos = 0
    private var pior = 0L

    private fun quadros(w: Window) {
        w.addOnFrameMetricsAvailableListener({ _, m, _ ->
            val ms = m.getMetric(FrameMetrics.TOTAL_DURATION) / 1_000_000
            total++
            if (ms > 34) lentos++
            if (ms > pior) pior = ms
            // o primeiro quadro de uma janela é sempre longo
            if (ms > 250 && m.getMetric(FrameMetrics.FIRST_DRAW_FRAME) != 1L) {
                fun p(k: Int) = m.getMetric(k) / 1_000_000
                Registro.w(
                    "quadro.longo", null, "ms" vale ms, "toque" vale p(FrameMetrics.INPUT_HANDLING_DURATION), "animacao" vale p(FrameMetrics.ANIMATION_DURATION),
                    "medida" vale p(FrameMetrics.LAYOUT_MEASURE_DURATION), "desenho" vale p(FrameMetrics.DRAW_DURATION), "espera" vale p(FrameMetrics.UNKNOWN_DELAY_DURATION),
                )
            }
        }, fora)
    }

    /** A cada 10 s de tela: só se algum quadro atrasou. */
    private fun contarQuadros() {
        if (lentos > 2) Registro.i("quadros.lentos", "quantos" vale lentos, "de" vale total, "pior_ms" vale pior, "tela" vale onde())
        total = 0
        lentos = 0
        pior = 0
    }

    /** O retrato de agora, que vai junto numa queda. */
    fun momento() {
        val e = runCatching { estado }.getOrNull() ?: return
        Registro.momento(
            "tela" vale onde(),
            "na_frente" vale (abertas > 0),
            "toca" vale cod("faixa", e.tocador.caminhos.getOrNull(e.tocador.pos)),
            "tocando" vale e.tocador.tocando,
            "pos_s" vale e.tocador.posMs / 1000,
            "fila" vale e.tocador.caminhos.size,
            "faixas" vale (e.colecao?.faixas?.size ?: -1),
            "pc" vale e.pc.ligacao,
            "caminho" vale chave(e.pc.caminho),
            "sincronizando" vale e.pc.sincronizando,
            *memoria(),
            *energia(),
        )
    }

    // ── os toques e as teclas, antes de qualquer botão: um toque que não deu em nada também aparece ──

    private var x0 = 0f
    private var y0 = 0f
    private var dedos = 0

    fun viuToque(w: Window, e: MotionEvent) {
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                x0 = e.x
                y0 = e.y
                dedos = 1
            }
            MotionEvent.ACTION_POINTER_DOWN -> dedos = maxOf(dedos, e.pointerCount)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                val (l, a) = maxOf(w.decorView.width, 1) to maxOf(w.decorView.height, 1)
                val (dx, dy) = e.x - x0 to e.y - y0
                val dur = e.eventTime - e.downTime
                val andou = hypot(dx, dy) / app.resources.displayMetrics.density
                val gesto =
                    when {
                        e.actionMasked == MotionEvent.ACTION_CANCEL -> fixo("cancelado")
                        andou < 12 -> if (dur >= 500) fixo("segurou") else fixo("tocou")
                        abs(dx) > abs(dy) -> if (dx > 0) fixo("para_direita") else fixo("para_esquerda")
                        else -> if (dy > 0) fixo("para_baixo") else fixo("para_cima")
                    }
                Registro.i(
                    "dedo.gesto", "qual" vale gesto, "x" vale (x0 * 100 / l).toInt(), "y" vale (y0 * 100 / a).toInt(), "andou_dp" vale andou.toInt(),
                    "ms" vale dur, "dedos" vale dedos, "tela" vale onde(),
                )
            }
        }
    }

    /** Só as teclas de comando; o que se escreve num teclado físico não. */
    fun viuTecla(e: KeyEvent) {
        if (e.action != KeyEvent.ACTION_DOWN || e.repeatCount > 0 || e.isPrintingKey || e.keyCode == KeyEvent.KEYCODE_SPACE) return
        Registro.passo("tecla.apertou", "qual" vale Dado("f", KeyEvent.keyCodeToString(e.keyCode).removePrefix("KEYCODE_").lowercase()), "tela" vale onde())
    }
}
