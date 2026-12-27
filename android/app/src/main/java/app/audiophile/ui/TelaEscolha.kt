package app.audiophile.ui

import app.audiophile.Registro
import app.audiophile.runCatching
import app.audiophile.vale
import android.os.StatFs
import android.text.format.Formatter
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import app.audiophile.AlbumPc
import app.audiophile.CatalogoPc
import app.audiophile.EstadoPrevia
import app.audiophile.Ligacao
import app.audiophile.Selecao
import app.audiophile.Sincronizacao
import app.audiophile.chaveMusica
import app.audiophile.estado
import app.audiophile.semAcento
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
import app.audiophile.tr
import app.audiophile.trf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

private val MAIS_MUSICAS = listOf(0, 50, 100, 200, 500, 1000)
private val MAIS_ALBUNS = listOf(0, 25, 50, 100)
private val LIMITES_GB = listOf(0L, 4L, 8L, 16L, 32L, 64L)

/** "1.234": as contagens daqui passam de mil. */
private fun milhar(n: Int): String = java.text.NumberFormat.getIntegerInstance().format(n)

private fun qtd(n: Int, um: String, varios: String) = if (n == 1) "1 $um" else "${milhar(n)} $varios"

private fun musicas(n: Int) = qtd(n, tr("música"), tr("músicas"))

private fun gb(mb: Long): String = if (mb % 1024 == 0L) "${mb / 1024} GB" else "$mb MB"

/** A escolha em uma linha: "2 artistas, as curtidas e as 200 músicas mais tocadas · até 32 GB". */
fun resumoDaEscolha(s: Selecao): String {
    val partes = buildList {
        if (s.tudo) add(tr("Tudo o que está pronto no PC"))
        else {
            if (s.artistas.isNotEmpty()) add(qtd(s.artistas.size, tr("artista"), tr("artistas")))
            if (s.albuns.isNotEmpty()) add(qtd(s.albuns.size, tr("álbum"), tr("álbuns")))
            if (s.musicas.isNotEmpty()) add(musicas(s.musicas.size))
            val pls = (s.playlists + s.playlistsMusicas).distinctBy { it.lowercase() }.size
            if (pls > 0) add(qtd(pls, tr("playlist"), tr("playlists")))
            if (s.curtidas) add(tr("as “Amei”"))
            if (s.pedidos) add(tr("os pedidos do celular"))
            if (s.maisMusicas > 0) add(trf("as {a0} músicas mais ouvidas", "a0" to s.maisMusicas))
            if (s.maisTocadas > 0) add(trf("os {a0} álbuns mais tocados", "a0" to s.maisTocadas))
        }
    }
    val t =
        when (partes.size) {
            0 -> tr("Nada escolhido")
            1 -> partes[0].replaceFirstChar { it.uppercase() }
            else -> trf("{a0} e {ultimo}", "a0" to partes.dropLast(1).joinToString(", "), "ultimo" to partes.last())
        }
    return if (s.limiteMb > 0) t + trf(" · até {a0}", "a0" to gb(s.limiteMb)) else t
}

/** Com um PC 2.0 toda a coleção se ouve; isto é só o que fica guardado aqui. */
@Composable
internal fun tituloDaEscolha(): String = if (estado.prefs.pcOuve) tr("Baixado no celular") else tr("O que recebo do PC")

/** Quanto o que veio do PC ocupa, do limite escolhido ou do espaço livre. */
@Composable
private fun Medidor(limiteMb: Long) {
    val pc = estado.pc
    val ctx = LocalContext.current
    val tem by produceState<Pair<Int, Long>?>(null, pc.quandoSync, pc.sincronizando) { value = pc.baixado() }
    val (n, bytes) = tem ?: return
    val livre = pc.espacoLivre()?.toLong() ?: 0L
    val teto = if (limiteMb > 0) limiteMb shl 20 else bytes + livre
    val f by animateFloatAsState(if (teto > 0) (bytes.toDouble() / teto).toFloat().coerceIn(0f, 1f) else 0f, tween(600), label = "espaço")
    val tam = { b: Long -> Formatter.formatShortFileSize(ctx, b) }
    Bloco {
        Row(verticalAlignment = Alignment.Bottom) {
            Texto(tam(bytes), Tokens.tipoTitle1, numeros = true)
            Spacer(Modifier.width(Tokens.x2))
            Texto(musicas(n), Tokens.tipoCallout, cores.textMuted, numeros = true, modifier = Modifier.padding(bottom = 3.dp))
        }
        Box(Modifier.padding(vertical = Tokens.x3).fillMaxWidth().height(6.dp).clip(CircleShape).background(cores.peca)) {
            Box(Modifier.fillMaxWidth(f).height(6.dp).clip(CircleShape).background(if (limiteMb > 0 && bytes > teto) Tokens.tomWarn else acento))
        }
        Texto(
            if (limiteMb > 0) trf("Limite de {a} · {b} livres no celular", "a" to gb(limiteMb), "b" to tam(livre)) else trf("{b} livres no celular", "b" to tam(livre)),
            Tokens.tipoCaption,
            cores.textMuted,
            numeros = true,
            linhas = 2,
        )
        if (estado.prefs.pcOuve) Texto(tr("O resto da coleção você ouve pelo PC, sem ocupar espaço."), Tokens.tipoCaption, cores.textMuted, linhas = 2)
    }
}

/** A linha do cartão "Receber a música do PC" que abre a escolha. */
@Composable
fun LinhaDaEscolha(abrir: () -> Unit) {
    val esc = estado.pc.escolha
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(RoundedCornerShape(Tokens.raioMedium)).background(cores.peca)
            .toque(0.98f, tituloDaEscolha(), acao = abrir).padding(horizontal = Tokens.x3, vertical = Tokens.x2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icones.slidersHorizontal, null, Modifier.size(20.dp), tint = acento)
        Spacer(Modifier.width(Tokens.x3))
        Column(Modifier.weight(1f)) {
            Texto(tituloDaEscolha(), Tokens.tipoCallout, peso = 600)
            Texto(esc.atual?.let { resumoDaEscolha(it) } ?: tr("Escolher as músicas"), Tokens.tipoCaption, cores.textMuted, linhas = 2)
            if (esc.mudou) Texto(tr("Há mudanças que ainda não foram aplicadas"), Tokens.tipoCaption, Tokens.tomWarn, linhas = 2)
        }
        Icon(Icones.chevronRight, null, Modifier.size(18.dp), tint = cores.textFaint)
    }
}

