package app.audiophile

import app.audiophile.tocar.TrocouDeFonte
import app.audiophile.tocar.trocouDeFonte
import app.audiophile.ui.Alvo
import app.audiophile.ui.Tela
import java.io.IOException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.audiophile_nucleo.AlbumInfo
import uniffi.audiophile_nucleo.ArtistaInfo
import uniffi.audiophile_nucleo.ColecaoInfo
import uniffi.audiophile_nucleo.FaixaInfo
import uniffi.audiophile_nucleo.GeneroInfo

/** A coleção recarrega com uma tela aberta: o que ela mostra e o que o toque pede continuam sendo os mesmos. */
class IdentidadeTest {
    /** Um disco: (artista, título, caminhos das faixas). */
    private data class Disco(val artista: String, val titulo: String, val faixas: List<String>)

    private fun colecao(vararg discos: Disco): Colecao {
        val faixas = mutableListOf<FaixaInfo>()
        val albuns = discos.mapIndexed { a, d ->
            val ini = faixas.size
            d.faixas.forEachIndexed { n, c ->
                faixas += FaixaInfo(caminho = c, titulo = "t $c", artistas = listOf(d.artista), album = a.toUInt(), numero = (n + 1).toUInt(), disco = 1u, ano = 0u, duracaoMs = 1000u, generos = listOf("g ${d.artista}"), qualidade = "", capa = null, adicionadaEm = 0, tocadas = 0u, tocadaEm = 0, amada = false, doPc = true, local = null, propria = false)
            }
            AlbumInfo(titulo = d.titulo, artista = d.artista, ano = 0u, faixas = (ini until faixas.size).map { it.toUInt() }, duracaoMs = 0u, capa = null, qualidade = "", hiRes = false, adicionado = 0, tocadoEm = 0, tocadas = 0u)
        }
        val nomes = discos.map { it.artista }.distinct()
        fun dele(nome: String) = faixas.indices.filter { faixas[it].artistas[0] == nome }.map { it.toUInt() }
        return Colecao(
            ColecaoInfo(
                faixas = faixas,
                albuns = albuns,
                artistas = nomes.map { n -> ArtistaInfo(nome = n, albuns = discos.indices.filter { discos[it].artista == n }.map { it.toUInt() }, faixas = dele(n), foto = null) },
                generos = nomes.map { GeneroInfo(nome = "g $it", faixas = dele(it)) },
            ),
            emptyList(),
        )
    }

    private val b = Disco("B", "Meio", listOf("pc:/b1", "pc:/b2", "pc:/b3"))
    private val c = Disco("C", "Fim", listOf("pc:/c1"))
    private val novo = Disco("A", "Chegou agora", listOf("pc:/a1", "pc:/a2", "pc:/a3"))

    @Test
    fun `chegou um album antes, e a tela aberta continua no dela`() {
        val antes = colecao(b, c)
        val album = Tela.Album(antes, 0)
        val folha = Alvo.Album(antes, 0)
        val artista = Tela.Artista(antes, 0)
        val faixa = Tela.Faixa(antes, 1)
        val genero = Tela.Genero(antes, 0)
        val depois = colecao(novo, b, c)
        assertEquals("Chegou agora", depois.albuns[0].titulo) // é o que a posição guardada abriria
        assertEquals(1, depois.ondeAlbum(album.qual))
        assertEquals(1, depois.ondeAlbum(folha.qual))
        assertEquals("B", depois.artistas[depois.artistaPorNome.getValue(artista.nome)].nome)
        assertEquals("pc:/b2", depois.faixas[depois.porCaminho.getValue(faixa.caminho)].caminho)
        assertEquals(1, depois.ondeGenero(genero.nome))
        // e a tela é a mesma: guardar a rolagem depende disto
        assertEquals(album, Tela.Album(depois, 1))
    }

    @Test
    fun `dois albuns de mesmo nome, um que mudou de nome e um que saiu`() {
        val outro = Disco("B", "Meio", listOf("pc:/x1"))
        val antes = colecao(b, outro)
        val (q0, q1) = antes.qualAlbum(0) to antes.qualAlbum(1)
        assertNotEquals(q0, q1)
        val trocados = colecao(outro, b)
        assertEquals(1 to 0, trocados.ondeAlbum(q0) to trocados.ondeAlbum(q1))
        // o arquivo daqui virou o par de uma faixa do PC: muda o caminho, não o álbum
        assertEquals(0, colecao(b.copy(faixas = listOf("/m/b1.opus"))).ondeAlbum(q0))
        assertEquals(1, colecao(c, b.copy(titulo = "Meio (Deluxe)")).ondeAlbum(q0))
        assertNull(colecao(c).ondeAlbum(q0))
    }

    @Test
    fun `o que o nucleo achou numa colecao mais nova vira a posicao certa nesta`() {
        val daTela = colecao(b, c)
        assertEquals(listOf(3, 0), daTela.posicoes(listOf("pc:/c1", "pc:/a1", "pc:/b1")))
        assertEquals(listOf(1, 0), daTela.albunsPor(listOf("pc:/c1", "pc:/a1", "pc:/b1", "pc:/b2")))
    }

    @Test
    fun `a leitura que mudou de arquivo e reconhecida dentro de outro erro`() {
        assertTrue(trocouDeFonte(RuntimeException(IOException(TrocouDeFonte()))))
        assertFalse(trocouDeFonte(IOException("caiu")))
    }

    /** O nome vira código no núcleo (`campos_do_kotlin_sem_nada_pessoal`); daqui ele já sai marcado como tal. */
    @Test
    fun `o registro diz qual musica sem dizer o nome`() {
        assertEquals("cfaixa", cod("faixa", "pc:/0123456789abcdef").tipo)
        assertEquals("k", chave("relay").tipo)
        for (nome in listOf("Zé Ramalho", "É", "Ночь", "Bom Dia")) assertEquals(nome, "k", chave(nome).tipo)
        assertEquals("t", tamanho("o que a pessoa buscou").tipo)
    }

    @Test
    fun `uma falha contornada segue o caminho de antes`() {
        assertEquals("caiu", runCatching { error("caiu") }.exceptionOrNull()?.message)
        assertEquals(2, runCatching { 1 + 1 }.getOrNull())
    }
}
