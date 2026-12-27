package app.audiophile.ui

import app.audiophile.Registro
import app.audiophile.runCatching
import app.audiophile.trf
import app.audiophile.mensagemRemota
import app.audiophile.tr
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.material3.LinearProgressIndicator
import android.text.format.Formatter
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import app.audiophile.Colecao
import app.audiophile.Ligacao
import app.audiophile.Sincronizacao
import app.audiophile.OrigemDoConvite
import app.audiophile.estado
import app.audiophile.pedirParaParear
import app.audiophile.tema.Icones
import app.audiophile.tema.LocalPaleta
import app.audiophile.tema.Tato
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.acentoTexto
import app.audiophile.tema.cores
import app.audiophile.tema.estilo
import app.audiophile.tema.tato
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject
import uniffi.audiophile_nucleo.Tom
import uniffi.audiophile_nucleo.estados

/** O tom de cada estado de pedido, do núcleo (o mesmo mapeamento do desktop). */
private val tons: Map<String, Tom> by lazy { runCatching { estados().associate { it.nome to it.tom } }.getOrDefault(emptyMap()) }

fun corDoTom(t: Tom?): Color =
    when (t) {
        Tom.OK -> Tokens.tomOk
        Tom.ATENCAO -> Tokens.tomWarn
        Tom.ERRO -> Tokens.tomError
        Tom.ANDAMENTO -> Tokens.acentoPadrao
        else -> Color(0xFF6C7280)
    }

/**
 * A aba PC: o que era o Audiófilo do Auxio Plus, agora no próprio player. Parear, pedir música (direto ou
 * escolhendo a fonte), acompanhar os pedidos ao vivo, controlar o que toca no PC e sincronizar.
 */
/** Como ordenar os pedidos (o PC manda do mais recente para o mais antigo). */
enum class OrdemPedidos(val rotulo: () -> String) {
    Recentes({ tr("Recentes") }),
    Andamento({ tr("Em andamento") }),
    Atualizados({ tr("Mexidos por último") }),
    Nome({ tr("A–Z") }),
}

private val EM_ANDAMENTO = setOf("novo", "buscando", "escolhendo", "na_fila", "baixando", "verificando", "importando", "convertendo", "sincronizando")

private fun ordenarPedidos(l: List<org.json.JSONObject>, o: OrdemPedidos): List<org.json.JSONObject> =
    when (o) {
        OrdemPedidos.Recentes -> l
        // os que andam primeiro (os que esperam a sua escolha no topo), cada grupo do mais recente
        OrdemPedidos.Andamento -> l.sortedBy { if (it.optString("state") == "escolhendo") 0 else if (it.optString("state") in EM_ANDAMENTO) 1 else 2 }
        OrdemPedidos.Atualizados -> l.sortedByDescending { it.optLong("updated").takeIf { u -> u > 0 } ?: it.optLong("created") }
        OrdemPedidos.Nome -> l.sortedBy { it.optString("title").ifBlank { it.optString("query") }.lowercase() }
    }