@Composable
internal fun Topo(titulo: String, nav: Navegacao, acao: (@Composable () -> Unit)? = null) {
    Row(
        Modifier.windowInsetsPadding(WindowInsets.statusBars).fillMaxWidth().padding(start = Tokens.x2, end = Tokens.x2, top = Tokens.x3, bottom = Tokens.x2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        BotaoIcone(Icones.arrowLeft, tr("Voltar")) { nav.voltar() }
        Spacer(Modifier.width(Tokens.x1))
        Texto(titulo, Tokens.tipoTitle2, linhas = 2, modifier = Modifier.weight(1f))
        acao?.invoke()
    }
}

/** Um recado no topo: sem o PC, PC antigo, receber desligado. */
@Composable
private fun Recado(icone: ImageVector, texto: String, cor: Color = Tokens.tomWarn, rotulo: String? = null, acao: () -> Unit = {}) {
    Row(
        Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2).fillMaxWidth().clip(RoundedCornerShape(Tokens.raioCard)).background(cor.copy(alpha = 0.14f)).padding(Tokens.x3),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icone, null, Modifier.size(20.dp), tint = cor)
        Spacer(Modifier.width(Tokens.x3))
        Column(Modifier.weight(1f)) {
            Texto(texto, Tokens.tipoCallout, linhas = 6)
            if (rotulo != null) Texto(rotulo, Tokens.tipoCallout, acentoTexto, peso = 600, modifier = Modifier.toque(0.96f, rotulo, acao = acao).padding(vertical = Tokens.x2))
        }
    }
}

@Composable
private fun Bloco(conteudo: @Composable () -> Unit) {
    Column(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2).fillMaxWidth().clip(RoundedCornerShape(Tokens.raioCard)).background(cores.surfaceRaised).padding(Tokens.x4)) { conteudo() }
}

/** Título, apoio e o interruptor, com a linha toda tocável. */
@Composable
private fun Interruptor(icone: ImageVector, titulo: String, apoio: String, valor: Boolean, mudar: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).toque(0.99f, titulo) { mudar(!valor) }, verticalAlignment = Alignment.CenterVertically) {
        Icon(icone, null, Modifier.size(22.dp), tint = if (valor) acento else cores.textMuted)
        Spacer(Modifier.width(Tokens.x3))
        Column(Modifier.weight(1f).padding(vertical = Tokens.x2)) {
            Texto(titulo, Tokens.tipoBody, linhas = 2)
            Texto(apoio, Tokens.tipoCaption, cores.textMuted, linhas = 4)
        }
        Spacer(Modifier.width(Tokens.x3))
        Chave(valor, mudar)
    }
}

/** Uma opção que abre uma lista para marcar. */
@Composable
private fun Porta(icone: ImageVector, titulo: String, marcados: Int, apoio: String, abrir: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).toque(0.98f, titulo, acao = abrir), verticalAlignment = Alignment.CenterVertically) {
        Icon(icone, null, Modifier.size(22.dp), tint = if (marcados > 0) acento else cores.textMuted)
        Spacer(Modifier.width(Tokens.x3))
        Column(Modifier.weight(1f).padding(vertical = Tokens.x2)) {
            Texto(titulo, Tokens.tipoBody, linhas = 2)
            Texto(apoio, Tokens.tipoCaption, cores.textMuted, linhas = 2)
        }
        AnimatedContent(marcados, transitionSpec = { fadeIn(tween(Tokens.msFade)) togetherWith fadeOut(tween(Tokens.msFadeShort)) }, label = "marcados") { n ->
            if (n > 0) {
                Box(Modifier.clip(RoundedCornerShape(Tokens.raioPill)).background(acento).padding(horizontal = Tokens.x2, vertical = 2.dp)) {
                    Texto(milhar(n), Tokens.tipoCaption, LocalPaleta.current.sobreAcento, peso = 600, numeros = true)
                }
            }
        }
        Spacer(Modifier.width(Tokens.x2))
        Icon(Icones.chevronRight, null, Modifier.size(18.dp), tint = cores.textFaint)
    }
}

