package app.audiophile.bancada

import android.os.SystemClock
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.text.AnnotatedString
import androidx.media3.common.util.UnstableApi
import app.audiophile.Diagnostico
import app.audiophile.Registro
import app.audiophile.estado
import app.audiophile.fixo
import app.audiophile.ui.Aba
import app.audiophile.ui.Tela
import app.audiophile.ui.Ui
import app.audiophile.ui.onde
import app.audiophile.vale
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import kotlin.random.Random

/** Quem roda a bancada: a JVM (o relógio é dela) ou o aparelho (o relógio é o de verdade). */
interface Palco {
    /** Quanto esperar, sem olhar, antes de conferir se a tela parou (ms). */
    val folego: Long get() = 0

    fun <T> naTela(f: () -> T): T

    /** Deixa o app andar por [ms]. */
    fun andar(ms: Long)

    /** Há trabalho em segundo plano que ainda pode mudar a tela. */
    fun ocupado(): Boolean

    val saida: File

    /** Onde ninguém desenha a tela sozinho (a JVM): o Compose só acerta o lugar das camadas ao desenhar. */
    fun desenhar() {}

    /** A janela de cima como imagem, se este palco a tem de graça (para medir o contraste do que se vê). */
    fun imagem(): android.graphics.Bitmap? = null

    /** O voltar do sistema, onde há um. `false`: a tecla vai direto à janela. */
    fun voltar(): Boolean = false

    /** Um toque abriu outro programa (compartilhar, ajustes): traz o app para a frente de novo. */
    fun trazer() {}

    /** Uma janela do sistema (o painel de saída de som, por exemplo) ficou por cima: fecha-a, como a pessoa faria. */
    fun liberarAFrente() {}

    /** Vira o aparelho: a Activity nasce de novo. */
    fun girar()

    /** A tela de agora em PNG, para quem for julgar o problema. */
    fun foto(f: File) {}
}

class Falhou(m: String) : Exception(m)

/** Um passo sorteado. Diz a peça pelo lugar dela na lista: o encolhimento refaz a mesma sequência com menos passos. */
data class Passo(val gesto: String, val n: Int)

@UnstableApi
class Motor(val p: Palco) {
    /** O véu e a alça da folha são do Material, no idioma dele: tocar neles não é ação do app. */
    private val doSistema by lazy {
        p.naTela {
            val r = Olho.janelas().first().context.applicationContext.resources
            val pacote = Olho.janelas().first().context.packageName
            listOf("close_sheet", "m3c_bottom_sheet_drag_handle_description", "m3c_bottom_sheet_dismiss_description", "m3c_bottom_sheet_collapse_description", "m3c_bottom_sheet_expand_description", "m3c_bottom_sheet_pane_title")
                .mapNotNull { n -> r.getIdentifier(n, "string", pacote).takeIf { it != 0 }?.let { r.getString(it) } }.toSet()
        }
    }
    private var marca = 0
    private val pastas by lazy { p.naTela { estado.prefs.pastas } }
    private val faixas by lazy { p.naTela { estado.colecao?.faixas?.size ?: 0 } }
    private var gestos = JSONArray()
    private val problemas = LinkedHashMap<String, JSONObject>()
    private var alvo = ""

    val nav get() = Ui.nav ?: throw Falhou("o app não montou a tela")

    // ── o dedo ──

    private fun marcar(gesto: String, alvo: String, vale: Boolean) {
        val n = ++marca
        this.alvo = "$gesto em $alvo"
        Registro.passo("bancada.marca", "n" vale n, "o_que" vale fixo(gesto))
        gestos.put(JSONObject().put("marca", n).put("gesto", gesto).put("alvo", alvo).put("vale", vale))
    }

    private fun evento(v: View, acao: Int, baixo: Long, quando: Long, x: Float, y: Float) {
        // o Olho mede a partir do conteúdo; o Android 8 o põe abaixo da barra de cima, e o dedo cairia 63 px antes do alvo
        val (dx, dy) = Olho.margem(v)
        val e = MotionEvent.obtain(baixo, quando, acao, x + dx, y + dy, 1f, 1f, 0, 1f, 1f, 0, 0)
        e.source = InputDevice.SOURCE_TOUCHSCREEN
        v.dispatchTouchEvent(e)
        e.recycle()
    }

