package app.audiophile

import org.junit.Assert.assertEquals
import org.junit.Test

/** O "disco" guarda o que cada gravação deixou, como os dois arquivos do aparelho. */
class GravadorDaFilaTest {
    private class Disco {
        var fila: FilaGuardada? = null
        var daFila = Posicao(0, 0, 0)
        var solta: Posicao? = null
        var filasGravadas = 0

        fun abrir() = GravadorDaFila(daFila.fila, { f, p -> fila = f; daFila = p; filasGravadas++ }, { solta = it })

        fun retomar() = posicaoParaRetomar(daFila, solta).let { it.indice to it.ms }
    }

    private fun fila(vararg c: String, embaralhado: Boolean = false, repetir: Int = 0) = FilaGuardada(c.toList(), c.toList(), embaralhado, repetir)

    @Test
    fun `uma hora tocando grava a fila uma vez so`() {
        val d = Disco()
        val g = d.abrir()
        for (s in 0..3600 step 4) g.guardar(fila("a", "b"), 0, s * 1000L)
        assertEquals(1, d.filasGravadas)
        assertEquals(0 to 3_600_000L, d.retomar())
    }

    @Test
    fun `cada mudanca da fila vai na hora`() {
        val d = Disco()
        val g = d.abrir()
        val estados = listOf(fila("a", "b"), fila("a", "c", "b"), fila("a", "c", "b", embaralhado = true), fila("a", "c", "b", embaralhado = true, repetir = 2), fila("a"))
        for ((i, f) in estados.withIndex()) {
            g.guardar(f, 0, 0)
            assertEquals(f, d.fila)
            assertEquals(i + 1, d.filasGravadas)
        }
    }

    @Test
    fun `fila nova nao herda a posicao da anterior`() {
        val d = Disco()
        val g = d.abrir()
        g.guardar(fila("a", "b", "c"), 0, 0)
        g.guardar(fila("a", "b", "c"), 2, 90_000)
        // o app morre logo depois de trocar a fila: a posição solta ainda é a da outra
        g.guardar(fila("x", "y", "z"), 1, 0)
        assertEquals(1 to 0L, d.retomar())
    }

    @Test
    fun `reabrir o app nao confunde a posicao velha com a fila nova`() {
        val d = Disco()
        d.abrir().apply { guardar(fila("a", "b"), 0, 0); guardar(fila("a", "b"), 1, 50_000) }
        assertEquals(1 to 50_000L, d.retomar())
        d.abrir().guardar(fila("x", "y"), 0, 1_000)
        assertEquals(0 to 1_000L, d.retomar())
    }

    @Test
    fun `quem atualiza de uma versao sem o arquivo da posicao continua de onde parou`() {
        assertEquals(Posicao(0, 7, 12_345), posicaoParaRetomar(Posicao(0, 7, 12_345), null))
    }
}