/** Uma fila de quantidades; a que veio do PC e não é das daqui entra na fila, e "Outro" aceita qualquer uma. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Quantidades(opcoes: List<Int>, valor: Int, titulo: String, mudar: (Int) -> Unit) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(Tokens.x2), verticalArrangement = Arrangement.spacedBy(Tokens.x2)) {
        for (n in (opcoes + valor).distinct().sorted()) Chip(if (n == 0) tr("Não") else milhar(n), n == valor) { mudar(n) }
        Chip(tr("Outro número"), false) {
            Ui.texto = PedidoTexto(titulo, if (valor > 0) "$valor" else "", tr("Usar")) { t -> t.filter { it.isDigit() }.take(5).toIntOrNull()?.let(mudar) }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun TelaEscolha(nav: Navegacao, pad: PaddingValues, conferirJa: Boolean = false) {
    val pc = estado.pc
    val esc = pc.escolha
    val s = esc.rascunho
    val c = esc.catalogo
    val ctx = LocalContext.current
    val p = estado.prefs
    var conferindo by rememberSaveable { mutableStateOf(conferirJa) }
    LaunchedEffect(Unit) { pc.conectar() }
    LaunchedEffect(pc.ligacao, esc.suportada) { esc.carregarCatalogo() }
    // a conta do rodapé vem do PC, um instante depois do último toque
    LaunchedEffect(s, pc.ligacao, esc.suportada) {
        if (!esc.suportada || pc.ligacao != Ligacao.Ok || (esc.estadoPrevia == EstadoPrevia.Pronta && !esc.mudou)) return@LaunchedEffect
        delay(600)
        esc.conferir()
    }
    Box(Modifier.fillMaxSize().background(cores.bg)) {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = pad.calculateBottomPadding() + 120.dp)) {
            item(key = "topo") { Topo(tituloDaEscolha(), nav) }
            when {
                pc.ligacao == Ligacao.Ok && !esc.suportada ->
                    item(key = "antigo") {
                        Recado(Icones.info, tr("O Audiophile do PC ainda não sabe receber a escolha daqui. Atualize o programa no PC. Enquanto isso, continua chegando o que está escolhido lá, em Aparelhos."))
                    }
                pc.ligacao != Ligacao.Ok ->
                    item(key = "fora") { Recado(Icones.wifiOff, tr("Sem o PC agora. O que você mudar fica guardado aqui, e você confere e aplica quando ele voltar.")) }
            }
            if (!p.sincronizar) {
                item(key = "desligado") {
                    Recado(Icones.circleAlert, tr("Receber a música do PC está desligado neste celular."), acento, tr("Ligar agora")) {
                        p.sincronizar = true
                        Sincronizacao.agendar(ctx, p, agora = true)
                    }
                }
            }
            item(key = "juntou") {
                AnimatedVisibility(esc.juntou) { Recado(Icones.refreshCw, tr("A escolha também mudou no PC. Juntei as duas: confira antes de aplicar."), acento) }
            }
            if (pc.ligacao == Ligacao.Ok && !esc.suportada) {
                item(key = "resumo") { Bloco { Texto(resumoDaEscolha(s), Tokens.tipoBody, linhas = 4) } }
                return@LazyColumn
            }
            item(key = "medidor") { Medidor(esc.atual?.limiteMb ?: 0) }
            item(key = "tudo") {
                Bloco {
                    Interruptor(
                        Icones.library,
                        tr("Tudo"),
                        c?.let { trf("As {n} músicas prontas no PC, e as próximas que chegarem", "n" to milhar(it.musicas.size)) } ?: tr("Todas as músicas prontas no PC, e as próximas que chegarem"),
                        s.tudo,
                    ) { v -> esc.editar { it.copy(tudo = v) } }
                }
            }
            item(key = "explica") {
                Texto(
                    when {
                        !s.tudo -> tr("As opções se somam: chega o que estiver em qualquer uma delas.")
                        s.limiteMb > 0 -> tr("Com Tudo ligado, as opções abaixo dizem o que entra primeiro no espaço que você deu.")
                        else -> tr("Com Tudo ligado e sem limite de espaço, vem tudo. As opções abaixo só contam se você puser um limite.")
                    },
                    Tokens.tipoCaption,
                    cores.textMuted,
                    linhas = 4,
                    modifier = Modifier.padding(horizontal = Tokens.x5, vertical = Tokens.x2),
                )
            }
            item(key = "automaticas") {
                Bloco {
                    Texto(tr("Músicas mais ouvidas"), Tokens.tipoBody, linhas = 2)
                    Texto(tr("No PC e nos seus aparelhos, com mais peso para o que você ouviu há pouco. A lista muda sozinha."), Tokens.tipoCaption, cores.textMuted, linhas = 3, modifier = Modifier.padding(top = 2.dp, bottom = Tokens.x3))
                    Quantidades(MAIS_MUSICAS, s.maisMusicas, tr("Quantas músicas mais ouvidas?")) { n -> esc.editar { it.copy(maisMusicas = n) } }
                    Spacer(Modifier.height(Tokens.x5))
                    Texto(tr("Álbuns mais tocados"), Tokens.tipoBody, linhas = 2)
                    Texto(tr("O álbum vem inteiro."), Tokens.tipoCaption, cores.textMuted, linhas = 2, modifier = Modifier.padding(top = 2.dp, bottom = Tokens.x3))
                    Quantidades(MAIS_ALBUNS, s.maisTocadas, tr("Quantos álbuns mais tocados?")) { n -> esc.editar { it.copy(maisTocadas = n) } }
                    Spacer(Modifier.height(Tokens.x3))
                    Interruptor(Icones.heart, tr("Todas as “Amei”"), c?.let { musicas(it.curtidas.size) } ?: tr("As que você curtiu, no PC ou aqui"), s.curtidas) { v -> esc.editar { it.copy(curtidas = v) } }
                    Interruptor(Icones.download, tr("O que eu pedi daqui"), tr("Os pedidos feitos neste celular chegam assim que ficam prontos"), s.pedidos) { v -> esc.editar { it.copy(pedidos = v) } }
                }
            }
            item(key = "adedo") {
                Bloco {
                    Porta(Icones.music, tr("Músicas uma a uma"), s.musicas.size, c?.let { trf("{n} para escolher", "n" to musicas(it.musicas.size)) } ?: tr("Busque e marque as que quiser")) { nav.abrir(Tela.EscolhaLista("musicas")) }
                    Porta(Icones.disc3, tr("Álbuns"), s.albuns.size, c?.let { trf("{n} para escolher", "n" to qtd(it.albuns.size, tr("álbum"), tr("álbuns"))) } ?: tr("Inteiros")) { nav.abrir(Tela.EscolhaLista("albuns")) }
                    Porta(Icones.userRound, tr("Artistas"), s.artistas.size, tr("Todos os álbuns, e os próximos que chegarem")) { nav.abrir(Tela.EscolhaLista("artistas")) }
                    Porta(Icones.listMusic, tr("Playlists"), (s.playlists + s.playlistsMusicas).distinctBy { it.lowercase() }.size, tr("As músicas delas, e as que entrarem depois")) { nav.abrir(Tela.EscolhaLista("playlists")) }
                }
            }
            item(key = "limite") {
                Bloco {
                    Texto(tr("Limite de espaço no celular"), Tokens.tipoBody, linhas = 2)
                    Texto(
                        tr("Entram primeiro as músicas uma a uma, depois o resto escolhido à mão, as mais ouvidas, as “Amei” e, por fim, o que sobrar. Sempre fica 1 GB livre no celular."),
                        Tokens.tipoCaption,
                        cores.textMuted,
                        linhas = 4,
                        modifier = Modifier.padding(top = 2.dp, bottom = Tokens.x3),
                    )
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(Tokens.x2), verticalArrangement = Arrangement.spacedBy(Tokens.x2)) {
                        for (mb in (LIMITES_GB.map { it * 1024 } + s.limiteMb).distinct().sorted()) Chip(if (mb == 0L) tr("Sem limite") else gb(mb), mb == s.limiteMb) { esc.editar { it.copy(limiteMb = mb) } }
                    }
                    if (s.limpezaMeses > 0) {
                        Texto(
                            trf("Limpeza ligada no PC: sai daqui o que veio por Tudo e não toca há {n} meses.", "n" to s.limpezaMeses),
                            Tokens.tipoCaption,
                            cores.textMuted,
                            linhas = 3,
                            modifier = Modifier.padding(top = Tokens.x3),
                        )
                    }
                }
            }
            item(key = "catalogo") { EstadoDoCatalogo(c) }
        }
        if (esc.suportada) BarraDaEscolha(Modifier.align(Alignment.BottomCenter).padding(bottom = pad.calculateBottomPadding() - Tokens.x3)) { conferindo = true }
    }
    if (conferindo) FolhaConferir { conferindo = false }
}

/** A lista chegando, o erro, ou o que fica de fora da escolha (as músicas que não estão nos prontos). */
@Composable
private fun EstadoDoCatalogo(c: CatalogoPc?) {
    val esc = estado.pc.escolha
    Column(Modifier.padding(horizontal = Tokens.x5, vertical = Tokens.x2)) {
        when {
            esc.carregando && c == null -> {
                Texto(if (esc.recebidas > 0) trf("Lendo a lista do PC… {n}", "n" to musicas(esc.recebidas)) else tr("Lendo a lista do PC…"), Tokens.tipoCaption, cores.textMuted, numeros = true)
                LinearProgressIndicator(Modifier.padding(top = Tokens.x2).fillMaxWidth().height(4.dp).clip(CircleShape), color = acento, trackColor = cores.peca)
            }
            esc.erroCatalogo != null -> {
                val escopo = app.audiophile.ui.escopoDaTela()
                Texto(trf("A lista do PC não veio: {motivo}", "motivo" to esc.erroCatalogo), Tokens.tipoCaption, Tokens.tomError, linhas = 3)
                Texto(tr("Tentar de novo"), Tokens.tipoCallout, acentoTexto, peso = 600, modifier = Modifier.toque(0.96f, tr("Tentar de novo")) { escopo.launch { esc.carregarCatalogo() } }.padding(vertical = Tokens.x2))
            }
        }
        if (c != null && c.fora > 0) {
            Texto(
                trf("Só dá para receber o que está na pasta de prontos do PC. {n} da biblioteca de lá ainda não estão nela e não aparecem aqui.", "n" to musicas(c.fora)),
                Tokens.tipoCaption,
                cores.textFaint,
                linhas = 5,
                modifier = Modifier.padding(top = Tokens.x2),
            )
        }
    }
}

