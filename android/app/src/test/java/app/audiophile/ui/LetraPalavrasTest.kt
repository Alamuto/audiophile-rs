package app.audiophile.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import uniffi.audiophile_nucleo.LetraInfo
import uniffi.audiophile_nucleo.LinhaLetra
import uniffi.audiophile_nucleo.PalavraLetra

class LetraPalavrasTest {
    private fun linha(ms: Int, texto: String, vararg p: Pair<Int, Int>) =
        LinhaLetra(ms.toULong(), texto, p.map { PalavraLetra(it.first.toULong(), it.second.toUInt()) })

    private val gato = linha(1000, "o gato azul", 1000 to 2, 1400 to 7, 2100 to 11)

    @Test
    fun `a palavra acende na hora dela e nao antes`() {
        assertEquals(0, palavrasCantadas(gato, 999))
        assertEquals(1, palavrasCantadas(gato, 1000))
        assertEquals(1, palavrasCantadas(gato, 1399))
        assertEquals(3, palavrasCantadas(gato, 9000))
        // voltar apaga de novo
        assertEquals(2, palavrasCantadas(gato, 1500))
    }

    @Test
    fun `o relogio so acorda na proxima palavra`() {
        assertEquals(300L, ateProximaPalavra(gato, 700))
        assertEquals(100L, ateProximaPalavra(gato, 1300))
        assertNull(ateProximaPalavra(gato, 2100))
        assertNull(ateProximaPalavra(linha(0, "sem tempo"), 0))
    }

    @Test
    fun `o trecho aceso nunca sai do texto`() {
        assertEquals(0, fimDaPalavra(gato, 0))
        assertEquals(0, fimDaPalavra(gato, -1))
        assertEquals(7, fimDaPalavra(gato, 2))
        assertEquals(4, fimDaPalavra(linha(0, "あいうえ", 0 to 2, 10 to 99), 2))
    }

    @Test
    fun `a linha atual segue a hora, e a letra sem tempo nao tem linha atual`() {
        val l = LetraInfo(true, true, listOf(gato, linha(3000, "dorme")), "LRCLIB")
        assertEquals(-1, linhaAtual(l, 500))
        assertEquals(0, linhaAtual(l, 2999))
        assertEquals(1, linhaAtual(l, 3000))
        assertEquals(-1, linhaAtual(l.copy(sincronizada = false), 3000))
    }
}