@Composable
fun TelaPc(c: Colecao, nav: Navegacao, pad: PaddingValues) {
    var ordemPedidos by rememberSaveable { mutableStateOf(OrdemPedidos.Recentes) }
    val pc = estado.pc
    LaunchedEffect(Unit) { pc.conectar() }
    LaunchedEffect(Unit) { pc.acompanharCaminho() }
    LazyColumn(Modifier.fillMaxSize().background(cores.bg), contentPadding = pad) {
        item(key = "topo") {
            Row(
                Modifier.windowInsetsPadding(WindowInsets.statusBars).fillMaxWidth().padding(start = Tokens.x4, end = Tokens.x2, top = Tokens.x5, bottom = Tokens.x2),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                BotaoIcone(Icones.arrowLeft, tr("Voltar")) { nav.voltar() }
                Texto(tr("PC"), Tokens.tipoTitle1, modifier = Modifier.weight(1f))
                if (pc.pareado) {
                    BotaoIcone(Icones.refreshCw, tr("Atualizar")) {
                        estado.escopo.launch {
                            pc.tentarFila()
                            pc.recarregarPedidos()
                        }
                        pc.conectar()
                    }
                }
            }
        }
        if (!pc.pareado) {
            item(key = "parear") { Parear(nav) }
            return@LazyColumn
        }
        item(key = "status") { Status() }
        item(key = "dica") {
            DicaUmaVez(
                "pc",
                Icones.listChecks,
                if (estado.prefs.pcOuve) trf("Em “{tela}” você escolhe o que fica guardado para tocar sem internet. Fora de casa, o resto também toca, mais leve.", "tela" to tituloDaEscolha())
                else trf("Em “{tela}” você escolhe o que vem do PC. O que já chegou toca em qualquer lugar, sem internet.", "tela" to tituloDaEscolha()),
            )
        }
        if (pc.ligacao == Ligacao.Ok || pc.naFila > 0 || pc.ligacao == Ligacao.Fora) {
            if (pc.pode("pedir") || pc.permissoes.isEmpty()) item(key = "pedir") { Pedir(nav) }
            if (pc.pode("controlar")) item(key = "tocando") { TocandoNoPc() }
            // sem o PC (permissões ainda não lidas) o cartão fica: dá para ver e montar a escolha
            if (pc.pode("receber") || pc.permissoes.isEmpty()) item(key = "sync") { Sincronia(nav) }
        }
        if (pc.pedidos.isNotEmpty()) {
            item(key = "pedidos-t") { Texto(tr("Pedidos"), Tokens.tipoTitle2, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x6, bottom = Tokens.x2)) }
            item(key = "pedidos-ordem") {
                Row(
                    Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Tokens.x4, vertical = Tokens.x1),
                    horizontalArrangement = Arrangement.spacedBy(Tokens.x2),
                ) {
                    OrdemPedidos.entries.forEach { o -> Chip(o.rotulo(), o == ordemPedidos) { ordemPedidos = o } }
                }
            }
            items(ordenarPedidos(pc.pedidos, ordemPedidos), key = { "p" + it.optString("id") }) { p -> LinhaPedido(p) { nav.abrir(Tela.Pedido(p.optString("id"))) } }
        }
        item(key = "esquecer") {
            Texto(
                tr("Esquecer este PC"),
                Tokens.tipoCallout,
                Tokens.tomError,
                peso = 600,
                modifier =
                    Modifier.padding(Tokens.x4).toque(0.96f, tr("Esquecer este PC")) {
                        Ui.confirmar = Triple("Esquecer ${pc.info?.nome ?: "o PC"}?", tr("O celular deixa de pedir e de sincronizar. A música que já chegou fica.")) { pc.esquecer() }
                    },
            )
        }
    }
}

/** Sem PC: os três jeitos de parear. */
@Composable
private fun Parear(nav: Navegacao) {
    val ctx = LocalContext.current
    var erro by remember { mutableStateOf<String?>(null) }
    var pareando by remember { mutableStateOf(false) }
    Column(Modifier.padding(Tokens.x4)) {
        Box(Modifier.size(72.dp).clip(CircleShape).background(acento.copy(alpha = 0.2f)), contentAlignment = Alignment.Center) {
            Icon(Icones.monitor, null, Modifier.size(36.dp), tint = acento)
        }
        Spacer(Modifier.height(Tokens.x4))
        Texto(tr("Ligue o celular ao seu PC"), Tokens.tipoTitle2)
        Spacer(Modifier.height(Tokens.x2))
        Texto(
            tr("Com o Audiophile do PC, você pede álbuns daqui (ele procura, baixa e confere a qualidade), recebe a música no celular sozinho e controla o que toca lá. Sem conta, sem nuvem: só o seu PC."),
            Tokens.tipoCallout,
            cores.textMuted,
            linhas = 6,
        )
        Spacer(Modifier.height(Tokens.x5))
        Texto(tr("No PC: Aparelhos → Parear um celular. Depois:"), Tokens.tipoCaption, cores.textMuted, linhas = 2)
        Spacer(Modifier.height(Tokens.x3))
        BotaoGrande(Icones.qrCode, tr("Ler o QR do PC"), true) { nav.abrir(Tela.LerQr) }
        Spacer(Modifier.height(Tokens.x2))
        BotaoGrande(Icones.clipboardPaste, tr("Colar o link"), false) {
            val cb = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            val colado = cb.primaryClip?.getItemAt(0)?.text?.toString()?.takeIf { it.startsWith("audiophile:") } ?: ""
            Ui.texto =
                PedidoTexto(tr("Link do PC"), colado, tr("Parear")) { link ->
                    estado.pc.pedirParaParear(link, OrigemDoConvite.Colado, { pareando = true }) {
                        pareando = false
                        erro = it
                    }
                }
        }
        Spacer(Modifier.height(Tokens.x2))
        Texto(tr("Ou toque no link do QR com a câmera do sistema: o app abre e pergunta antes de parear."), Tokens.tipoCaption, cores.textFaint, linhas = 2)
        if (pareando) Texto(tr("Pareando…"), Tokens.tipoCallout, cores.textMuted, modifier = Modifier.padding(top = Tokens.x3))
        erro?.let { Texto(it, Tokens.tipoCallout, Tokens.tomError, linhas = 3, modifier = Modifier.padding(top = Tokens.x3)) }
    }
}

