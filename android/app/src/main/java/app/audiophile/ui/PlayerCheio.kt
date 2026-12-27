package app.audiophile.ui

import app.audiophile.runCatching
import app.audiophile.vale
import app.audiophile.trf
import app.audiophile.tr
import android.os.Build
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.media3.common.Player
import app.audiophile.Colecao
import app.audiophile.Origem
import app.audiophile.Qualidade
import app.audiophile.estado
import app.audiophile.tema.Icones
import app.audiophile.tema.LocalPaleta
import app.audiophile.tema.Tato
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.tato
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.launch
import uniffi.audiophile_nucleo.LetraInfo

/**
 * O player cheio. Do Spotify: a cor da capa no fundo, a capa grande que se arrasta para trocar de faixa,
 * a letra num cartão logo abaixo. Melhor que ele: a capa desfocada por trás, a etiqueta da saída (formato,
 * bits, taxa, ganho do ReplayGain ou "bit-perfect"), a fila arrastável e a letra sincronizada local.
 */
@Composable
fun PlayerCheio(c: Colecao) {
    val t = estado.tocador
    val i = t.atual ?: return
    val f = c.faixas.getOrNull(i) ?: return
    val a = c.albuns[f.album.toInt()]
    val hash = f.capa ?: a.capa
    val cor = coresDaCapa(hash)
    val view = LocalView.current
    val escopo = app.audiophile.ui.escopoDaTela()
    val desce = remember { Animatable(0f) }
    val dens = LocalDensity.current
    val fechar = with(dens) { 160.dp.toPx() }
    AoVoltar { Ui.player = false }

    Box(
        Modifier.fillMaxSize()
            .offset { IntOffset(0, desce.value.roundToInt()) }
            .background(Color(0xFF0E0F12))
    ) {
        // a capa desfocada por trás (Android 12+; antes, só a cor)
        if (Build.VERSION.SDK_INT >= 31 && !estado.prefs.movimentoReduzido) {
            Capa(hash, Modifier.fillMaxSize().graphicsLayer { alpha = 0.45f }.blur(Tokens.capaFundoDesfoque.dp), raio = 0.dp, grande = true)
        }
        Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(cor.fundo.copy(alpha = 0.92f), cor.fundo.copy(alpha = 0.7f), Color(0xF20E0F12)))))

        Column(
            Modifier.fillMaxSize()
                .verticalScroll(rememberScrollState())
                .windowInsetsPadding(WindowInsets.statusBars)
                .windowInsetsPadding(WindowInsets.navigationBars)
                .padding(horizontal = Tokens.x6)
        ) {
            // a barra de cima: arrastar para baixo fecha
            Row(
                Modifier.fillMaxWidth().height(comLetra(56.dp)).pointerInput(Unit) {
                    detectVerticalDragGestures(
                        onDragEnd = {
                            if (desce.value > fechar) {
                                view.tato(Tato.Soltar)
                                gesto("gesto.fechou_player") { Ui.player = false }
                            }
                            escopo.launch { desce.animateTo(0f, Tokens.snappy()) }
                        }
                    ) { ch, d ->
                        ch.consume()
                        escopo.launch { desce.snapTo((desce.value + d).coerceAtLeast(0f)) }
                    }
                },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                BotaoIcone(Icones.chevronDown, tr("Fechar o player"), Color.White, 28.dp) { Ui.player = false }
                Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                    val o = origemDoPlayer(c)
                    Texto(o.tipo.uppercase(), Tokens.tipoMicro, Color.White.copy(alpha = 0.85f))
                    Texto(o.nome, Tokens.tipoCaption, Color.White, peso = 600)
                }
                BotaoIcone(Icones.ellipsis, tr("Mais ações"), Color.White) { Ui.acoes = Alvo.Faixa(f.caminho) }
            }
            Spacer(Modifier.height(Tokens.x6))
            CapaDeslizante(c, hash)
            Spacer(Modifier.height(Tokens.x8))

            // título, artistas e amar
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    AnimatedContent(f.titulo, Modifier.segurar { Ui.acoes = Alvo.Esteira(Alvo.Faixa(f.caminho)) }, transitionSpec = { fadeIn(tween(Tokens.msFade)) togetherWith fadeOut(tween(Tokens.msFadeShort)) }, label = "titulo") {
                        Texto(it, Tokens.tipoTitle2, Color.White)
                    }
                    Texto(
                        f.artistas.joinToString(", "),
                        Tokens.tipoBody,
                        Color.White.copy(alpha = 0.85f),
                        modifier =
                            Modifier.toque(0.97f, tr("Abrir o artista"), longo = {
                                c.artistaPorNome[f.artistas.firstOrNull() ?: a.artista]?.let { k -> Ui.acoes = Alvo.Esteira(Alvo.Artista(c, k)) }
                            }) {
                                c.artistaPorNome[f.artistas.firstOrNull() ?: a.artista]?.let { k ->
                                    Ui.player = false
                                    Ui.nav?.abrir(Tela.Artista(c, k))
                                }
                            },
                    )
                }
                // R7.8: Amei e "+" separados (o + põe numa playlist)
                BotaoIcone(Icones.circlePlus, tr("Adicionar a uma playlist"), Color.White, 28.dp) {
                    view.tato(Tato.Tique)
                    Ui.paraPlaylist = listOf(f.caminho)
                }
                BotaoIcone(if (f.amada) Icones.heartFill else Icones.heart, if (f.amada) tr("Tirar das amadas") else tr("Amar"), if (f.amada) cor.acento else Color.White, 28.dp) {
                    view.tato(Tato.Confirmar)
                    estado.amar(listOf(f.caminho), !f.amada)
                }
            }
            Spacer(Modifier.height(Tokens.x4))
            Andamento()
            t.erro?.let { Texto(it, Tokens.tipoCaption, Color.White, linhas = 3, modifier = Modifier.padding(top = Tokens.x2)) }
            Spacer(Modifier.height(Tokens.x2))
            Controles()
            Spacer(Modifier.height(Tokens.x3))
            Saida(f.qualidade)
            Spacer(Modifier.height(Tokens.x5))
            Atalhos(f.caminho, "${f.titulo} — ${f.artistas.joinToString(", ")}")
            Spacer(Modifier.height(Tokens.x6))
            t.letra?.takeIf { it.linhas.isNotEmpty() }?.let { CartaoLetra(it, cor.fundo) }
            Spacer(Modifier.height(Tokens.x8))
        }
    }
    if (Ui.letra) t.letra?.let { LetraCheia(it, cor.fundo) }
}

