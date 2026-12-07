package app.audiophile.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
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

/** Toque com a resposta do design system: encolhe um pouco ao apertar (mola `snappy`), sem ondulação. */
@OptIn(ExperimentalFoundationApi::class)
fun Modifier.toque(escala: Float = 0.96f, rotulo: String? = null, longo: (() -> Unit)? = null, acao: () -> Unit): Modifier =
    composed {
        val fonte = remember { MutableInteractionSource() }
        val apertado by fonte.collectIsPressedAsState()
        val s by animateFloatAsState(if (apertado) escala else 1f, Tokens.snappy(), label = "toque")
        val view = LocalView.current
        this.graphicsLayer {
            scaleX = s
            scaleY = s
        }.combinedClickable(
            interactionSource = fonte,
            indication = null,
            role = Role.Button,
            onClickLabel = rotulo,
            onLongClick = longo?.let { l -> { view.tato(Tato.Contexto); l() } },
            onClick = acao,
        )
    }

@Composable
fun BotaoIcone(icone: ImageVector, descricao: String, cor: Color = cores.text, tamanho: Dp = 24.dp, acao: () -> Unit) {
    Box(Modifier.size(Tokens.alvoMin).toque(0.85f, descricao, acao = acao), contentAlignment = Alignment.Center) {
        Icon(icone, descricao, Modifier.size(tamanho), tint = cor)
    }
}

/** O botão redondo de tocar, no acento. */
@Composable
fun BotaoTocar(tocando: Boolean, tamanho: Dp = 56.dp, acao: () -> Unit) {
    val view = LocalView.current
    Box(
        Modifier.size(tamanho).clip(CircleShape).background(acento).toque(0.92f, if (tocando) "Pausar" else "Tocar") {
            view.tato(Tato.Confirmar)
            acao()
        },
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            if (tocando) Icones.pause else Icones.play,
            if (tocando) "Pausar" else "Tocar",
            Modifier.size(tamanho * 0.42f),
            tint = app.audiophile.tema.LocalPaleta.current.sobreAcento,
        )
    }
}

@Composable
fun Chip(texto: String, ativo: Boolean, acao: () -> Unit) {
    val view = LocalView.current
    Box(
        Modifier.height(32.dp)
            .clip(RoundedCornerShape(Tokens.raioPill))
            .background(if (ativo) acento else cores.surfaceOverlay)
            .toque(0.94f) {
                view.tato(Tato.Tique)
                acao()
            }
            .padding(horizontal = Tokens.x3),
        contentAlignment = Alignment.Center,
    ) {
        Texto(texto, Tokens.tipoCaption, if (ativo) app.audiophile.tema.LocalPaleta.current.sobreAcento else cores.text)
    }
}

/** Etiqueta de qualidade: "FLAC 24/96"; hi-res ganha o acento. Coisa que o Spotify não mostra. */
@Composable
fun Etiqueta(texto: String, destaque: Boolean = false) {
    if (texto.isBlank()) return
    val cor = if (destaque) acento else cores.textMuted
    Box(
        Modifier.clip(RoundedCornerShape(Tokens.raioSmall)).border(Tokens.tracoHairline, cor.copy(alpha = 0.6f), RoundedCornerShape(Tokens.raioSmall))
            .padding(horizontal = 6.dp, vertical = 2.dp)
    ) {
        Texto(texto, Tokens.tipoMicro, cor, numeros = true)
    }
}

/** Uma faixa numa lista: capa (ou número), título, artistas; a que toca fica no acento. */
@Composable
fun LinhaFaixa(c: Colecao, i: Int, numero: Int? = null, mostrarCapa: Boolean = true, aoTocar: () -> Unit) {
    val f = c.faixas[i]
    val tocando = estado.tocador.atual == i
    Row(
        Modifier.fillMaxWidth().height(64.dp).toque(0.98f, longo = { acoesDaFaixa(c, i) }, acao = aoTocar).padding(start = Tokens.x4),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (mostrarCapa) {
            Capa(c.albuns[f.album.toInt()].capa, Modifier.size(48.dp))
            Spacer(Modifier.width(Tokens.x3))
        } else if (numero != null) {
            Box(Modifier.width(28.dp), contentAlignment = Alignment.CenterStart) {
                if (tocando) Icon(Icones.audioLines, null, Modifier.size(16.dp), tint = acento)
                else Texto("$numero", Tokens.tipoCallout, cores.textMuted, numeros = true)
            }
            Spacer(Modifier.width(Tokens.x2))
        }
        Column(Modifier.weight(1f)) {
            Texto(f.titulo, Tokens.tipoBody, if (tocando) acento else cores.text)
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (f.amada) {
                    Icon(Icones.heartFill, "Amada", Modifier.size(12.dp), tint = acento)
                    Spacer(Modifier.width(Tokens.x1))
                }
                Texto(f.artistas.joinToString(", "), Tokens.tipoCaption, cores.textMuted)
            }
        }
        Spacer(Modifier.width(Tokens.x2))
        Texto(duracao(f.duracaoMs.toLong()), Tokens.tipoCaption, cores.textFaint, numeros = true)
        BotaoIcone(Icones.ellipsis, "Mais ações", cores.textMuted, 18.dp) { acoesDaFaixa(c, i) }
    }
}

