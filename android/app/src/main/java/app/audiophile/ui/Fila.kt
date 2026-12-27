package app.audiophile.ui

import app.audiophile.cod
import app.audiophile.vale
import app.audiophile.tr
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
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
import androidx.compose.foundation.lazy.items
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
import app.audiophile.tema.acentoTexto
import app.audiophile.tema.cores
import app.audiophile.tema.tato
import kotlin.math.roundToInt

/** Uma folha de baixo com o visual do app (o mesmo para fila, ações, playlists). [nome]: como o registro a chama. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Folha(nome: String, aoFechar: () -> Unit, cheia: Boolean = false, conteudo: @Composable ColumnScope.() -> Unit) {
    androidx.compose.runtime.DisposableEffect(nome) {
        folhas += nome
        onDispose { folhas -= nome }
    }
    ModalBottomSheet(
        // tocar fora, puxar para baixo ou voltar
        onDismissRequest = { gesto("folha.fechou_por_fora") { aoFechar() } },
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
    Folha("Fila", { Ui.fila = false }, cheia = true) {
        val altura = comLetra(64.dp)
        val alturaPx = with(LocalDensity.current) { altura.toPx() }
        var arrastando by remember { mutableStateOf<Int?>(null) }
        var dy by remember { mutableFloatStateOf(0f) }

        Row(Modifier.fillMaxWidth().padding(horizontal = Tokens.x4), verticalAlignment = Alignment.CenterVertically) {
            Texto(tr("Fila"), Tokens.tipoTitle2, modifier = Modifier.weight(1f))
            if (t.pos + 1 < t.caminhos.size) {
                Texto(
                    tr("Limpar"),
                    Tokens.tipoCallout,
                    cores.textMuted,
                    peso = 600,
                    modifier =
                        Modifier.toque(0.95f, tr("Limpar o que vem a seguir")) {
                            view.tato(Tato.Confirmar)
                            t.limparASeguir()
                        }.padding(Tokens.x2),
                )
            }
        }
        // R7.8: a fila em blocos (sequências de faixas que vieram do mesmo lugar)
        val trechos = remember(t.caminhos, t.pos, t.blocoDe.toMap()) {
            val l = mutableListOf<Pair<Int?, IntRange>>()
            var k = t.pos
            while (k in t.caminhos.indices) {
                val b = t.blocoDe[t.caminhos[k]]
                var z = k
                while (z + 1 < t.caminhos.size && t.blocoDe[t.caminhos[z + 1]] == b) z++
                l += b to (k..z)
                k = z + 1
            }
            l
        }
        LazyColumn(Modifier.fillMaxWidth().fillMaxHeight(0.92f), contentPadding = PaddingValues(bottom = Tokens.x8)) {
            for ((n, trecho) in trechos.withIndex()) {
                val (b, r) = trecho
                val nome = b?.let { t.nomeDoBloco[it] } ?: tr("Na fila")
                val primeiro = n == 0
                val continua = !primeiro && trechos.take(n).any { it.first == b && b != null }
                val restantes = if (primeiro) r.last - r.first else r.last - r.first + 1
                item(key = "b$n/${r.first}") {
                    CabecaBloco(
                        if (primeiro) tr("TOCANDO DE") else if (continua) tr("CONTINUA") else tr("A SEGUIR"),
                        nome,
                        restantes,
                        b != null && t.blocoRepetido == b,
                        aoEmbaralhar = b?.let { { view.tato(Tato.Confirmar); t.embaralharBloco(it) } },
                        aoRepetir = b?.let { { view.tato(Tato.Confirmar); t.repetirBloco(it) } },
                        aoTirar = b?.let { { view.tato(Tato.Confirmar); t.tirarBloco(it) } },
                    )
                }
                if (primeiro) t.caminhos.getOrNull(t.pos)?.let { cm -> item(key = "agora") { LinhaFila(c, cm, true, null, {}, {}) } }
                // a fila pode mudar entre a composição e a medida da lista: índice fora vira linha pulada (monkey, R7.15)
                val faixas = (if (primeiro) (r.first + 1)..r.last else r).filter { it in t.caminhos.indices }
                items(faixas, key = { k -> "q$k/${t.caminhos.getOrNull(k)}" }) { k ->
                    val cm = t.caminhos.getOrNull(k) ?: return@items
                    // arrastar reordena dentro do bloco
                    val alvoAqui = arrastando?.takeIf { it in faixas }?.let { a -> (a + (dy / alturaPx).roundToInt()).coerceIn(faixas.first(), faixas.last()) }
                    val desloc =
                        when {
                            arrastando == k -> dy
                            alvoAqui != null && arrastando!! < k && k <= alvoAqui -> -alturaPx
                            alvoAqui != null && alvoAqui <= k && k < arrastando!! -> alturaPx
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
                            Modifier.pointerInput(k, faixas) {
                                detectDragGestures(
                                    onDragStart = {
                                        view.tato(Tato.Arrastar)
                                        arrastando = k
                                        dy = 0f
                                    },
                                    onDragEnd = {
                                        val de = arrastando
                                        val para = de?.let { (it + (dy / alturaPx).roundToInt()).coerceIn(faixas.first(), faixas.last()) }
                                        arrastando = null
                                        dy = 0f
                                        view.tato(Tato.Soltar)
                                        if (de != null && para != null) gesto("gesto.moveu_na_fila", "de" vale de, "para" vale para, "total" vale t.caminhos.size) { t.mover(de, para) }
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
}

/** R7.8: o cabeçalho de um bloco da fila. Arrastar para o lado tira o bloco inteiro. */
@Composable
private fun CabecaBloco(
    quando: String,
    nome: String,
    restantes: Int,
    repete: Boolean,
    aoEmbaralhar: (() -> Unit)?,
    aoRepetir: (() -> Unit)?,
    aoTirar: (() -> Unit)?,
) {
    var dx by remember(nome, quando) { mutableFloatStateOf(0f) }
    val largura = with(LocalDensity.current) { 360.dp.toPx() }
    val anim by animateFloatAsState(dx, Tokens.snappy(), label = "bloco")
    val podeTirar = aoTirar != null && restantes > 0
    Row(
        Modifier.fillMaxWidth()
            .offset { IntOffset(anim.roundToInt(), 0) }
            .graphicsLayer { alpha = 1f - (kotlin.math.abs(anim) / largura).coerceIn(0f, 0.7f) }
            .then(
                if (podeTirar) {
                    Modifier.pointerInput(nome, quando) {
                        detectHorizontalDragGestures(
                            onDragEnd = {
                                if (kotlin.math.abs(dx) > largura * 0.4f) gesto("gesto.tirou_bloco", "faixas" vale restantes) { aoTirar?.invoke() }
                                dx = 0f
                            },
                            onDragCancel = { dx = 0f },
                        ) { ch, d ->
                            ch.consume()
                            dx += d
                        }
                    }
                } else Modifier
            )
            .padding(start = Tokens.x4, end = Tokens.x2, top = Tokens.x4, bottom = Tokens.x1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Texto(quando, Tokens.tipoMicro, if (quando == tr("TOCANDO DE")) acentoTexto else cores.textMuted)
            Texto(nome, Tokens.tipoHeadline)
        }
        if (restantes > 0) {
            Texto("$restantes", Tokens.tipoCaption, cores.textMuted, numeros = true, modifier = Modifier.padding(end = Tokens.x1))
            if (restantes > 1 && aoEmbaralhar != null) BotaoIcone(Icones.shuffle, tr("Embaralhar este bloco"), cores.textMuted, 20.dp, aoEmbaralhar)
            if (aoRepetir != null) BotaoIcone(Icones.repeat, if (repete) tr("Parar de repetir o bloco") else tr("Repetir só este bloco"), if (repete) acento else cores.textMuted, 20.dp, aoRepetir)
            if (podeTirar) BotaoIcone(Icones.x, tr("Tirar o bloco da fila"), cores.textMuted, 20.dp) { aoTirar?.invoke() }
        }
    }
}