/** O rodapé: quanto dá a escolha de agora e, se ela mudou, o botão de conferir. */
@Composable
private fun BarraDaEscolha(modifier: Modifier, conferir: () -> Unit) {
    val pc = estado.pc
    val esc = pc.escolha
    val ctx = LocalContext.current
    AnimatedVisibility(
        esc.mudou || esc.previa != null,
        modifier,
        enter = slideInVertically(Tokens.smooth()) { it } + fadeIn(tween(Tokens.msFade)),
        exit = slideOutVertically(Tokens.smooth()) { it } + fadeOut(tween(Tokens.msFade)),
    ) {
        Column(
            Modifier.padding(horizontal = Tokens.x3, vertical = Tokens.x2).fillMaxWidth().clip(RoundedCornerShape(Tokens.raioCard)).background(cores.surfaceOverlay)
                .border(Tokens.tracoHairline, cores.outline, RoundedCornerShape(Tokens.raioCard)).padding(Tokens.x3)
        ) {
            val p = esc.previa
            val linha =
                when {
                    pc.ligacao != Ligacao.Ok -> tr("Guardado aqui. Falta o PC para conferir e aplicar.")
                    esc.estadoPrevia == EstadoPrevia.Erro -> esc.erroPrevia ?: tr("O PC não respondeu")
                    p == null || esc.estadoPrevia != EstadoPrevia.Pronta -> tr("Fazendo a conta no PC…")
                    p.optBoolean("fica_como_esta") -> tr("Nada escolhido")
                    else -> musicas(p.optInt("musicas")) + " · " + Formatter.formatShortFileSize(ctx, p.optLong("bytes"))
                }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Texto(linha, Tokens.tipoCallout, if (esc.estadoPrevia == EstadoPrevia.Erro) Tokens.tomError else cores.text, peso = 600, linhas = 3, numeros = true)
                    val sai = p?.optInt("sair_musicas") ?: 0
                    if (esc.estadoPrevia == EstadoPrevia.Pronta && pc.ligacao == Ligacao.Ok && esc.mudou) {
                        val partes = listOfNotNull(
                            p?.optInt("baixar_musicas")?.takeIf { it > 0 }?.let { trf("{n} para baixar", "n" to milhar(it)) },
                            sai.takeIf { it > 0 }?.let { trf("{n} saem", "n" to milhar(it)) },
                        )
                        if (partes.isNotEmpty()) Texto(partes.joinToString(" · "), Tokens.tipoCaption, if (sai > 0) Tokens.tomWarn else cores.textMuted, linhas = 2, numeros = true)
                    }
                }
                if (esc.mudou) Texto(tr("Descartar"), Tokens.tipoCallout, cores.textMuted, peso = 600, modifier = Modifier.toque(0.95f, tr("Descartar")) { esc.descartar() }.padding(Tokens.x3))
            }
            AnimatedVisibility(esc.mudou && pc.ligacao == Ligacao.Ok) {
                Column {
                    Spacer(Modifier.height(Tokens.x2))
                    BotaoGrande(Icones.check, tr("Conferir e aplicar"), true, conferir)
                }
            }
        }
    }
}

