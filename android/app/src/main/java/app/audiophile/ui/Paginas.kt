package app.audiophile.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import app.audiophile.Colecao
import app.audiophile.estado
import app.audiophile.runCatching
import app.audiophile.tema.Icones
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.acentoTexto
import app.audiophile.tema.cores
import app.audiophile.tr
import app.audiophile.trf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.audiophile_nucleo.CreditoInfo
import uniffi.audiophile_nucleo.PaginaArtistaInfo

/*
 * As páginas da R7.7 no celular, como no PC: o artista com abas (Início, Álbuns, Singles e EPs,
 * Coletâneas, Participações), a página da faixa (Letra, Créditos, Parecidas), a seleção múltipla do
 * álbum (segurar uma faixa) e "Ocultar faixa".
 */

/** Esconde ou mostra de novo uma faixa (some do Descobrir; a fila pula). */
fun alternarOculta(caminho: String) {
    val l = estado.prefs.faixasOcultas
    if (caminho in l) {
        estado.prefs.faixasOcultas = l - caminho
        Ui.avisar(tr("A faixa voltou a aparecer"))
    } else {
        estado.prefs.faixasOcultas = l + caminho
        Ui.avisar(tr("Faixa escondida: some do Descobrir e a fila pula ela"))
    }
}

/** Põe faixas na playlist "Salvos" (criando na primeira vez). */
fun salvarNosSalvos(caminhos: List<String>) {
    val existente = estado.playlists.firstOrNull { it.nome == SALVOS }
    estado.playlist { b ->
        if (existente == null) b.criarPlaylist(SALVOS, caminhos) else b.adicionarAPlaylist(existente.id, caminhos, true)
        "${plural(caminhos.size, tr("faixa"), tr("faixas"))} em $SALVOS"
    }
}

/** Abas de texto com um traço embaixo da aberta; as com contagem 0 somem. */
@Composable
fun AbasSublinhadas(abas: List<Triple<String, ImageVector?, Int?>>, aberta: Int, escolher: (Int) -> Unit) {
    Row(
        Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = Tokens.x4),
        horizontalArrangement = Arrangement.spacedBy(Tokens.x5),
    ) {
        for ((i, aba) in abas.withIndex()) {
            val (rotulo, icone, n) = aba
            if (n == 0 && i != aberta) continue
            val sel = i == aberta
            val traco by animateFloatAsState(if (sel) 1f else 0f, label = "traco")
            Column(Modifier.width(IntrinsicSize.Max).toque(0.95f, rotulo) { escolher(i) }.padding(top = Tokens.x2)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (icone != null) {
                        Icon(icone, null, Modifier.size(16.dp), tint = if (sel) cores.text else cores.textMuted)
                        Spacer(Modifier.width(Tokens.x1))
                    }
                    Texto(rotulo, Tokens.tipoBody, if (sel) cores.text else cores.textMuted)
                    if (n != null) {
                        Spacer(Modifier.width(Tokens.x1))
                        Texto("$n", Tokens.tipoCaption, if (sel) acentoTexto else cores.textMuted)
                    }
                }
                Spacer(Modifier.height(Tokens.x2))
                Box(Modifier.fillMaxWidth(traco).height(3.dp).clip(CircleShape).background(acento))
            }
        }
    }
    Box(Modifier.fillMaxWidth().height(1.dp).background(cores.outline.copy(alpha = 0.6f)))
}

// ------------------------------------------------------------------ artista

