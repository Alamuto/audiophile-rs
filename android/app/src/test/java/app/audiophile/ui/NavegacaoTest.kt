package app.audiophile.ui

import app.audiophile.QualAlbum
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** A pilha de telas volta igual depois de o Android recriar a tela (achado pela bancada do celular). */
class NavegacaoTest {
    @Test
    fun `toda tela vai e volta em texto`() {
        val v = listOf(
            Tela.Album(QualAlbum("", "Zé; & Cia", "/a b/ç.flac")), Tela.Artista("青いカワウソ"), Tela.Faixa("/x"), Tela.Genero(""), Tela.Categoria("dec:1970"), Tela.Amadas, Tela.Playlist(-3),
            Tela.Estatisticas, Tela.Configuracoes, Tela.Pedido("p"), Tela.Faltando("f"), Tela.LerQr, Tela.Pc, Tela.Escolha, Tela.EscolhaConferir, Tela.EscolhaLista("albuns"),
            Tela.EscolhaAlbum("a/b"), Tela.Conexao, Tela.Historico, Tela.Feedback, Tela.Guia, Tela.ImportarAuxio, Tela.Descobrir, Tela.ConfigGrupo("pc"),
        )
        for (t in v) assertEquals(t, lida(escrita(t)))
        assertNull(lida("TelaDeOutraVersao"))
        assertNull(lida("Playlist\u001fabc"))
        assertNull(lida(""))
    }

    @Test
    fun `a pilha de cada aba volta igual`() {
        val n = Navegacao()
        n.abrir(Tela.Playlist(1))
        n.ir(Aba.Biblioteca)
        n.abrir(Tela.Artista("A"))
        n.abrir(Tela.Album(QualAlbum("T", "A", "/f")))
        val m = Navegacao.de(n.guardar())
        assertEquals(n.aba to n.pilha.toList(), m.aba to m.pilha.toList())
        m.ir(Aba.Inicio)
        assertEquals(listOf(Tela.Raiz, Tela.Playlist(1)), m.pilha.toList())
        assertEquals(listOf<Tela>(Tela.Raiz), Navegacao.de(emptyList()).pilha.toList())
    }
}