@Composable
private fun LinhaPrevia(icone: ImageVector, titulo: String, valor: String, cor: Color = cores.text) {
    Row(Modifier.fillMaxWidth().padding(vertical = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
        Icon(icone, null, Modifier.size(20.dp), tint = cor)
        Spacer(Modifier.width(Tokens.x3))
        Column(Modifier.weight(1f)) {
            Texto(titulo, Tokens.tipoCaption, cores.textMuted, linhas = 2)
            Texto(valor, Tokens.tipoBody, cor, linhas = 2, numeros = true)
        }
    }
}

/**
 * A primeira abertura da 2.0 com música do PC já aqui: o que muda, e o convite para liberar o espaço. Nada sai sem a pessoa
 * ver a conta ([FolhaConferir]) e confirmar.
 */
@Composable
fun FolhaOferta20(nav: Navegacao, fechar: () -> Unit) {
    val esc = estado.pc.escolha
    val ctx = LocalContext.current
    val tudo = esc.atual?.tudo == true
    val tem by produceState<Pair<Int, Long>?>(null, estado.pc.quandoSync) { value = estado.pc.baixado() }
    Folha("Oferta20", fechar) {
        Column(Modifier.padding(horizontal = Tokens.x5).padding(bottom = Tokens.x5)) {
            Texto(tr("Ouça tudo sem baixar"), Tokens.tipoTitle1, linhas = 2)
            Texto(tr("A coleção inteira do PC agora toca aqui pela rede, em casa e fora."), Tokens.tipoBody, cores.textMuted, linhas = 4, modifier = Modifier.padding(top = Tokens.x2, bottom = Tokens.x3))
            LinhaPrevia(Icones.download, tr("Fica baixado, para ouvir sem o PC"), if (tudo) tr("As 200 mais ouvidas e todas as “Amei”") else tr("O que você já escolheu, as 200 mais ouvidas e todas as “Amei”"))
            tem?.takeIf { tudo && it.second > 0 }?.let { LinhaPrevia(Icones.smartphone, tr("Hoje, no celular"), musicas(it.first) + " · " + Formatter.formatShortFileSize(ctx, it.second)) }
            Texto(
                if (tudo) tr("O resto sai do celular e libera espaço, mas só depois de você ver a conta e confirmar, e só o que o PC confirma ter. Música que não veio do PC fica como está.") else tr("Você confere antes de aplicar."),
                Tokens.tipoCallout,
                linhas = 6,
                modifier = Modifier.padding(vertical = Tokens.x3),
            )
            BotaoGrande(Icones.check, if (tudo) tr("Ver quanto libera") else tr("Conferir"), true) {
                esc.proporDa20()
                fechar()
                nav.abrir(Tela.EscolhaConferir)
            }
            Spacer(Modifier.height(Tokens.x2))
            BotaoGrande(Icones.x, tr("Deixar como está"), false) {
                esc.respondeuOferta(false)
                fechar()
                Ui.avisar(tr("Dá para mudar depois em Baixado no celular"))
            }
        }
    }
}

/** A prévia: o que fica, o que baixa e o que sai do celular. Só daqui a escolha é gravada. */
@Composable
private fun FolhaConferir(fechar: () -> Unit) {
    val esc = estado.pc.escolha
    val ctx = LocalContext.current
    val view = LocalView.current
    val escopo = app.audiophile.ui.escopoDaTela()
    var aplicando by remember { mutableStateOf(false) }
    var erro by remember { mutableStateOf<String?>(null) }
    var verSaida by remember { mutableStateOf(false) }
    val tam = { b: Long -> Formatter.formatShortFileSize(ctx, b) }
    // com a música parada de chegar, a conta que a pessoa vê é a que vale ao confirmar
    var parado by remember { mutableStateOf(!estado.pc.sincronizando) }
    LaunchedEffect(Unit) {
        val andava = estado.pc.sincronizando
        estado.pc.segurarSync()
        if (andava || esc.estadoPrevia == EstadoPrevia.Nada) esc.conferir()
        parado = true
    }
    DisposableEffect(Unit) { onDispose { estado.pc.soltarSync() } }
    Folha("ConferirEscolha", fechar, cheia = true) {
        val p = esc.previa
        LazyColumn(Modifier.fillMaxWidth().weight(1f, fill = false).padding(horizontal = Tokens.x5)) {
            item {
                Texto(tr("Conferir a escolha"), Tokens.tipoTitle2, linhas = 2)
                Texto(resumoDaEscolha(esc.rascunho), Tokens.tipoCallout, cores.textMuted, linhas = 5, modifier = Modifier.padding(top = Tokens.x1, bottom = Tokens.x3))
            }
            if (esc.juntou) item { Texto(tr("A escolha também mudou no PC. Juntei as duas: confira antes de aplicar."), Tokens.tipoCallout, acentoTexto, linhas = 4, modifier = Modifier.padding(bottom = Tokens.x2)) }
            if (p == null || !parado || esc.estadoPrevia != EstadoPrevia.Pronta) {
                item {
                    Texto(esc.erroPrevia ?: tr("Fazendo a conta no PC…"), Tokens.tipoCallout, if (esc.erroPrevia != null) Tokens.tomError else cores.text, linhas = 4)
                    if (esc.erroPrevia == null) LinearProgressIndicator(Modifier.padding(vertical = Tokens.x3).fillMaxWidth().height(4.dp).clip(CircleShape), color = acento, trackColor = cores.peca)
                }
                return@LazyColumn
            }
            if (p.optBoolean("fica_como_esta")) {
                item { LinhaPrevia(Icones.circleAlert, tr("Nada escolhido"), tr("Nada novo chega, e o que já está no celular fica."), Tokens.tomWarn) }
                return@LazyColumn
            }
            item { LinhaPrevia(Icones.smartphone, tr("No celular, no fim"), musicas(p.optInt("musicas")) + " · " + tam(p.optLong("bytes"))) }
            val baixar = p.optLong("baixar_bytes")
            item { LinhaPrevia(Icones.download, tr("Para baixar"), if (p.optInt("baixar_musicas") > 0) musicas(p.optInt("baixar_musicas")) + " · " + tam(baixar) else tr("Nada: já está tudo aqui"), if (p.optInt("baixar_musicas") > 0) acento else cores.text) }
            val livre = runCatching { StatFs(java.io.File(estado.pastaSync).let { if (it.exists()) it else ctx.filesDir }.path).availableBytes }.getOrDefault(Long.MAX_VALUE)
            // o que sai só sai depois que o novo chegou: não conta como espaço ganho
            if (baixar > livre) item { LinhaPrevia(Icones.circleAlert, tr("Não cabe no celular"), trf("Faltam {a}. Ponha um limite de espaço ou escolha menos.", "a" to tam(baixar - livre)), Tokens.tomError) }
            if (p.optInt("musicas_fora_por_espaco") > 0) item { LinhaPrevia(Icones.info, tr("Fora do limite de espaço"), musicas(p.optInt("musicas_fora_por_espaco"))) }
            if (p.optInt("nao_achadas") > 0) item { LinhaPrevia(Icones.info, tr("Escolhidas que não estão mais no PC"), milhar(p.optInt("nao_achadas"))) }
            val n = p.optInt("sair_musicas")
            if (n > 0) {
                item {
                    LinhaPrevia(Icones.trash2, tr("Saem do celular"), musicas(n) + " · " + tam(p.optLong("sair_bytes")), Tokens.tomError)
                    Texto(tr("No PC elas continuam, e voltam se você as escolher de novo. O que não veio do PC não é tocado."), Tokens.tipoCaption, cores.textMuted, linhas = 4)
                    Row(Modifier.toque(0.98f, tr("Ver quais")) { verSaida = !verSaida }.padding(vertical = Tokens.x3), verticalAlignment = Alignment.CenterVertically) {
                        Texto(if (verSaida) tr("Esconder a lista") else tr("Ver quais"), Tokens.tipoCallout, acentoTexto, peso = 600)
                        Spacer(Modifier.width(Tokens.x1))
                        val giro by animateFloatAsState(if (verSaida) 180f else 0f, Tokens.snappy(), label = "giro")
                        Icon(Icones.chevronDown, null, Modifier.size(18.dp).graphicsLayer { rotationZ = giro }, tint = acento)
                    }
                }
                val quais = p.optJSONArray("sair")
                if (verSaida && quais != null) {
                    items(quais.length()) { i ->
                        val q = quais.getJSONObject(i)
                        Column(Modifier.padding(vertical = Tokens.x1)) {
                            Texto(q.optString("titulo"), Tokens.tipoCallout)
                            Texto(q.optString("album"), Tokens.tipoCaption, cores.textMuted)
                        }
                    }
                    if (n > quais.length()) item { Texto(trf("e mais {n}", "n" to milhar(n - quais.length())), Tokens.tipoCaption, cores.textFaint, modifier = Modifier.padding(vertical = Tokens.x2)) }
                }
            } else item { LinhaPrevia(Icones.circleCheck, tr("Sai do celular"), tr("Nada")) }
        }
        Column(Modifier.padding(start = Tokens.x5, end = Tokens.x5, top = Tokens.x3, bottom = Tokens.x5)) {
            erro?.let { Texto(it, Tokens.tipoCallout, Tokens.tomError, linhas = 4, modifier = Modifier.padding(bottom = Tokens.x3)) }
            val pronta = parado && esc.estadoPrevia == EstadoPrevia.Pronta && p != null
            val n = if (pronta) p.optInt("sair_musicas") else 0
            val rotulo =
                when {
                    aplicando -> tr("Aplicando…")
                    n > 0 -> trf("Tirar {n} e aplicar", "n" to musicas(n))
                    else -> tr("Aplicar")
                }
            Box(Modifier.alpha(if (pronta && !aplicando) 1f else 0.5f).semantics { if (!pronta || aplicando) disabled() }) {
                BotaoGrande(if (n > 0) Icones.trash2 else Icones.check, rotulo, true) {
                    if (!pronta || aplicando) return@BotaoGrande
                    aplicando = true
                    erro = null
                    escopo.launch {
                        erro = esc.aplicar()
                        aplicando = false
                        if (erro == null) {
                            view.tato(Tato.Confirmar)
                            Ui.avisar(if (estado.prefs.sincronizar) tr("Escolha aplicada") else tr("Escolha guardada no PC. Ligue “Receber a música do PC” para ela chegar."))
                            fechar()
                        }
                    }
                }
            }
        }
    }
}

// ── as listas ──

/** Uma capa do PC: a do próprio aparelho quando ele já tem o álbum; senão a miniatura que o PC manda. */
@Composable
private fun CapaPc(a: AlbumPc?, modifier: Modifier, redonda: Boolean = false, icone: ImageVector = Icones.disc3) {
    if (a?.propria != null || a?.capa == null) return Capa(a?.propria, modifier, icone = icone, redonda = redonda)
    val esc = estado.pc.escolha
    val h = a.capa
    val semCapas = estado.prefs.modoCapas == app.audiophile.ModoCapas.Desligadas
    var img by remember(h) { mutableStateOf(esc.capaNaMemoria(h)) }
    LaunchedEffect(h) { if (img == null && !semCapas) img = esc.capa(h) }
    val alfa by animateFloatAsState(if (img != null) 1f else 0f, tween(Tokens.msFade), label = "capa")
    Box(modifier.clip(if (redonda) CircleShape else RoundedCornerShape(if (estado.prefs.cantosRedondos) Tokens.raioSmall else 0.dp)).background(cores.surfaceRaised), contentAlignment = Alignment.Center) {
        if (img == null || alfa < 1f) Icon(icone, null, Modifier.fillMaxWidth(0.36f), tint = cores.textFaint)
        img?.let { Image(it, null, Modifier.fillMaxSize().graphicsLayer { alpha = alfa }, contentScale = ContentScale.Crop) }
    }
}

/** A bolinha de marcar. [jaVem]: entra por outra opção (o álbum ou o artista marcado). */
@Composable
private fun Marca(marcado: Boolean, jaVem: Boolean) {
    val fundo by animateColorAsState(if (marcado) acento else Color.Transparent, tween(Tokens.msFadeShort), label = "marca")
    val escala by animateFloatAsState(if (marcado || jaVem) 1f else 0f, Tokens.snappy(), label = "marca")
    Box(
        Modifier.size(24.dp).clip(CircleShape).background(fundo).border(1.5.dp, if (marcado) acento else if (jaVem) acento.copy(alpha = 0.5f) else cores.textFaint, CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        Icon(Icones.check, null, Modifier.size(15.dp).graphicsLayer { scaleX = escala; scaleY = escala }, tint = if (marcado) LocalPaleta.current.sobreAcento else acento.copy(alpha = 0.7f))
    }
}

@Composable
private fun LinhaMarcar(
    titulo: String,
    apoio: String,
    marcado: Boolean,
    jaVem: Boolean = false,
    capa: (@Composable (Modifier) -> Unit)? = null,
    abrir: (() -> Unit)? = null,
    alternar: () -> Unit,
) {
    val view = LocalView.current
    Row(
        Modifier.fillMaxWidth().heightIn(min = 64.dp)
            .toque(0.98f, if (marcado) trf("Desmarcar {x}", "x" to titulo) else trf("Marcar {x}", "x" to titulo)) {
                view.tato(Tato.Tique)
                alternar()
            }
            .semantics { selected = marcado }
            .padding(start = Tokens.x4, end = if (abrir == null) Tokens.x4 else 0.dp, top = Tokens.x1, bottom = Tokens.x1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Marca(marcado, jaVem)
        Spacer(Modifier.width(Tokens.x3))
        if (capa != null) {
            capa(Modifier.size(48.dp))
            Spacer(Modifier.width(Tokens.x3))
        }
        Column(Modifier.weight(1f)) {
            Texto(titulo, Tokens.tipoBody)
            Texto(apoio, Tokens.tipoCaption, cores.textMuted)
        }
        if (abrir != null) BotaoIcone(Icones.chevronRight, trf("Ver as músicas de {x}", "x" to titulo), cores.textMuted, 20.dp, abrir)
    }
}

@Composable
private fun CampoBusca(termo: String, dica: String, mudar: (String) -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(Tokens.raioSmall)).background(cores.peca).padding(horizontal = Tokens.x3),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icones.search, null, Modifier.size(20.dp), tint = cores.textMuted)
        Spacer(Modifier.width(Tokens.x3))
        Box(Modifier.weight(1f)) {
            if (termo.isEmpty()) Texto(dica, Tokens.tipoBody, cores.textFaint)
            BasicTextField(
                termo,
                { mudar(it); Registro.digitou("escolha", it) },
                Modifier.fillMaxWidth().semantics { contentDescription = dica },
                singleLine = true,
                textStyle = estilo(Tokens.tipoBody, cores.text),
                cursorBrush = SolidColor(acento),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            )
        }
        if (termo.isNotEmpty()) BotaoIcone(Icones.x, tr("Limpar"), cores.textMuted, 20.dp) { mudar("") }
    }
}