/** A capa grande: arrastar para os lados troca de faixa (com a próxima espiando, como no Spotify). */
@Composable
private fun CapaDeslizante(c: Colecao, hash: String?) {
    val t = estado.tocador
    val view = LocalView.current
    val escopo = app.audiophile.ui.escopoDaTela()
    val dx = remember { Animatable(0f) }
    // deitado, um quadrado da largura toda tomava a tela e empurrava os botões para fora
    val teto = (LocalConfiguration.current.screenHeightDp * 0.55f).dp
    BoxWithConstraints(Modifier.fillMaxWidth().wrapContentWidth().widthIn(max = teto).aspectRatio(1f)) {
        val largura = constraints.maxWidth.toFloat()
        val raio = if (estado.prefs.cantosRedondos) Tokens.raioCard else 2.dp
        val vizinho = if (dx.value < 0) t.caminhos.getOrNull(t.pos + 1) else t.caminhos.getOrNull(t.pos - 1)
        val hv = vizinho?.let { c.porCaminho[it] }?.let { c.faixas[it].capa ?: c.albuns[c.faixas[it].album.toInt()].capa }
        if (dx.value != 0f && vizinho != null) {
            Capa(
                hv,
                Modifier.fillMaxSize().offset { IntOffset((dx.value + if (dx.value < 0) largura + 48 else -largura - 48).roundToInt(), 0) },
                raio = raio,
                grande = true,
            )
        }
        Capa(
            hash,
            Modifier.fillMaxSize()
                .offset { IntOffset(dx.value.roundToInt(), 0) }
                .shadow(28.dp, RoundedCornerShape(raio))
                .segurar { t.caminhos.getOrNull(t.pos)?.let { Ui.acoes = Alvo.Esteira(Alvo.Faixa(it)) } }
                .pointerInput(t.pos) {
                    detectHorizontalDragGestures(
                        onDragEnd = {
                            val v = dx.value
                            escopo.launch {
                                if (abs(v) > largura * 0.28f) {
                                    view.tato(Tato.Soltar)
                                    dx.animateTo(if (v < 0) -largura - 48 else largura + 48, Tokens.snappy())
                                    gesto("gesto.trocou_faixa", "proxima" vale (v < 0)) { if (v < 0) t.proxima() else t.anterior() }
                                    dx.snapTo(0f)
                                } else {
                                    dx.animateTo(0f, Tokens.snappy())
                                }
                            }
                        },
                        onDragCancel = { escopo.launch { dx.animateTo(0f, Tokens.snappy()) } },
                    ) { ch, d ->
                        ch.consume()
                        escopo.launch { dx.snapTo(dx.value + d) }
                    }
                },
            raio = raio,
            grande = true,
        )
    }
}