@Composable
fun BotaoGrande(icone: ImageVector, rotulo: String, cheio: Boolean, acao: () -> Unit) {
    val view = LocalView.current
    val cor = if (cheio) LocalPaleta.current.sobreAcento else cores.text
    Row(
        Modifier.fillMaxWidth().height(comLetra(52.dp)).clip(RoundedCornerShape(Tokens.raioPill))
            .then(if (cheio) Modifier.background(acento) else Modifier.border(Tokens.tracoHairline, cores.outline, RoundedCornerShape(Tokens.raioPill)))
            .toque(0.97f, rotulo) {
                view.tato(Tato.Confirmar)
                acao()
            },
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icone, null, Modifier.size(20.dp), tint = cor)
        Spacer(Modifier.width(Tokens.x2))
        Texto(rotulo, Tokens.tipoCallout, cor, peso = 600)
    }
}

@Composable
private fun Cartao(conteudo: @Composable () -> Unit) {
    Column(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2).fillMaxWidth().clip(RoundedCornerShape(Tokens.raioCard)).background(cores.surfaceRaised).padding(Tokens.x4)) {
        conteudo()
    }
}

@Composable
private fun Status() {
    val pc = estado.pc
    val cor =
        when (pc.ligacao) {
            Ligacao.Ok -> Tokens.tomOk
            Ligacao.Pendente, Ligacao.Conectando -> Tokens.tomWarn
            else -> Tokens.tomError
        }
    Cartao {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icones.laptop, null, Modifier.size(28.dp), tint = cores.text)
            Spacer(Modifier.width(Tokens.x3))
            Column(Modifier.weight(1f)) {
                Texto(pc.info?.nome ?: tr("PC"), Tokens.tipoHeadline)
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(8.dp).clip(CircleShape).background(cor))
                    Spacer(Modifier.width(Tokens.x2))
                    val via = when (pc.caminho) { "direto" -> tr(" · direto"); "relay" -> tr(" · pelo relay"); else -> "" }
                    Texto(pc.ligacao.rotulo + if (pc.ligacao == Ligacao.Ok) via else "", Tokens.tipoCaption, cores.textMuted)
                }
            }
        }
        when (pc.ligacao) {
            Ligacao.Pendente ->
                Texto(
                    trf("No PC, abra Aparelhos e permita “{v}”. Esta tela atualiza sozinha.", "v" to android.os.Build.MODEL),
                    Tokens.tipoCallout,
                    cores.textMuted,
                    linhas = 3,
                    modifier = Modifier.padding(top = Tokens.x3),
                )
            Ligacao.Revogado ->
                Texto(tr("O PC tirou o acesso deste celular. Esqueça o PC e pareie de novo."), Tokens.tipoCallout, cores.textMuted, linhas = 3, modifier = Modifier.padding(top = Tokens.x3))
            Ligacao.Fora ->
                Texto(
                    tr("O PC está desligado ou sem internet. Pedidos feitos agora entram na fila e vão quando ele voltar.") + (pc.erro?.let { "\n($it)" } ?: ""),
                    Tokens.tipoCallout,
                    cores.textMuted,
                    linhas = 4,
                    modifier = Modifier.padding(top = Tokens.x3),
                )
            else -> {}
        }
        when (pc.atualize) {
            "celular" -> Texto(tr("O PC está numa versão mais nova do Audiophile, que este celular não entende. Atualize o app do celular."), Tokens.tipoCallout, Tokens.tomWarn, linhas = 3, modifier = Modifier.padding(top = Tokens.x3))
            "pc" -> Texto(tr("O PC está numa versão mais velha do Audiophile, que não entende este celular. Atualize o app do PC."), Tokens.tipoCallout, Tokens.tomWarn, linhas = 3, modifier = Modifier.padding(top = Tokens.x3))
        }
        if (pc.naFila > 0) {
            // o PC já respondeu e pediu para tentar depois (sem Soulseek, por exemplo): diz o porquê
            val motivo = pc.motivoFila
            val linha =
                if (motivo != null && pc.ligacao == Ligacao.Ok) trf("{naFila} pedido(s) na fila: {motivo}. Vai de novo sozinho.", "naFila" to pc.naFila, "motivo" to motivo)
                else trf("{naFila} pedido(s) esperando o PC voltar", "naFila" to pc.naFila)
            Texto(linha, Tokens.tipoCaption, Tokens.tomWarn, linhas = 3, modifier = Modifier.padding(top = Tokens.x2))
        }
    }
}