private fun alternar(v: List<String>, x: String): List<String> = if (v.any { it.equals(x, true) }) v.filterNot { it.equals(x, true) } else v + x

/** Filtros das listas. "Marcados" mostra só o que já foi escolhido. */
private enum class FiltroEscolha { Todos, Marcados, MaisTocadas, Curtidas }

/** O mesmo corpo para as quatro listas: busca e filtros fixos no topo, e as linhas embaixo. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Lista(titulo: String, dica: String, marcados: Int, filtros: List<FiltroEscolha>, nav: Navegacao, pad: PaddingValues, linhas: LazyListScope.(CatalogoPc, String, FiltroEscolha) -> Unit) {
    val esc = estado.pc.escolha
    val c = esc.catalogo
    var termo by rememberSaveable { mutableStateOf("") }
    var filtro by rememberSaveable { mutableStateOf(FiltroEscolha.Todos) }
    val foco = LocalFocusManager.current
    LaunchedEffect(estado.pc.ligacao, esc.suportada) { esc.carregarCatalogo() }
    LazyColumn(Modifier.fillMaxSize().background(cores.bg), contentPadding = pad) {
        item(key = "topo") { Topo(titulo, nav) }
        stickyHeader(key = "busca") {
            Column(Modifier.background(cores.bg).padding(top = Tokens.x1, bottom = Tokens.x2)) {
                Box(Modifier.padding(horizontal = Tokens.x4)) { CampoBusca(termo, dica) { termo = it } }
                Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Tokens.x4, vertical = Tokens.x2), horizontalArrangement = Arrangement.spacedBy(Tokens.x2)) {
                    for (f in filtros) {
                        val rotulo =
                            when (f) {
                                FiltroEscolha.Todos -> tr("Todos")
                                FiltroEscolha.Marcados -> trf("Marcados ({n})", "n" to milhar(marcados))
                                FiltroEscolha.MaisTocadas -> tr("Mais tocadas")
                                FiltroEscolha.Curtidas -> tr("Curtidas")
                            }
                        Chip(rotulo, f == filtro) {
                            foco.clearFocus()
                            filtro = f
                        }
                    }
                }
            }
        }
        if (c == null) {
            item(key = "sem") {
                if (esc.carregando || esc.erroCatalogo != null) EstadoDoCatalogo(null)
                else Vazio(Icones.wifiOff, tr("A lista do PC ainda não veio"), tr("Ela é lida na primeira vez que o celular encontra o PC. Depois fica guardada, e dá para escolher mesmo sem ele."))
            }
        } else linhas(c, semAcento(termo.trim()), filtro)
    }
}

private fun LazyListScope.nadaAqui(filtro: FiltroEscolha, termo: String) =
    item(key = "nada") {
        Vazio(
            Icones.search,
            if (filtro == FiltroEscolha.Marcados && termo.isEmpty()) tr("Nada marcado ainda") else tr("Nada com esse filtro"),
            if (filtro == FiltroEscolha.Marcados && termo.isEmpty()) tr("Toque nas linhas de “Todos” para marcar.") else tr("Confira a grafia ou troque o filtro."),
        )
    }

/**
 * Quantas linhas, e marcar ou desmarcar todas de uma vez. Só com busca ou filtro ([deUmaVez]): na lista inteira
 * um toque errado marcaria milhares (para isso há o "Tudo").
 */
