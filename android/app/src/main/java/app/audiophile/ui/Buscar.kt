package app.audiophile.ui

import app.audiophile.Registro
import app.audiophile.runCatching
import app.audiophile.trChave
import app.audiophile.trf
import app.audiophile.tr
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import app.audiophile.Colecao
import app.audiophile.estado
import app.audiophile.semAcento
import app.audiophile.tema.Icones
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.cores
import app.audiophile.tema.legivel
import app.audiophile.tema.estilo
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import uniffi.audiophile_nucleo.Achados

/** A cor de um gênero: sempre a mesma para o mesmo nome, em tons que aguentam texto branco. */
fun corDoGenero(nome: String): Color {
    val h = ((nome.lowercase().hashCode() % 360) + 360) % 360
    return legivel(Color(android.graphics.Color.HSVToColor(floatArrayOf(h.toFloat(), 0.62f, 0.62f))), Color.White)
}

/** O que a última busca achou, para a volta. */
private var ultimaBusca: Pair<String, Achados>? = null

@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
fun TelaBuscar(c: Colecao, nav: Navegacao, pad: PaddingValues) {
    var termo by rememberSaveable { mutableStateOf("") }
    // ao voltar de um álbum os resultados já estão lá: sem isto a tela mostrava Explorar por um instante e perdia a rolagem
    var achados by remember { mutableStateOf(ultimaBusca?.takeIf { it.first == termo }?.second) }
    var filtroBusca by rememberSaveable { mutableStateOf(FiltroBusca.Tudo) }
    val foco = LocalFocusManager.current
    LaunchedEffect(termo, c) {
        if (termo.isBlank()) {
            achados = null
            return@LaunchedEffect
        }
        if (achados == null || ultimaBusca?.first != termo) delay(60) // junta as teclas rápidas; a busca no núcleo leva poucos milissegundos
        achados = withContext(Dispatchers.IO) { runCatching { estado.bib?.buscar(termo, 30u) }.getOrNull() }
        ultimaBusca = achados?.let { termo to it }
    }

    val nestaColecao = remember(achados, c) { achados?.let { Encontrados(c, it) } }
    LazyColumn(Modifier.fillMaxSize().background(cores.bg), contentPadding = pad) {
        item(key = "titulo") {
            Texto(
                tr("Buscar"),
                Tokens.tipoTitle1,
                modifier = Modifier.windowInsetsPadding(WindowInsets.statusBars).padding(start = Tokens.x4, top = Tokens.x5, bottom = Tokens.x3),
            )
        }
        stickyHeader(key = "campo") {
            Box(Modifier.background(cores.bg).padding(horizontal = Tokens.x4, vertical = Tokens.x2)) {
                Row(
                    Modifier.fillMaxWidth().height(comLetra(48.dp)).clip(RoundedCornerShape(Tokens.raioSmall)).background(cores.text).padding(horizontal = Tokens.x3),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(Icones.search, null, Modifier.size(22.dp), tint = cores.bg)
                    Spacer(Modifier.width(Tokens.x3))
                    Box(Modifier.weight(1f)) {
                        if (termo.isEmpty()) Texto(tr("O que você quer ouvir?"), Tokens.tipoBody, cores.bg.copy(alpha = 0.6f))
                        BasicTextField(
                            termo,
                            { termo = it; Registro.digitou("busca", it) },
                            Modifier.fillMaxWidth().semantics { contentDescription = tr("Buscar na biblioteca") },
                            singleLine = true,
                            textStyle = estilo(Tokens.tipoBody, cores.bg),
                            cursorBrush = SolidColor(cores.bg),
                            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                        )
                    }
                    if (termo.isNotEmpty()) BotaoIcone(Icones.x, tr("Limpar"), cores.bg, 20.dp) { termo = "" }
                }
            }
        }
        val a = nestaColecao
        if (a == null) {
            explorar(c, nav)
        } else {
            val procurado = semAcento(termo.trim())
            val playlists = estado.playlists.filter { semAcento(it.nome).contains(procurado) }
            // R7.6: abas de resultado sublinhadas (o ajuste "filtros da busca" esconde as abas)
            if (estado.prefs.filtrosDaBusca) {
                item(key = "abas") {
                    Column(Modifier.background(cores.bg)) {
                        AbasResultado(filtroBusca, { f ->
                            when (f) {
                                FiltroBusca.Faixas -> a.faixas.size
                                FiltroBusca.Albuns -> a.albuns.size
                                FiltroBusca.Artistas -> a.artistas.size
                                FiltroBusca.Playlists -> playlists.size
                                else -> null
                            }
                        }) { filtroBusca = it }
                    }
                }
            }
            val vazio = a.faixas.isEmpty() && a.albuns.isEmpty() && a.artistas.isEmpty() && playlists.isEmpty()
            when {
                filtroBusca == FiltroBusca.Pc -> item(key = "pc") { CartaoPedirAoPc(termo.trim(), nav) }
                filtroBusca == FiltroBusca.Playlists -> {
                    if (playlists.isEmpty()) item(key = "nada-pl") { Vazio(Icones.listMusic, tr("Nenhuma playlist"), trf("Nenhuma playlist com “{termo}” no nome.", "termo" to termo)) }
                    items(playlists, key = { "pl${it.id}" }) { pl ->
                        LinhaColecao(pl.nome, "Playlist · ${plural(pl.faixas.size, tr("faixa"), tr("faixas"))}", { Capa(pl.faixas.firstNotNullOfOrNull { cam -> c.porCaminho[cam]?.let { f -> c.faixas[f].capa } }, it, icone = Icones.listMusic) }) {
                            foco.clearFocus()
                            nav.abrir(Tela.Playlist(pl.id))
                        }
                    }
                }
                vazio && filtroBusca == FiltroBusca.Tudo -> {
                    item(key = "nada") { Vazio(Icones.search, trf("Nada no aparelho com “{termo}”", "termo" to termo), tr("Confira a grafia, ou peça ao PC.")) }
                    item(key = "pc") { CartaoPedirAoPc(termo.trim(), nav) }
                }
                else -> {
                    resultados(c, a, nav, filtroBusca) { foco.clearFocus() }
                    if (filtroBusca == FiltroBusca.Tudo) {
                        if (playlists.isNotEmpty()) {
                            item(key = "pl-t") { Texto(tr("Playlists"), Tokens.tipoHeadline, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x5, bottom = Tokens.x1)) }
                            items(playlists.take(4), key = { "plt${it.id}" }) { pl ->
                                LinhaColecao(pl.nome, "Playlist · ${plural(pl.faixas.size, tr("faixa"), tr("faixas"))}", { Capa(null, it, icone = Icones.listMusic) }) {
                                    foco.clearFocus()
                                    nav.abrir(Tela.Playlist(pl.id))
                                }
                            }
                        }
                        item(key = "pc-fim") { CartaoPedirAoPc(termo.trim(), nav) }
                    }
                }
            }
        }
    }
}