/** Um álbum numa prateleira ou grade: capa, título e uma linha de apoio. */
@Composable
fun CartaoAlbum(c: Colecao, i: Int, largura: Dp?, apoio: String? = null, longo: (() -> Unit)? = { Ui.acoes = Alvo.Album(i) }, aoAbrir: () -> Unit) {
    val a = c.albuns[i]
    val m = if (largura != null) Modifier.width(largura) else Modifier.fillMaxWidth()
    Column(m.toque(0.97f, a.titulo, longo, aoAbrir)) {
        Box {
            Capa(a.capa, Modifier.fillMaxWidth().aspectRatio(1f), raio = Tokens.raioSmall)
            if (a.hiRes) {
                Box(Modifier.align(Alignment.BottomStart).padding(6.dp).clip(RoundedCornerShape(4.dp)).background(Color(0xCC000000)).padding(horizontal = 5.dp, vertical = 1.dp)) {
                    Texto("HI-RES", Tokens.tipoMicro, Color.White)
                }
            }
        }
        Spacer(Modifier.height(Tokens.x2))
        Texto(a.titulo, Tokens.tipoCallout, peso = 600)
        Texto(apoio ?: a.artista, Tokens.tipoCaption, cores.textMuted)
    }
}

@Composable
fun CartaoArtista(c: Colecao, i: Int, largura: Dp, aoAbrir: () -> Unit) {
    val a = c.artistas[i]
    Column(Modifier.width(largura).toque(0.97f, a.nome, { Ui.acoes = Alvo.Artista(i) }, aoAbrir), horizontalAlignment = Alignment.CenterHorizontally) {
        Capa(c.capaDoArtista(a), Modifier.size(largura), redonda = true, icone = Icones.userRound)
        Spacer(Modifier.height(Tokens.x2))
        Texto(a.nome, Tokens.tipoCallout, peso = 600, centro = true)
        Texto("Artista", Tokens.tipoCaption, cores.textMuted, centro = true)
    }
}

/** Uma prateleira horizontal com título, como as do Início. Some se estiver vazia. */
fun LazyListScope.prateleira(titulo: String, itens: List<Int>, item: @Composable (Int) -> Unit) {
    if (itens.isEmpty()) return
    item(key = "prat-$titulo") {
        Column(Modifier.padding(top = Tokens.x6)) {
            Texto(titulo, Tokens.tipoTitle2, modifier = Modifier.padding(horizontal = Tokens.x4))
            Spacer(Modifier.height(Tokens.x3))
            LazyRow(
                contentPadding = PaddingValues(horizontal = Tokens.x4),
                horizontalArrangement = Arrangement.spacedBy(Tokens.x4),
            ) {
                items(itens.size, key = { itens[it] }) { item(itens[it]) }
            }
        }
    }
}

fun duracao(ms: Long): String {
    val s = ms / 1000
    return "%d:%02d".format(s / 60, s % 60)
}

fun duracaoLonga(ms: Long): String {
    val min = ms / 60000
    return if (min >= 60) "${min / 60} h ${min % 60} min" else "$min min"
}

fun plural(n: Int, um: String, varios: String) = if (n == 1) "1 $um" else "$n $varios"

@Composable
fun Vazio(icone: ImageVector, titulo: String, texto: String, rotulo: String? = null, acao: (() -> Unit)? = null) {
    Column(Modifier.fillMaxWidth().padding(Tokens.x8), horizontalAlignment = Alignment.CenterHorizontally) {
        Icon(icone, null, Modifier.size(48.dp), tint = cores.textFaint)
        Spacer(Modifier.height(Tokens.x4))
        Texto(titulo, Tokens.tipoTitle2, centro = true, linhas = 2)
        Spacer(Modifier.height(Tokens.x2))
        Texto(texto, Tokens.tipoCallout, cores.textMuted, centro = true, linhas = 4)
        if (rotulo != null && acao != null) {
            Spacer(Modifier.height(Tokens.x6))
            Box(
                Modifier.height(48.dp).clip(RoundedCornerShape(Tokens.raioPill)).background(cores.text).toque(acao = acao).padding(horizontal = Tokens.x8),
                contentAlignment = Alignment.Center,
            ) {
                Texto(rotulo, Tokens.tipoHeadline, cores.bg)
            }
        }
    }
}
