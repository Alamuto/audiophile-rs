package app.audiophile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SonoTest {
    private val fundo = UsoDaConexao(naFrente = false)

    @Test
    fun `com o app na tela a conexao nunca fecha`() {
        assertNull(quantoAteDormir(UsoDaConexao(naFrente = true)))
        assertNull(quantoAteDormir(UsoDaConexao(naFrente = true, esperandoPc = true, esperandoPermissao = true)))
    }

    @Test
    fun `parado no fundo, fecha em ate um minuto`() {
        val t = quantoAteDormir(fundo)
        assertNotNull(t)
        assertTrue(t!! in 30_000L..60_000L)
    }

    @Test
    fun `musica do PC ou sincronia no fundo seguram a conexao, mesmo com o PC sumindo no meio`() {
        assertNull(quantoAteDormir(fundo.copy(tocandoDoPc = true)))
        assertNull(quantoAteDormir(fundo.copy(sincronizando = true)))
        assertNull(quantoAteDormir(fundo.copy(sincronizando = true, esperandoPc = true)))
    }

    @Test
    fun `esperar o PC ou a permissao dura mais, mas acaba`() {
        for (u in listOf(fundo.copy(esperandoPc = true), fundo.copy(esperandoPermissao = true))) {
            val t = quantoAteDormir(u)
            assertNotNull(t)
            assertTrue(t!! > quantoAteDormir(fundo)!!)
        }
    }

    @Test
    fun `so um pedido que ainda anda pede uma olhada depois`() {
        assertTrue(haPedidoACaminho(listOf("concluido", "baixando")))
        // parados à espera da pessoa ou de alguém ter a música: olhar de 20 em 20 min não adianta
        assertFalse(haPedidoACaminho(listOf("na_wishlist", "escolhendo", "erro", "pronto", "no_celular")))
        assertFalse(haPedidoACaminho(emptyList()))
    }

    @Test
    fun `pedidos sem estado conhecido nao contam`() = assertEquals(false, haPedidoACaminho(listOf("", "coisa_nova")))
}
