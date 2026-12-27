package app.audiophile.ui

import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.compositeOver
import app.audiophile.tema.legivel
import app.audiophile.trf
import app.audiophile.tr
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
fun TelaColecao(
    titulo: String,
    corFundo: Color,
    nav: Navegacao,
    pad: PaddingValues,
    cabeca: @Composable () -> Unit,
    corpo: LazyListScope.() -> Unit,
) {
    val lista = rememberLazyListState()
    // o que se escreve por cima tem a cor do tema: no claro a cor da capa clareia, no escuro escurece se for preciso
    val c = cores
    val fundo = remember(corFundo, c) { legivel(corFundo.compositeOver(c.bg), if (c.bg.luminance() > 0.5f) c.textMuted else c.text) }
    Box(Modifier.fillMaxSize().background(cores.bg)) {
        LazyColumn(Modifier.fillMaxSize(), lista, contentPadding = pad) {
            item(key = "cabeca") {
                Box(Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(fundo, fundo.copy(alpha = 0.55f), cores.bg)))) {
                    Column(Modifier.windowInsetsPadding(WindowInsets.statusBars).padding(top = 56.dp)) { cabeca() }
                }
            }
            corpo()
        }
        BarraTopo(lista, titulo, fundo, nav)
    }
}

@Composable
private fun BarraTopo(lista: LazyListState, titulo: String, cor: Color, nav: Navegacao) {
    val rolou by remember { derivedStateOf { lista.firstVisibleItemIndex > 0 || lista.firstVisibleItemScrollOffset > 520 } }
    val alfa by animateFloatAsState(if (rolou) 1f else 0f, Tokens.smooth(), label = "barra")
    Box(Modifier.fillMaxWidth()) {
        // 1.0.1: opaca (o fundo sólido por baixo da cor da capa, que tem transparência): o que rola não
        // aparece através dela
        Box(Modifier.matchParentSize().graphicsLayer { alpha = alfa }.background(cores.bg).background(cor))
        Row(Modifier.windowInsetsPadding(WindowInsets.statusBars).height(comLetra(56.dp)).padding(horizontal = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
            BotaoIcone(Icones.arrowLeft, tr("Voltar")) { nav.voltar() }
            Texto(titulo, Tokens.tipoHeadline, modifier = Modifier.weight(1f).graphicsLayer { alpha = alfa })
        }
    }
}

@Composable
fun CapaGrande(hash: String?, icone: androidx.compose.ui.graphics.vector.ImageVector = Icones.disc3, redonda: Boolean = false, longo: (() -> Unit)? = null) {
    Box(Modifier.fillMaxWidth().padding(top = Tokens.x2, bottom = Tokens.x5), contentAlignment = Alignment.Center) {
        Capa(
            hash,
            Modifier.size(232.dp).shadow(24.dp, if (redonda) RoundedCornerShape(50) else RoundedCornerShape(Tokens.raioSmall)).segurar(longo),
            raio = Tokens.raioSmall,
            grande = true,
            icone = icone,
            redonda = redonda,
        )
    }
}

/** A linha de ações: amar e embaralhar à esquerda, o botão de tocar grande à direita. */
@Composable
fun Acoes(faixas: List<Int>, c: Colecao, amada: Boolean?, aoAmar: (() -> Unit)?, alvo: Alvo? = null) {
    val t = estado.tocador
    val view = LocalView.current
    val tocandoDaqui = t.atual != null && t.atual in faixas && t.fila == faixas
    val de = alvo?.let { origemDe(c, it) }
    Row(Modifier.fillMaxWidth().padding(start = Tokens.x2, end = Tokens.x4, top = Tokens.x2, bottom = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
        if (amada != null && aoAmar != null) {
            BotaoIcone(if (amada) Icones.heartFill else Icones.heart, if (amada) tr("Tirar das amadas") else tr("Amar tudo"), if (amada) acento else cores.textMuted, 26.dp) {
                view.tato(Tato.Confirmar)
                aoAmar()
            }
        }
        BotaoIcone(Icones.shuffle, tr("Tocar embaralhado"), cores.textMuted, 24.dp) {
            view.tato(Tato.Confirmar)
            if (faixas.isNotEmpty()) t.tocar(c, faixas, (faixas.indices).random(), embaralhar = true, de = de)
        }
        val esc = estado.pc.escolha
        val baixar = remember(c, alvo, esc.catalogo, esc.atual) { alvo?.let { baixarDoAlvo(c, it) } }
        baixar?.let { b ->
            BotaoIcone(b.icone, b.rotulo, if (b.marcada) acento else cores.textMuted, 24.dp, b.fazer)
        }
        if (alvo != null) BotaoIcone(Icones.ellipsis, tr("Mais ações"), cores.textMuted, 24.dp) { Ui.acoes = alvo }
        Spacer(Modifier.weight(1f))
        BotaoTocar(tocandoDaqui && t.tocando) { if (tocandoDaqui) t.alternar() else t.tocar(c, faixas, 0, de = de) }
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
    // R7.7: segurar uma faixa começa a seleção; com seleção, tocar marca/desmarca
    val sel = remember(c, i) { androidx.compose.runtime.mutableStateListOf<Int>() }
    AoVoltar(sel.isNotEmpty()) { sel.clear() }
    Box(Modifier.fillMaxSize()) {
    TelaColecao(a.titulo, cor.fundo, nav, pad, {
        CapaGrande(a.capa, longo = { Ui.acoes = Alvo.Esteira(Alvo.Album(c, i)) })
        Column(Modifier.padding(horizontal = Tokens.x4)) {
            Texto(a.titulo, Tokens.tipoTitle1, linhas = 3, modifier = Modifier.segurar { Ui.acoes = Alvo.Esteira(Alvo.Album(c, i)) })
            Spacer(Modifier.height(Tokens.x2))
            val art = c.artistaPorNome[a.artista]
            Row(
                Modifier.then(if (art != null) Modifier.toque(0.97f, a.artista, longo = { Ui.acoes = Alvo.Esteira(Alvo.Artista(c, art)) }) { nav.abrir(Tela.Artista(c, art)) } else Modifier),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Capa(art?.let { c.capaDoArtista(c.artistas[it]) }, Modifier.size(24.dp), redonda = true, icone = Icones.userRound)
                Spacer(Modifier.width(Tokens.x2))
                Texto(a.artista, Tokens.tipoCallout, peso = 600)
            }
            Spacer(Modifier.height(Tokens.x2))
            Row(verticalAlignment = Alignment.CenterVertically) {
                val ano = if (a.ano > 0u) " · ${a.ano}" else ""
                Texto(trf("Álbum{ano}", "ano" to ano), Tokens.tipoCaption, cores.textMuted)
                Spacer(Modifier.width(Tokens.x2))
                Etiqueta(a.qualidade, destaque = a.hiRes)
            }
        }
        Acoes(faixas, c, todasAmadas, { estado.amar(faixas.map { c.faixas[it].caminho }, !todasAmadas) }, Alvo.Album(c, i))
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
                        Texto(trf("Disco {d}", "d" to d), Tokens.tipoCaption, cores.textMuted, peso = 600)
                    }
                }
            }
            item(key = "f$f") {
                val alternar = { if (f in sel) sel.remove(f) else sel.add(f); Unit }
                LinhaFaixa(
                    c, f, numero = c.faixas[f].numero.toInt().takeIf { it > 0 } ?: (n + 1), mostrarCapa = false,
                    selecionada = f in sel, aoSegurar = alternar,
                ) {
                    if (sel.isNotEmpty()) alternar()
                    else estado.tocador.tocarDaLista(c, faixas, f, doPai = true, de = origemDe(c, Alvo.Album(c, i)))
                }
            }
        }
        item(key = "rodape") {
            Texto(
                "${plural(faixas.size, tr("faixa"), tr("faixas"))} · ${duracaoLonga(a.duracaoMs.toLong())}",
                Tokens.tipoCaption,
                cores.textFaint,
                numeros = true,
                modifier = Modifier.padding(Tokens.x4),
            )
        }
        if (sel.isNotEmpty()) item(key = "folga-sel") { Spacer(Modifier.height(140.dp)) }
    }
    androidx.compose.animation.AnimatedVisibility(
        sel.isNotEmpty(),
        Modifier.align(Alignment.BottomCenter).padding(bottom = pad.calculateBottomPadding() + Ui.alturaAviso),
        enter = androidx.compose.animation.slideInVertically { it } + androidx.compose.animation.fadeIn(),
        exit = androidx.compose.animation.slideOutVertically { it } + androidx.compose.animation.fadeOut(),
    ) { BarraSelecao(c, sel.toList()) { sel.clear() } }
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
            Texto("${plural(albuns.size, tr("álbum"), tr("álbuns"))} · ${plural(faixas.size, tr("faixa"), tr("faixas"))}", Tokens.tipoCaption, cores.textMuted)
        }
        Acoes(faixas, c, null, null, Alvo.Faixas(g.nome, faixas.map { c.faixas[it].caminho }))
    }) {
        for (trio in albuns.chunked(capasPorLinha)) {
            item(key = "g${trio.first()}") {
                Row(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2), horizontalArrangement = Arrangement.spacedBy(Tokens.x3)) {
                    for (al in trio) Box(Modifier.weight(1f)) { CartaoAlbum(c, al, null) { nav.abrir(Tela.Album(c, al)) } }
                    repeat(capasPorLinha - trio.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

@Composable
fun TelaAmadas(c: Colecao, nav: Navegacao, pad: PaddingValues) {
    val faixas = c.amadas
    TelaColecao(tr("Faixas amadas"), acento.copy(alpha = 0.7f), nav, pad, {
        Box(Modifier.fillMaxWidth().padding(top = Tokens.x2, bottom = Tokens.x5), contentAlignment = Alignment.Center) {
            CapaAmadas(Modifier.size(232.dp).shadow(24.dp, RoundedCornerShape(Tokens.raioSmall)))
        }
        Column(Modifier.padding(horizontal = Tokens.x4)) {
            Texto(tr("Faixas amadas"), Tokens.tipoTitle1)
            Spacer(Modifier.height(Tokens.x1))
            Texto(plural(faixas.size, tr("faixa"), tr("faixas")), Tokens.tipoCaption, cores.textMuted)
        }
        Acoes(faixas, c, null, null, Alvo.Faixas(tr("Faixas amadas"), faixas.map { c.faixas[it].caminho }))
    }) {
        items(faixas, key = { "a$it" }) { f -> LinhaFaixa(c, f) { estado.tocador.tocarDaLista(c, faixas, f, de = Origem(tr("Tocando"), tr("Faixas amadas"))) } }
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
            Texto("Playlist · ${plural(p.faixas.size, tr("faixa"), tr("faixas"))} · ${duracaoLonga(ms)}", Tokens.tipoCaption, cores.textMuted, numeros = true)
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f)) { Acoes(faixas, c, null, null, Alvo.Playlist(id)) }
        }
        Row(Modifier.padding(horizontal = Tokens.x4), verticalAlignment = Alignment.CenterVertically) {
            Chip(if (editando) tr("Pronto") else tr("Editar"), editando) { editando = !editando }
        }
    }) {
        if (faixas.isEmpty()) {
            item(key = "vazia") {
                Vazio(Icones.listPlus, tr("Playlist vazia"), tr("Segure uma faixa, um álbum ou um artista e escolha \u201cAdicionar a uma playlist\u201d."))
            }
        }
        itemsIndexed(p.faixas, key = { n, cm -> "pl$n/$cm" }) { n, cm ->
            val f = c.porCaminho[cm] ?: return@itemsIndexed
            if (!editando) {
                LinhaFaixa(c, f) { estado.tocador.tocarDaLista(c, faixas, f, de = origemDe(c, Alvo.Playlist(id))) }
            } else {
                Row(Modifier.fillMaxWidth().height(comLetra(64.dp)).padding(start = Tokens.x4), verticalAlignment = Alignment.CenterVertically) {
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
                    if (n > 0) BotaoIcone(Icones.chevronUp, tr("Subir"), cores.textMuted, 20.dp) { mudar(p.faixas.toMutableList().apply { add(n - 1, removeAt(n)) }) }
                    if (n < p.faixas.lastIndex) BotaoIcone(Icones.chevronDown, tr("Descer"), cores.textMuted, 20.dp) { mudar(p.faixas.toMutableList().apply { add(n + 1, removeAt(n)) }) }
                    BotaoIcone(Icones.x, tr("Tirar da playlist"), cores.textMuted, 20.dp) { mudar(p.faixas.toMutableList().apply { removeAt(n) }) }
                }
            }
        }
    }
}
