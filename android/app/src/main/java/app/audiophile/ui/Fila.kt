package app.audiophile.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.IntOffset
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
import kotlin.math.roundToInt

/** Uma folha de baixo com o visual do app (o mesmo para fila, ações, playlists). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Folha(aoFechar: () -> Unit, cheia: Boolean = false, conteudo: @Composable ColumnScope.() -> Unit) {
    ModalBottomSheet(
        onDismissRequest = aoFechar,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = cheia),
        containerColor = cores.surfaceRaised,
        contentColor = cores.text,
        scrimColor = cores.scrim,
        shape = androidx.compose.foundation.shape.RoundedCornerShape(topStart = Tokens.raioSheet, topEnd = Tokens.raioSheet),
        content = conteudo,
    )
}

/**
 * A fila: a que toca, o que vem a seguir. Arrastar pela alça reordena (os vizinhos abrem espaço), o X
 * tira, tocar pula para ela. Mostra também de onde veio o embaralhado e o repetir.
 */
@Composable
fun FolhaFila(c: Colecao) {
    val t = estado.tocador
    val view = LocalView.current
    Folha({ Ui.fila = false }, cheia = true) {
        val altura = 64.dp
        val alturaPx = with(LocalDensity.current) { altura.toPx() }
        var arrastando by remember { mutableStateOf<Int?>(null) }
        var dy by remember { mutableFloatStateOf(0f) }
        val alvo = arrastando?.let { k -> (k + (dy / alturaPx).roundToInt()).coerceIn(t.pos + 1, t.caminhos.lastIndex) }

        Row(Modifier.fillMaxWidth().padding(horizontal = Tokens.x4), verticalAlignment = Alignment.CenterVertically) {
            Texto("Fila", Tokens.tipoTitle2, modifier = Modifier.weight(1f))
            if (t.pos + 1 < t.caminhos.size) {
                Texto(
                    "Limpar",
                    Tokens.tipoCallout,
                    cores.textMuted,
                    peso = 600,
                    modifier =
                        Modifier.toque(0.95f, "Limpar o que vem a seguir") {
                            view.tato(Tato.Confirmar)
                            t.limparASeguir()
                        }.padding(Tokens.x2),
                )
            }
        }
        LazyColumn(Modifier.fillMaxWidth().fillMaxHeight(0.92f), contentPadding = PaddingValues(bottom = Tokens.x8)) {
            item(key = "agora-t") { Cabecalho("Tocando agora") }
            t.caminhos.getOrNull(t.pos)?.let { cm -> item(key = "agora") { LinhaFila(c, cm, true, null, {}, {}) } }
            if (t.pos + 1 < t.caminhos.size) {
                item(key = "seguir-t") {
                    Cabecalho(
                        buildString {
                            append("A seguir")
                            if (t.embaralhado) append(" · embaralhado")
                            when (t.repetir) {
                                androidx.media3.common.Player.REPEAT_MODE_ALL -> append(" · repetindo a fila")
                                androidx.media3.common.Player.REPEAT_MODE_ONE -> append(" · repetindo a faixa")
                            }
                        }
                    )
                }
            }
            itemsIndexed(t.caminhos.drop(t.pos + 1), key = { n, cm -> "q${t.pos + 1 + n}/$cm" }) { n, cm ->
                val k = t.pos + 1 + n
                val desloc =
                    when {
                        arrastando == k -> dy
                        arrastando != null && alvo != null && arrastando!! < k && k <= alvo -> -alturaPx
                        arrastando != null && alvo != null && alvo <= k && k < arrastando!! -> alturaPx
                        else -> 0f
                    }
                val anim by animateFloatAsState(desloc, if (arrastando == k) Tokens.drag() else Tokens.snappy(), label = "fila")
                Box(
                    Modifier.offset { IntOffset(0, (if (arrastando == k) dy else anim).roundToInt()) }
                        .graphicsLayer { if (arrastando == k) { scaleX = 1.02f; scaleY = 1.02f } }
                        .then(if (arrastando == k) Modifier.shadow(12.dp).background(cores.surfaceOverlay) else Modifier)
                ) {
                    LinhaFila(
                        c,
                        cm,
                        false,
                        Modifier.pointerInput(k) {
                            detectDragGestures(
                                onDragStart = {
                                    view.tato(Tato.Arrastar)
                                    arrastando = k
                                    dy = 0f
                                },
                                onDragEnd = {
                                    val de = arrastando
                                    val para = alvo
                                    arrastando = null
                                    dy = 0f
                                    view.tato(Tato.Soltar)
                                    if (de != null && para != null) t.mover(de, para)
                                },
                                onDragCancel = {
                                    arrastando = null
                                    dy = 0f
                                },
                            ) { ch, d ->
                                ch.consume()
                                dy += d.y
                            }
                        },
                        { t.irParaItem(k) },
                        {
                            view.tato(Tato.Confirmar)
                            t.tirar(k)
                        },
                    )
                }
            }
        }
    }
}

@Composable
private fun Cabecalho(t: String) {
    Texto(t, Tokens.tipoHeadline, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x4, bottom = Tokens.x2))
}

@Composable
private fun LinhaFila(c: Colecao, caminho: String, atual: Boolean, alca: Modifier?, aoTocar: () -> Unit, aoTirar: () -> Unit) {
    val i = c.porCaminho[caminho]
    val f = i?.let { c.faixas[it] }
    Row(
        Modifier.fillMaxWidth().height(64.dp).toque(0.98f, acao = aoTocar).padding(start = Tokens.x4, end = Tokens.x1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Capa(f?.let { it.capa ?: c.albuns[it.album.toInt()].capa }, Modifier.size(44.dp))
        Spacer(Modifier.width(Tokens.x3))
        Column(Modifier.weight(1f)) {
            Texto(f?.titulo ?: java.io.File(caminho).nameWithoutExtension, Tokens.tipoBody, if (atual) acento else cores.text)
            Texto(f?.artistas?.joinToString(", ") ?: "", Tokens.tipoCaption, cores.textMuted)
        }
        if (alca != null) {
            BotaoIcone(Icones.x, "Tirar da fila", cores.textMuted, 20.dp, aoTirar)
            Box(alca.size(Tokens.alvoMin), contentAlignment = Alignment.Center) {
                Icon(Icones.gripVertical, "Arrastar para reordenar", Modifier.size(20.dp), tint = cores.textMuted)
            }
        } else if (atual) {
            Icon(Icones.audioLines, null, Modifier.padding(end = Tokens.x3).size(18.dp), tint = acento)
        }
    }
}