/** Pedir: direto (o PC escolhe a melhor fonte) ou procurando e escolhendo. */
@Composable
private fun Pedir(nav: Navegacao) {
    val pc = estado.pc
    val foco = LocalFocusManager.current
    var termo by rememberSaveable { mutableStateOf("") }
    var tipo by rememberSaveable { mutableStateOf("album") }
    var perdas by rememberSaveable { mutableStateOf(false) }
    var noCelular by rememberSaveable { mutableStateOf(false) }
    var buscando by remember { mutableStateOf(false) }
    val link = termo.trim().let { it.startsWith("https://") || it.startsWith("http://") }
    val escopo = app.audiophile.ui.escopoDaTela()
    LaunchedEffect(Ui.pedirAoPc) {
        Ui.pedirAoPc?.let {
            termo = it
            Ui.pedirAoPc = null
        }
    }
    Cartao {
        Texto(tr("Pedir música"), Tokens.tipoHeadline)
        Spacer(Modifier.height(Tokens.x3))
        Row(
            Modifier.fillMaxWidth().height(comLetra(48.dp)).clip(RoundedCornerShape(Tokens.raioSmall)).background(cores.surfaceOverlay).padding(horizontal = Tokens.x3),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Icones.search, null, Modifier.size(20.dp), tint = cores.textMuted)
            Spacer(Modifier.width(Tokens.x2))
            Box(Modifier.weight(1f)) {
                if (termo.isEmpty()) Texto(tr("Artista e álbum, ou um link"), Tokens.tipoBody, cores.textFaint)
                BasicTextField(
                    termo,
                    { termo = it; Registro.digitou("pedido", it) },
                    Modifier.fillMaxWidth().semantics { contentDescription = tr("Artista e álbum, ou um link") },
                    singleLine = true,
                    textStyle = estilo(Tokens.tipoBody, cores.text),
                    cursorBrush = SolidColor(acento),
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
                    keyboardActions = KeyboardActions(onSend = { gesto("teclado.concluiu") { if (termo.isNotBlank()) { foco.clearFocus(); pc.pedir(termo.trim(), tipo, perdas, noCelular) { termo = "" } } } }),
                )
            }
            if (termo.isNotEmpty()) BotaoIcone(Icones.x, tr("Limpar"), cores.textMuted, 18.dp) { termo = "" }
        }
        Spacer(Modifier.height(Tokens.x3))
        LazyRow(horizontalArrangement = Arrangement.spacedBy(Tokens.x2)) {
            if (!link) items(listOf("album" to tr("Álbum"), "faixa" to tr("Faixa"), "artista" to tr("Discografia")), key = { it.first }) { (k, r) -> Chip(r, tipo == k) { tipo = k } }
            item { Chip(if (perdas) tr("Aceita MP3") else tr("Só sem perdas"), perdas) { perdas = !perdas } }
        }
        if (estado.prefs.pcOuve) {
            Spacer(Modifier.height(Tokens.x2))
            LinhaChave(tr("Baixar no celular também"), noCelular) { noCelular = it }
            Texto(tr("Desligado, chega ao PC e você ouve daqui sem ocupar espaço."), Tokens.tipoCaption, cores.textMuted, linhas = 2)
        }
        Spacer(Modifier.height(Tokens.x4))
        Row(horizontalArrangement = Arrangement.spacedBy(Tokens.x2)) {
            Box(Modifier.weight(1f)) {
                BotaoGrande(Icones.download, tr("Pedir"), true) {
                    if (termo.isBlank()) return@BotaoGrande
                    foco.clearFocus()
                    pc.pedir(termo.trim(), tipo, perdas, noCelular) { termo = "" }
                }
            }
            // um link já diz qual é a música: não há o que escolher antes
            if (!link) Box(Modifier.weight(1f)) {
                BotaoGrande(Icones.list, if (buscando) tr("Procurando…") else tr("Escolher fonte"), false) {
                    if (termo.isBlank() || buscando) return@BotaoGrande
                    foco.clearFocus()
                    buscando = true
                    escopo.launch {
                        val id = runCatching { pc.buscar(termo.trim(), tipo, perdas) }
                        buscando = false
                        id.onSuccess { if (it.isNotBlank()) nav.abrir(Tela.Pedido(it)) }
                        id.onFailure { Ui.avisarErro(mensagemRemota(it) ?: tr("O PC não respondeu")) }
                    }
                }
            }
        }
        Spacer(Modifier.height(Tokens.x2))
        Texto(if (link) tr("O PC vê que música é e traz do próprio site, se ele oferecer o arquivo, ou de outra fonte.") else tr("“Pedir” deixa o PC escolher a melhor fonte; “Escolher fonte” mostra as opções com a nota de cada uma."), Tokens.tipoCaption, cores.textFaint, linhas = 3)
    }
}

