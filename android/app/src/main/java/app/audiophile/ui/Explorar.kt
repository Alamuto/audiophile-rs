package app.audiophile.ui

import app.audiophile.trf
import app.audiophile.tr
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import app.audiophile.Colecao
import app.audiophile.estado
import app.audiophile.tema.Icones
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.acentoTexto
import app.audiophile.tema.cores

/*
 * Explorar (R7.6): a Busca vazia mostra a coleção por categorias, como no PC: Descobrir e Salvos,
 * Da sua coleção (chegou agora, esquecidas, nunca tocadas), Gêneros e Décadas. Uma categoria abre
 * a tela `Tela.Categoria` com os álbuns dela em grade.
 */

private const val ESQUECIDO_MS = 180L * 86_400 * 1000
private const val MAX_CATEGORIA = 120

/** "chegou", "esquecidas", "nunca" ou "dec:1970". */
fun tituloCategoria(chave: String): String = when {
    chave == "chegou" -> tr("Chegou agora")
    chave == "esquecidas" -> tr("Esquecidas")
    chave == "nunca" -> tr("Nunca tocadas")
    chave.startsWith("dec:") -> trf("Anos {d}", "d" to nomeDecada(chave.removePrefix("dec:").toIntOrNull() ?: 0))
    else -> chave
}

private fun subtituloCategoria(chave: String): String = when {
    chave == "chegou" -> tr("Os álbuns que entraram por último")
    chave == "esquecidas" -> tr("Você ouvia, mas faz mais de seis meses que não toca")
    chave == "nunca" -> tr("Na coleção e nunca tocados")
    else -> tr("Pelo ano do álbum, os mais ouvidos primeiro")
}

private fun iconeCategoria(chave: String): ImageVector = when {
    chave == "chegou" -> Icones.sparkles
    chave == "esquecidas" -> Icones.history
    chave == "nunca" -> Icones.disc3
    else -> Icones.calendar
}

fun nomeDecada(d: Int): String = if (d in 1900..1999) "${d % 100}" else "$d"

/** O tempo da coleção está em segundos ou milissegundos? (O núcleo guarda segundos.) */
private fun agoraNaEscala(): Long = System.currentTimeMillis() / 1000

/** Os álbuns de uma categoria, na ordem. */
fun albunsDaCategoria(c: Colecao, chave: String): List<Int> {
    val a = c.albuns
    val agora = agoraNaEscala()
    val l: List<Int> = when {
        chave == "chegou" -> a.indices.sortedByDescending { a[it].adicionado }
        chave == "esquecidas" ->
            a.indices.filter { a[it].tocadas > 0u && agora - a[it].tocadoEm > ESQUECIDO_MS / 1000 }
                .sortedWith(compareByDescending<Int> { a[it].tocadas }.thenBy { a[it].tocadoEm })
        chave == "nunca" -> a.indices.filter { a[it].tocadas == 0u }.sortedByDescending { a[it].adicionado }
        chave.startsWith("dec:") -> {
            val d = chave.removePrefix("dec:").toIntOrNull() ?: return emptyList()
            a.indices.filter { a[it].ano.toInt() in d until d + 10 }
                .sortedWith(compareByDescending<Int> { a[it].tocadas }.thenBy { a[it].ano })
        }
        else -> emptyList()
    }
    return l.take(MAX_CATEGORIA)
}

/** As décadas com álbuns (e quantos), da mais nova para a mais antiga. */
fun decadas(c: Colecao): List<Pair<Int, Int>> =
    c.albuns.map { it.ano.toInt() }.filter { it in 1900..2100 }.groupingBy { it / 10 * 10 }.eachCount().toSortedMap().toList().reversed()

