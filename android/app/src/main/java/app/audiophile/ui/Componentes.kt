package app.audiophile.ui

import app.audiophile.tr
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
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.onLongClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.audiophile.Colecao
import app.audiophile.cod
import app.audiophile.estado
import app.audiophile.tema.Icones
import app.audiophile.tema.Tato
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.acentoTexto
import app.audiophile.tema.cores
import app.audiophile.tema.tato

/**
 * Toque com a resposta do design system: encolhe um pouco ao apertar (mola `snappy`), sem ondulação. Cada toque
 * vai ao registro: `rotulo` é o nome do botão, e `alvo`, o código do que ele mostra.
 */
@OptIn(ExperimentalFoundationApi::class)
fun Modifier.toque(escala: Float = 0.96f, rotulo: String?, longo: (() -> Unit)? = null, alvo: app.audiophile.Dado? = null, acao: () -> Unit): Modifier =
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
            onLongClick = longo?.let { l -> { tocou("toque.segurou", rotulo, alvo) { view.tato(Tato.Contexto); l() } } },
            onClick = { tocou("toque.botao", rotulo, alvo, acao) },
        )
    }

/**
 * R7.11: segurar o dedo (sem toque curto): a capa e o nome abrem a esteira. O leitor de tela ganha a
 * mesma ação como "toque duplo e segure".
 */
fun Modifier.segurar(segurou: (() -> Unit)?): Modifier =
    if (segurou == null) this
    else composed {
        val longo = { tocou("toque.segurou", null, null, segurou) }
        val view = LocalView.current
        this.semantics { onLongClick("Esteira do PC") { longo(); true } }
            .pointerInput(segurou) { detectTapGestures(onLongPress = { view.tato(Tato.Contexto); longo() }) }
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
        Modifier.size(tamanho).clip(CircleShape).background(acento).toque(0.92f, if (tocando) tr("Pausar") else tr("Tocar")) {
            view.tato(Tato.Confirmar)
            acao()
        },
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            if (tocando) Icones.pause else Icones.play,
            if (tocando) tr("Pausar") else tr("Tocar"),
            Modifier.size(tamanho * 0.42f),
            tint = app.audiophile.tema.LocalPaleta.current.sobreAcento,
        )
    }
}

/**
 * A altura de uma linha ou de um botão, com a letra do sistema na conta: com a letra grande, os textos de uma linha de
 * altura fixa saíam cortados ao meio (achado pela bancada do celular). Na letra normal nada muda.
 */
@Composable
@androidx.compose.runtime.ReadOnlyComposable
fun comLetra(d: Dp): Dp = d * (1f + (LocalDensity.current.fontScale - 1f).coerceAtLeast(0f) * 0.4f)

/** Quantas capas cabem lado a lado: com a letra grande do Android, três deixavam duas letras de cada nome. */
internal val capasPorLinha: Int get() = if (estado.letraGrande) 2 else 3