/** A barra de andamento: tocar ou arrastar em qualquer ponto; o tempo segue o dedo. */
@Composable
fun Andamento(claro: Boolean = true) {
    val t = estado.tocador
    var arrasto by remember { mutableStateOf<Float?>(null) }
    val view = LocalView.current
    val frac = arrasto ?: if (t.durMs > 0) (t.posMs.toFloat() / t.durMs).coerceIn(0f, 1f) else 0f
    val grosso by animateFloatAsState(if (arrasto != null) 6f else 4f, Tokens.snappy(), label = "barra")
    val corBarra = if (claro) Color.White else app.audiophile.tema.cores.text
    val nome = tr("Posição na música")
    Column {
        BoxWithConstraints(
            Modifier.fillMaxWidth().height(28.dp)
                // para o leitor de tela: o que é, onde está, e avançar ou voltar sem precisar mirar
                .semantics {
                    contentDescription = nome
                    stateDescription = "${duracao(t.posMs)} / ${duracao(t.durMs)}"
                    progressBarRangeInfo = ProgressBarRangeInfo(frac, 0f..1f)
                    setProgress { v ->
                        gesto("gesto.pulou_para", "parte" vale (v * 100).toInt()) { t.irPara((v.coerceIn(0f, 1f) * t.durMs).toLong()) }
                        true
                    }
                }
                .pointerInput(t.durMs) {
                    detectTapGestures { o ->
                        view.tato(Tato.Tique)
                        gesto("gesto.pulou_para", "parte" vale (o.x * 100 / size.width).toInt()) { t.irPara((o.x / size.width * t.durMs).toLong()) }
                    }
                }
                .pointerInput(t.durMs) {
                    detectHorizontalDragGestures(
                        onDragStart = { o ->
                            view.tato(Tato.Arrastar)
                            arrasto = (o.x / size.width).coerceIn(0f, 1f)
                        },
                        onDragEnd = {
                            arrasto?.let { gesto("gesto.arrastou_para", "parte" vale (it * 100).toInt()) { t.irPara((it * t.durMs).toLong()) } }
                            view.tato(Tato.Soltar)
                            arrasto = null
                        },
                        onDragCancel = { arrasto = null },
                    ) { ch, _ ->
                        ch.consume()
                        arrasto = (ch.position.x / size.width).coerceIn(0f, 1f)
                    }
                },
            contentAlignment = Alignment.CenterStart,
        ) {
            Box(Modifier.fillMaxWidth().height(grosso.dp).clip(CircleShape).background(corBarra.copy(alpha = 0.25f))) {
                Box(Modifier.fillMaxWidth(frac).fillMaxHeight().background(corBarra))
            }
            Box(Modifier.offset { IntOffset((frac * constraints.maxWidth - 6.dp.toPx()).roundToInt(), 0) }.size(12.dp).clip(CircleShape).background(corBarra))
        }
        Row {
            Texto(duracao(if (arrasto != null) (arrasto!! * t.durMs).toLong() else t.posMs), Tokens.tipoMicro, corBarra.copy(alpha = 0.85f), numeros = true)
            Spacer(Modifier.weight(1f))
            Texto("-" + duracao((t.durMs - t.posMs).coerceAtLeast(0)), Tokens.tipoMicro, corBarra.copy(alpha = 0.85f), numeros = true)
        }
    }
}

