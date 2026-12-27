package app.audiophile.ui

import app.audiophile.vale
import app.audiophile.trChave
import app.audiophile.trf
import app.audiophile.tr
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
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import kotlinx.coroutines.launch
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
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
import app.audiophile.tema.acentoTexto
import app.audiophile.tema.cores
import app.audiophile.tema.tato
import java.text.Collator

enum class Filtro(val rotuloPt: String) { Albuns(trChave("Álbuns")), Artistas(trChave("Artistas")), Faixas(trChave("Faixas")), Generos(trChave("Gêneros")), Playlists(trChave("Playlists"));

    /** R7.12: traduzido ao desenhar (o enum nasce antes do idioma). */
    val rotulo: String get() = app.audiophile.tr(rotuloPt)
}

enum class Ordem(val rotuloPt: String) { Recentes(trChave("Recentes")), Adicionados(trChave("Adicionados")), Alfabetica(trChave("Alfabética")), MaisTocados(trChave("Mais tocados"));

    /** R7.12: traduzido ao desenhar (o enum nasce antes do idioma). */
    val rotulo: String get() = app.audiophile.tr(rotuloPt)
}

private val alfabeto = Collator.getInstance().apply { strength = Collator.PRIMARY }

private val artigos = Regex("^(the|a|an|o|os|as|um|uma|el|la|los|las|le|les|der|die|das)\\s+", RegexOption.IGNORE_CASE)

/** "Ordenar sem artigos" (auto_sort_names): "The Beatles" fica no B. */
fun chaveAlfabetica(s: String): String = if (estado.prefs.ordenarSemArtigos) s.replace(artigos, "") else s

val porNome: Comparator<String> = Comparator { a, b -> alfabeto.compare(chaveAlfabetica(a), chaveAlfabetica(b)) }

/** A ordem lembrada de cada lista (songs_sort, albums_sort, ...). */
private fun ordemDe(f: Filtro): Ordem {
    val p = estado.prefs
    val n = when (f) {
        Filtro.Albuns -> p.ordemAlbuns
        Filtro.Artistas -> p.ordemArtistas
        Filtro.Faixas -> p.ordemFaixas
        Filtro.Generos -> p.ordemGeneros
        Filtro.Playlists -> p.ordemPlaylists
    }
    return Ordem.entries.firstOrNull { it.name == n } ?: Ordem.Recentes
}

private fun guardarOrdem(f: Filtro, o: Ordem) {
    val p = estado.prefs
    when (f) {
        Filtro.Albuns -> p.ordemAlbuns = o.name
        Filtro.Artistas -> p.ordemArtistas = o.name
        Filtro.Faixas -> p.ordemFaixas = o.name
        Filtro.Generos -> p.ordemGeneros = o.name
        Filtro.Playlists -> p.ordemPlaylists = o.name
    }
}

