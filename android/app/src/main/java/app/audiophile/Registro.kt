package app.audiophile

import android.util.Log
import java.util.concurrent.ConcurrentHashMap
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.CopyableThreadContextElement
import kotlinx.coroutines.DelicateCoroutinesApi
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import uniffi.audiophile_nucleo.TipoLinha
import uniffi.audiophile_nucleo.trilhaComecar
import uniffi.audiophile_nucleo.trilhaContinuo
import uniffi.audiophile_nucleo.trilhaLinha
import uniffi.audiophile_nucleo.trilhaMarcar
import uniffi.audiophile_nucleo.trilhaMomento
import uniffi.audiophile_nucleo.trilhaSegurar
import uniffi.audiophile_nucleo.trilhaSoltar
import uniffi.audiophile_nucleo.trilhaTerminar

/**
 * Um valor do registro. Não há como pôr um texto solto: quem anota diz o que ele é, e o núcleo o trata. Um nome
 * de música, de pessoa ou de pasta só entra como [cod]; o que a pessoa escreveu, só como [tamanho].
 */
class Dado internal constructor(internal val tipo: String, internal val valor: String) {
    fun igual(o: Dado?) = o != null && tipo == o.tipo && valor == o.valor
}

/** Um texto do programa, escrito ali mesmo: a checagem `tools/dev/registro.py` recusa qualquer outra coisa. */
// registro-direto: aqui ela nasce
fun fixo(t: String) = Dado("f", t)

/** O código anônimo de algo da pessoa: o mesmo no relato inteiro, e o das faixas do PC igual ao de lá. */
fun cod(tipo: String, valor: String?) = Dado("c$tipo", valor.orEmpty())

/** Quantas letras e palavras tem; o texto não vai. */
fun tamanho(t: String) = Dado("t", t)

/** Um texto de fora (a mensagem de um erro): ficam as palavras técnicas, o resto vira código. */
fun limpo(t: String?) = if (t.isNullOrBlank()) Dado("f", "-") else Dado("l", t)

private val CHAVE = Regex("[a-z0-9_./+-]{1,40}")

/** Uma palavra do protocolo ou do sistema (o caminho até o PC, o código de um erro, um formato de som); o que não tem jeito disso é limpo. */
fun chave(t: String?) = if (t.isNullOrBlank()) Dado("f", "-") else if (CHAVE.matches(t)) Dado("f", t) else limpo(t)

/** O do Kotlin, e o que falhou fica no registro: uma falha engolida é a primeira a fazer falta num relato. */
inline fun <T> runCatching(f: () -> T): Result<T> = kotlin.runCatching(f).also { r -> r.exceptionOrNull()?.let(Registro::engolida) }

typealias Campo = Pair<String, Dado>

infix fun String.vale(v: Dado): Campo = this to v
infix fun String.vale(v: Int): Campo = this to Dado("n", v.toString())
infix fun String.vale(v: Long): Campo = this to Dado("n", v.toString())
infix fun String.vale(v: Float): Campo = this to Dado("d", v.toString())
infix fun String.vale(v: Double): Campo = this to Dado("d", v.toString())
infix fun String.vale(v: Boolean): Campo = this to Dado("f", if (v) "sim" else "nao")
infix fun String.vale(v: Enum<*>?): Campo = this to Dado("f", v?.name ?: "-")

/**
 * O que o app anota sobre si e sobre o que a pessoa faz nele (docs/REGISTRO.md). Vai ao núcleo, que guarda no
 * aparelho; só sai num relato que a pessoa manda, ou no de uma queda, com os dados anônimos ligados.
 *
 * Uma ação tem um número: o que ela faz depois, também em segundo plano e no PC, leva o mesmo.
 */
object Registro {
    private const val ALVO = "audiophile"

    internal val atual = ThreadLocal<Int>()

    /** A ação de agora nesta linha, ou 0. */
    val op: Int get() = atual.get() ?: 0

    private fun fio(campos: Array<out Campo>): String {
        val s = StringBuilder()
        for ((k, d) in campos) {
            if (s.isNotEmpty()) s.append(FIM)
            s.append(k).append(MEIO).append(d.tipo).append(MEIO).append(d.valor.replace(FIM, ' ').replace(MEIO, ' '))
        }
        return s.toString()
    }