@Composable
private fun LinhaFila(c: Colecao, caminho: String, atual: Boolean, alca: Modifier?, aoTocar: () -> Unit, aoTirar: () -> Unit) {
    val i = c.porCaminho[caminho]
    val f = i?.let { c.faixas[it] }
    Row(
        Modifier.fillMaxWidth().height(comLetra(64.dp)).toque(0.98f, null, alvo = cod("faixa", caminho), acao = aoTocar).padding(start = Tokens.x4, end = Tokens.x1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Capa(f?.let { it.capa ?: c.albuns[it.album.toInt()].capa }, Modifier.size(44.dp))
        Spacer(Modifier.width(Tokens.x3))
        Column(Modifier.weight(1f)) {
            Texto(f?.titulo ?: java.io.File(caminho).nameWithoutExtension, Tokens.tipoBody, if (atual) acentoTexto else cores.text)
            Texto(f?.artistas?.joinToString(", ") ?: "", Tokens.tipoCaption, cores.textMuted)
        }
        if (alca != null) {
            BotaoIcone(Icones.x, tr("Tirar da fila"), cores.textMuted, 20.dp, aoTirar)
            Box(alca.size(Tokens.alvoMin), contentAlignment = Alignment.Center) {
                Icon(Icones.gripVertical, tr("Arrastar para reordenar"), Modifier.size(20.dp), tint = cores.textMuted)
            }
        } else if (atual) {
            Icon(Icones.audioLines, null, Modifier.padding(end = Tokens.x3).size(18.dp), tint = acento)
        }
    }
}
