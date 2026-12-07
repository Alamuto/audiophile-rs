package app.audiophile.ui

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
import app.audiophile.estado
import app.audiophile.tema.Icones
import app.audiophile.tema.Tato
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.cores
import app.audiophile.tema.tato
import java.text.Collator

enum class Filtro(val rotulo: String) { Albuns("Álbuns"), Artistas("Artistas"), Faixas("Faixas"), Generos("Gêneros") }

enum class Ordem(val rotulo: String) { Recentes("Recentes"), Adicionados("Adicionados"), Alfabetica("Alfabética"), MaisTocados("Mais tocados") }

private val alfabeto = Collator.getInstance().apply { strength = Collator.PRIMARY }

@Composable
fun TelaBiblioteca(c: Colecao, nav: Navegacao, pad: PaddingValues) {
    var filtro by rememberSaveable { mutableStateOf(Filtro.Albuns) }
    var ordem by rememberSaveable { mutableStateOf(Ordem.Recentes) }
    var grade by rememberSaveable { mutableStateOf(false) }
    val view = LocalView.current

    val albuns =
        remember(c, ordem) {
            val idx = c.albuns.indices.toList()
            when (ordem) {
                Ordem.Recentes -> idx.sortedByDescending { maxOf(c.albuns[it].tocadoEm, c.albuns[it].adicionado) }
                Ordem.Adicionados -> c.albunsNovos
                Ordem.Alfabetica -> idx.sortedWith { a, b -> alfabeto.compare(c.albuns[a].titulo, c.albuns[b].titulo) }
                Ordem.MaisTocados -> idx.sortedByDescending { c.albuns[it].tocadas }
            }
        }
    val artistas =
        remember(c, ordem) {
            if (ordem == Ordem.Alfabetica) c.artistas.indices.sortedWith { a, b -> alfabeto.compare(c.artistas[a].nome, c.artistas[b].nome) }
            else c.artistasPrincipais
        }
    val faixas =
        remember(c, ordem) {
            val idx = c.faixas.indices.toList()
            when (ordem) {
                Ordem.Recentes -> idx.sortedByDescending { c.faixas[it].tocadaEm }
                Ordem.Adicionados -> idx.sortedByDescending { c.faixas[it].adicionadaEm }
                Ordem.Alfabetica -> idx.sortedWith { a, b -> alfabeto.compare(c.faixas[a].titulo, c.faixas[b].titulo) }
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
                Texto("Sua biblioteca", Tokens.tipoTitle2, modifier = Modifier.weight(1f))
                BotaoIcone(Icones.refreshCw, "Procurar música nova") {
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
                items(Filtro.entries, key = { it }) { f -> Chip(f.rotulo, filtro == f) { filtro = f } }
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
                    Modifier.toque(0.95f, "Ordenar") {
                        view.tato(Tato.Tique)
                        ordem = Ordem.entries[(ordem.ordinal + 1) % Ordem.entries.size]
                    }.padding(vertical = Tokens.x2),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(Icones.arrowUpDown, null, Modifier.size(16.dp), tint = cores.text)
                    Spacer(Modifier.width(Tokens.x2))
                    Texto(ordem.rotulo, Tokens.tipoCaption, peso = 600)
                }
                Spacer(Modifier.weight(1f))
                if (filtro == Filtro.Albuns) {
                    BotaoIcone(if (grade) Icones.list else Icones.layoutGrid, if (grade) "Ver em lista" else "Ver em grade", tamanho = 18.dp) { grade = !grade }
                }
            }
        }
        when (filtro) {
            Filtro.Albuns -> {
                if (c.amadas.isNotEmpty()) {
                    item(key = "amadas") {
                        LinhaColecao("Faixas amadas", "Playlist · ${plural(c.amadas.size, "faixa", "faixas")}", { CapaAmadas(it) }) { nav.abrir(Tela.Amadas) }
                    }
                }
                if (grade) {
                    for (trio in albuns.chunked(3)) {
                        item(key = "g${trio.first()}") {
                            Row(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2), horizontalArrangement = Arrangement.spacedBy(Tokens.x3)) {
                                for (i in trio) Box(Modifier.weight(1f)) { CartaoAlbum(c, i, null) { nav.abrir(Tela.Album(i)) } }
                                repeat(3 - trio.size) { Spacer(Modifier.weight(1f)) }
                            }
                        }
                    }
                } else {
                    items(albuns, key = { "a$it" }) { i ->
                        val a = c.albuns[i]
                        LinhaColecao(a.titulo, "Álbum · ${a.artista}", { Capa(a.capa, it) }, a.qualidade.takeIf { a.hiRes }) { nav.abrir(Tela.Album(i)) }
                    }
                }
            }
            Filtro.Artistas ->
                items(artistas, key = { "r$it" }) { i ->
                    val a = c.artistas[i]
                    LinhaColecao(a.nome, plural(a.albuns.size, "álbum", "álbuns"), { Capa(c.capaDoArtista(a), it, redonda = true, icone = Icones.userRound) }) {
                        nav.abrir(Tela.Artista(i))
                    }
                }
            Filtro.Faixas -> items(faixas, key = { "f$it" }) { i -> LinhaFaixa(c, i) { estado.tocador.tocar(faixas, faixas.indexOf(i)) } }
            Filtro.Generos ->
                items(c.info.generos.indices.sortedByDescending { c.info.generos[it].faixas.size }, key = { "g$it" }) { i ->
                    val g = c.info.generos[i]
                    LinhaColecao(g.nome, plural(g.faixas.size, "faixa", "faixas"), { Box(it.background(corDoGenero(g.nome)), contentAlignment = Alignment.Center) { Icon(Icones.tags, null, Modifier.size(22.dp), tint = androidx.compose.ui.graphics.Color.White) } }) {
                        nav.abrir(Tela.Genero(i))
                    }
                }
        }
    }
}

/** Um item da biblioteca: capa de 64, título e uma linha de apoio (e a qualidade, se for hi-res). */
@Composable
private fun LinhaColecao(titulo: String, apoio: String, capa: @Composable (Modifier) -> Unit, etiqueta: String? = null, abrir: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().height(80.dp).toque(0.98f, titulo, acao = abrir).padding(horizontal = Tokens.x4),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        capa(Modifier.size(64.dp).clip(androidx.compose.foundation.shape.RoundedCornerShape(4.dp)))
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