    private fun linha(t: TipoLinha, nome: String, campos: Array<out Campo>) {
        // antes de o núcleo carregar, ou num teste de unidade, não há onde anotar
        kotlin.runCatching { trilhaLinha(t, nome, fio(campos), op.toUInt()) }
    }

    /** Algo que a pessoa fez e que não tem resultado a esperar. */
    fun passo(nome: String, vararg campos: Campo) = linha(TipoLinha.PASSO, nome, campos)

    /** Algo que o app ou o sistema fez. */
    fun i(nome: String, vararg campos: Campo) = linha(TipoLinha.APP, nome, campos)

    fun w(nome: String, x: Throwable? = null, vararg campos: Campo) {
        if (x != null) falhou(x)
        if (x != null) Log.w(ALVO, nome, x)
        linha(TipoLinha.AVISO, nome, if (x == null) campos else arrayOf(*campos, "erro" vale rastro(x, 4)))
    }

    fun e(nome: String, x: Throwable? = null, vararg campos: Campo) {
        if (x != null) falhou(x)
        Log.e(ALVO, nome, x)
        linha(TipoLinha.ERRO, nome, if (x == null) campos else arrayOf(*campos, "erro" vale rastro(x, 30)))
    }

    /** O que se repete depressa (arrastar, escrever): o começo e o resumo. */
    fun continuo(nome: String, vararg campos: Campo) {
        kotlin.runCatching { trilhaContinuo(nome, fio(campos)) }
    }

    /** A pessoa escreve num campo: só quanto. */
    fun digitou(campo: String, t: String) = continuo("texto.digitou", "campo" vale Dado("f", campo), "tamanho" vale t.length)

    /** A classe e a mensagem de cada causa, com até [quadros] linhas da pilha de cada uma. */
    private fun rastro(x: Throwable, quadros: Int): Dado {
        val s = StringBuilder()
        var c: Throwable? = x
        var n = 0
        while (c != null && n++ < 4) {
            if (n > 1) s.append("\nCaused by: ")
            s.append(c.javaClass.name).append(": ")
            if (c is androidx.media3.datasource.HttpDataSource.InvalidResponseCodeException) s.append("status ").append(c.responseCode).append(' ')
            s.append(c.message.orEmpty().replace('\n', ' '))
            val daqui = if (quadros > 10) c.stackTrace.toList() else c.stackTrace.filter { it.className.startsWith("app.audiophile") }
            for (q in daqui.take(quadros)) s.append("\n\tat ").append(q)
            c = c.cause.takeIf { it !== c }
        }
        return Dado("m", s.toString())
    }

    fun pilha(q: Array<StackTraceElement>) = Dado("m", q.take(24).joinToString("\n") { "at $it" })

    // ── ações: o começo, o fim e o que acontece no meio ──

    /**
     * Uma ação da pessoa. O fim sai quando [f] e tudo o que ela pôs em segundo plano acabam. Dentro de outra ação,
     * é só um passo dela.
     */
    inline fun <T> acao(nome: String, vararg campos: Campo, f: () -> T): T {
        if (op != 0) {
            i(nome, *campos)
            return f()
        }
        val n = comecar(nome, campos)
        try {
            return f()
        } catch (x: Throwable) {
            falhou(x)
            throw x
        } finally {
            terminar(n)
        }
    }

    @PublishedApi
    internal fun comecar(nome: String, campos: Array<out Campo>): Int {
        val n = kotlin.runCatching { trilhaComecar(nome, fio(campos)).toInt() }.getOrDefault(0)
        atual.set(n)
        return n
    }

    @PublishedApi
    internal fun terminar(n: Int) {
        atual.set(0)
        if (n != 0) kotlin.runCatching { trilhaTerminar(n.toUInt(), "", "") }
    }

    /** Roda [f] fora da ação de agora: o que ela liga e que fica vivo o dia todo não é parte da ação. */
    inline fun <T> foraDaAcao(f: () -> T): T {
        val n = trocar(0)
        try {
            return f()
        } finally {
            trocar(n)
        }
    }

    @PublishedApi
    internal fun trocar(n: Int): Int = op.also { atual.set(n) }