private fun LazyListScope.marcarTodos(n: Int, todos: Boolean, deUmaVez: Boolean, mudar: () -> Unit) =
    item(key = "todos") {
        val view = LocalView.current
        Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).padding(start = Tokens.x4, end = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
            Texto(qtd(n, tr("resultado"), tr("resultados")), Tokens.tipoCaption, cores.textMuted, numeros = true, modifier = Modifier.weight(1f))
            if (!deUmaVez) return@Row
            val r = if (todos) tr("Desmarcar todos") else tr("Marcar todos")
            Texto(r, Tokens.tipoCallout, acentoTexto, peso = 600, modifier = Modifier.toque(0.96f, r) { view.tato(Tato.Confirmar); mudar() }.padding(Tokens.x3))
        }
    }

private fun LazyListScope.linhasDeMusicas(c: CatalogoPc, ids: List<Int>, s: Selecao, marcadas: Set<String>, comCapa: Boolean = true, deUmaVez: Boolean = true) {
    val esc = estado.pc.escolha
    val artistas = s.artistas.mapTo(HashSet()) { it.lowercase() }
    val albuns = s.albuns.mapTo(HashSet()) { it.lowercase() }
    val todas = ids.isNotEmpty() && ids.all { c.musicas[it].chave in marcadas }
    marcarTodos(ids.size, todas, deUmaVez) {
        esc.editar { x ->
            val k = ids.mapTo(HashSet()) { c.musicas[it].chave }
            val resto = x.musicas.filterNot { chaveMusica(it) in k }
            x.copy(musicas = if (todas) resto else resto + ids.map { c.musicas[it].rel })
        }
    }
    items(ids, key = { "m$it" }) { i ->
        val m = c.musicas[i]
        val a = c.albuns[m.album]
        val jaVem = a.pasta.lowercase() in albuns || a.pastaArtista.lowercase() in artistas
        LinhaMarcar(
            m.titulo,
            if (jaVem) tr("Já vem com o álbum") else if (comCapa) "${m.artista} · ${a.titulo}" else m.artista,
            m.chave in marcadas,
            jaVem,
            if (comCapa) ({ CapaPc(a, it) }) else null,
        ) {
            esc.editar { x -> x.copy(musicas = if (m.chave in marcadas) x.musicas.filterNot { chaveMusica(it) == m.chave } else x.musicas + m.rel) }
        }
    }
}

