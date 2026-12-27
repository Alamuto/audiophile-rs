package app.audiophile.bancada

import androidx.compose.ui.unit.dp
import app.audiophile.ui.Ui
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.Color
import android.view.View
import android.view.ViewGroup
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.LayoutInfo
import androidx.compose.ui.node.RootForTest
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.toSize

/** Algo que a pessoa pode tocar, como a mão e o leitor de tela o encontram. */
class Peca(
    val rotulo: String,
    val area: Rect,
    /** A área que aceita o toque, em dp: o Compose estica as peças pequenas. */
    val toque: Rect,
    val clica: Boolean,
    val segura: Boolean,
    val desliza: Boolean,
    val escreve: Boolean,
    val ligada: Boolean,
    /** Ligada ou desligada, escolhida ou não: o que ela diz do estado. */
    val estado: String,
    val no: SemanticsNode,
    val janela: View,
)

class Escrito(val texto: String, val area: Rect, val inteira: Rect, val layout: TextLayoutResult?, val no: SemanticsNode)

/** O que está à vista agora: a janela de cima, sem o que outra camada cobre. */
class Quadro(val pecas: List<Peca>, val escritos: List<Escrito>, val rolaveis: List<SemanticsNode>, val janela: View, val largura: Float, val altura: Float, val densidade: Float) {
    /** Onde as coisas estão, sem o que dizem: o tempo que corre no player não é a tela se mexendo. */
    val forma: Int = pecas.fold(1) { h, p -> 31 * h + p.area.hashCode() } * 31 + escritos.fold(7) { h, e -> 31 * h + e.inteira.topLeft.hashCode() }

    /** Parou de se mexer: só assim o lugar das coisas vale. */
    var parado = true

    /** Duas olhadas iguais: nada mudou entre elas. */
    val marca: Int = pecas.fold(1) { h, p -> 31 * h + p.rotulo.hashCode() + p.area.hashCode() + p.estado.hashCode() } * 31 + escritos.fold(7) { h, e -> 31 * h + e.texto.hashCode() + e.area.hashCode() }
}

object Olho {
    /** Todas as janelas do processo, de baixo para cima (a Activity, as folhas, os diálogos). */
    fun janelas(): List<View> {
        val g = Class.forName("android.view.WindowManagerGlobal")
        val i = g.getMethod("getInstance").invoke(null)
        val f = g.getDeclaredField("mViews").apply { isAccessible = true }
        @Suppress("UNCHECKED_CAST") val v = f.get(i) as List<View>
        return v.filter { it.isAttachedToWindow && it.visibility == View.VISIBLE && it.width > 0 && !passageira(it) }
    }

    /** O menu de copiar e colar do Android: não recebe o voltar nem é tela do app. */
    private fun passageira(v: View) = ((v.layoutParams as? android.view.WindowManager.LayoutParams)?.flags ?: 0) and android.view.WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE != 0

    private fun raiz(v: View): RootForTest? {
        if (v is RootForTest) return v
        if (v is ViewGroup) for (i in v.childCount - 1 downTo 0) raiz(v.getChildAt(i))?.let { return it }
        return null
    }

    /** Onde o conteúdo começa dentro da janela [v]. */
    fun margem(v: View): Pair<Int, Int> {
        val c = raiz(v) as? View ?: return 0 to 0
        val a = IntArray(2).also(v::getLocationInWindow)
        val b = IntArray(2).also(c::getLocationInWindow)
        return b[0] - a[0] to b[1] - a[1]
    }

    private fun corrente(n: SemanticsNode): List<LayoutInfo> {
        val v = ArrayList<LayoutInfo>()
        var l: LayoutInfo? = n.layoutInfo
        while (l != null) {
            v += l
            l = l.parentInfo
        }
        v.reverse()
        return v
    }

