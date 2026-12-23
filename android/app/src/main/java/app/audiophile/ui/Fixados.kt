package app.audiophile.ui

import app.audiophile.trf
import app.audiophile.tr
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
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

/**
 * R7.9: o que fica fixado no topo da biblioteca. As chaves são estáveis (não dependem dos índices da
 * coleção, que mudam a cada varredura): "al:título␟artista", "ar:nome", "pl:id", "ge:nome".
 */
object Fixar {
    private const val SEP = '\u001f'

    fun album(c: Colecao, i: Int): String? = c.albuns.getOrNull(i)?.let { "al:${it.titulo}$SEP${it.artista}" }

    fun artista(c: Colecao, i: Int): String? = c.artistas.getOrNull(i)?.let { "ar:${it.nome}" }

    fun playlist(id: Long) = "pl:$id"

    fun genero(nome: String) = "ge:$nome"

    fun tem(k: String?) = k != null && k in estado.prefs.fixados

    /** Fixa (no fim da lista, como no computador) ou desafixa. */
    fun alternar(k: String) {
        val l = estado.prefs.fixados.toMutableList()
        if (!l.remove(k)) {
            l += k
            Ui.avisar(tr("Fixado na biblioteca"))
        } else {
            Ui.avisar(tr("Desafixado"))
        }
        estado.prefs.fixados = l
    }

    /** Troca dois fixados de lugar (o vizinho visível, que com a ficha de tipo pode não ser o da lista toda). */
    fun trocar(a: String, b: String) {
        val l = estado.prefs.fixados.toMutableList()
        val i = l.indexOf(a)
        val j = l.indexOf(b)
        if (i < 0 || j < 0) return
        l[i] = b
        l[j] = a
        estado.prefs.fixados = l
    }

    /** Um fixado resolvido na coleção de agora (os que sumiram ficam de fora, sem apagar a chave). */
    data class Item(val chave: String, val titulo: String, val apoio: String, val capa: @Composable (Modifier) -> Unit, val longo: (() -> Unit)?, val abrir: () -> Unit)

    fun resolver(c: Colecao, nav: Navegacao): List<Item> =
        estado.prefs.fixados.mapNotNull { k ->
            val resto = k.substringAfter(':')
            when (k.substringBefore(':')) {
                "al" -> {
                    val (t, a) = resto.split(SEP).let { it.getOrElse(0) { "" } to it.getOrElse(1) { "" } }
                    val i = c.albuns.indexOfFirst { it.titulo == t && it.artista == a }.takeIf { it >= 0 } ?: return@mapNotNull null
                    val al = c.albuns[i]
                    Item(k, al.titulo, trf("Álbum · {artista}", "artista" to al.artista), { m -> Capa(al.capa, m) }, { Ui.acoes = Alvo.Album(c, i) }) { nav.abrir(Tela.Album(c, i)) }
                }
                "ar" -> {
                    val i = c.artistaPorNome[resto] ?: return@mapNotNull null
                    val a = c.artistas[i]
                    Item(k, a.nome, tr("Artista"), { m -> Capa(c.capaDoArtista(a), m, redonda = true, icone = Icones.userRound) }, { Ui.acoes = Alvo.Artista(c, i) }) { nav.abrir(Tela.Artista(c, i)) }
                }
                "pl" -> {
                    val p = estado.playlists.firstOrNull { it.id == resto.toLongOrNull() } ?: return@mapNotNull null
                    Item(k, p.nome, "Playlist · ${plural(p.faixas.size, tr("faixa"), tr("faixas"))}", { m -> CapaPilha(p.faixas.size, m, pequena = true) { x -> CapaPlaylist(c, p.faixas, x) } }, { Ui.acoes = Alvo.Playlist(p.id) }) {
                        nav.abrir(Tela.Playlist(p.id))
                    }
                }
                "ge" -> {
                    val i = c.info.generos.indexOfFirst { it.nome == resto }.takeIf { it >= 0 } ?: return@mapNotNull null
                    val g = c.info.generos[i]
                    Item(k, g.nome, "Gênero · ${plural(g.faixas.size, tr("faixa"), tr("faixas"))}", { m -> CapaGenero(g.nome, corDoGenero(g.nome), m, pequena = true) }, null) { nav.abrir(Tela.Genero(c, i)) }
                }
                else -> null
            }
        }
}

/** Uma linha fixada: no modo Organizar ganha subir, descer e desafixar; fora dele, o alfinete. */
@Composable
fun LinhaFixada(item: Fixar.Item, organizar: Boolean, acima: String?, abaixo: String?) {
    val view = LocalView.current
    Box {
        Box(Modifier.padding(end = if (organizar) 132.dp else 28.dp)) {
            LinhaColecao(item.titulo, item.apoio, item.capa, longo = item.longo.takeIf { !organizar }, abrir = { if (!organizar) item.abrir() })
        }
        Row(Modifier.align(Alignment.CenterEnd).padding(end = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
            if (organizar) {
                if (acima != null) BotaoIcone(Icones.chevronUp, trf("Subir {titulo}", "titulo" to item.titulo), tamanho = 20.dp) { view.tato(Tato.Tique); Fixar.trocar(item.chave, acima) }
                if (abaixo != null) BotaoIcone(Icones.chevronDown, trf("Descer {titulo}", "titulo" to item.titulo), tamanho = 20.dp) { view.tato(Tato.Tique); Fixar.trocar(item.chave, abaixo) }
                BotaoIcone(Icones.pinOff, trf("Desafixar {titulo}", "titulo" to item.titulo), tamanho = 20.dp) { view.tato(Tato.Confirmar); Fixar.alternar(item.chave) }
            } else {
                Icon(Icones.pin, tr("Fixado"), Modifier.padding(end = Tokens.x2).size(16.dp), tint = acento)
            }
        }
    }
}

/** No modo Organizar, as linhas que não estão fixadas ganham o alfinete para fixar. */
@Composable
fun ComFixar(chave: String?, titulo: String, organizar: Boolean, linha: @Composable () -> Unit) {
    if (!organizar || chave == null) {
        linha()
        return
    }
    val view = LocalView.current
    Box {
        Box(Modifier.padding(end = 44.dp)) { linha() }
        Box(Modifier.align(Alignment.CenterEnd).padding(end = Tokens.x2)) {
            BotaoIcone(Icones.pin, trf("Fixar {titulo}", "titulo" to titulo), cor = cores.textMuted, tamanho = 20.dp) { view.tato(Tato.Confirmar); Fixar.alternar(chave) }
        }
    }
}

/** A cabeça da seção Fixados (o rótulo e quantos). */
@Composable
fun CabecaFixados(n: Int) {
    Row(Modifier.fillMaxWidth().padding(start = Tokens.x4, end = Tokens.x4, top = Tokens.x2, bottom = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
        Icon(Icones.pin, null, Modifier.size(14.dp), tint = cores.textMuted)
        Spacer(Modifier.width(Tokens.x2))
        Texto(tr("FIXADOS"), Tokens.tipoMicro, cores.textMuted, peso = 600, modifier = Modifier.weight(1f))
        Texto("$n", Tokens.tipoCaption, cores.textMuted)
    }
    Box(Modifier.fillMaxWidth().padding(horizontal = Tokens.x4).size(1.dp).background(cores.outline))
}