@Composable
private fun Controles() {
    val t = estado.tocador
    val view = LocalView.current
    val ac = LocalPaleta.current.acento
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
        Box {
            BotaoIcone(Icones.shuffle, if (t.embaralhado) tr("Desembaralhar") else tr("Embaralhar"), if (t.embaralhado) ac else Color.White, 24.dp) {
                view.tato(Tato.Tique)
                t.alternarEmbaralhar()
            }
            if (t.embaralhado) Ponto(ac, Modifier.align(Alignment.BottomCenter))
        }
        BotaoIcone(Icones.skipBack, tr("Anterior"), Color.White, 32.dp) {
            view.tato(Tato.Tique)
            t.anterior()
        }
        Box(
            Modifier.size(68.dp).clip(CircleShape).background(Color.White).toque(0.92f, if (t.tocando) tr("Pausar") else tr("Tocar")) {
                view.tato(Tato.Confirmar)
                t.alternar()
            },
            contentAlignment = Alignment.Center,
        ) {
            Icon(if (t.tocando) Icones.pause else Icones.play, if (t.tocando) tr("Pausar") else tr("Tocar"), Modifier.size(28.dp), tint = Color(0xFF0E0F12))
        }
        BotaoIcone(Icones.skipForward, tr("Próxima"), Color.White, 32.dp) {
            view.tato(Tato.Tique)
            t.proxima()
        }
        Box {
            val r = t.repetir
            BotaoIcone(
                if (r == Player.REPEAT_MODE_ONE) Icones.repeat1 else Icones.repeat,
                when (r) {
                    Player.REPEAT_MODE_OFF -> tr("Repetir a fila")
                    Player.REPEAT_MODE_ALL -> tr("Repetir a faixa")
                    else -> tr("Não repetir")
                },
                if (r != Player.REPEAT_MODE_OFF) ac else Color.White,
                24.dp,
            ) {
                view.tato(Tato.Tique)
                t.alternarRepetir()
            }
            if (r != Player.REPEAT_MODE_OFF) Ponto(ac, Modifier.align(Alignment.BottomCenter))
        }
    }
}

@Composable
private fun Ponto(cor: Color, m: Modifier) {
    Box(m.padding(bottom = 6.dp).size(4.dp).clip(CircleShape).background(cor))
}

/** A linha da saída: o que está tocando e como chega ao ouvido. O Spotify não conta isso. */
@Composable
private fun Saida(qualidade: String) {
    val t = estado.tocador
    val view = LocalView.current
    Row(verticalAlignment = Alignment.CenterVertically) {
        val i = t.info
        val formato =
            if (i != null && i.taxa > 0u) {
                val khz = (i.taxa.toInt() / 100) / 10.0
                val k = if (khz % 1.0 == 0.0) "${khz.toInt()}" else "$khz"
                listOfNotNull(i.formato.uppercase().ifBlank { null }, if (i.bits > 0u) "${i.bits}/$k" else "$k kHz").joinToString(" ")
            } else qualidade
        EtiquetaClara(formato, i != null && (i.bits > 16u || i.taxa > 48000u))
        Spacer(Modifier.width(Tokens.x2))
        when {
            t.saida != null -> EtiquetaClara("bit-perfect", true)
            t.ganhoDb != null -> EtiquetaClara("RG ${"%+.1f".format(t.ganhoDb)} dB", false)
        }
        androidx.compose.runtime.LaunchedEffect(Unit) {
            while (true) {
                estado.streaming.olharCaminho()
                kotlinx.coroutines.delay(2_000)
            }
        }
        estado.streaming.agora?.let { a ->
            Spacer(Modifier.width(Tokens.x2))
            // R11: por onde o som chega. O formato ao lado é o do arquivo do PC
            val onde =
                when {
                    a.qualidade == null -> null
                    a.doCache -> tr("guardada no celular")
                    a.lugar == "local" -> tr("do PC, em casa")
                    a.lugar == "direto" -> tr("do PC, direto")
                    a.lugar == "relay" -> tr("do PC, pelo relay")
                    else -> tr("do PC")
                }
            if (onde != null) EtiquetaClara(if (a.qualidade == Qualidade.Original) onde else "${a.qualidade?.rotulo} · $onde", false)
        }
    }
    t.saida?.let { Texto(it, Tokens.tipoMicro, Color.White.copy(alpha = 0.85f)) }
}

@Composable
private fun EtiquetaClara(texto: String, destaque: Boolean) {
    if (texto.isBlank()) return
    val cor = if (destaque) LocalPaleta.current.acento else Color.White.copy(alpha = 0.85f)
    Box(Modifier.clip(RoundedCornerShape(Tokens.raioSmall)).background(Color.Black.copy(alpha = 0.25f)).padding(horizontal = 8.dp, vertical = 3.dp)) {
        Texto(texto, Tokens.tipoMicro, cor, numeros = true)
    }
}