    fun olhar(): Quadro? {
        val (janela, r) = janelas().asReversed().firstNotNullOfOrNull { v -> raiz(v)?.let { v to it } } ?: return null
        val densidade = janela.resources.displayMetrics.density
        val dono = r.semanticsOwner
        val nos = ArrayList<SemanticsNode>()
        fun descer(n: SemanticsNode) {
            if (n.layoutInfo.isPlaced) {
                nos += n
                n.children.forEach(::descer)
            }
        }
        descer(dono.unmergedRootSemanticsNode)
        val inteira = dono.unmergedRootSemanticsNode.size.toSize()
        // as camadas da tela (as abas, o player cheio, as boas-vindas): a última que cobre tudo esconde as de baixo
        val diz = nos.filter { it.config.contains(SemanticsProperties.Text) || it.config.contains(SemanticsActions.OnClick) || it.config.contains(SemanticsProperties.ContentDescription) || it.config.contains(SemanticsProperties.VerticalScrollAxisRange) }
        val cadeias = diz.map { it to corrente(it) }
        var d = 0
        if (cadeias.size > 1) while (cadeias.all { it.second.size > d + 1 } && cadeias.all { it.second[d] === cadeias[0].second[d] }) d++
        val camadas = LinkedHashMap<LayoutInfo, MutableSet<Int>>()
        for ((n, c) in cadeias) c.getOrNull(d)?.let { camadas.getOrPut(it) { HashSet() } += n.id }
        val cheias = camadas.keys.toList()
        val primeira = cheias.indexOfLast { it.width >= inteira.width * 0.95f && it.height >= inteira.height * 0.95f }.coerceAtLeast(0)
        val vistos = cheias.drop(primeira).flatMapTo(HashSet()) { camadas.getValue(it) }
        // um painel que cobre a tela (a letra cheia) esconde do dedo e do leitor de tela o que está debaixo dele
        nos.lastOrNull { it.config.contains(SemanticsProperties.PaneTitle) && it.size.width >= inteira.width * 0.95f && it.size.height >= inteira.height * 0.9f }?.let { painel -> vistos.removeAll { id -> nos.first { it.id == id }.let { !parente(it, painel) } } }

        val textos = ArrayList<Escrito>()
        val rolaveis = ArrayList<SemanticsNode>()
        for (n in nos) {
            if (n.id !in vistos) continue
            val area = n.boundsInRoot
            if (area.width <= 0.5f || area.height <= 0.5f) continue
            if (n.config.contains(SemanticsProperties.VerticalScrollAxisRange) || n.config.contains(SemanticsProperties.HorizontalScrollAxisRange)) rolaveis += n
            val t = n.config.getOrNull(SemanticsProperties.Text)?.joinToString(" ") { it.text } ?: continue
            if (t.isBlank()) continue
            val l = ArrayList<TextLayoutResult>()
            n.config.getOrNull(SemanticsActions.GetTextLayoutResult)?.action?.invoke(l)
            textos += Escrito(t, area, Rect(n.positionInRoot, n.size.toSize()), l.firstOrNull(), n)
        }

        val pecas = ArrayList<Peca>()
        fun juntos(n: SemanticsNode) {
            val c = n.config
            val clica = c.contains(SemanticsActions.OnClick)
            val desliza = c.contains(SemanticsActions.SetProgress)
            val escreve = c.contains(SemanticsActions.SetText)
            if (n.id in vistos && (clica || desliza || escreve) && n.layoutInfo.isPlaced) {
                val a = n.boundsInRoot
                if (a.width > 1f && a.height > 1f) {
                    val rot =
                        c.getOrNull(SemanticsProperties.ContentDescription)?.joinToString(" ")?.takeIf { it.isNotBlank() }
                            ?: c.getOrNull(SemanticsProperties.Text)?.joinToString(" ") { it.text }?.takeIf { it.isNotBlank() }
                            ?: c.getOrNull(SemanticsActions.OnClick)?.label?.takeIf { it.isNotBlank() }
                            ?: c.getOrNull(SemanticsProperties.EditableText)?.text?.takeIf { it.isNotBlank() }
                            ?: ""
                    val estado = listOfNotNull(c.getOrNull(SemanticsProperties.Selected)?.toString(), c.getOrNull(SemanticsProperties.ToggleableState)?.name, c.getOrNull(SemanticsProperties.ProgressBarRangeInfo)?.current?.toString(), c.getOrNull(SemanticsProperties.StateDescription)).joinToString()
                    pecas += Peca(rot, a, n.touchBoundsInRoot, clica, c.contains(SemanticsActions.OnLongClick), desliza, escreve, !c.contains(SemanticsProperties.Disabled), estado, n, janela)
                }
            }
            n.children.forEach(::juntos)
        }
        juntos(dono.rootSemanticsNode)
        return Quadro(pecas, textos, rolaveis, janela, inteira.width, inteira.height, densidade)
    }