fun LazyListScope.explorar(c: Colecao, nav: Navegacao) {
    item(key = "ex-desc-t") { TituloExplorar(tr("Descobrir")) }
    item(key = "ex-desc") {
        val salvos = estado.playlists.firstOrNull { it.nome == SALVOS }
        ParDeCartoes(
            { m -> CartaoExplorar(tr("Descobrir"), tr("Prévias do que você quase não ouve"), Icones.compass, m) { nav.abrir(Tela.Descobrir) } },
            { m ->
                val n = salvos?.faixas?.size ?: 0
                CartaoExplorar(tr(SALVOS), if (n > 0) plural(n, tr("faixa"), tr("faixas")) else tr("Salve no Descobrir"), Icones.bookmark, m) {
                    if (salvos != null) nav.abrir(Tela.Playlist(salvos.id)) else nav.abrir(Tela.Descobrir)
                }
            },
        )
    }
    val cats = listOf("chegou", "esquecidas", "nunca").map { it to albunsDaCategoria(c, it).size }.filter { it.second > 0 || it.first == "chegou" }
    item(key = "ex-col-t") { TituloExplorar(tr("Da sua coleção")) }
    for (par in cats.chunked(2)) {
        item(key = "ex-col-${par.first().first}") {
            ParDeCartoes(
                { m -> CartaoExplorar(tituloCategoria(par[0].first), plural(par[0].second, tr("álbum"), tr("álbuns")), iconeCategoria(par[0].first), m) { nav.abrir(Tela.Categoria(par[0].first)) } },
                par.getOrNull(1)?.let { (k, n) -> { m: Modifier -> CartaoExplorar(tituloCategoria(k), plural(n, tr("álbum"), tr("álbuns")), iconeCategoria(k), m) { nav.abrir(Tela.Categoria(k)) } } },
            )
        }
    }
    generos(c, nav)
    val ds = decadas(c)
    if (ds.size > 1) {
        item(key = "ex-dec-t") { TituloExplorar(tr("Décadas")) }
        for (par in ds.chunked(2)) {
            item(key = "ex-dec-${par.first().first}") {
                val k0 = "dec:${par[0].first}"
                ParDeCartoes(
                    { m -> CartaoExplorar(tituloCategoria(k0), plural(par[0].second, tr("álbum"), tr("álbuns")), Icones.calendar, m) { nav.abrir(Tela.Categoria(k0)) } },
                    par.getOrNull(1)?.let { (d, n) ->
                        val k = "dec:$d"
                        { m: Modifier -> CartaoExplorar(tituloCategoria(k), plural(n, tr("álbum"), tr("álbuns")), Icones.calendar, m) { nav.abrir(Tela.Categoria(k)) } }
                    },
                )
            }
        }
    }
}

@Composable
private fun TituloExplorar(t: String) {
    Texto(t, Tokens.tipoHeadline, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x5, bottom = Tokens.x3))
}

@Composable
private fun ParDeCartoes(a: @Composable (Modifier) -> Unit, b: (@Composable (Modifier) -> Unit)?) {
    Row(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x1), horizontalArrangement = Arrangement.spacedBy(Tokens.x3)) {
        a(Modifier.weight(1f))
        if (b != null) b(Modifier.weight(1f)) else Spacer(Modifier.weight(1f))
    }
}

@Composable
private fun CartaoExplorar(nome: String, sub: String, icone: ImageVector, modifier: Modifier, abrir: () -> Unit) {
    Box(modifier.height(comLetra(100.dp)).clip(RoundedCornerShape(Tokens.raioSmall)).background(corDoGenero(nome)).toque(0.97f, nome, acao = abrir)) {
        Column(Modifier.padding(Tokens.x3).fillMaxWidth(0.78f)) {
            Texto(nome, Tokens.tipoHeadline, Color.White, linhas = 2)
            Texto(sub, Tokens.tipoCaption, Color.White)
        }
        Box(
            Modifier.align(Alignment.BottomEnd).padding(Tokens.x3).size(36.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.18f)),
            contentAlignment = Alignment.Center,
        ) { Icon(icone, null, Modifier.size(18.dp), tint = Color.White) }
    }
}