@Composable
fun TelaBiblioteca(c: Colecao, nav: Navegacao, pad: PaddingValues) {
    // as fichas visíveis e a ordem delas vêm das configurações (home_tabs)
    val fichas = estado.prefs.abas.mapNotNull { n -> Filtro.entries.firstOrNull { it.name == n } }.ifEmpty { Filtro.entries }
    var filtro by rememberSaveable { mutableStateOf(fichas.first()) }
    if (filtro !in fichas) filtro = fichas.first()
    val ordem = ordemDe(filtro)
    val grade = estado.prefs.gradeAlbuns
    val view = LocalView.current
    // R7.9: o modo Organizar (subir, descer, fixar e desafixar)
    var organizar by rememberSaveable { mutableStateOf(false) }
    val prefixo = when (filtro) {
        Filtro.Albuns -> "al:"
        Filtro.Artistas -> "ar:"
        Filtro.Playlists -> "pl:"
        Filtro.Generos -> "ge:"
        Filtro.Faixas -> null
    }
    val fixados = remember(c, estado.prefs.fixados, estado.playlists, prefixo) {
        if (prefixo == null) emptyList() else Fixar.resolver(c, nav).filter { it.chave.startsWith(prefixo) }
    }

    val so = estado.prefs.soBaixadas && c.temDoPc
    val albuns =
        remember(c, ordem, so) {
            val idx = c.albuns.indices.filter { !so || it in c.albunsBaixados }
            when (ordem) {
                Ordem.Recentes -> idx.sortedByDescending { maxOf(c.albuns[it].tocadoEm, c.albuns[it].adicionado) }
                Ordem.Adicionados -> c.albunsNovos.filter { !so || it in c.albunsBaixados }
                Ordem.Alfabetica -> idx.sortedWith { a, b -> porNome.compare(c.albuns[a].titulo, c.albuns[b].titulo) }
                Ordem.MaisTocados -> idx.sortedByDescending { c.albuns[it].tocadas }
            }
        }
    val artistas =
        remember(c, ordem, so) {
            val r =
                if (ordem == Ordem.Alfabetica) c.artistas.indices.sortedWith { a, b -> porNome.compare(c.artistas[a].nome, c.artistas[b].nome) }
                else c.artistasPrincipais
            if (so) r.filter { a -> c.artistas[a].faixas.any { it.toInt() in c.baixadas } } else r
        }
    val faixas =
        remember(c, ordem, so) {
            val idx = c.faixas.indices.filter { !so || it in c.baixadas }
            when (ordem) {
                Ordem.Recentes -> idx.sortedByDescending { c.faixas[it].tocadaEm }
                Ordem.Adicionados -> idx.sortedByDescending { c.faixas[it].adicionadaEm }
                Ordem.Alfabetica -> idx.sortedWith { a, b -> porNome.compare(c.faixas[a].titulo, c.faixas[b].titulo) }
                Ordem.MaisTocados -> idx.sortedByDescending { c.faixas[it].tocadas }
            }
        }

    LazyColumn(Modifier.fillMaxSize().background(cores.bg), contentPadding = pad) {
        item(key = "topo") {
            Row(
                Modifier.windowInsetsPadding(WindowInsets.statusBars).fillMaxWidth().padding(start = Tokens.x4, end = Tokens.x2, top = Tokens.x5),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(32.dp).clip(CircleShape).background(acento), contentAlignment = Alignment.Center) {
                    Icon(Icones.headphones, null, Modifier.size(18.dp), tint = app.audiophile.tema.LocalPaleta.current.sobreAcento)
                }
                Spacer(Modifier.width(Tokens.x3))
                Texto(tr("Sua biblioteca"), Tokens.tipoTitle2, modifier = Modifier.weight(1f))
                BotaoIcone(Icones.refreshCw, tr("Procurar música nova")) {
                    view.tato(Tato.Confirmar)
                    estado.varrer()
                }
            }
        }
        item(key = "filtros") {
            LazyRow(
                contentPadding = PaddingValues(horizontal = Tokens.x4, vertical = Tokens.x3),
                horizontalArrangement = Arrangement.spacedBy(Tokens.x2),
            ) {
                if (c.temDoPc) {
                    // R11: vale para todas as fichas; é o que toca sem o PC
                    item(key = "baixadas") {
                        FichaBaixadas(so) {
                            view.tato(Tato.Tique)
                            estado.prefs.soBaixadas = !so
                        }
                    }
                }
                items(fichas, key = { it }) { f -> Chip(f.rotulo, filtro == f) { filtro = f } }
            }
        }
        if (estado.varredura != null) item(key = "varrendo") { Varrendo() }
        if (c.vazia) {
            item(key = "vazio") { SemMusica() }
            return@LazyColumn
        }
        item(key = "ordem") {
            Row(Modifier.fillMaxWidth().padding(start = Tokens.x4, end = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
                Row(
                    Modifier.toque(0.95f, tr("Ordenar")) {
                        view.tato(Tato.Tique)
                        guardarOrdem(filtro, Ordem.entries[(ordem.ordinal + 1) % Ordem.entries.size])
                    }.padding(vertical = Tokens.x2),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(Icones.arrowUpDown, null, Modifier.size(16.dp), tint = cores.text)
                    Spacer(Modifier.width(Tokens.x2))
                    Texto(ordem.rotulo, Tokens.tipoCaption, peso = 600)
                }
                Spacer(Modifier.weight(1f))
                if (prefixo != null) {
                    Row(
                        Modifier.toque(0.95f, if (organizar) tr("Pronto") else tr("Organizar")) {
                            view.tato(Tato.Tique)
                            organizar = !organizar
                        }.padding(horizontal = Tokens.x2, vertical = Tokens.x2),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(if (organizar) Icones.check else Icones.pin, null, Modifier.size(16.dp), tint = if (organizar) acento else cores.text)
                        Spacer(Modifier.width(Tokens.x1))
                        Texto(if (organizar) tr("Pronto") else tr("Organizar"), Tokens.tipoCaption, if (organizar) acentoTexto else cores.text, peso = 600)
                    }
                }
                if (filtro == Filtro.Albuns && !organizar) {
                    BotaoIcone(if (grade) Icones.list else Icones.layoutGrid, if (grade) tr("Ver em lista") else tr("Ver em grade"), tamanho = 18.dp) { estado.prefs.gradeAlbuns = !grade }
                }
            }
        }
        if (fixados.isNotEmpty()) {
            item(key = "fixados-cab") { CabecaFixados(fixados.size) }
            items(fixados.size, key = { "fx" + fixados[it].chave }) { k ->
                LinhaFixada(fixados[k], organizar, fixados.getOrNull(k - 1)?.chave, fixados.getOrNull(k + 1)?.chave)
            }
            item(key = "fixados-fim") { Spacer(Modifier.height(Tokens.x3)) }
        }
        // os fixados saem da lista de baixo (ficam só no topo)
        val fixadas = fixados.map { it.chave }.toSet()
        val albunsSoltos = if (fixadas.isEmpty()) albuns else albuns.filter { Fixar.album(c, it) !in fixadas }
        when (filtro) {
            Filtro.Albuns -> {
                if (c.amadas.isNotEmpty()) {
                    item(key = "amadas") {
                        LinhaColecao(tr("Faixas amadas"), "Playlist · ${plural(c.amadas.size, tr("faixa"), tr("faixas"))}", { CapaPilha(c.amadas.size, it, pequena = true) { m -> CapaAmadas(m) } }) { nav.abrir(Tela.Amadas) }
                    }
                }
                if (grade && !organizar) {
                    for (trio in albunsSoltos.chunked(capasPorLinha)) {
                        item(key = "g${trio.first()}") {
                            Row(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2), horizontalArrangement = Arrangement.spacedBy(Tokens.x3)) {
                                for (i in trio) Box(Modifier.weight(1f)) { CartaoAlbum(c, i, null, longo = { Ui.acoes = Alvo.Album(c, i) }) { nav.abrir(Tela.Album(c, i)) } }
                                repeat(capasPorLinha - trio.size) { Spacer(Modifier.weight(1f)) }
                            }
                        }
                    }
                } else {
                    items(albunsSoltos, key = { "a$it" }) { i ->
                        val a = c.albuns[i]
                        val k = Fixar.album(c, i)
                        ComFixar(k.takeIf { it !in fixadas }, a.titulo, organizar) {
                            LinhaColecao(a.titulo, trf("Álbum · {artista}", "artista" to a.artista), { Capa(a.capa, it) }, a.qualidade.takeIf { a.hiRes }, { Ui.acoes = Alvo.Album(c, i) }) { nav.abrir(Tela.Album(c, i)) }
                        }
                    }
                }
            }
            Filtro.Artistas ->
                items(artistas.filter { Fixar.artista(c, it) !in fixadas }, key = { "r$it" }) { i ->
                    val a = c.artistas[i]
                    ComFixar(Fixar.artista(c, i)?.takeIf { it !in fixadas }, a.nome, organizar) {
                        LinhaColecao(a.nome, plural(a.albuns.size, tr("álbum"), tr("álbuns")), { Capa(c.capaDoArtista(a), it, redonda = true, icone = Icones.userRound) }, longo = { Ui.acoes = Alvo.Artista(c, i) }) {
                            nav.abrir(Tela.Artista(c, i))
                        }
                    }
                }
            Filtro.Faixas -> items(faixas, key = { "f$it" }) { i -> LinhaFaixa(c, i) { estado.tocador.tocarDaLista(c, faixas, i, de = Origem(tr("Tocando da biblioteca"), tr("Faixas"))) } }
            Filtro.Playlists -> {
                item(key = "nova") {
                    LinhaColecao(tr("Nova playlist"), tr("Crie e adicione faixas pela folha de ações"), {
                        Box(it.background(cores.surfaceOverlay), contentAlignment = Alignment.Center) { Icon(Icones.listPlus, null, Modifier.size(28.dp), tint = cores.text) }
                    }) {
                        Ui.texto = PedidoTexto(tr("Nova playlist"), "", tr("Criar")) { nome ->
                            estado.playlist { b -> val id = b.criarPlaylist(nome, emptyList()); estado.escopo.launch { nav.abrir(Tela.Playlist(id)) }; null }
                        }
                    }
                }
                if (c.amadas.isNotEmpty()) {
                    item(key = "amadas-p") {
                        LinhaColecao(tr("Faixas amadas"), "Playlist · ${plural(c.amadas.size, tr("faixa"), tr("faixas"))}", { CapaPilha(c.amadas.size, it, pequena = true) { m -> CapaAmadas(m) } }) { nav.abrir(Tela.Amadas) }
                    }
                }
                val pls =
                    when (ordem) {
                        Ordem.Alfabetica -> estado.playlists.sortedWith { a, b -> porNome.compare(a.nome, b.nome) }
                        Ordem.MaisTocados -> estado.playlists.sortedByDescending { p -> p.faixas.sumOf { cm -> c.porCaminho[cm]?.let { c.faixas[it].tocadas.toInt() } ?: 0 } }
                        else -> estado.playlists
                    }
                items(pls.filter { p -> Fixar.playlist(p.id) !in fixadas && (!so || p.faixas.any { c.porCaminho[it] in c.baixadas }) }, key = { "p${it.id}" }) { p ->
                    ComFixar(Fixar.playlist(p.id).takeIf { it !in fixadas }, p.nome, organizar) {
                        LinhaColecao(p.nome, "Playlist · ${plural(p.faixas.size, tr("faixa"), tr("faixas"))}", { CapaPilha(p.faixas.size, it, pequena = true) { m -> CapaPlaylist(c, p.faixas, m) } }, longo = { Ui.acoes = Alvo.Playlist(p.id) }) {
                            nav.abrir(Tela.Playlist(p.id))
                        }
                    }
                }
            }
            Filtro.Generos ->
                items(c.info.generos.indices.sortedByDescending { c.info.generos[it].faixas.size }.filter { g -> Fixar.genero(c.info.generos[g].nome) !in fixadas && (!so || c.info.generos[g].faixas.any { it.toInt() in c.baixadas }) }, key = { "g$it" }) { i ->
                    val g = c.info.generos[i]
                    ComFixar(Fixar.genero(g.nome).takeIf { it !in fixadas }, g.nome, organizar) {
                        LinhaColecao(g.nome, plural(g.faixas.size, tr("faixa"), tr("faixas")), { CapaGenero(g.nome, corDoGenero(g.nome), it, pequena = true) }) {
                            nav.abrir(Tela.Genero(c, i))
                        }
                    }
                }
        }
    }
}