@Composable
fun Chip(texto: String, ativo: Boolean, acao: () -> Unit) {
    val view = LocalView.current
    Box(
        Modifier.height(comLetra(32.dp))
            .clip(RoundedCornerShape(Tokens.raioPill))
            .background(if (ativo) acento else cores.peca)
            .toque(0.94f, texto) {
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

/** R11: onde a faixa está. Baixada tem a seta; só no PC não tem nada; fora de alcance, a nuvem cortada. */
@Composable
private fun Selo(f: uniffi.audiophile_nucleo.FaixaInfo) {
    if (!f.doPc) return
    val s = estado.streaming
    val (i, t, cor) =
        when {
            f.local != null -> Triple(Icones.circleArrowDown, tr("Baixada neste celular"), acento)
            !s.tocavel(f) -> Triple(Icones.cloudOff, tr("Só no PC, e ele não responde"), cores.textMuted)
            else -> return
        }
    Icon(i, t, Modifier.size(13.dp), tint = cor)
    Spacer(Modifier.width(Tokens.x1))
}

/** Uma faixa numa lista: capa (ou número), título, artistas; a que toca fica no acento. */
@Composable
fun LinhaFaixa(
    c: Colecao,
    i: Int,
    numero: Int? = null,
    mostrarCapa: Boolean = true,
    selecionada: Boolean = false,
    aoSegurar: (() -> Unit)? = null,
    aoTocar: () -> Unit,
) {
    val f = c.faixas[i]
    val tocando = estado.tocador.atual == i
    val oculta = f.caminho in estado.prefs.faixasOcultas
    val toca = estado.streaming.tocavel(f)
    Row(
        Modifier.fillMaxWidth().height(comLetra(64.dp))
            .background(if (selecionada) acento.copy(alpha = 0.18f) else Color.Transparent)
            .alpha(if (oculta || !toca) 0.45f else 1f)
            .toque(0.98f, null, aoSegurar ?: { acoesDaFaixa(c, i) }, cod("faixa", f.caminho), { if (toca) aoTocar() else Ui.avisar(tr("Sem contato com o PC: esta faixa não está no celular")) }).padding(start = Tokens.x4),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (mostrarCapa) {
            Capa(c.albuns[f.album.toInt()].capa, Modifier.size(48.dp))
            Spacer(Modifier.width(Tokens.x3))
        } else if (numero != null) {
            Box(Modifier.widthIn(min = 28.dp), contentAlignment = Alignment.CenterStart) {
                if (tocando) Icon(Icones.audioLines, null, Modifier.size(16.dp), tint = acento)
                else Texto("$numero", Tokens.tipoCallout, cores.textMuted, numeros = true)
            }
            Spacer(Modifier.width(Tokens.x2))
        }
        Column(Modifier.weight(1f)) {
            Texto(f.titulo, Tokens.tipoBody, if (tocando) acentoTexto else cores.text)
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (f.amada) {
                    Icon(Icones.heartFill, tr("Amada"), Modifier.size(12.dp), tint = acento)
                    Spacer(Modifier.width(Tokens.x1))
                }
                Selo(f)
                Texto(f.artistas.joinToString(", "), Tokens.tipoCaption, cores.textMuted)
            }
        }
        Spacer(Modifier.width(Tokens.x2))
        if (oculta) {
            Icon(Icones.eyeOff, tr("Escondida"), Modifier.size(14.dp), tint = cores.textFaint)
            Spacer(Modifier.width(Tokens.x2))
        }
        if (selecionada) {
            Icon(Icones.check, tr("Selecionada"), Modifier.size(16.dp), tint = acento)
            Spacer(Modifier.width(Tokens.x2))
        }
        Texto(duracao(f.duracaoMs.toLong()), Tokens.tipoCaption, cores.textFaint, numeros = true)
        BotaoIcone(Icones.ellipsis, tr("Mais ações"), cores.textMuted, 18.dp) { acoesDaFaixa(c, i) }
    }
}

/** Um álbum numa prateleira ou grade: capa, título e uma linha de apoio. */
@Composable
fun CartaoAlbum(c: Colecao, i: Int, largura: Dp?, apoio: String? = null, longo: (() -> Unit)? = { Ui.acoes = Alvo.Album(c, i) }, aoAbrir: () -> Unit) {
    val a = c.albuns[i]
    val m = if (largura != null) Modifier.width(largura) else Modifier.fillMaxWidth()
    Column(m.toque(0.97f, a.titulo, longo, alvoAlbum(c.qualAlbum(i)), aoAbrir)) {
        Box {
            Capa(a.capa, Modifier.fillMaxWidth().aspectRatio(1f), raio = Tokens.raioMedium)
            if (a.hiRes) {
                Box(Modifier.align(Alignment.BottomStart).padding(6.dp).clip(RoundedCornerShape(4.dp)).background(Color(0xCC000000)).padding(horizontal = 5.dp, vertical = 1.dp)) {
                    Texto(tr("HI-RES"), Tokens.tipoMicro, Color.White)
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
    Column(Modifier.width(largura).toque(0.97f, a.nome, { Ui.acoes = Alvo.Artista(c, i) }, cod("artista", a.nome), aoAbrir), horizontalAlignment = Alignment.CenterHorizontally) {
        Capa(c.capaDoArtista(a), Modifier.size(largura), redonda = true, icone = Icones.userRound)
        Spacer(Modifier.height(Tokens.x2))
        Texto(a.nome, Tokens.tipoCallout, peso = 600, centro = true)
        Texto(tr("Artista"), Tokens.tipoCaption, cores.textMuted, centro = true)
    }
}

/** Uma prateleira horizontal com título, como as do Início. Some se estiver vazia. */
fun LazyListScope.prateleira(titulo: String, itens: List<Int>, aoSegurar: (() -> Unit)? = null, item: @Composable (Int) -> Unit) {
    if (itens.isEmpty()) return
    item(key = "prat-$titulo") {
        Column(Modifier.padding(top = Tokens.x6)) {
            // segurar o título abre as opções da seção (pôr no topo, esconder)
            val m = if (aoSegurar != null) Modifier.toque(1f, titulo, longo = aoSegurar) {} else Modifier
            Texto(titulo, Tokens.tipoTitle2, modifier = m.padding(horizontal = Tokens.x4))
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
                Modifier.height(comLetra(48.dp)).clip(RoundedCornerShape(Tokens.raioPill)).background(cores.text).toque(rotulo = rotulo, acao = acao).padding(horizontal = Tokens.x8),
                contentAlignment = Alignment.Center,
            ) {
                Texto(rotulo, Tokens.tipoHeadline, cores.bg)
            }
        }
    }
}

/**
 * O formato diz o tipo (dicionário de design, R7.1): artista é círculo, álbum é quadrado e a playlist é
 * um quadrado com duas abas empilhadas no topo (como uma pilha de discos) e o número de faixas no canto.
 * `pequena` é a versão das linhas da biblioteca (abas mais finas, sem o contador).
 */
@Composable
fun CapaPilha(faixas: Int, modifier: Modifier, pequena: Boolean = false, capa: @Composable (Modifier) -> Unit) {
    val aba = if (pequena) 3.dp else 5.dp
    val raio = if (pequena) Tokens.raioSmall else Tokens.raioMedium
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.fillMaxWidth(0.78f).height(aba).clip(RoundedCornerShape(topStart = raio, topEnd = raio)).background(cores.text.copy(alpha = 0.16f)))
        Spacer(Modifier.height(1.dp))
        Box(Modifier.fillMaxWidth(0.89f).height(aba).clip(RoundedCornerShape(topStart = raio, topEnd = raio)).background(cores.text.copy(alpha = 0.30f)))
        Spacer(Modifier.height(1.dp))
        Box(Modifier.fillMaxWidth().weight(1f).clip(RoundedCornerShape(raio))) {
            capa(Modifier.matchParentSize())
            if (!pequena && faixas > 0) {
                Row(
                    Modifier.align(Alignment.BottomEnd).padding(6.dp).clip(RoundedCornerShape(Tokens.raioPill)).background(Color(0xCC000000)).padding(horizontal = 7.dp, vertical = 2.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(Icones.listMusic, null, Modifier.size(11.dp), tint = Color.White)
                    Spacer(Modifier.width(3.dp))
                    Texto("$faixas", Tokens.tipoMicro, Color.White, numeros = true)
                }
            }
        }
    }
}

/** Uma playlist numa prateleira ou grade: a capa em pilha, o nome e quantas faixas. */
@Composable
fun CartaoPlaylist(c: Colecao, nome: String, caminhos: List<String>, largura: Dp?, longo: (() -> Unit)? = null, aoAbrir: () -> Unit) {
    val m = if (largura != null) Modifier.width(largura) else Modifier.fillMaxWidth()
    Column(m.toque(0.97f, nome, longo, cod("playlist", nome), aoAbrir)) {
        // a pilha soma 2 abas (5 + 1 dp cada) ao quadrado
        CapaPilha(caminhos.size, Modifier.fillMaxWidth().aspectRatio(1f / 1.06f)) { CapaPlaylist(c, caminhos, it) }
        Spacer(Modifier.height(Tokens.x2))
        Texto(nome, Tokens.tipoCallout, peso = 600)
        Texto("Playlist · ${plural(caminhos.size, tr("faixa"), tr("faixas"))}", Tokens.tipoCaption, cores.textMuted)
    }
}

/** Um gênero: quadrado na cor do gênero com a etiqueta (o ícone de tag) no canto, o tipo dos cartões de categoria. */
@Composable
fun CapaGenero(nome: String, cor: Color, modifier: Modifier, pequena: Boolean = false) {
    Box(modifier.clip(RoundedCornerShape(if (pequena) Tokens.raioSmall else Tokens.raioMedium)).background(cor)) {
        if (!pequena) Box(Modifier.align(Alignment.TopStart).padding(10.dp)) { Texto(nome, Tokens.tipoHeadline, Color.White, linhas = 2) }
        Box(
            Modifier.align(Alignment.BottomEnd).padding(if (pequena) 4.dp else 8.dp).clip(RoundedCornerShape(Tokens.raioPill)).background(Color(0x33FFFFFF)).padding(if (pequena) 3.dp else 5.dp),
        ) { Icon(Icones.tags, null, Modifier.size(if (pequena) 12.dp else 16.dp), tint = Color.White) }
    }
}