@Composable
fun TelaCategoria(c: Colecao, chave: String, nav: Navegacao, pad: PaddingValues) {
    val albuns = remember(c, chave) { albunsDaCategoria(c, chave) }
    val faixas = remember(albuns) { albuns.flatMap { c.albuns[it].faixas.map { f -> f.toInt() } } }
    TelaColecao(tituloCategoria(chave), corDoGenero(tituloCategoria(chave)).copy(alpha = 0.85f), nav, pad, {
        Column(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x6)) {
            Texto(tituloCategoria(chave), Tokens.tipoDisplay, linhas = 2)
            Spacer(Modifier.height(Tokens.x1))
            Texto("${subtituloCategoria(chave)} · ${plural(albuns.size, tr("álbum"), tr("álbuns"))}", Tokens.tipoCaption, cores.textMuted)
        }
        Acoes(faixas, c, null, null, Alvo.Faixas(tituloCategoria(chave), faixas.map { c.faixas[it].caminho }))
    }) {
        if (albuns.isEmpty()) item(key = "vazio") { Vazio(iconeCategoria(chave), tr("Nada aqui por enquanto"), subtituloCategoria(chave)) }
        for (trio in albuns.chunked(capasPorLinha)) {
            item(key = "c${trio.first()}") {
                Row(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2), horizontalArrangement = Arrangement.spacedBy(Tokens.x3)) {
                    for (al in trio) Box(Modifier.weight(1f)) { CartaoAlbum(c, al, null) { nav.abrir(Tela.Album(c, al)) } }
                    repeat(capasPorLinha - trio.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

/** As abas de resultado da busca: texto com um traço embaixo da aberta (diferentes das pílulas). */
@Composable
fun AbasResultado(aberta: FiltroBusca, contagem: (FiltroBusca) -> Int?, escolher: (FiltroBusca) -> Unit) {
    Row(
        Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = Tokens.x4),
        horizontalArrangement = Arrangement.spacedBy(Tokens.x5),
    ) {
        for (f in FiltroBusca.entries) {
            val sel = f == aberta
            val traco by animateFloatAsState(if (sel) 1f else 0f, label = "traco")
            Column(Modifier.width(IntrinsicSize.Max).toque(0.95f, f.rotulo) { escolher(f) }.padding(top = Tokens.x2)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (f == FiltroBusca.Pc) {
                        Icon(Icones.monitor, null, Modifier.size(16.dp), tint = if (sel) cores.text else cores.textMuted)
                        Spacer(Modifier.width(Tokens.x1))
                    }
                    Texto(f.rotulo, Tokens.tipoBody, if (sel) cores.text else cores.textMuted)
                    contagem(f)?.let {
                        Spacer(Modifier.width(Tokens.x1))
                        Texto("$it", Tokens.tipoCaption, if (sel) acentoTexto else cores.textMuted)
                    }
                }
                Spacer(Modifier.height(Tokens.x2))
                Box(Modifier.fillMaxWidth(traco).height(3.dp).clip(CircleShape).background(acento))
            }
        }
    }
    Box(Modifier.fillMaxWidth().height(1.dp).background(cores.outline.copy(alpha = 0.6f)))
}

/** O convite de pedir ao PC (aba "Pedir ao PC" e o fim da aba Tudo). */
@Composable
fun CartaoPedirAoPc(termo: String, nav: Navegacao) {
    val pareado = estado.pc.pareado
    Row(
        Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x4).fillMaxWidth().clip(RoundedCornerShape(Tokens.raioCard)).background(cores.surfaceRaised)
            .toque(0.98f, tr("Pedir ao PC")) {
                Ui.pedirAoPc = termo
                nav.irPc()
            }.padding(Tokens.x4),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(44.dp).clip(CircleShape).background(acento.copy(alpha = 0.16f)), contentAlignment = Alignment.Center) {
            Icon(Icones.download, null, Modifier.size(22.dp), tint = acento)
        }
        Spacer(Modifier.width(Tokens.x3))
        Column(Modifier.weight(1f)) {
            Texto(trf("Pedir “{termo}” ao PC", "termo" to termo), Tokens.tipoHeadline, linhas = 2)
            Texto(
                if (pareado) tr("O PC procura no Soulseek, baixa, converte e manda para cá.") else tr("Pareie com o PC na aba PC para pedir músicas que não estão aqui."),
                Tokens.tipoCaption,
                cores.textMuted,
                linhas = 3,
            )
        }
    }
}