@Composable
fun TelaArtista(c: Colecao, i: Int, nav: Navegacao, pad: PaddingValues) {
    val a = c.artistas.getOrNull(i) ?: return
    val capa = c.capaDoArtista(a)
    val cor = coresDaCapa(capa)
    var pg by remember(a.nome) { mutableStateOf<PaginaArtistaInfo?>(null) }
    androidx.compose.runtime.LaunchedEffect(c, a.nome) {
        pg = withContext(Dispatchers.IO) { runCatching { estado.bib?.paginaArtista(a.nome) }.getOrNull() }
    }
    var aba by rememberSaveable(a.nome) { mutableStateOf(0) }
    val p = pg
    val ordem = p?.ordemTocar?.filter { it !in estado.prefs.faixasOcultas }?.let(c::posicoes).orEmpty()
    TelaColecao(a.nome, cor.fundo, nav, pad, {
        CapaGrande(capa, Icones.userRound, redonda = true, longo = { Ui.acoes = Alvo.Esteira(Alvo.Artista(c, i)) })
        Column(Modifier.padding(horizontal = Tokens.x4)) {
            Texto(a.nome, Tokens.tipoDisplay, linhas = 2, modifier = Modifier.segurar { Ui.acoes = Alvo.Esteira(Alvo.Artista(c, i)) })
            Spacer(Modifier.height(Tokens.x1))
            Texto("${plural(a.albuns.size, tr("álbum"), tr("álbuns"))} · ${plural(a.faixas.size, tr("faixa"), tr("faixas"))}", Tokens.tipoCaption, cores.textMuted)
        }
        // o play começa pelas suas mais tocadas
        Acoes(ordem.ifEmpty { a.faixas.map { it.toInt() } }, c, null, null, Alvo.Artista(c, i))
    }) {
        if (p == null) return@TelaColecao
        item(key = "abas") {
            AbasSublinhadas(
                listOf(
                    Triple(tr("Início"), null, null),
                    Triple(tr("Álbuns"), null, p.albuns.size),
                    Triple(tr("Singles e EPs"), null, p.singles.size),
                    Triple(tr("Coletâneas"), null, p.coletaneas.size),
                    Triple(tr("Participações"), null, p.participacoes.size),
                ),
                aba,
            ) { aba = it }
        }
        val grupos = listOf(p.albuns, p.singles, p.coletaneas, p.participacoes).map(c::albunsPor)
        if (aba == 0) {
            val mais = c.posicoes(p.maisTocadas)
            if (mais.isNotEmpty()) {
                item(key = "mt-t") { Texto(tr("Suas mais tocadas"), Tokens.tipoTitle2, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x5, bottom = Tokens.x2)) }
                items(mais, key = { "mt$it" }) { f -> LinhaFaixa(c, f) { estado.tocador.tocarDaLista(c, mais, f, doPai = true, de = origemDe(c, Alvo.Artista(c, i))) } }
            }
            p.destaque?.let(c::albumDaFaixa)?.let { d ->
                item(key = "destaque") { Destaque(c, d, c.albuns[d].tocadas > 0u) { nav.abrir(Tela.Album(c, d)) } }
            }
            val nomes = listOf(tr("Álbuns"), tr("Singles e EPs"), tr("Coletâneas"), tr("Participações"))
            for ((k, l) in grupos.withIndex()) {
                if (l.isEmpty()) continue
                item(key = "g$k") {
                    Column(Modifier.padding(top = Tokens.x6)) {
                        Row(Modifier.fillMaxWidth().padding(horizontal = Tokens.x4), verticalAlignment = Alignment.CenterVertically) {
                            Texto(nomes[k], Tokens.tipoTitle2, modifier = Modifier.weight(1f))
                            if (l.size > 3) Texto(tr("Ver tudo"), Tokens.tipoCallout, cores.textMuted, peso = 600, modifier = Modifier.toque(0.95f, tr("Ver tudo")) { aba = k + 1 })
                        }
                        Spacer(Modifier.height(Tokens.x3))
                        LazyRow(contentPadding = PaddingValues(horizontal = Tokens.x4), horizontalArrangement = Arrangement.spacedBy(Tokens.x4)) {
                            items(l, key = { it }) { al ->
                                val ano = c.albuns[al].ano
                                CartaoAlbum(c, al, 140.dp, if (ano > 0u) "$ano" else c.albuns[al].artista) { nav.abrir(Tela.Album(c, al)) }
                            }
                        }
                    }
                }
            }
        } else {
            val l = grupos[aba - 1]
            if (l.isEmpty()) item(key = "nada") { Vazio(Icones.disc3, tr("Nada aqui"), tr("Este artista não tem lançamentos deste tipo na coleção.")) }
            for (trio in l.chunked(capasPorLinha)) {
                item(key = "t${trio.first()}") {
                    Row(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2), horizontalArrangement = Arrangement.spacedBy(Tokens.x3)) {
                        for (al in trio) Box(Modifier.weight(1f)) { CartaoAlbum(c, al, null, c.albuns[al].ano.takeIf { it > 0u }?.toString()) { nav.abrir(Tela.Album(c, al)) } }
                        repeat(capasPorLinha - trio.size) { Spacer(Modifier.weight(1f)) }
                    }
                }
            }
        }
    }
}

