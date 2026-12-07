package app.audiophile.ui

import androidx.compose.ui.draw.clip
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.animation.core.animateFloatAsState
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import app.audiophile.Colecao
import app.audiophile.Origem
import app.audiophile.estado
import app.audiophile.tema.Icones
import app.audiophile.tema.Tato
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.cores
import app.audiophile.tema.tato

/**
 * O esqueleto das telas de coleção (álbum, artista, gênero, amadas): um degradê da cor da capa que
 * desce até o fundo, a capa grande, título, ações e a lista. Ao rolar, uma barra com o título aparece.
 */
@Composable
private fun TelaColecao(
    titulo: String,
    corFundo: Color,
    nav: Navegacao,
    pad: PaddingValues,
    cabeca: @Composable () -> Unit,
    corpo: LazyListScope.() -> Unit,
) {
    val lista = rememberLazyListState()
    Box(Modifier.fillMaxSize().background(cores.bg)) {
        LazyColumn(Modifier.fillMaxSize(), lista, contentPadding = pad) {
            item(key = "cabeca") {
                Box(Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(corFundo, corFundo.copy(alpha = 0.55f), cores.bg)))) {
                    Column(Modifier.windowInsetsPadding(WindowInsets.statusBars).padding(top = 56.dp)) { cabeca() }
                }
            }
            corpo()
        }
        BarraTopo(lista, titulo, corFundo, nav)
    }
}