@Composable
private fun TocandoNoPc() {
    val pc = estado.pc
    LaunchedEffect(Unit) {
        while (true) {
            pc.lerTocando()
            delay(2500)
        }
    }
    val t = pc.tocandoNoPc ?: return
    val titulo = t.optString("title")
    Cartao {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icones.speaker, null, Modifier.size(20.dp), tint = acento)
            Spacer(Modifier.width(Tokens.x2))
            Texto(tr("Tocando no PC"), Tokens.tipoCaption, acentoTexto, peso = 600)
        }
        Spacer(Modifier.height(Tokens.x2))
        if (titulo.isBlank()) {
            Texto(tr("Nada tocando no PC agora"), Tokens.tipoCallout, cores.textMuted)
        } else {
            Texto(titulo, Tokens.tipoHeadline)
            Texto(t.optString("artist"), Tokens.tipoCaption, cores.textMuted)
        }
        Spacer(Modifier.height(Tokens.x3))
        val tocando = t.optBoolean("playing")
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
            BotaoIcone(Icones.skipBack, tr("Anterior no PC"), cores.text, 26.dp) { pc.controlar("anterior") }
            BotaoTocar(tocando, 52.dp) { pc.controlar(if (tocando) "pausar" else "tocar") }
            BotaoIcone(Icones.skipForward, tr("Próxima no PC"), cores.text, 26.dp) { pc.controlar("proxima") }
        }
        val vol = t.optDouble("volume", -1.0)
        if (vol >= 0) {
            Spacer(Modifier.height(Tokens.x2))
            Row(verticalAlignment = Alignment.CenterVertically) {
                BotaoIcone(Icones.volumeX, tr("Baixar o volume do PC"), cores.textMuted, 18.dp) { pc.controlar("volume") { put("volume", (vol - 0.1).coerceAtLeast(0.0)) } }
                Box(Modifier.weight(1f).height(4.dp).clip(CircleShape).background(cores.peca)) {
                    Box(Modifier.fillMaxWidth(vol.toFloat().coerceIn(0f, 1f)).fillMaxHeight().background(cores.text))
                }
                BotaoIcone(Icones.volume2, tr("Subir o volume do PC"), cores.textMuted, 18.dp) { pc.controlar("volume") { put("volume", (vol + 0.1).coerceAtMost(1.0)) } }
            }
        }
    }
}