    /** A ação de agora não deu no que a pessoa queria. */
    fun marcar(motivo: Dado, cancelada: Boolean = false) {
        if (op != 0) kotlin.runCatching { trilhaMarcar(op.toUInt(), cancelada, fio(arrayOf("motivo" vale motivo))) }
    }

    /** Uma falha que o código esperava e contornou: fica no detalhe, sem alarme. */
    fun engolida(x: Throwable) {
        if (x !is kotlinx.coroutines.CancellationException) i("falha.contornada", "erro" vale rastro(x, 3))
    }

    fun falhou(x: Throwable) =
        if (x is kotlinx.coroutines.CancellationException) marcar(fixo("interrompida"), cancelada = true)
        else marcar(Dado("m", x.javaClass.name))

    /** Uma operação do app: quanto demorou e no que deu. Com [limite], a que deu certo só aparece se passar dele. */
    inline fun <T> medir(nome: String, vararg campos: Campo, limite: Long = 0, f: () -> T): T {
        val t0 = System.nanoTime()
        try {
            val r = f()
            val ms = desde(t0)
            if (ms >= limite) i(nome, *campos, "res" vale fixo("ok"), "ms" vale ms)
            return r
        } catch (x: kotlinx.coroutines.CancellationException) {
            i(nome, *campos, "res" vale fixo("cancelada"), "ms" vale desde(t0))
            throw x
        } catch (x: Throwable) {
            w(nome, x, *campos, "res" vale fixo("falhou"), "ms" vale desde(t0))
            throw x
        }
    }

    @PublishedApi
    internal fun desde(t0: Long) = (System.nanoTime() - t0) / 1_000_000

    fun momento(vararg campos: Campo) {
        kotlin.runCatching { trilhaMomento(fio(campos)) }
    }

    // ── os botões ──

    /** De onde veio cada texto da tela: a frase do código, sem o que ela recebeu no lugar das variáveis. */
    private val frases = ConcurrentHashMap<String, String>()

    fun viuFrase(naTela: String, noCodigo: String) {
        if (frases.size > 8_000) frases.clear()
        frases[naTela] = noCodigo
    }

    /** Um texto que está na tela: a frase do programa, ou o código do que é da pessoa. */
    fun daTela(t: String?): Dado = if (t.isNullOrBlank()) fixo("-") else frases[t]?.let { Dado("f", it) } ?: cod("item", t)

    /** A frase do programa que este texto é, ou o texto limpo (um aviso montado com a resposta do PC). */
    fun aviso(t: String): Dado = frases[t]?.let { Dado("f", it) } ?: limpo(t)

    private const val MEIO = '\u001e'
    private const val FIM = '\u001f'
}

/**
 * Leva a ação de quem chamou para dentro das tarefas: cada `launch` num escopo que tem isto fica com a ação que
 * valia na hora, e ela só termina quando a tarefa acabar.
 */
@OptIn(ExperimentalCoroutinesApi::class, DelicateCoroutinesApi::class)
class AcaoNaTarefa private constructor(private val op: Int, private var segura: Boolean) : CopyableThreadContextElement<Int> {
    constructor() : this(0, false)

    companion object Chave : CoroutineContext.Key<AcaoNaTarefa>

    override val key: CoroutineContext.Key<*> get() = Chave

    override fun updateThreadContext(context: CoroutineContext): Int {
        if (segura) {
            segura = false
            val t = context[Job]
            if (t == null) soltar(null) else t.invokeOnCompletion { soltar(it) }
        }
        return Registro.trocar(op)
    }

    private fun soltar(x: Throwable?) {
        val n = Registro.trocar(op)
        if (x != null) Registro.falhou(x)
        kotlin.runCatching { trilhaSoltar(op.toUInt()) }
        Registro.trocar(n)
    }

    override fun restoreThreadContext(context: CoroutineContext, oldState: Int) {
        Registro.trocar(oldState)
    }

    override fun copyForChild(): CopyableThreadContextElement<Int> {
        val n = Registro.op
        if (n == 0) return AcaoNaTarefa()
        return AcaoNaTarefa(n, kotlin.runCatching { trilhaSegurar(n.toUInt()) }.isSuccess)
    }

    override fun mergeForChild(overwritingElement: CoroutineContext.Element): CoroutineContext = overwritingElement
}