fun androidx.compose.foundation.lazy.LazyListScope.generos(c: Colecao, nav: Navegacao) {
    val g = c.info.generos.indices.sortedByDescending { c.info.generos[it].faixas.size }
    if (g.isEmpty()) return
    item(key = "gen-titulo") {
        Texto(tr("Gêneros"), Tokens.tipoHeadline, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x5, bottom = Tokens.x3))
    }
    for (par in g.take(12).chunked(2)) {
        item(key = "gen-${par.first()}") {
            Row(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x1), horizontalArrangement = Arrangement.spacedBy(Tokens.x3)) {
                for (i in par) CartaoGenero(c, i, Modifier.weight(1f)) { nav.abrir(Tela.Genero(c, i)) }
                if (par.size == 1) Spacer(Modifier.weight(1f))
            }
        }
    }
}

@Composable
private fun CartaoGenero(c: Colecao, i: Int, modifier: Modifier, abrir: () -> Unit) {
    val g = c.info.generos[i]
    val capa = g.faixas.firstNotNullOfOrNull { c.albuns[c.faixas[it.toInt()].album.toInt()].capa }
    Box(modifier.height(comLetra(100.dp)).clip(RoundedCornerShape(Tokens.raioSmall)).background(corDoGenero(g.nome)).toque(0.97f, g.nome, acao = abrir)) {
        Texto(g.nome, Tokens.tipoHeadline, Color.White, linhas = 2, modifier = Modifier.padding(Tokens.x3).fillMaxWidth(0.7f))
        // a capa inclinada no canto, como um disco saindo da pilha
        Capa(capa, Modifier.align(Alignment.BottomEnd).offset(x = 16.dp, y = 8.dp).size(68.dp).rotate(25f), raio = 4.dp)
    }
}

enum class FiltroBusca(val rotuloPt: String) { Tudo(trChave("Tudo")), Faixas(trChave("Faixas")), Albuns(trChave("Álbuns")), Artistas(trChave("Artistas")), Playlists(trChave("Playlists")), Pc(trChave("Pedir ao PC"));

    /** R7.12: traduzido ao desenhar (o enum nasce antes do idioma). */
    val rotulo: String get() = app.audiophile.tr(rotuloPt)
}

/** O que a busca achou, nas posições da coleção que a tela desenha. */
private class Encontrados(c: Colecao, a: Achados) {
    val faixas = c.posicoes(a.faixas)
    val albuns = c.albunsPor(a.albuns)
    val artistas = a.artistas.mapNotNull { c.artistaPorNome[it] }
}