@Composable
private fun Sincronia(nav: Navegacao) {
    val pc = estado.pc
    val p = estado.prefs
    val ctx = LocalContext.current
    val ligarSync = { v: Boolean ->
        p.sincronizar = v
        Sincronizacao.agendar(ctx, p, agora = v)
    }
    Cartao {
        Row(Modifier.toque(0.99f, tr("Receber a música do PC")) { ligarSync(!p.sincronizar) }, verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Texto(tr("Receber a música do PC"), Tokens.tipoHeadline)
                Texto(tr("O que você escolher chega sozinho"), Tokens.tipoCaption, cores.textMuted, linhas = 2)
            }
            Chave(p.sincronizar, ligarSync)
        }
        Spacer(Modifier.height(Tokens.x3))
        LinhaDaEscolha { nav.abrir(Tela.Escolha) }
        AnimatedVisibility(p.sincronizar) {
            Column(Modifier.padding(top = Tokens.x3)) {
                LinhaChave(tr("Só no Wi-Fi"), p.sincronizarSoWifi) { p.sincronizarSoWifi = it; Sincronizacao.agendar(ctx, p, false) }
                LinhaChave(tr("Só carregando"), p.sincronizarCarregando) { p.sincronizarCarregando = it; Sincronizacao.agendar(ctx, p, false) }
                // o Android não avisa quando a economia de bateria liga ou o app é isento: olha de novo a cada 3 s
                var segurando by remember { mutableStateOf(false) }
                LaunchedEffect(Unit) {
                    while (true) {
                        segurando = Sincronizacao.bateriaSegurando(ctx, p, pc)
                        delay(3000)
                    }
                }
                AnimatedVisibility(segurando) {
                    Column(Modifier.padding(top = Tokens.x2)) {
                        Texto(
                            if (Sincronizacao.economiaLigada(ctx)) tr("A economia de bateria está segurando a sincronia: o Android não deixa o app receber música em segundo plano.")
                            else tr("O Android está segurando a sincronia para poupar bateria: faz tempo que nada chega em segundo plano."),
                            Tokens.tipoCaption,
                            Tokens.tomWarn,
                            linhas = 3,
                        )
                        Texto(
                            tr("Deixar o app sincronizar"),
                            Tokens.tipoCallout,
                            acento,
                            peso = 600,
                            modifier = Modifier.toque(0.96f, tr("Deixar o app sincronizar")) { Sincronizacao.isentarDaBateria(ctx) }.padding(vertical = Tokens.x2),
                        )
                    }
                }
                val s = pc.sync
                if (pc.sincronizando || s != null) {
                    Spacer(Modifier.height(Tokens.x2))
                    if (s == null || s.arquivos == 0uL) {
                        // antes do primeiro andamento: o PC lendo a coleção e montando a lista
                        Texto(tr("O PC está montando a lista…"), Tokens.tipoCallout, numeros = true)
                        LinearProgressIndicator(Modifier.padding(top = Tokens.x2).fillMaxWidth().height(4.dp).clip(CircleShape), color = acento, trackColor = cores.peca)
                    } else {
                        Texto(tr("Recebendo") + " · " + Sincronizacao.linhaArquivos(s), Tokens.tipoCallout, numeros = true)
                        Texto(Sincronizacao.linhaBytes(ctx, s, pc.velocidadeSync), Tokens.tipoCaption, cores.textMuted, numeros = true, modifier = Modifier.padding(top = Tokens.x1))
                        val alvo = if (s.bytes > 0u) (s.bytesFeitos.toDouble() / s.bytes.toDouble()).toFloat().coerceIn(0f, 1f) else 0f
                        val f by animateFloatAsState(alvo, tween(600), label = "sync")
                        Box(Modifier.padding(top = Tokens.x2).fillMaxWidth().height(4.dp).clip(CircleShape).background(cores.peca)) {
                            Box(Modifier.fillMaxWidth(f).fillMaxHeight().background(acento))
                        }
                        if (s.atual.isNotBlank()) Texto(s.atual.substringAfterLast('/'), Tokens.tipoCaption, cores.textFaint, modifier = Modifier.padding(top = Tokens.x1))
                    }
                } else {
                    if (pc.adiadaPeloRelay) {
                        // não é erro: espera o caminho direto (Pc.adiadaPeloRelay)
                        Texto(if (p.pcOuve) tr("Longe do PC agora: dá para ouvir a coleção, e o que falta baixar espera o caminho direto.") else tr("Só pelo relay agora (lento, perto de 0,1 MB/s): a sincronia espera o caminho direto. \"Sincronizar agora\" vai assim mesmo."), Tokens.tipoCaption, cores.textMuted, linhas = 3, modifier = Modifier.padding(top = Tokens.x2))
                    } else pc.erroSync?.let {
                        // a rodada parou no meio: dizer por quê (antes ficava calado e parecia que nada acontecia)
                        Texto(trf("Não deu para receber: {motivo}", "motivo" to it), Tokens.tipoCaption, Tokens.tomError, linhas = 3, modifier = Modifier.padding(top = Tokens.x2))
                        Texto(tr("Tenta de novo sozinho daqui a pouco."), Tokens.tipoCaption, cores.textFaint)
                    }
                    pc.ultimoSync?.let { u ->
                        Texto(
                            resumoSync(u.baixados.toInt(), u.albunsNovos.toInt(), u.erros.size) + (if (u.bytes > 0uL) " · " + Formatter.formatShortFileSize(ctx, u.bytes.toLong()) else "") + quando(pc.quandoSync),
                            Tokens.tipoCaption,
                            cores.textMuted,
                            modifier = Modifier.padding(top = Tokens.x2),
                        )
                        // o que não veio, com o motivo (fica para a próxima rodada)
                        u.erros.take(3).forEach { Texto(it, Tokens.tipoCaption, cores.textFaint, linhas = 2, modifier = Modifier.padding(top = Tokens.x1)) }
                        if (u.erros.size > 3) Texto(trf("e mais {n}", "n" to u.erros.size - 3), Tokens.tipoCaption, cores.textFaint)
                    }
                    // saiu da escolha mas o PC não confirmou que tem: fica aqui, e a pessoa decide
                    pc.ultimoSync?.mantidos?.toInt()?.takeIf { it > 0 }?.let { n ->
                        Texto(
                            trf("{n} ficaram no celular porque o PC não tem mais o mesmo arquivo.", "n" to plural(n, tr("arquivo"), tr("arquivos"))),
                            Tokens.tipoCaption,
                            cores.textMuted,
                            linhas = 3,
                            modifier = Modifier.padding(top = Tokens.x2),
                        )
                        Texto(
                            tr("Tirar mesmo assim"),
                            Tokens.tipoCallout,
                            Tokens.tomError,
                            peso = 600,
                            modifier =
                                Modifier.toque(0.96f, tr("Tirar mesmo assim")) {
                                    Ui.confirmar =
                                        Triple(
                                            trf("Tirar {n} do celular?", "n" to plural(n, tr("arquivo"), tr("arquivos"))),
                                            tr("O PC não tem estes arquivos. Eles vão para uma pasta de versões no celular e são apagados de vez depois de 30 dias."),
                                        ) { pc.tirarMantidos() }
                                }.padding(vertical = Tokens.x2),
                        )
                    }
                    // passou da trava de remoção grande: nada sai sem a pessoa mandar
                    pc.ultimoSync?.retidos?.toInt()?.takeIf { it > 0 }?.let { n ->
                        Texto(
                            trf("{n} não fazem mais parte da escolha e continuam no celular.", "n" to plural(n, tr("arquivo"), tr("arquivos"))),
                            Tokens.tipoCaption,
                            Tokens.tomWarn,
                            linhas = 3,
                            modifier = Modifier.padding(top = Tokens.x2),
                        )
                        Texto(
                            tr("Tirar do celular"),
                            Tokens.tipoCallout,
                            Tokens.tomError,
                            peso = 600,
                            modifier =
                                Modifier.toque(0.96f, tr("Tirar do celular")) {
                                    Ui.confirmar =
                                        Triple(
                                            trf("Tirar {n} do celular?", "n" to plural(n, tr("arquivo"), tr("arquivos"))),
                                            tr("Só sai o que veio do PC e não está mais na escolha. No PC, nada muda. O que já era do celular fica."),
                                        ) { pc.tirarRetidos() }
                                }.padding(vertical = Tokens.x2),
                        )
                    }
                    Spacer(Modifier.height(Tokens.x3))
                    BotaoGrande(Icones.refreshCw, tr("Sincronizar agora"), false) { Sincronizacao.agoraPeloUsuario(ctx) }
                }
            }
        }
    }
}