/** A letra num cartão da cor da capa, rolando sozinha com a música; tocar abre a letra inteira. */
@Composable
private fun CartaoLetra(l: LetraInfo, fundo: Color) {
    val t = estado.tocador
    val atual by remember(l) { derivedStateOf { linhaAtual(l, t.posMs + 300) } }
    val lista = rememberLazyListState()
    LaunchedEffect(atual) { if (atual >= 0) lista.animateScrollToItem((atual - 1).coerceAtLeast(0)) }
    // o cartão existe mesmo rolado para fora da tela, ou atrás da letra inteira: aí não acende nada
    var naTela by remember { mutableStateOf(false) }
    Column(
        Modifier.fillMaxWidth()
            .onGloballyPositioned { naTela = it.boundsInWindow().height > 0f }
            .clip(RoundedCornerShape(Tokens.raioCard))
            .background(lerpEscuro(fundo))
            .toque(0.98f, tr("Abrir a letra")) { Ui.letra = true }
            .padding(Tokens.x4)
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Texto(tr("Letra"), Tokens.tipoHeadline, Color.White)
            Spacer(Modifier.weight(1f))
            Texto(origemDaLetra(l), Tokens.tipoMicro, Color.White.copy(alpha = 0.85f))
        }
        Spacer(Modifier.height(Tokens.x3))
        LazyColumn(Modifier.fillMaxWidth().height(232.dp), lista, userScrollEnabled = false) {
            items(l.linhas.size) { n ->
                LinhaDaLetra(l, n, atual, Tokens.tipoHeadline, 3, naTela && !Ui.letra, Modifier.padding(vertical = 4.dp))
            }
        }
    }
}

private fun lerpEscuro(c: Color) = Color(c.red * 0.7f, c.green * 0.7f, c.blue * 0.7f, 1f)

/** R7.8: os 5 atalhos embaixo do player: Dispositivos, Compartilhar, Letra, Fila e Mais. */
@Composable
private fun Atalhos(caminho: String, texto: String) {
    val t = estado.tocador
    val view = LocalView.current
    val ctx = androidx.compose.ui.platform.LocalContext.current
    // com a letra grande, cinco numa linha só deixavam reticências
    FlowRow(Modifier.fillMaxWidth(), maxItemsInEachRow = if (LocalDensity.current.fontScale > 1.3f) 3 else 5) {
        Atalho(Icones.speaker, tr("Dispositivos")) {
            view.tato(Tato.Tique)
            abrirSaidas(ctx)
        }
        Atalho(Icones.share2, tr("Enviar")) {
            view.tato(Tato.Tique)
            val i = android.content.Intent(android.content.Intent.ACTION_SEND).setType("text/plain").putExtra(android.content.Intent.EXTRA_TEXT, texto)
            runCatching { ctx.startActivity(android.content.Intent.createChooser(i, tr("Compartilhar")).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)) }
        }
        Atalho(Icones.micVocal, tr("Letra")) {
            view.tato(Tato.Tique)
            if (t.letra?.linhas?.isNotEmpty() == true) Ui.letra = true else Ui.avisar(tr("Esta faixa não tem letra"))
        }
        Atalho(Icones.listMusic, tr("Fila")) {
            view.tato(Tato.Tique)
            Ui.fila = true
        }
        Atalho(Icones.ellipsis, tr("Mais")) {
            view.tato(Tato.Tique)
            Ui.acoes = Alvo.Faixa(caminho)
        }
    }
}

@Composable
private fun androidx.compose.foundation.layout.RowScope.Atalho(icone: androidx.compose.ui.graphics.vector.ImageVector, rotulo: String, acao: () -> Unit) {
    Column(
        Modifier.weight(1f).clip(RoundedCornerShape(Tokens.raioMedium)).toque(0.92f, rotulo, acao = acao).padding(vertical = Tokens.x2),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Icon(icone, null, Modifier.size(22.dp), tint = Color.White)
        Spacer(Modifier.height(Tokens.x1))
        Texto(rotulo, Tokens.tipoMicro, Color.White.copy(alpha = 0.85f), centro = true)
    }
}