    private fun parente(a: SemanticsNode, b: SemanticsNode): Boolean {
        var p: SemanticsNode? = a
        while (p != null) {
            if (p.id == b.id) return true
            p = p.parent
        }
        return false
    }

    /** O que outra peça, desenhada depois, tapa bem no meio: o dedo acertaria a de cima. */
    fun tapada(q: Quadro, i: Int): Boolean {
        val p = q.pecas[i]
        return q.pecas.drop(i + 1).any { it.area.contains(p.area.center) && !parente(it.no, p.no) }
    }

    private fun rola(n: SemanticsNode, vertical: Boolean): Boolean {
        val chave = if (vertical) SemanticsProperties.VerticalScrollAxisRange else SemanticsProperties.HorizontalScrollAxisRange
        var p: SemanticsNode? = n
        while (p != null) {
            if (p.config.contains(chave)) return true
            p = p.parent
        }
        return false
    }

    /** O que está errado nesta tela, para quem olha e para quem usa o leitor de tela. */
    fun problemas(q: Quadro): List<Problema> {
        val v = ArrayList<Problema>()
        val dp = q.densidade
        for (p in q.pecas) {
            if (p.rotulo.isBlank()) v += Problema("sem_nome", "", "peça sem nome para o leitor de tela, ${medida(p.area, dp)}")
            // só a peça inteira à vista: a que a rolagem corta não tem o tamanho dela
            val inteira = p.no.size.width <= p.area.width + 1 && p.no.size.height <= p.area.height + 1
            if (inteira && p.clica && p.ligada && (p.toque.width < 40 * dp || p.toque.height < 40 * dp)) {
                v += Problema("alvo_pequeno", p.rotulo, medida(p.toque, dp))
            }
        }
        for (e in q.escritos) {
            val l = e.layout
            val maisDentro = e.area.width >= e.inteira.width - 1 && e.area.height >= e.inteira.height - 1
            if (l != null && maisDentro) {
                val reticencias = (0 until l.lineCount).any { l.isLineEllipsized(it) }
                // a conta do Compose acusa por uma fração de pixel; aqui só o que se vê
                val passa = l.multiParagraph.didExceedMaxLines || l.multiParagraph.height > l.size.height + 2 || l.lineCount == 1 && !l.layoutInput.softWrap && l.multiParagraph.maxIntrinsicWidth > l.size.width + 2
                val corta = l.layoutInput.overflow != TextOverflow.Visible && passa && !reticencias
                if (corta) v += Problema("texto_cortado", e.texto, "não coube e não há reticências: ${l.multiParagraph.height.toInt()} px de altura em ${l.size.height}, texto de ${l.multiParagraph.maxIntrinsicWidth.toInt()} px de largura em ${l.size.width}")
                // um botão só com reticências não diz nada
                if (reticencias && l.layoutInput.text.length in 1..14 && l.lineCount == 1 && l.getLineEnd(0, true) <= 2) v += Problema("texto_sumido", e.texto, "só sobraram as reticências")
            }
            if (!rola(e.no, false) && (e.inteira.left < -2 || e.inteira.right > q.largura + 2)) v += Problema("texto_fora", e.texto, "passa da borda da tela: ${e.inteira.left.toInt()}..${e.inteira.right.toInt()} de ${q.largura.toInt()}")
        }
        // dois textos um em cima do outro
        val soltos = q.escritos.filter { it.area.width > 4 && it.area.height > 4 }
        for (i in soltos.indices) for (j in i + 1 until minOf(soltos.size, i + 40)) {
            val (a, b) = soltos[i] to soltos[j]
            val x = a.area.intersect(b.area)
            if (x.width > 6 * dp && x.height > 6 * dp && !parente(b.no, a.no) && !parente(a.no, b.no) && !tampado(q, a, b)) {
                v += Problema("texto_sobre_texto", a.texto, "por cima de “${b.texto.take(40)}”")
            }
        }
        if (q.escritos.isEmpty() && q.pecas.isEmpty()) v += Problema("tela_vazia", "", "nada à vista")
        return v
    }