@Composable
fun LinhaChave(rotulo: String, valor: Boolean, mudar: (Boolean) -> Unit) {
    // a linha toda liga e desliga, como nas Configurações
    Row(Modifier.fillMaxWidth().height(comLetra(44.dp)).toque(0.99f, rotulo) { mudar(!valor) }, verticalAlignment = Alignment.CenterVertically) {
        Texto(rotulo, Tokens.tipoCallout, modifier = Modifier.weight(1f))
        Chave(valor, mudar)
    }
}

/** Um interruptor no visual do app (trilho e bolinha com mola). */
@Composable
fun Chave(valor: Boolean, mudar: (Boolean) -> Unit) {
    val view = LocalView.current
    val x by androidx.compose.animation.core.animateDpAsState(if (valor) 20.dp else 0.dp, Tokens.snappy(), label = "chave")
    Box(
        Modifier.size(48.dp, 28.dp).clip(RoundedCornerShape(Tokens.raioPill)).background(if (valor) acento else cores.peca)
            .toque(0.94f, if (valor) tr("Desligar") else tr("Ligar")) {
                view.tato(Tato.Tique)
                mudar(!valor)
            }
            .padding(4.dp)
    ) {
        // offset, não padding: a mola passa um pouco de 0 e padding negativo derruba o app (achado no monkey, R7.15)
        Box(Modifier.offset(x = x).size(20.dp).clip(CircleShape).background(if (valor) LocalPaleta.current.sobreAcento else cores.textMuted))
    }
}