    fun toque(v: View, o: Offset, segurar: Long = 40) {
        val t0 = p.naTela { SystemClock.uptimeMillis().also { evento(v, MotionEvent.ACTION_DOWN, it, it, o.x, o.y) } }
        p.andar(segurar)
        p.naTela { evento(v, MotionEvent.ACTION_UP, t0, SystemClock.uptimeMillis(), o.x, o.y) }
    }

    fun arrastar(v: View, de: Offset, para: Offset, passos: Int = 8, cancela: Boolean = false, segura: Boolean = false) {
        val t0 = p.naTela { SystemClock.uptimeMillis().also { evento(v, MotionEvent.ACTION_DOWN, it, it, de.x, de.y) } }
        for (i in 1..passos) {
            p.andar(16)
            val k = i / passos.toFloat()
            p.naTela { evento(v, MotionEvent.ACTION_MOVE, t0, SystemClock.uptimeMillis(), de.x + (para.x - de.x) * k, de.y + (para.y - de.y) * k) }
        }
        // parado antes de soltar, a lista não segue no embalo e nada passa sem ser visto
        if (segura) for (i in 1..4) {
            p.andar(40)
            p.naTela { evento(v, MotionEvent.ACTION_MOVE, t0, SystemClock.uptimeMillis(), para.x, para.y + i % 2) }
        }
        p.andar(16)
        p.naTela { evento(v, if (cancela) MotionEvent.ACTION_CANCEL else MotionEvent.ACTION_UP, t0, SystemClock.uptimeMillis(), para.x, para.y) }
    }

    fun voltar() {
        marcar("voltar", "", false)
        if (!p.voltar()) p.naTela {
            val v = Olho.janelas().last()
            val t = SystemClock.uptimeMillis()
            v.dispatchKeyEvent(KeyEvent(t, t, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_BACK, 0))
            v.dispatchKeyEvent(KeyEvent(t, t, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_BACK, 0))
        }
        assentar()
    }

    // ── o olho ──

    fun olhar(): Quadro {
        p.liberarAFrente()
        p.naTela { p.desenhar(); Olho.olhar() }?.let { return it }
        p.trazer()
        return p.naTela { p.desenhar(); Olho.olhar() } ?: throw Falhou("nenhuma tela à vista")
    }

    /** Telas que não pararam a tempo: o lugar das coisas nelas não foi julgado. */
    private var mexendo = 0
    private val fotos = HashSet<Int>()

    /** Espera a tela parar: três olhadas iguais, sem trabalho em segundo plano. */
    fun assentar(ate: Long = 4_000): Quadro {
        var andou = 0L
        var antes = 0
        var iguais = 0
        var formas = 0
        var forma = 0
        var q: Quadro? = null
        // no Android 8, ler a tela no meio de uma animação a segura até o fim (sem a bancada ela corre): espera antes de olhar
        if (p.folego > 0) p.andar(p.folego)
        val bastam = if (p.folego > 0) 1 else 3
        // o prazo é de quem só espera dados; o que ainda se mexe ganha mais tempo
        while (andou < ate || (formas < bastam && andou < ate + 4_000)) {
            p.andar(100)
            andou += 100
            q = olhar()
            if (q.marca == antes && !p.ocupado()) {
                if (++iguais >= bastam) return q
            } else {
                iguais = 0
            }
            antes = q.marca
            formas = if (q.forma == forma) formas + 1 else 0
            forma = q.forma
            q.parado = formas >= bastam
        }
        if (q?.parado == false) mexendo++
        return q ?: olhar()
    }

    fun conferirAgora() = conferir(assentar())

    fun tocarPeca(q: Quadro, x: Peca) = agir(q, x, "tocar", Random(0))

    /**
     * O contraste com a cor parada: a cor da capa muda numa mola depois que o lugar das coisas já parou. Só vale quando duas
     * leituras seguidas dão as mesmas cores; a que não para em 3 s é julgada como está, para nada passar sem ser visto.
     */
    private fun contrastes(q0: Quadro): List<Problema> {
        var q = q0
        var a = p.naTela { p.imagem()?.let { Olho.contrastes(q, it) } } ?: return emptyList()
        for (i in 0 until 30) {
            p.andar(100)
            q = olhar()
            val b = p.naTela { p.imagem()?.let { Olho.contrastes(q, it) } } ?: break
            val parou = b.cores == a.cores
            a = b
            if (parou) break
        }
        return a.problemas
    }