    private fun luz(c: Int): Double {
        fun x(v: Int) = (v / 255.0).let { if (it <= 0.04045) it / 12.92 else Math.pow((it + 0.055) / 1.055, 2.4) }
        return 0.2126 * x(c shr 16 and 255) + 0.7152 * x(c shr 8 and 255) + 0.0722 * x(c and 255)
    }

    /** O canto de cima e o de baixo do texto têm a mesma cor de fundo? */
    private fun mesmoFundo(b: android.graphics.Bitmap, a: Rect): Boolean {
        fun comum(y: Int): Int {
            val m = HashMap<Int, Int>()
            for (x in a.left.toInt().coerceAtLeast(0) until minOf(a.right.toInt(), b.width)) m.merge(b.getPixel(x, y.coerceIn(0, b.height - 1)), 1, Int::plus)
            return m.maxByOrNull { it.value }?.key ?: 0
        }
        val (c, d) = comum(a.top.toInt() + 1) to comum(a.bottom.toInt() - 1)
        return listOf(16, 8, 0).all { kotlin.math.abs((c shr it and 255) - (d shr it and 255)) <= 24 }
    }

    /** O texto que mal se lê (WCAG AA: 4,5; 3 nas letras grandes), pelo que está desenhado: o fundo é a cor que mais aparece em volta. */
    fun contrastes(q: Quadro, b: android.graphics.Bitmap): Leitura {
        val v = ArrayList<Problema>()
        val cores = ArrayList<Triple<Int, Int, Int>>()
        val sp = q.densidade * (q.escritos.firstNotNullOfOrNull { it.layout?.layoutInput?.density?.fontScale } ?: 1f)
        // a lista passa por trás da barra de baixo, esmaecendo: o que está ali se lê rolando
        val barra = q.escritos.filter { it.area.top > q.janela.height * 0.75f && !rola(it.no, true) }.minOfOrNull { it.area.top - 48 * q.densidade } ?: Float.MAX_VALUE
        for (e in q.escritos) {
            val i = e.layout?.layoutInput ?: continue
            if (e.area.bottom > barra && rola(e.no, true)) continue
            // só o que está inteiro à vista e ligado: o apagado de propósito fica de fora, como na regra
            if (e.area.width < e.inteira.width - 1 || e.area.height < e.inteira.height - 1) continue
            if (generateSequence(e.no) { it.parent }.any { it.config.contains(SemanticsProperties.Disabled) }) continue
            val cor = i.style.color
            if (cor.alpha == 0f || !cor.toString().contains("sRGB")) continue
            // metade sob um aviso, ou no esmaecido do fim da lista: o fundo de cima não é o de baixo
            if (Ui.alturaAviso > 0.dp && e.area.bottom > q.janela.height - (Ui.alturaAviso.value + 160) * q.densidade) continue
            if (!mesmoFundo(b, e.area)) continue
            val conta = HashMap<Int, Int>()
            var n = 0
            var y = e.area.top.toInt().coerceAtLeast(0)
            while (y < minOf(e.area.bottom.toInt(), b.height)) {
                var x = e.area.left.toInt().coerceAtLeast(0)
                while (x < minOf(e.area.right.toInt(), b.width)) {
                    conta.merge(b.getPixel(x, y), 1, Int::plus)
                    n++
                    x += 2
                }
                y += 2
            }
            val (fundo, quantos) = conta.maxByOrNull { it.value } ?: continue
            // capa ou degradê por baixo: não há um fundo só para comparar
            if (quantos < n * 0.4) continue
            val f = Color(fundo)
            val tinta = cor.compositeOver(f)
            // só o que está mesmo desenhado com essa cor: o que um aviso cobre, ou o que a tela apaga de propósito, não conta
            val t = tinta.toArgb()
            fun perto(c: Int) = listOf(16, 8, 0).all { kotlin.math.abs((c shr it and 255) - (t shr it and 255)) <= 10 }
            if (conta.entries.sumOf { if (perto(it.key)) it.value else 0 } < 8) continue
            cores += Triple(e.no.id, fundo, t)
            val (l1, l2) = luz(t) to luz(fundo)
            val c = (maxOf(l1, l2) + 0.05) / (minOf(l1, l2) + 0.05)
            // o cabeçalho que fica grudado no alto cobre a lista que passa por trás dele
            if (c < 1.1 && q.pecas.any { it.area.overlaps(e.area) && !parente(it.no, e.no) && itemDaLista(it.no) !== itemDaLista(e.no) }) continue
            val letra = i.style.fontSize.value
            val grande = letra * sp / q.densidade >= 24 || letra * sp / q.densidade >= 18.5 && (i.style.fontWeight?.weight ?: 400) >= 700
            if (c < (if (grande) 3.0 else 4.5) - 0.05) v += Problema("pouco_contraste", e.texto, "contraste %.1f".format(java.util.Locale.ROOT, c))
        }
        return Leitura(cores, v)
    }