@Composable
fun TelaEscolhaLista(tipo: String, nav: Navegacao, pad: PaddingValues) {
    val esc = estado.pc.escolha
    val s = esc.rascunho
    val simples = listOf(FiltroEscolha.Todos, FiltroEscolha.Marcados)
    when (tipo) {
        "musicas" -> {
            val marcadas = remember(s.musicas) { s.musicas.mapTo(HashSet()) { chaveMusica(it) } }
            Lista(tr("Músicas uma a uma"), tr("Buscar música, artista ou álbum"), marcadas.size, simples + FiltroEscolha.MaisTocadas + FiltroEscolha.Curtidas, nav, pad) { c, termo, filtro ->
                val de: List<Int> =
                    when (filtro) {
                        FiltroEscolha.Todos -> c.musicas.indices.toList()
                        FiltroEscolha.Marcados -> c.musicas.indices.filter { c.musicas[it].chave in marcadas }
                        FiltroEscolha.MaisTocadas -> c.mais.toList()
                        FiltroEscolha.Curtidas -> c.curtidas.toList()
                    }
                val ids = if (termo.isEmpty()) de else de.filter { termo in c.musicas[it].busca || termo in c.albuns[c.musicas[it].album].busca }
                if (ids.isEmpty()) nadaAqui(filtro, termo) else linhasDeMusicas(c, ids, s, marcadas, deUmaVez = termo.isNotEmpty() || filtro != FiltroEscolha.Todos)
            }
        }
        "albuns" -> {
            val marcados = remember(s.albuns) { s.albuns.mapTo(HashSet()) { it.lowercase() } }
            val artistas = remember(s.artistas) { s.artistas.mapTo(HashSet()) { it.lowercase() } }
            Lista(tr("Álbuns"), tr("Buscar álbum ou artista"), marcados.size, simples, nav, pad) { c, termo, filtro ->
                val v = c.albuns.filter { (filtro == FiltroEscolha.Todos || it.pasta.lowercase() in marcados) && (termo.isEmpty() || termo in it.busca) }
                if (v.isEmpty()) return@Lista nadaAqui(filtro, termo)
                val todos = v.all { it.pasta.lowercase() in marcados }
                marcarTodos(v.size, todos, termo.isNotEmpty() || filtro != FiltroEscolha.Todos) {
                    val k = v.mapTo(HashSet()) { it.pasta.lowercase() }
                    esc.editar { x -> x.albuns.filterNot { it.lowercase() in k }.let { r -> x.copy(albuns = if (todos) r else r + v.map { it.pasta }) } }
                }
                items(v, key = { it.pasta }) { a ->
                    val jaVem = a.pastaArtista.lowercase() in artistas
                    LinhaMarcar(a.titulo, if (jaVem) tr("Já vem com o artista") else "${a.artista} · ${musicas(a.musicas)}", a.pasta.lowercase() in marcados, jaVem, { CapaPc(a, it) }, { nav.abrir(Tela.EscolhaAlbum(a.pasta)) }) {
                        esc.editar { x -> x.copy(albuns = alternar(x.albuns, a.pasta)) }
                    }
                }
            }
        }
        "artistas" -> {
            val marcados = remember(s.artistas) { s.artistas.mapTo(HashSet()) { it.lowercase() } }
            Lista(tr("Artistas"), tr("Buscar artista"), marcados.size, simples, nav, pad) { c, termo, filtro ->
                val v = c.artistas.filter { (filtro == FiltroEscolha.Todos || it.nome.lowercase() in marcados) && (termo.isEmpty() || termo in it.busca) }
                if (v.isEmpty()) return@Lista nadaAqui(filtro, termo)
                items(v, key = { it.nome }) { a ->
                    LinhaMarcar(a.nome, qtd(a.albuns, tr("álbum"), tr("álbuns")) + " · " + musicas(a.musicas), a.nome.lowercase() in marcados, capa = { CapaPc(a.capa, it, true, Icones.userRound) }) {
                        esc.editar { x -> x.copy(artistas = alternar(x.artistas, a.nome)) }
                    }
                }
            }
        }
        else -> {
            val inteiras = remember(s.playlists) { s.playlists.mapTo(HashSet()) { it.lowercase() } }
            val soMusicas = remember(s.playlistsMusicas) { s.playlistsMusicas.mapTo(HashSet()) { it.lowercase() } }
            Lista(tr("Playlists"), tr("Buscar playlist"), (inteiras + soMusicas).size, simples, nav, pad) { c, termo, filtro ->
                val v = c.playlists.filter { (filtro == FiltroEscolha.Todos || it.nome.lowercase() in inteiras || it.nome.lowercase() in soMusicas) && (termo.isEmpty() || termo in it.busca) }
                if (v.isEmpty()) return@Lista nadaAqui(filtro, termo)
                items(v, key = { it.nome }) { p ->
                    val k = p.nome.lowercase()
                    val marcada = k in inteiras || k in soMusicas
                    Column {
                        LinhaMarcar(p.nome, musicas(p.musicas), marcada, capa = { Capa(null, it, icone = Icones.listMusic) }) {
                            esc.editar { x ->
                                if (marcada) x.copy(playlists = x.playlists.filterNot { it.lowercase() == k }, playlistsMusicas = x.playlistsMusicas.filterNot { it.lowercase() == k })
                                else x.copy(playlistsMusicas = x.playlistsMusicas + p.nome)
                            }
                        }
                        // marcada, dá para levar também o resto do álbum de cada música
                        AnimatedVisibility(marcada) {
                            Box(Modifier.padding(start = 52.dp, end = Tokens.x4, bottom = Tokens.x2)) {
                                LinhaChave(tr("Levar os álbuns inteiros"), k in inteiras) { v2 ->
                                    esc.editar { x ->
                                        val a = x.playlists.filterNot { it.lowercase() == k }
                                        val b = x.playlistsMusicas.filterNot { it.lowercase() == k }
                                        if (v2) x.copy(playlists = a + p.nome, playlistsMusicas = b) else x.copy(playlists = a, playlistsMusicas = b + p.nome)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/** As músicas de um álbum do PC: o álbum inteiro, ou só as marcadas. */
@Composable
fun TelaEscolhaAlbum(pasta: String, nav: Navegacao, pad: PaddingValues) {
    val esc = estado.pc.escolha
    val s = esc.rascunho
    val c = esc.catalogo
    val a = c?.porPasta?.get(pasta.lowercase())?.let { c.albuns[it] }
    val marcadas = remember(s.musicas) { s.musicas.mapTo(HashSet()) { chaveMusica(it) } }
    val ctx = LocalContext.current
    LaunchedEffect(Unit) { if (c == null) esc.carregarCatalogo() }
    LazyColumn(Modifier.fillMaxSize().background(cores.bg), contentPadding = pad) {
        item(key = "topo") { Topo(a?.titulo ?: pasta.substringAfterLast('/'), nav) }
        if (a == null) {
            item(key = "sem") { Vazio(Icones.disc3, tr("Este álbum não está mais na lista do PC"), tr("Volte e escolha outro.")) }
            return@LazyColumn
        }
        item(key = "cabeca") {
            Row(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
                CapaPc(a, Modifier.size(88.dp))
                Spacer(Modifier.width(Tokens.x4))
                Column(Modifier.weight(1f)) {
                    Texto(a.artista, Tokens.tipoHeadline, linhas = 2)
                    Texto(musicas(a.musicas) + " · " + Formatter.formatShortFileSize(ctx, a.bytes), Tokens.tipoCaption, cores.textMuted, linhas = 2, numeros = true)
                }
            }
        }
        item(key = "inteiro") {
            Bloco {
                Interruptor(Icones.disc3, tr("O álbum inteiro"), tr("E o que entrar nele depois"), s.albuns.any { it.equals(a.pasta, true) }) { esc.editar { x -> x.copy(albuns = alternar(x.albuns, a.pasta)) } }
            }
        }
        linhasDeMusicas(c, (a.de until a.ate).toList(), s, marcadas, comCapa = false)
    }
}