    private fun conferir(q: Quadro) {
        val tela = p.naTela { onde().let { d -> d.toString(); nomeDaqui() } }
        for (x in if (q.parado) p.naTela { Olho.problemas(q) } + contrastes(q) else emptyList()) {
            val k = "${x.tipo}|$tela|${x.onde}"
            problemas[k]?.let { it.put("vezes", it.getInt("vezes") + 1) }
                ?: problemas.put(k, JSONObject().put("tipo", x.tipo).put("tela", tela).put("onde", x.onde.take(80)).put("texto", x.texto).put("vezes", 1).put("marca", marca)).also {
                    if (fotos.add(marca) && fotos.size <= 8) p.naTela { p.foto(File(p.saida, "tela-$marca.png")) }
                }
        }
        p.naTela {
            val t = estado.tocador
            if (t.caminhos.isNotEmpty() && t.pos !in t.caminhos.indices) throw Falhou("a fila tem ${t.caminhos.size} e a posição é ${t.pos}")
            if (t.caminhos.size != t.player.mediaItemCount) throw Falhou("a fila mostra ${t.caminhos.size} e o player tem ${t.player.mediaItemCount}")
            if (nav.pilha.firstOrNull() != Tela.Raiz) throw Falhou("a pilha da aba ${nav.aba} perdeu a raiz")
        }
    }

    fun nomeDaqui(): String {
        val s = StringBuilder(app.audiophile.ui.nomeDaTela(nav.topo, nav.aba))
        if (Ui.player) s.append("+Player")
        app.audiophile.ui.folhas.forEach { s.append('+').append(it) }
        if (Ui.texto != null) s.append("+PedeTexto")
        if (Ui.confirmar != null) s.append("+Confirma")
        return s.toString()
    }

    // ── os casos ──

    fun abrir(l: Lugar): Boolean {
        val pode = p.naTela {
            Lugares.zerar(nav)
            estado.colecao?.let { l.precisa(it) } ?: false
        }
        if (!pode) return false
        assentar(1_500)
        marcar("abrir", l.nome, false)
        p.naTela { l.abrir(estado.colecao!!, nav) }
        conferir(assentar())
        return true
    }

    private fun lugar(nome: String) = Lugares.todos.firstOrNull { it.nome == nome } ?: throw Falhou("não há o lugar $nome")

    /** Abre o lugar e olha tudo, rolando até o fim. */
    private fun ver(nome: String) {
        if (!abrir(lugar(nome))) return
        var antes = 0
        for (i in 0 until 12) {
            val q = olhar()
            if (q.marca == antes) break
            antes = q.marca
            if (!descer(q)) break
            conferir(assentar(2_500))
        }
        voltarAoInicio()
    }

    /** Rola a maior lista da tela uma página. `false`: não há o que rolar. */
    fun descer(q: Quadro, paraCima: Boolean = false): Boolean {
        val r = q.rolaveis.filter { it.config.contains(SemanticsProperties.VerticalScrollAxisRange) }.maxByOrNull { it.size.height } ?: return false
        val a = r.boundsInRoot
        val x = a.left + a.width * 0.04f
        val baixo = minOf(a.bottom, q.altura * 0.78f)
        if (baixo - a.top < 80) return false
        marcar("rolar", "", false)
        val (de, para) = Offset(x, baixo - 10) to Offset(x, a.top + (baixo - a.top) * 0.25f)
        if (paraCima) arrastar(q.janela, para, de, 6, segura = true) else arrastar(q.janela, de, para, 6, segura = true)
        assentar(2_500)
        return true
    }

    private fun podeTocar(q: Quadro) = q.pecas.indices.filter { i -> q.pecas[i].let { it.ligada && it.area.center.y < q.altura && it.area.center.x < q.largura && it.area.width > 8 && it.area.height > 8 } && !p.naTela { Olho.tapada(q, i) } }