/** O seletor de saída do sistema (Android 14+), o painel de mídia (Android 10+), ou o Bluetooth. */
private fun abrirSaidas(ctx: android.content.Context) {
    if (Build.VERSION.SDK_INT >= 34 && runCatching { android.media.MediaRouter2.getInstance(ctx).showSystemOutputSwitcher() }.getOrDefault(false)) return
    val painel = android.content.Intent("com.android.settings.panel.action.MEDIA_OUTPUT")
        .putExtra("com.android.settings.panel.extra.PACKAGE_NAME", ctx.packageName)
        .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
    if (Build.VERSION.SDK_INT >= 29 && runCatching { ctx.startActivity(painel) }.isSuccess) return
    runCatching { ctx.startActivity(android.content.Intent(android.provider.Settings.ACTION_BLUETOOTH_SETTINGS).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)) }
}

/** A letra na tela toda: rola com a música; tocar numa linha pula para ela. */
@Composable
private fun LetraCheia(l: LetraInfo, fundo: Color) {
    val t = estado.tocador
    val view = LocalView.current
    val atual by remember(l) { derivedStateOf { linhaAtual(l, t.posMs + 300) } }
    val lista = rememberLazyListState()
    AoVoltar { Ui.letra = false }
    LaunchedEffect(atual) { if (atual >= 0) lista.animateScrollToItem((atual - 2).coerceAtLeast(0)) }
    // R7.8: arrastar o topo para baixo fecha, como o player
    val escopo = app.audiophile.ui.escopoDaTela()
    val desce = remember { Animatable(0f) }
    val fechar = with(LocalDensity.current) { 140.dp.toPx() }
    Box(Modifier.fillMaxSize().offset { IntOffset(0, desce.value.roundToInt()) }.background(lerpEscuro(fundo)).semantics { paneTitle = tr("Letra") }) {
        Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.statusBars).windowInsetsPadding(WindowInsets.navigationBars)) {
            Row(
                Modifier.fillMaxWidth().height(comLetra(56.dp)).padding(horizontal = Tokens.x2).pointerInput(Unit) {
                    detectVerticalDragGestures(
                        onDragEnd = {
                            if (desce.value > fechar) {
                                view.tato(Tato.Soltar)
                                gesto("gesto.fechou_letra") { Ui.letra = false }
                            }
                            escopo.launch { desce.animateTo(0f, Tokens.snappy()) }
                        }
                    ) { ch, d ->
                        ch.consume()
                        escopo.launch { desce.snapTo((desce.value + d).coerceAtLeast(0f)) }
                    }
                },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                BotaoIcone(Icones.chevronDown, tr("Fechar a letra"), Color.White, 28.dp) { Ui.letra = false }
            }
            LazyColumn(Modifier.weight(1f).fillMaxWidth(), lista, contentPadding = PaddingValues(horizontal = Tokens.x6, vertical = Tokens.x4)) {
                itemsIndexed(l.linhas) { n, x ->
                    LinhaDaLetra(
                        l,
                        n,
                        atual,
                        Tokens.tipoTitle2,
                        Int.MAX_VALUE,
                        aVista = true,
                        modifier =
                            Modifier.padding(vertical = 6.dp).then(
                                if (l.sincronizada) Modifier.toque(0.98f, tr("Pular para esta linha")) {
                                    view.tato(Tato.Tique)
                                    t.irPara(x.inicioMs.toLong())
                                } else Modifier
                            ),
                    )
                }
            }
            Column(Modifier.padding(horizontal = Tokens.x6, vertical = Tokens.x3)) { Andamento() }
        }
    }
}

/** O topo do player: a origem dada por quem mandou tocar, ou deduzida da fila (um álbum, um artista). */
private fun origemDoPlayer(c: Colecao): Origem {
    val t = estado.tocador
    t.origem?.let { return it }
    val fila = t.fila
    val albuns = fila.map { c.faixas[it].album }.distinct()
    if (albuns.size == 1) return Origem(tr("Tocando do álbum"), c.albuns[albuns[0].toInt()].titulo)
    val artistas = albuns.map { c.albuns[it.toInt()].artista }.distinct()
    if (artistas.size == 1) return Origem(tr("Tocando do artista"), artistas[0])
    return Origem(tr("Tocando"), tr("Sua fila"))
}