@Composable
private fun Destaque(c: Colecao, al: Int, mais: Boolean, abrir: () -> Unit) {
    val a = c.albuns[al]
    Column(Modifier.padding(top = Tokens.x5)) {
        Texto(tr("Destaque"), Tokens.tipoTitle2, modifier = Modifier.padding(start = Tokens.x4, bottom = Tokens.x3))
        Row(
            Modifier.padding(horizontal = Tokens.x4).fillMaxWidth().clip(RoundedCornerShape(Tokens.raioCard)).background(cores.surfaceRaised).toque(0.98f, a.titulo, acao = abrir).padding(Tokens.x3),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Capa(a.capa, Modifier.size(88.dp), raio = Tokens.raioSmall)
            Spacer(Modifier.width(Tokens.x3))
            Column(Modifier.weight(1f)) {
                Texto(if (mais) tr("O QUE VOCÊ MAIS TOCA") else tr("CHEGOU POR ÚLTIMO"), Tokens.tipoMicro, acentoTexto)
                Texto(a.titulo, Tokens.tipoHeadline, linhas = 2)
                Texto(listOfNotNull(a.ano.takeIf { it > 0u }?.toString(), plural(a.faixas.size, tr("faixa"), tr("faixas"))).joinToString(" · "), Tokens.tipoCaption, cores.textMuted)
            }
        }
    }
}

// ------------------------------------------------------------------ faixa

@Composable
fun TelaFaixa(c: Colecao, i: Int, nav: Navegacao, pad: PaddingValues) {
    val f = c.faixas.getOrNull(i) ?: return
    val al = c.albuns[f.album.toInt()]
    val cor = coresDaCapa(f.capa ?: al.capa)
    var aba by rememberSaveable(f.caminho) { mutableStateOf(0) }
    var letra by remember(f.caminho) { mutableStateOf<uniffi.audiophile_nucleo.LetraInfo?>(null) }
    var creditos by remember(f.caminho) { mutableStateOf<List<CreditoInfo>>(emptyList()) }
    var achadas by remember(f.caminho) { mutableStateOf<List<String>>(emptyList()) }
    val parecidas = remember(achadas, c) { c.posicoes(achadas) }
    androidx.compose.runtime.LaunchedEffect(c, f.caminho) {
        withContext(Dispatchers.IO) {
            val b = estado.bib ?: return@withContext
            letra = runCatching { b.letra(f.caminho) }.getOrNull()
            creditos = runCatching { b.creditos(f.caminho) }.getOrDefault(emptyList())
            achadas = runCatching { b.parecidas(f.caminho, 20u, 7u, emptyList()) }.getOrDefault(emptyList())
                .filter { it !in estado.prefs.faixasOcultas }
        }
    }
    val oculta = f.caminho in estado.prefs.faixasOcultas
    TelaColecao(f.titulo, cor.fundo, nav, pad, {
        CapaGrande(f.capa ?: al.capa)
        Column(Modifier.padding(horizontal = Tokens.x4)) {
            Texto(if (oculta) tr("FAIXA · ESCONDIDA") else tr("FAIXA"), Tokens.tipoMicro, acentoTexto)
            Texto(f.titulo, Tokens.tipoTitle1, linhas = 3)
            Spacer(Modifier.height(Tokens.x1))
            Row(verticalAlignment = Alignment.CenterVertically) {
                val art = c.artistaPorNome[f.artistas.firstOrNull() ?: al.artista]
                Texto(
                    f.artistas.joinToString(", "),
                    Tokens.tipoCallout,
                    peso = 600,
                    modifier = if (art != null) Modifier.toque(0.97f, tr("Artista")) { nav.abrir(Tela.Artista(c, art)) } else Modifier,
                )
                Texto("  ·  ", Tokens.tipoCallout, cores.textMuted)
                Texto(al.titulo, Tokens.tipoCallout, cores.textMuted, modifier = Modifier.weight(1f, fill = false).toque(0.97f, tr("Álbum")) { nav.abrir(Tela.Album(c, f.album.toInt())) })
            }
            Spacer(Modifier.height(Tokens.x3))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(Tokens.x2), verticalArrangement = Arrangement.spacedBy(Tokens.x2)) {
                Chip(tr("Tocar"), true) {
                    val l = c.faixasDoAlbum(f.album.toInt())
                    estado.tocador.tocarDaLista(c, l, i, doPai = true, de = origemDe(c, Alvo.Album(c, f.album.toInt())))
                }
                Chip(if (oculta) tr("Mostrar") else tr("Ocultar"), false) { alternarOculta(f.caminho) }
                Chip(tr("Mais"), false) { acoesDaFaixaDireto(c, i) }
            }
        }
        Spacer(Modifier.height(Tokens.x4))
    }) {
        item(key = "abas") {
            AbasSublinhadas(listOf(Triple(tr("Letra"), null, null), Triple(tr("Créditos"), null, null), Triple(tr("Parecidas"), null, parecidas.size.takeIf { it > 0 })), aba) { aba = it }
        }
        when (aba) {
            0 -> {
                val l = letra
                if (l == null || l.linhas.isEmpty()) {
                    item(key = "sem") { Vazio(Icones.micVocal, tr("Sem letra"), tr("Ponha um .lrc ao lado do arquivo, ou deixe as letras online ligadas.")) }
                } else {
                    items(l.linhas.size, key = { "l$it" }) { k ->
                        val t = l.linhas[k].texto
                        if (t.isBlank()) Spacer(Modifier.height(Tokens.x3))
                        else Texto(t, Tokens.tipoHeadline, modifier = Modifier.padding(horizontal = Tokens.x4, vertical = 3.dp))
                    }
                    item(key = "origem") { Texto(trf("Letra: {origem}", "origem" to origemDaLetra(l)), Tokens.tipoCaption, cores.textFaint, modifier = Modifier.padding(Tokens.x4)) }
                }
            }
            1 -> {
                val pares = buildList {
                    add(tr("Intérpretes") to f.artistas.joinToString(", "))
                    for (cr in creditos) add(cr.papel.replaceFirstChar { it.uppercase() } to cr.nome)
                    add(tr("Álbum") to al.titulo)
                    if (f.numero > 0u) add(tr("Faixa") to "${f.numero}")
                    if (f.generos.isNotEmpty()) add(tr("Gêneros") to f.generos.joinToString(", "))
                    add(tr("Arquivo") to al.qualidade)
                    add(tr("De onde veio") to (if (f.doPc) f.local ?: tr("Só no PC: toca pela rede") else f.caminho))
                }
                items(pares.size, key = { "c$it" }) { k ->
                    Column(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2)) {
                        Texto(pares[k].first, Tokens.tipoCaption, cores.textMuted)
                        Texto(pares[k].second, Tokens.tipoBody, linhas = 4)
                    }
                }
                if (creditos.isEmpty()) {
                    item(key = "c-dica") {
                        Texto(tr("Compositor, produtor e os outros créditos aparecem quando estão nas etiquetas do arquivo."), Tokens.tipoCaption, cores.textFaint, modifier = Modifier.padding(Tokens.x4))
                    }
                }
            }
            else -> items(parecidas, key = { "p$it" }) { f2 -> LinhaFaixa(c, f2) { estado.tocador.tocarDaLista(c, parecidas, f2) } }
        }
    }
}