/** Já está na coleção do PC: dá para ouvir daqui. */
internal val PRONTOS_NO_PC = setOf("pronto", "concluido", "sincronizando")

/** Uma linha de pedido: título, estado (na cor do tom) e o andamento quando baixa. */
@Composable
fun LinhaPedido(p: JSONObject, abrir: () -> Unit) {
    val estadoP = p.optString("state")
    val cor = if (estado.prefs.pcOuve && estadoP in PRONTOS_NO_PC) Tokens.tomOk else corDoTom(tons[estadoP])
    Row(Modifier.fillMaxWidth().toque(0.98f, p.optString("title"), acao = abrir).padding(horizontal = Tokens.x4, vertical = Tokens.x3), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.width(Tokens.tracoStateBand).height(40.dp).clip(RoundedCornerShape(2.dp)).background(cor))
        Spacer(Modifier.width(Tokens.x3))
        Column(Modifier.weight(1f)) {
            Texto(p.optString("title").ifBlank { p.optString("query") }, Tokens.tipoBody)
            // a sincronia automática espera o caminho direto: diz por que ainda não chegou
            val rotulo =
                when {
                    estado.prefs.pcOuve && estadoP in PRONTOS_NO_PC -> if (p.optBoolean("no_celular")) tr("Pronto para ouvir · baixando no celular") else tr("Pronto para ouvir")
                    estadoP == "sincronizando" && estado.pc.adiadaPeloRelay -> tr("Esperando a rede do PC (Sincronizar agora manda pelo relay)")
                    else -> app.audiophile.traduzirMensagem(p.optString("label"))
                }
            Texto(rotulo, Tokens.tipoCaption, cor)
            p.optJSONObject("progress")?.let { g ->
                val total = g.optLong("total")
                if (total > 0) {
                    Box(Modifier.padding(top = 4.dp).fillMaxWidth().height(3.dp).clip(CircleShape).background(cores.peca)) {
                        Box(Modifier.fillMaxWidth((g.optLong("bytes").toFloat() / total).coerceIn(0f, 1f)).fillMaxHeight().background(cor))
                    }
                }
            }
        }
        Icon(Icones.chevronRight, null, Modifier.size(18.dp), tint = cores.textFaint)
    }
}

/** " · há 5 min" (vazio se não houve rodada nesta abertura). */
private fun quando(ms: Long): String {
    if (ms <= 0L) return ""
    val min = (System.currentTimeMillis() - ms) / 60_000
    return " · " + when {
        min < 1 -> tr("agora há pouco")
        min < 60 -> trf("há {n} min", "n" to min)
        min < 48 * 60 -> trf("há {n} h", "n" to min / 60)
        else -> trf("há {n} dias", "n" to min / (24 * 60))
    }
}

/** "Última sincronização: 2 álbuns novos (14 arquivos)" / "tudo em dia", no singular quando é um. */
private fun resumoSync(arquivos: Int, albuns: Int, erros: Int): String {
    fun n(q: Int, um: String, varios: String) = if (q == 1) "1 $um" else "$q $varios"
    val novo =
        when {
            albuns > 0 -> "${n(albuns, tr("álbum novo"), tr("álbuns novos"))} (${n(arquivos, tr("arquivo"), tr("arquivos"))})"
            arquivos > 0 -> n(arquivos, tr("arquivo novo"), tr("arquivos novos"))
            else -> tr("tudo em dia")
        }
    return trf("Última sincronização: {novo}", "novo" to novo) + (if (erros > 0) " · ${n(erros, tr("erro"), tr("erros"))}" else "")
}