private fun androidx.compose.foundation.lazy.LazyListScope.resultados(c: Colecao, a: Encontrados, nav: Navegacao, filtro: FiltroBusca, soltar: () -> Unit) {
    when (filtro) {
        FiltroBusca.Faixas -> {
            val fila = a.faixas
            items(fila, key = { "ff$it" }) { i -> LinhaFaixa(c, i) { soltar(); estado.tocador.tocarDaLista(c, fila, i) } }
            return
        }
        FiltroBusca.Albuns -> {
            items(a.albuns, key = { "fa$it" }) { i ->
                val al = c.albuns[i]
                LinhaColecao(al.titulo, trf("Álbum · {artista}", "artista" to al.artista), { Capa(al.capa, it) }, al.qualidade.takeIf { al.hiRes }, { Ui.acoes = Alvo.Album(c, i) }) { soltar(); nav.abrir(Tela.Album(c, i)) }
            }
            return
        }
        FiltroBusca.Artistas -> {
            items(a.artistas, key = { "fr$it" }) { i ->
                val ar = c.artistas[i]
                LinhaColecao(ar.nome, tr("Artista"), { Capa(c.capaDoArtista(ar), it, redonda = true, icone = Icones.userRound) }, longo = { Ui.acoes = Alvo.Artista(c, i) }) { soltar(); nav.abrir(Tela.Artista(c, i)) }
            }
            return
        }
        FiltroBusca.Tudo, FiltroBusca.Playlists, FiltroBusca.Pc -> {}
    }
    // o melhor resultado: o artista se o termo casou com um, senão o álbum, senão a faixa
    val topo: (@Composable () -> Unit)? =
        when {
            a.artistas.isNotEmpty() -> {
                val i = a.artistas.first()
                ({ MelhorResultado(c.capaDoArtista(c.artistas[i]), c.artistas[i].nome, tr("Artista"), true) { soltar(); nav.abrir(Tela.Artista(c, i)) } })
            }
            a.albuns.isNotEmpty() -> {
                val i = a.albuns.first()
                ({ MelhorResultado(c.albuns[i].capa, c.albuns[i].titulo, trf("Álbum · {v}", "v" to c.albuns[i].artista), false) { soltar(); nav.abrir(Tela.Album(c, i)) } })
            }
            else -> null
        }
    if (topo != null) {
        item(key = "melhor-t") { Texto(tr("Melhor resultado"), Tokens.tipoHeadline, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x4, bottom = Tokens.x3)) }
        item(key = "melhor") { topo() }
    }
    if (a.faixas.isNotEmpty()) {
        item(key = "faixas-t") { Texto(tr("Faixas"), Tokens.tipoHeadline, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x5, bottom = Tokens.x1)) }
        val fila = a.faixas
        items(fila.take(8), key = { "f$it" }) { i ->
            LinhaFaixa(c, i) {
                soltar()
                estado.tocador.tocarDaLista(c, fila, i)
            }
        }
    }
    if (a.albuns.isNotEmpty()) {
        item(key = "albuns") {
            Column(Modifier.padding(top = Tokens.x5)) {
                Texto(tr("Álbuns"), Tokens.tipoHeadline, modifier = Modifier.padding(start = Tokens.x4, bottom = Tokens.x3))
                LazyRow(contentPadding = PaddingValues(horizontal = Tokens.x4), horizontalArrangement = Arrangement.spacedBy(Tokens.x4)) {
                    items(a.albuns, key = { it }) { i -> CartaoAlbum(c, i, 130.dp) { soltar(); nav.abrir(Tela.Album(c, i)) } }
                }
            }
        }
    }
    if (a.artistas.size > 1) {
        item(key = "artistas") {
            Column(Modifier.padding(top = Tokens.x5)) {
                Texto(tr("Artistas"), Tokens.tipoHeadline, modifier = Modifier.padding(start = Tokens.x4, bottom = Tokens.x3))
                LazyRow(contentPadding = PaddingValues(horizontal = Tokens.x4), horizontalArrangement = Arrangement.spacedBy(Tokens.x4)) {
                    items(a.artistas, key = { it }) { i -> CartaoArtista(c, i, 110.dp) { soltar(); nav.abrir(Tela.Artista(c, i)) } }
                }
            }
        }
    }
}

@Composable
private fun MelhorResultado(capa: String?, titulo: String, apoio: String, redonda: Boolean, abrir: () -> Unit) {
    Column(
        Modifier.padding(horizontal = Tokens.x4).fillMaxWidth().clip(RoundedCornerShape(Tokens.raioCard)).background(cores.surfaceRaised).toque(0.98f, titulo, acao = abrir).padding(Tokens.x4)
    ) {
        Capa(capa, Modifier.size(96.dp), raio = Tokens.raioSmall, redonda = redonda, icone = if (redonda) Icones.userRound else Icones.disc3)
        Spacer(Modifier.height(Tokens.x4))
        Texto(titulo, Tokens.tipoTitle2)
        Spacer(Modifier.height(Tokens.x1))
        Texto(apoio, Tokens.tipoCallout, cores.textMuted)
    }
}