    /** As barras de baixo e de cima flutuam sobre a lista: passar por trás delas é o desenho. */
    private fun noPlayerPequeno(n: SemanticsNode) = generateSequence(n) { it.parent }.any { app.audiophile.tr("Abrir o player") in it.config.getOrNull(SemanticsProperties.ContentDescription).orEmpty() }

    private fun clicavel(n: SemanticsNode) = generateSequence(n) { it.parent }.any { it.config.contains(SemanticsActions.OnClick) }

    private fun tampado(q: Quadro, a: Escrito, b: Escrito): Boolean {
        // o player pequeno é um cartão opaco: o texto solto da página passa por trás dele (um botão por trás dele é defeito)
        if (noPlayerPequeno(a.no) && !clicavel(b.no) || noPlayerPequeno(b.no) && !clicavel(a.no)) return true
        val rolaA = rola(a.no, true)
        val rolaB = rola(b.no, true)
        if (rolaA != rolaB) return true
        // duas linhas da mesma lista só se cruzam quando uma delas é o cabeçalho que fica grudado no alto
        val (x, y) = itemDaLista(a.no) to itemDaLista(b.no)
        return x != null && y != null && x !== y
    }

    private fun itemDaLista(n: SemanticsNode): LayoutInfo? {
        var p: SemanticsNode? = n
        while (p != null && !p.config.contains(SemanticsProperties.VerticalScrollAxisRange)) p = p.parent
        val lista = p?.layoutInfo ?: return null
        var l: LayoutInfo? = n.layoutInfo
        while (l != null && l.parentInfo !== lista) l = l.parentInfo
        return l
    }

    private fun medida(r: Rect, dp: Float) = "${(r.width / dp).toInt()}×${(r.height / dp).toInt()} dp"
}

class Problema(val tipo: String, val onde: String, val texto: String)

/** Uma medida de contraste: os problemas, e de que cores (o texto, o fundo, a tinta) eles saíram. */
class Leitura(val cores: List<Triple<Int, Int, Int>>, val problemas: List<Problema>)
