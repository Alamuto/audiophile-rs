package app.audiophile

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Test

/** Relato 20: vários eventos do mesmo pedido, com a lista relida no meio, punham o mesmo id duas vezes na tela. */
class ListaDoPcTest {
    private data class P(val id: String, val estado: String = "")

    private var tela = emptyList<P>()
    private val lista = ListaDoPc<P>({ it.id }) { tela = it }

    /** Uma leitura do PC que só responde quando o teste manda. */
    private class Resposta<T> { val v = CompletableDeferred<T>() }

    private fun teste(f: suspend kotlinx.coroutines.CoroutineScope.() -> Unit) = runBlocking { f() }

    private fun kotlinx.coroutines.CoroutineScope.item(id: String) = Resposta<P?>().also { r -> launch(start = CoroutineStart.UNDISPATCHED) { lista.atualizar(id) { r.v.await() } } }

    private fun kotlinx.coroutines.CoroutineScope.inteira() = Resposta<List<P>?>().also { r -> launch(start = CoroutineStart.UNDISPATCHED) { lista.recarregar { r.v.await() } } }

    private suspend fun <T> Resposta<T>.chega(x: T) {
        v.complete(x)
        kotlinx.coroutines.yield()
    }

    private suspend fun kotlinx.coroutines.CoroutineScope.comeca(vararg p: P) = inteira().chega(p.toList())

    @Test
    fun doisEventosDoMesmoPedidoNovoEntramUmaVez() = teste {
        val a = item("x")
        val b = item("x")
        a.chega(P("x", "buscando"))
        b.chega(P("x", "baixando"))
        assertEquals(listOf(P("x", "baixando")), tela)
    }

    @Test
    fun aListaRelidaNoMeioNaoTrocaOPedidoDeOutro() = teste {
        comeca(P("a"), P("b"))
        val b = item("b")
        inteira().chega(listOf(P("c"), P("a"), P("b")))
        val b2 = item("b")
        b.chega(P("b", "velha"))
        b2.chega(P("b", "nova"))
        assertEquals(listOf(P("c"), P("a"), P("b", "nova")), tela)
    }

    @Test
    fun aListaRelidaMaisCurtaNoMeioNaoQuebra() = teste {
        comeca(P("a"), P("b"))
        val b = item("b")
        val l = inteira()
        l.chega(listOf(P("a")))
        b.chega(P("b", "velha"))
        assertEquals(listOf(P("a")), tela)
    }

    @Test
    fun aRespostaVelhaDeUmItemNaoDesfazANova() = teste {
        comeca(P("a"))
        val velha = item("a")
        val nova = item("a")
        nova.chega(P("a", "nova"))
        velha.chega(P("a", "velha"))
        assertEquals(listOf(P("a", "nova")), tela)
    }

    @Test
    fun aListaVelhaNaoDesfazOItemLidoDepois() = teste {
        comeca(P("a"), P("b"))
        val l = inteira()
        item("b").chega(P("b", "nova"))
        item("c").chega(P("c", "criado depois"))
        l.chega(listOf(P("b", "velha"), P("a")))
        assertEquals(listOf(P("c", "criado depois"), P("b", "nova"), P("a")), tela)
    }

    @Test
    fun duasListasForaDeOrdem() = teste {
        val velha = inteira()
        val nova = inteira()
        nova.chega(listOf(P("b")))
        velha.chega(listOf(P("a")))
        assertEquals(listOf(P("b")), tela)
    }

    @Test
    fun idRepetidoOuVazioDoPcNaoChegaATela() = teste {
        comeca(P("a", "1"), P(""), P("b"), P("a", "2"), P(""))
        assertEquals(listOf(P("a", "1"), P("b")), tela)
        item("").chega(P(""))
        assertEquals(listOf(P("a", "1"), P("b")), tela)
    }

    @Test
    fun oQueEstavaACaminhoNaoVoltaDepoisDeEsquecerOPc() = teste {
        comeca(P("a"))
        val l = inteira()
        val a = item("a")
        lista.esvaziar()
        l.chega(listOf(P("a")))
        a.chega(P("a"))
        assertEquals(emptyList<P>(), tela)
    }

    @Test
    fun semRespostaFicaComoEstava() = teste {
        comeca(P("a"))
        inteira().chega(null)
        item("a").chega(null)
        assertEquals(listOf(P("a")), tela)
    }
}
