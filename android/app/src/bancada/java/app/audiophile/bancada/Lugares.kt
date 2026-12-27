package app.audiophile.bancada

import androidx.media3.common.util.UnstableApi
import app.audiophile.Colecao
import app.audiophile.Feedback
import app.audiophile.estado
import app.audiophile.ui.Aba
import app.audiophile.ui.Alvo
import app.audiophile.ui.Navegacao
import app.audiophile.ui.PedidoTexto
import app.audiophile.ui.Tela
import app.audiophile.ui.Ui

/** Um lugar do app, e como chegar nele de uma vez. [precisa] diz se dá, com os dados que há. */
class Lugar(val nome: String, val precisa: (Colecao) -> Boolean = { true }, val abrir: (Colecao, Navegacao) -> Unit)

@UnstableApi
object Lugares {
    private fun tela(nome: String, precisa: (Colecao) -> Boolean = { true }, t: (Colecao) -> Tela) = Lugar(nome, precisa) { c, n -> n.abrir(t(c)) }

    private val cheia: (Colecao) -> Boolean = { it.faixas.size > 60 }

    private fun tocar(c: Colecao, quantas: Int = 40) = estado.tocador.tocar(c, c.faixas.indices.take(quantas), 3)

    val todos: List<Lugar> = buildList {
        for (a in Aba.entries) add(Lugar("aba_${a.name}") { _, n -> n.ir(a) })
        add(tela("album_comprido", cheia) { c -> Tela.Album(c, c.albuns.indices.maxBy { c.albuns[it].faixas.size }) })
        add(tela("album_curto", cheia) { c -> Tela.Album(c, c.albuns.indices.minBy { c.albuns[it].faixas.size }) })
        add(tela("album_nome_grande", cheia) { c -> Tela.Album(c, c.albuns.indices.maxBy { c.albuns[it].titulo.length }) })
        add(tela("artista", cheia) { c -> Tela.Artista(c, c.artistasPrincipais.first()) })
        add(tela("artista_nome_grande", cheia) { c -> Tela.Artista(c, c.artistas.indices.maxBy { c.artistas[it].nome.length }) })
        add(tela("artista_que_saiu") { Tela.Artista("não existe mais") })
        add(tela("faixa", cheia) { c -> Tela.Faixa(c, 0) })
        add(tela("faixa_nome_grande", cheia) { c -> Tela.Faixa(c, c.faixas.indices.maxBy { c.faixas[it].titulo.length }) })
        add(tela("genero", cheia) { c -> Tela.Genero(c, 0) })
        for (k in listOf("chegou", "esquecidas", "nunca", "dec:1970")) add(tela("categoria_${k.replace(":", "")}") { Tela.Categoria(k) })
        add(tela("amadas") { Tela.Amadas })
        add(tela("playlist", { estado.playlists.isNotEmpty() }) { _ -> Tela.Playlist(estado.playlists.maxBy { it.faixas.size }.id) })
        add(tela("playlist_vazia", { estado.playlists.any { it.faixas.isEmpty() } }) { _ -> Tela.Playlist(estado.playlists.first { it.faixas.isEmpty() }.id) })
        add(tela("estatisticas") { Tela.Estatisticas })
        add(tela("descobrir") { Tela.Descobrir })
        add(tela("historico") { Tela.Historico })
        add(tela("configuracoes") { Tela.Configuracoes })
        for (g in listOf("aparencia", "reproducao", "biblioteca", "ouvir", "pc", "atualizacoes", "sobre")) add(tela("config_$g") { Tela.ConfigGrupo(g) })
        add(tela("pc") { Tela.Pc })
        add(tela("conexao") { Tela.Conexao })
        add(tela("escolha") { Tela.Escolha })
        add(tela("escolha_conferir") { Tela.EscolhaConferir })
        for (t in listOf("musicas", "albuns", "artistas", "playlists")) add(tela("escolha_$t") { Tela.EscolhaLista(t) })
        add(tela("pedido") { Tela.Pedido("nao-existe") })
        add(tela("faltando", cheia) { c -> Tela.Faltando(c.artistas[0].nome) })
        add(tela("importar_auxio") { Tela.ImportarAuxio })
        add(tela("feedback") { Tela.Feedback })
        add(tela("guia") { Tela.Guia })

        add(Lugar("mini_player", cheia) { c, _ -> tocar(c) })
        add(Lugar("player", cheia) { c, _ -> tocar(c); Ui.player = true })
        add(Lugar("player_letra", cheia) { c, _ ->
            val i = c.faixas.indices.firstOrNull { estado.bib?.letra(c.faixas[it].caminho) != null } ?: 0
            estado.tocador.tocar(c, listOf(i), 0)
            Ui.player = true
            Ui.letra = true
        })
        add(Lugar("fila", cheia) { c, _ -> tocar(c); Ui.fila = true })
        add(Lugar("acoes_faixa", cheia) { c, _ -> Ui.acoes = Alvo.Faixa(c.faixas[0].caminho) })
        add(Lugar("acoes_album", cheia) { c, _ -> Ui.acoes = Alvo.Album(c, 0) })
        add(Lugar("acoes_artista", cheia) { c, _ -> Ui.acoes = Alvo.Artista(c, 0) })
        add(Lugar("acoes_playlist", { estado.playlists.isNotEmpty() }) { _, _ -> Ui.acoes = Alvo.Playlist(estado.playlists[0].id) })
        add(Lugar("acoes_varias", cheia) { c, _ -> Ui.acoes = Alvo.Faixas("Amadas", c.faixas.take(30).map { it.caminho }) })
        add(Lugar("acoes_esteira", cheia) { c, _ -> Ui.acoes = Alvo.Esteira(Alvo.Album(c, 0)) })
        add(Lugar("detalhes", cheia) { c, _ -> Ui.detalhes = c.faixas[0].caminho })
        add(Lugar("para_playlist", cheia) { c, _ -> Ui.paraPlaylist = listOf(c.faixas[0].caminho) })
        add(Lugar("pede_texto") { _, _ -> Ui.texto = PedidoTexto("Nova playlist", "", "Nome") {} })
        add(Lugar("confirmar") { _, _ -> Ui.confirmar = Triple("Apagar?", "Isto não volta. ".repeat(6), {}) })
        add(Lugar("aviso") { _, _ -> Ui.avisar("Um aviso comprido o bastante para precisar de duas linhas inteiras na tela") })
    }

    /** Volta ao começo, sem depender dos botões: cada caso parte do mesmo lugar. */
    fun zerar(n: Navegacao) {
        Ui.player = false
        Ui.fila = false
        Ui.letra = false
        Ui.acoes = null
        Ui.detalhes = null
        Ui.paraPlaylist = null
        Ui.texto = null
        Ui.confirmar = null
        Ui.pedirAoPc = null
        Feedback.previa = null
        estado.tocador.parar()
        estado.tocador.player.clearMediaItems()
        for (a in Aba.entries) {
            n.ir(a)
            n.ir(a)
        }
        n.ir(Aba.Inicio)
        n.ir(Aba.Inicio)
    }
}