    /** Toca em cada peça do lugar, uma por vez, sempre partindo dele aberto de novo. De peças iguais (as linhas de uma lista), duas. */
    private fun tocar(nome: String, parte: Int, partes: Int) {
        val l = lugar(nome)
        if (!abrir(l)) return
        val q0 = olhar()
        val vistas = HashMap<String, Int>()
        val quais = podeTocar(q0).filter { i ->
            val x = q0.pecas[i]
            // o que muda de linha para linha é o texto; o tamanho e os papéis são os mesmos
            val feitio = if (x.area.width > q0.largura * 0.6f) "${x.area.height.toInt()} ${x.segura}" else "${x.rotulo.take(12)} ${x.area.width.toInt()}×${x.area.height.toInt()}"
            vistas.merge(feitio, 1, Int::plus)!! <= if (x.area.width > q0.largura * 0.6f && x.segura) 2 else 8
        }
        for ((k, i) in quais.withIndex()) {
            if (k % partes != parte) continue
            for (gesto in listOf("tocar", "segurar")) {
                if (gesto == "segurar" && !q0.pecas[i].segura) continue
                if (!abrir(l)) return
                val q = olhar()
                val x = q.pecas.getOrNull(i) ?: continue
                agir(q, x, gesto, Random(i))
                conferir(assentar())
                voltarAoInicio()
            }
        }
    }

    /** Onde a peça [x] parou. Duas leituras iguais não bastam no Android 8: a leitura segura a animação, e o dedo cairia no caminho. */
    private fun parada(q: Quadro, x: Peca): Pair<Quadro, Peca>? {
        var a = q to x
        if (p.folego == 0L) return a
        for (i in 0 until 6) {
            p.andar(p.folego)
            val n = olhar()
            val y = n.pecas.firstOrNull { it.no.id == a.second.no.id && it.rotulo == x.rotulo } ?: return null
            if (y.area == a.second.area) return n to y
            a = n to y
        }
        return a
    }

    private fun agir(onde: Quadro, peca: Peca, gesto: String, r: Random) {
        // o que sumiu enquanto a tela assentava não dá para tocar
        val (q, x) = parada(onde, peca) ?: return
        val nome = "${nomeDaqui()}/${x.rotulo.take(60)}"
        when {
            gesto == "segurar" -> { marcar("segurar", nome, x.segura); toque(q.janela, x.area.center, 700) }
            x.escreve -> {
                marcar("escrever", nome, false)
                toque(q.janela, x.area.center)
                assentar(1_000)
                val t = TEXTOS[r.nextInt(TEXTOS.size)]
                p.naTela { x.no.config.getOrNull(SemanticsActions.SetText)?.action?.invoke(AnnotatedString(t)) }
            }
            x.desliza && !x.clica -> {
                marcar("arrastar", nome, false)
                arrastar(q.janela, Offset(x.area.left + x.area.width * 0.3f, x.area.center.y), Offset(x.area.left + x.area.width * r.nextFloat(), x.area.center.y))
            }
            // o véu e a alça da folha são do Material: fecham sem passar pelo registro dos botões
            else -> { marcar("tocar", nome, x.clica && x.rotulo !in doSistema); toque(q.janela, x.area.center) }
        }
    }

    /** O botão de voltar sempre leva para casa, em passos contados. */
    private fun voltarAoInicio() {
        // cada tela empilhada, em qualquer aba, é um voltar; mais as camadas por cima (player, folhas, janelas)
        val ate = 12 + p.naTela { nav.guardar().drop(1).sumOf { a -> if (a.isEmpty()) 0 else a.count { it == '\u001e' } + 1 } }
        for (i in 0 until ate) {
            val casa = p.naTela { nav.aba == Aba.Inicio && nav.pilha.size == 1 && !Ui.player && Olho.janelas().size == 1 && app.audiophile.ui.folhas.isEmpty() }
            if (casa) return
            voltar()
        }
        throw Falhou("$ate toques em voltar e ainda não é o Início: ${p.naTela { nomeDaqui() }}")
    }