@Composable
private fun BarraTopo(lista: LazyListState, titulo: String, cor: Color, nav: Navegacao) {
    val rolou by remember { derivedStateOf { lista.firstVisibleItemIndex > 0 || lista.firstVisibleItemScrollOffset > 520 } }
    val alfa by animateFloatAsState(if (rolou) 1f else 0f, Tokens.smooth(), label = "barra")
    Box(Modifier.fillMaxWidth()) {
        Box(Modifier.matchParentSize().graphicsLayer { alpha = alfa }.background(Brush.verticalGradient(listOf(cor, cor.copy(alpha = 0.92f)))))
        Row(Modifier.windowInsetsPadding(WindowInsets.statusBars).height(56.dp).padding(horizontal = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
            BotaoIcone(Icones.arrowLeft, "Voltar") { nav.voltar() }
            Texto(titulo, Tokens.tipoHeadline, modifier = Modifier.weight(1f).graphicsLayer { alpha = alfa })
        }
    }
}

@Composable
private fun CapaGrande(hash: String?, icone: androidx.compose.ui.graphics.vector.ImageVector = Icones.disc3, redonda: Boolean = false) {
    Box(Modifier.fillMaxWidth().padding(top = Tokens.x2, bottom = Tokens.x5), contentAlignment = Alignment.Center) {
        Capa(
            hash,
            Modifier.size(232.dp).shadow(24.dp, if (redonda) RoundedCornerShape(50) else RoundedCornerShape(Tokens.raioSmall)),
            raio = Tokens.raioSmall,
            grande = true,
            icone = icone,
            redonda = redonda,
        )
    }
}

/** A linha de ações: amar e embaralhar à esquerda, o botão de tocar grande à direita. */
@Composable
private fun Acoes(faixas: List<Int>, c: Colecao, amada: Boolean?, aoAmar: (() -> Unit)?, alvo: Alvo? = null) {
    val t = estado.tocador
    val view = LocalView.current
    val tocandoDaqui = t.atual != null && t.atual in faixas && t.fila == faixas
    val de = alvo?.let { origemDe(c, it) }
    Row(Modifier.fillMaxWidth().padding(start = Tokens.x2, end = Tokens.x4, top = Tokens.x2, bottom = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
        if (amada != null && aoAmar != null) {
            BotaoIcone(if (amada) Icones.heartFill else Icones.heart, if (amada) "Tirar das amadas" else "Amar tudo", if (amada) acento else cores.textMuted, 26.dp) {
                view.tato(Tato.Confirmar)
                aoAmar()
            }
        }
        BotaoIcone(Icones.shuffle, "Tocar embaralhado", cores.textMuted, 24.dp) {
            view.tato(Tato.Confirmar)
            if (faixas.isNotEmpty()) t.tocar(faixas, (faixas.indices).random(), embaralhar = true, de = de)
        }
        if (alvo != null) BotaoIcone(Icones.ellipsis, "Mais ações", cores.textMuted, 24.dp) { Ui.acoes = alvo }
        Spacer(Modifier.weight(1f))
        BotaoTocar(tocandoDaqui && t.tocando) { if (tocandoDaqui) t.alternar() else t.tocar(faixas, 0, de = de) }
    }
}

@Composable
fun TelaAlbum(c: Colecao, i: Int, nav: Navegacao, pad: PaddingValues) {
    val a = c.albuns.getOrNull(i) ?: return
    val cor = coresDaCapa(a.capa)
    val ordemAlbum = estado.prefs.ordemFaixasDoAlbum
    val faixas = remember(c, i, ordemAlbum) { if (ordemAlbum == "Disco") c.faixasDoAlbum(i) else c.ordenar(c.faixasDoAlbum(i), ordemAlbum) }
    val todasAmadas = faixas.isNotEmpty() && faixas.all { c.faixas[it].amada }
    val discos = ordemAlbum == "Disco" && faixas.map { c.faixas[it].disco }.distinct().size > 1
    TelaColecao(a.titulo, cor.fundo, nav, pad, {
        CapaGrande(a.capa)
        Column(Modifier.padding(horizontal = Tokens.x4)) {
            Texto(a.titulo, Tokens.tipoTitle1, linhas = 3)
            Spacer(Modifier.height(Tokens.x2))
            val art = c.artistaPorNome[a.artista]
            Row(
                Modifier.then(if (art != null) Modifier.toque(0.97f, a.artista) { nav.abrir(Tela.Artista(art)) } else Modifier),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Capa(art?.let { c.capaDoArtista(c.artistas[it]) }, Modifier.size(24.dp), redonda = true, icone = Icones.userRound)
                Spacer(Modifier.width(Tokens.x2))
                Texto(a.artista, Tokens.tipoCallout, peso = 600)
            }
            Spacer(Modifier.height(Tokens.x2))
            Row(verticalAlignment = Alignment.CenterVertically) {
                val ano = if (a.ano > 0u) " · ${a.ano}" else ""
                Texto("Álbum$ano", Tokens.tipoCaption, cores.textMuted)
                Spacer(Modifier.width(Tokens.x2))
                Etiqueta(a.qualidade, destaque = a.hiRes)
            }
        }
        Acoes(faixas, c, todasAmadas, { estado.amar(faixas.map { c.faixas[it].caminho }, !todasAmadas) }, Alvo.Album(i))
    }) {
        var discoAtual = 0u
        for ((n, f) in faixas.withIndex()) {
            val d = c.faixas[f].disco
            if (discos && d != discoAtual) {
                discoAtual = d
                item(key = "d$d") {
                    Row(Modifier.padding(start = Tokens.x4, top = Tokens.x4, bottom = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icones.disc3, null, Modifier.size(16.dp), tint = cores.textMuted)
                        Spacer(Modifier.width(Tokens.x2))
                        Texto("Disco $d", Tokens.tipoCaption, cores.textMuted, peso = 600)
                    }
                }
            }
            item(key = "f$f") {
                LinhaFaixa(c, f, numero = c.faixas[f].numero.toInt().takeIf { it > 0 } ?: (n + 1), mostrarCapa = false) {
                    estado.tocador.tocarDaLista(faixas, f, doPai = true, de = origemDe(c, Alvo.Album(i)))
                }
            }
        }
        item(key = "rodape") {
            Texto(
                "${plural(faixas.size, "faixa", "faixas")} · ${duracaoLonga(a.duracaoMs.toLong())}",
                Tokens.tipoCaption,
                cores.textFaint,
                numeros = true,
                modifier = Modifier.padding(Tokens.x4),
            )
        }
    }
}

@Composable
fun TelaArtista(c: Colecao, i: Int, nav: Navegacao, pad: PaddingValues) {
    val a = c.artistas.getOrNull(i) ?: return
    val capa = c.capaDoArtista(a)
    val cor = coresDaCapa(capa)
    val populares = remember(c, i) { c.populares(a, 5) }
    val ordemArtista = estado.prefs.ordemFaixasDoArtista
    val todas = remember(c, i, ordemArtista) { c.ordenar(a.albuns.flatMap { c.faixasDoAlbum(it.toInt()) }, ordemArtista) }
    TelaColecao(a.nome, cor.fundo, nav, pad, {
        CapaGrande(capa, Icones.userRound, redonda = true)
        Column(Modifier.padding(horizontal = Tokens.x4)) {
            Texto(a.nome, Tokens.tipoDisplay, linhas = 2)
            Spacer(Modifier.height(Tokens.x1))
            Texto("${plural(a.albuns.size, "álbum", "álbuns")} · ${plural(a.faixas.size, "faixa", "faixas")}", Tokens.tipoCaption, cores.textMuted)
        }
        Acoes(todas, c, null, null, Alvo.Artista(i))
    }) {
        item(key = "pop-t") { Texto("Populares", Tokens.tipoTitle2, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x3, bottom = Tokens.x2)) }
        items(populares, key = { "p$it" }) { f -> LinhaFaixa(c, f) { estado.tocador.tocarDaLista(populares, f, doPai = true, de = origemDe(c, Alvo.Artista(i))) } }
        item(key = "disc") {
            Column(Modifier.padding(top = Tokens.x6)) {
                Texto("Discografia", Tokens.tipoTitle2, modifier = Modifier.padding(start = Tokens.x4, bottom = Tokens.x3))
                val albuns = a.albuns.map { it.toInt() }.sortedByDescending { c.albuns[it].ano }
                LazyRow(contentPadding = PaddingValues(horizontal = Tokens.x4), horizontalArrangement = Arrangement.spacedBy(Tokens.x4)) {
                    items(albuns, key = { it }) { al ->
                        val ano = c.albuns[al].ano
                        CartaoAlbum(c, al, 140.dp, if (ano > 0u) "$ano · Álbum" else "Álbum") { nav.abrir(Tela.Album(al)) }
                    }
                }
            }
        }
    }
}

@Composable
fun TelaGenero(c: Colecao, i: Int, nav: Navegacao, pad: PaddingValues) {
    val g = c.info.generos.getOrNull(i) ?: return
    val ordemGenero = estado.prefs.ordemFaixasDoGenero
    val faixas = remember(c, i, ordemGenero) { c.ordenar(g.faixas.map { it.toInt() }, ordemGenero) }
    val albuns = remember(c, i) { faixas.map { c.faixas[it].album.toInt() }.distinct() }
    TelaColecao(g.nome, corDoGenero(g.nome).copy(alpha = 0.85f), nav, pad, {
        Column(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x6)) {
            Texto(g.nome, Tokens.tipoDisplay, linhas = 2)
            Spacer(Modifier.height(Tokens.x1))
            Texto("${plural(albuns.size, "álbum", "álbuns")} · ${plural(faixas.size, "faixa", "faixas")}", Tokens.tipoCaption, cores.textMuted)
        }
        Acoes(faixas, c, null, null, Alvo.Faixas(g.nome, faixas.map { c.faixas[it].caminho }))
    }) {
        for (trio in albuns.chunked(3)) {
            item(key = "g${trio.first()}") {
                Row(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2), horizontalArrangement = Arrangement.spacedBy(Tokens.x3)) {
                    for (al in trio) Box(Modifier.weight(1f)) { CartaoAlbum(c, al, null) { nav.abrir(Tela.Album(al)) } }
                    repeat(3 - trio.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

@Composable
fun TelaAmadas(c: Colecao, nav: Navegacao, pad: PaddingValues) {
    val faixas = c.amadas
    TelaColecao("Faixas amadas", acento.copy(alpha = 0.7f), nav, pad, {
        Box(Modifier.fillMaxWidth().padding(top = Tokens.x2, bottom = Tokens.x5), contentAlignment = Alignment.Center) {
            CapaAmadas(Modifier.size(232.dp).shadow(24.dp, RoundedCornerShape(Tokens.raioSmall)))
        }
        Column(Modifier.padding(horizontal = Tokens.x4)) {
            Texto("Faixas amadas", Tokens.tipoTitle1)
            Spacer(Modifier.height(Tokens.x1))
            Texto(plural(faixas.size, "faixa", "faixas"), Tokens.tipoCaption, cores.textMuted)
        }
        Acoes(faixas, c, null, null, Alvo.Faixas("Faixas amadas", faixas.map { c.faixas[it].caminho }))
    }) {
        items(faixas, key = { "a$it" }) { f -> LinhaFaixa(c, f) { estado.tocador.tocarDaLista(faixas, f, de = Origem("Tocando", "Faixas amadas")) } }
    }
}

/**
 * Uma playlist do aparelho: o mosaico das capas, ações e as faixas. "Editar" troca o toque por
 * subir/descer/tirar, e o que muda vai direto ao núcleo.
 */
@Composable
fun TelaPlaylist(c: Colecao, id: Long, nav: Navegacao, pad: PaddingValues) {
    val p = estado.playlists.firstOrNull { it.id == id }
    if (p == null) {
        Box(Modifier.fillMaxSize().background(cores.bg))
        return
    }
    val faixas = remember(c, p) { p.faixas.mapNotNull { c.porCaminho[it] } }
    val primeira = faixas.firstNotNullOfOrNull { c.faixas[it].capa ?: c.albuns[c.faixas[it].album.toInt()].capa }
    val cor = coresDaCapa(primeira)
    var editando by remember { mutableStateOf(false) }
    val view = LocalView.current
    TelaColecao(p.nome, cor.fundo, nav, pad, {
        Box(Modifier.fillMaxWidth().padding(top = Tokens.x2, bottom = Tokens.x5), contentAlignment = Alignment.Center) {
            CapaPlaylist(c, p.faixas, Modifier.size(232.dp).shadow(24.dp, RoundedCornerShape(Tokens.raioSmall)).clip(RoundedCornerShape(Tokens.raioSmall)))
        }
        Column(Modifier.padding(horizontal = Tokens.x4)) {
            Texto(p.nome, Tokens.tipoTitle1, linhas = 3)
            Spacer(Modifier.height(Tokens.x1))
            val ms = faixas.sumOf { c.faixas[it].duracaoMs.toLong() }
            Texto("Playlist · ${plural(p.faixas.size, "faixa", "faixas")} · ${duracaoLonga(ms)}", Tokens.tipoCaption, cores.textMuted, numeros = true)
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f)) { Acoes(faixas, c, null, null, Alvo.Playlist(id)) }
        }
        Row(Modifier.padding(horizontal = Tokens.x4), verticalAlignment = Alignment.CenterVertically) {
            Chip(if (editando) "Pronto" else "Editar", editando) { editando = !editando }
        }
    }) {
        if (faixas.isEmpty()) {
            item(key = "vazia") {
                Vazio(Icones.listPlus, "Playlist vazia", "Segure uma faixa, um álbum ou um artista e escolha \u201cAdicionar a uma playlist\u201d.")
            }
        }
        itemsIndexed(p.faixas, key = { n, cm -> "pl$n/$cm" }) { n, cm ->
            val f = c.porCaminho[cm] ?: return@itemsIndexed
            if (!editando) {
                LinhaFaixa(c, f) { estado.tocador.tocarDaLista(faixas, f, de = origemDe(c, Alvo.Playlist(id))) }
            } else {
                Row(Modifier.fillMaxWidth().height(64.dp).padding(start = Tokens.x4), verticalAlignment = Alignment.CenterVertically) {
                    Capa(c.albuns[c.faixas[f].album.toInt()].capa, Modifier.size(44.dp))
                    Spacer(Modifier.width(Tokens.x3))
                    Column(Modifier.weight(1f)) {
                        Texto(c.faixas[f].titulo, Tokens.tipoBody)
                        Texto(c.faixas[f].artistas.joinToString(", "), Tokens.tipoCaption, cores.textMuted)
                    }
                    fun mudar(nova: List<String>) {
                        view.tato(Tato.Tique)
                        estado.playlist { it.definirFaixasDaPlaylist(id, nova); null }
                    }
                    if (n > 0) BotaoIcone(Icones.chevronLeft, "Subir", cores.textMuted, 20.dp) { mudar(p.faixas.toMutableList().apply { add(n - 1, removeAt(n)) }) }
                    if (n < p.faixas.lastIndex) BotaoIcone(Icones.chevronRight, "Descer", cores.textMuted, 20.dp) { mudar(p.faixas.toMutableList().apply { add(n + 1, removeAt(n)) }) }
                    BotaoIcone(Icones.x, "Tirar da playlist", cores.textMuted, 20.dp) { mudar(p.faixas.toMutableList().apply { removeAt(n) }) }
                }
            }
        }
    }
}