private fun acoesDaFaixaDireto(c: Colecao, i: Int) {
    Ui.acoes = Alvo.Faixa(c.faixas[i].caminho)
}

// ------------------------------------------------------------------ seleção do álbum

/** A barra de ações da seleção múltipla (aparece embaixo quando há faixas selecionadas). */
@Composable
fun BarraSelecao(c: Colecao, sel: List<Int>, limpar: () -> Unit) {
    val caminhos = sel.map { c.faixas[it].caminho }
    Column(
        Modifier.padding(Tokens.x3).fillMaxWidth().clip(RoundedCornerShape(Tokens.raioCard)).background(cores.surfaceRaised).padding(vertical = Tokens.x2),
    ) {
        Row(Modifier.padding(horizontal = Tokens.x4), verticalAlignment = Alignment.CenterVertically) {
            Texto(trf("{n} selecionadas", "n" to sel.size), Tokens.tipoHeadline, modifier = Modifier.weight(1f))
            BotaoIcone(Icones.x, tr("Limpar seleção"), cores.textMuted, 20.dp) { limpar() }
        }
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = Tokens.x3), horizontalArrangement = Arrangement.spacedBy(Tokens.x2)) {
            AcaoSel(Icones.listStart, tr("A seguir")) { estado.tocador.aSeguir(caminhos); Ui.avisar(tr("Toca a seguir")); limpar() }
            AcaoSel(Icones.listEnd, tr("Fila")) { estado.tocador.naFila(caminhos); Ui.avisar(tr("Na fila")); limpar() }
            AcaoSel(Icones.listPlus, tr("Playlist")) { Ui.paraPlaylist = caminhos; limpar() }
            AcaoSel(Icones.bookmark, tr("Salvar")) { salvarNosSalvos(caminhos); limpar() }
            AcaoSel(Icones.heart, tr("Amar")) { estado.amar(caminhos, true); limpar() }
        }
    }
}

@Composable
private fun AcaoSel(icone: ImageVector, rotulo: String, acao: () -> Unit) {
    Column(Modifier.toque(0.92f, rotulo, acao = acao).padding(horizontal = Tokens.x3, vertical = Tokens.x2), horizontalAlignment = Alignment.CenterHorizontally) {
        Icon(icone, null, Modifier.size(22.dp), tint = cores.text)
        Spacer(Modifier.height(Tokens.x1))
        Texto(rotulo, Tokens.tipoCaption, cores.textMuted)
    }
}