/** A ficha "Baixadas": liga e desliga por cima das outras. */
@Composable
private fun FichaBaixadas(ligada: Boolean, acao: () -> Unit) {
    val fundo by androidx.compose.animation.animateColorAsState(if (ligada) acento else cores.peca, label = "baixadas")
    val cor = if (ligada) app.audiophile.tema.LocalPaleta.current.sobreAcento else cores.text
    Row(
        Modifier.height(comLetra(34.dp)).clip(CircleShape).background(fundo).toque(0.95f, tr("Baixadas"), acao = acao).padding(horizontal = Tokens.x3),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icones.circleArrowDown, null, Modifier.size(16.dp), tint = cor)
        Spacer(Modifier.width(Tokens.x2))
        Texto(tr("Baixadas"), Tokens.tipoCallout, cor)
    }
}

/** Um item da biblioteca: capa de 64, título e uma linha de apoio (e a qualidade, se for hi-res). */
@Composable
fun LinhaColecao(titulo: String, apoio: String, capa: @Composable (Modifier) -> Unit, etiqueta: String? = null, longo: (() -> Unit)? = null, abrir: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().height(comLetra(80.dp)).toque(0.98f, titulo, longo, acao = abrir).padding(horizontal = Tokens.x4),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        capa(Modifier.size(64.dp))
        Spacer(Modifier.width(Tokens.x3))
        Column(Modifier.weight(1f)) {
            Texto(titulo, Tokens.tipoBody, peso = 600)
            Spacer(Modifier.height(2.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (etiqueta != null) {
                    Etiqueta(etiqueta, destaque = true)
                    Spacer(Modifier.width(Tokens.x2))
                }
                Texto(apoio, Tokens.tipoCaption, cores.textMuted)
            }
        }
    }
}

/** A capa de uma playlist: as quatro primeiras capas diferentes num mosaico (ou o ícone). */
@Composable
fun CapaPlaylist(c: Colecao, caminhos: List<String>, modifier: Modifier) {
    val capas = remember(c, caminhos) {
        caminhos.asSequence().mapNotNull { c.porCaminho[it] }.mapNotNull { c.faixas[it].capa ?: c.albuns[c.faixas[it].album.toInt()].capa }.distinct().take(4).toList()
    }
    if (capas.size < 4) {
        Capa(capas.firstOrNull(), modifier, raio = 0.dp, icone = Icones.listMusic)
    } else {
        Column(modifier) {
            for (linha in capas.chunked(2)) {
                Row(Modifier.weight(1f)) { for (h in linha) Capa(h, Modifier.weight(1f).fillMaxSize(), raio = 0.dp) }
            }
        }
    }
}
