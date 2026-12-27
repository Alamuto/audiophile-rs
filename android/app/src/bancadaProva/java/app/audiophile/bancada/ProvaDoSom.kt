package app.audiophile.bancada

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentProvider
import android.content.ContentValues
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.Gravity
import android.view.WindowManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.media3.common.util.UnstableApi
import app.audiophile.estado
import app.audiophile.tocar.ganchosDoSom
import java.io.File
import java.util.Locale
import kotlin.math.abs
import org.json.JSONObject

/** Nasce antes do app, para o tocador já sair com o medidor. */
@UnstableApi
class AntesDaProva : ContentProvider() {
    override fun onCreate(): Boolean {
        ganchosDoSom = Som
        return true
    }

    override fun query(u: Uri, p: Array<out String>?, s: String?, a: Array<out String>?, o: String?) = null
    override fun getType(u: Uri): String? = null
    override fun insert(u: Uri, v: ContentValues?): Uri? = null
    override fun delete(u: Uri, s: String?, a: Array<out String>?) = 0
    override fun update(u: Uri, v: ContentValues?, s: String?, a: Array<out String>?) = 0
}

/**
 * Um aplicativo à parte, que a pessoa instala e apaga (docs/BANCADA-CELULAR.md): toca os sons gerados com o tocador do
 * Audiophile e confere o que o Android recebeu: nota, altura, velocidade e formato. ~1 minuto e meio.
 */
@UnstableApi
class ProvaDoSom : Activity() {
    private lateinit var texto: TextView
    private lateinit var botoes: LinearLayout
    private val linhas = StringBuilder()

    override fun onCreate(b: Bundle?) {
        super.onCreate(b)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        val m = (24 * resources.displayMetrics.density).toInt()
        val tudo = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(m, m * 3, m, m * 2) }
        texto = TextView(this).apply { textSize = 17f; setTextColor(Color.WHITE); setTextIsSelectable(true) }
        botoes = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; gravity = Gravity.CENTER_HORIZONTAL; setPadding(0, m, 0, 0) }
        tudo.addView(texto)
        tudo.addView(botoes)
        setContentView(ScrollView(this).apply { setBackgroundColor(Color.rgb(14, 15, 19)); addView(tudo) })
        texto.text = "Prova de som do Audiophile\n\nVai tocar duas notas contínuas, em 12 formatos, por cerca de um minuto e meio. Deixe o volume baixo, mas audível. Não usa internet nem as suas músicas.\n\nDepois é só copiar o resultado. Pode apagar este aplicativo em seguida."
        botao("Começar") { comecar() }
    }

    private fun botao(nome: String, f: () -> Unit) = botoes.addView(Button(this).apply { text = nome; isAllCaps = false; textSize = 17f; setOnClickListener { f() } })

    private fun comecar() {
        botoes.removeAllViews()
        Thread({ runCatching { provar() }.onFailure { dizer("PAROU: $it") }; runOnUiThread { perguntar() } }, "prova").start()
    }

    private fun dizer(l: String) {
        linhas.append(l).append('\n')
        runOnUiThread { texto.text = linhas }
    }

    private fun <T> naTela(f: () -> T): T = PalcoAparelho(filesDir, applicationContext).naTela(f)

    private fun provar() {
        dizer("${Build.MANUFACTURER} ${Build.MODEL}, Android ${Build.VERSION.RELEASE}")
        val dir = File(filesDir, "sons").apply { mkdirs() }
        val nomes = assets.list("sons")!!.sorted()
        for (n in nomes) assets.open("sons/$n").use { e -> File(dir, n).outputStream().use { e.copyTo(it) } }
        var ruins = 0
        // na segunda volta, um formato emenda no outro: é onde um decodificador velho sobra
        for (n in nomes) if (!um(File(dir, n), n)) ruins++
        dizer(if (ruins == 0) "\nTudo certo: ${nomes.size} de ${nomes.size}." else "\n$ruins de ${nomes.size} com problema.")
    }

    private fun um(f: File, nome: String): Boolean {
        val t = naTela { estado.tocador }
        naTela { t.parar(); Som.trechos.clear(); t.tocarCaminhos(listOf(f.path), 0, false) }
        for (i in 0 until 80) if (naTela { t.player.isPlaying }) break else Thread.sleep(100)
        Thread.sleep(1_500)
        val p0 = naTela { t.player.currentPosition }
        val t0 = System.nanoTime()
        Thread.sleep(4_000)
        val anda = (naTela { t.player.currentPosition } - p0) / ((System.nanoTime() - t0) / 1e6)
        val erro = naTela { t.erro }
        val como = naTela { t.decodificador }
        naTela { t.parar() }
        val r = Som.relatorio()
        val x = (0 until r.length()).map { r.getJSONObject(it) }.maxByOrNull { it.getLong("quadros") }
        val ruins = if (x == null || x.getLong("quadros") == 0L) listOf("não saiu som (${erro ?: "sem erro dito"})") else julgar(x, nome) + listOfNotNull("anda a ${(anda * 100).toInt()}%".takeIf { abs(anda - 1) > 0.07 })
        val formato = x?.let { "${it.getString("codificacao")}/${it.getInt("taxa")}/${it.getInt("canais")}" } ?: "-"
        dizer("${if (ruins.isEmpty()) "ok  " else "RUIM"} $nome: $formato, $como" + ruins.joinToString("") { "\n       $it" })
        return ruins.isEmpty()
    }

    private fun julgar(x: JSONObject, nome: String): List<String> {
        val v = ArrayList<String>()
        for (k in 0 until x.getInt("canais")) {
            val certo = if (k == 0) 440.0 else 880.0
            val hz = x.getJSONArray("hz").getDouble(k)
            if (abs(hz - certo) > certo * 0.02) v += String.format(Locale.ROOT, "canal %d: %.0f Hz em vez de %.0f", k, hz, certo)
            val pico = x.getJSONArray("pico").getDouble(k)
            // o codificador AAC põe um estalo no começo do arquivo
            if (pico !in 0.44..(if (nome.endsWith(".m4a")) 0.88 else 0.58)) v += String.format(Locale.ROOT, "canal %d: volume %.2f em vez de 0.50", k, pico)
        }
        if (x.getLong("invalidas") > 0) v += "${x.getLong("invalidas")} amostras impossíveis"
        val ritmo = x.getDouble("ritmo")
        if (abs(ritmo - 1) > 0.03) v += "ritmo ${(ritmo * 100).toInt()}%"
        return v
    }

    private fun perguntar() {
        linhas.append("\nComo soou?\n")
        texto.text = linhas
        for (r in listOf("Notas limpas e contínuas", "Com chiado, estalo ou pausa", "Alto demais ou acelerado", "Não ouvi nada")) botao(r) {
            dizer("Resposta: $r")
            botoes.removeAllViews()
            botao("Copiar resultado") { getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("prova de som", linhas.toString())) }
        }
    }
}