    /** Uma sequência sorteada. A mesma semente refaz os mesmos passos; [so] deixa só alguns deles (o encolhimento). */
    private fun sortear(semente: Int, passos: Int, so: Set<Int>?) {
        val r = Random(semente)
        p.naTela { Lugares.zerar(nav) }
        assentar(1_500)
        for (k in 0 until passos) {
            val passo = Passo(GESTOS[r.nextInt(GESTOS.size)], r.nextInt(1_000_000))
            val rr = Random(passo.n)
            if (so != null && k !in so) continue
            val q = olhar()
            when (passo.gesto) {
                "voltar" -> voltar()
                "lugar" -> {
                    val l = Lugares.todos[passo.n % Lugares.todos.size]
                    if (p.naTela { l.precisa(estado.colecao!!) }) {
                        marcar("abrir", l.nome, false)
                        // sem zerar: as telas se empilham como na mão de alguém
                        p.naTela { l.abrir(estado.colecao!!, nav) }
                    }
                }
                "rolar", "jogar" -> {
                    val a = Offset(q.largura * rr.nextFloat(), q.altura * (0.2f + 0.6f * rr.nextFloat()))
                    val b = if (rr.nextInt(4) == 0) Offset(q.largura * rr.nextFloat(), a.y) else Offset(a.x, q.altura * rr.nextFloat())
                    marcar(passo.gesto, nomeDaqui(), false)
                    arrastar(q.janela, a, b, if (passo.gesto == "jogar") 3 else 10, cancela = rr.nextInt(12) == 0)
                }
                "depressa" -> {
                    // três toques em três lugares sem esperar a tela
                    repeat(3) {
                        val v = podeTocar(q)
                        if (v.isNotEmpty()) {
                            val x = q.pecas[v[rr.nextInt(v.size)]]
                            marcar("depressa", x.rotulo.take(60), false)
                            toque(q.janela, x.area.center, 16)
                            p.andar(16)
                        }
                    }
                }
                else -> {
                    val v = podeTocar(q)
                    if (v.isNotEmpty()) agir(q, q.pecas[v[passo.n % v.size]], passo.gesto, rr)
                }
            }
            conferir(assentar(1_200))
        }
        voltarAoInicio()
    }

    /** Roda um caso e devolve a linha do resultado. */
    fun caso(nome: String): JSONObject {
        pastas
        faixas
        gestos = JSONArray()
        problemas.clear()
        mexendo = 0
        fotos.clear()
        val de = marca + 1
        val t0 = System.nanoTime()
        val r = JSONObject().put("caso", nome)
        marcar("caso", nome, false)
        // um caso sorteado pode ter tirado a pasta da música: o seguinte começa com tudo de novo
        p.naTela {
            if (estado.prefs.pastas != pastas) {
                estado.prefs.pastas = pastas
                estado.varrer()
            }
        }
        for (i in 0 until 200) {
            if (p.naTela { (estado.colecao?.faixas?.size ?: 0) >= faixas }) break
            p.ocupado()
            p.andar(50)
        }
        try {
            val s = nome.split(":")
            when (s[0]) {
                "ver" -> ver(s[1])
                "tocar" -> tocar(s[1], s.getOrNull(2)?.toInt() ?: 0, s.getOrNull(3)?.toInt() ?: 1)
                "aleatorio" -> sortear(s[1].toInt(), s[2].toInt(), s.getOrNull(3)?.takeIf { it.isNotEmpty() }?.split(",")?.map { it.toInt() }?.toSet())
                "fluxo" -> Fluxos.todos.getValue(s[1])(this)
                else -> throw Falhou("caso desconhecido: $nome")
            }
        } catch (x: Falhou) {
            r.put("falhou", x.message)
        } catch (x: Throwable) {
            r.put("panico", "${x.javaClass.simpleName}: ${x.message.orEmpty().take(300)}").put("pilha", x.stackTraceToString().take(4_000)).put("fez", alvo)
        }
        if (r.has("falhou")) r.put("fez", alvo).put("tela", kotlin.runCatching { p.naTela { nomeDaqui() } }.getOrDefault("?"))
        Diagnostico.gravar()
        return r.put("ms", (System.nanoTime() - t0) / 1_000_000)
            .put("mexendo", mexendo)
            .put("acesso", JSONArray(problemas.values))
            .put("registro", JSONObject().put("de", de).put("ate", marca).put("gestos", gestos))
    }

    companion object {
        private val GESTOS = listOf("tocar", "tocar", "tocar", "tocar", "tocar", "segurar", "rolar", "rolar", "jogar", "depressa", "voltar", "voltar", "lugar")
        private val TEXTOS = listOf("a", "", "   ", "Lontra Azul", "青いカワウソ", "قطة زرقاء", "🦦🎧", "x".repeat(300), "'; DROP TABLE faixas; --", "https://example.invalid/a?b=c&d=%20", "a\nb\tc", "e\u0301\u0301\u0301\u0301")
    }
}
