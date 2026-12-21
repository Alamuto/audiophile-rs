package app.audiophile.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import app.audiophile.FatosGuia
import app.audiophile.Guia
import app.audiophile.Ligacao
import app.audiophile.PassoGuia
import app.audiophile.Sincronizacao
import app.audiophile.estado
import app.audiophile.tema.Icones
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.cores
import app.audiophile.tr
import app.audiophile.trf
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * O tutorial no celular (AFAZERES §4): parear, receber a primeira música, escolher o que vem e usar fora de casa. Cada
 * passo se marca com o que o app viu, nunca com um toque.
 */
@Composable
fun TelaGuia(nav: Navegacao, pad: PaddingValues) {
    val pc = estado.pc
    LaunchedEffect(Unit) {
        Guia.aberto()
        pc.conectar()
    }
    val f = Guia.fatos()
    // o passo aberto: o que a pessoa tocou, ou o próximo por fazer
    var escolhido by rememberSaveable { mutableStateOf<String?>(null) }
    val aberto = escolhido ?: f.proximo?.name
    // fechou um passo à vista: abre o seguinte
    LaunchedEffect(f.proximo) { escolhido = null }
    LazyColumn(Modifier.fillMaxSize().background(cores.bg), contentPadding = pad) {
        item(key = "topo") {
            Row(
                Modifier.windowInsetsPadding(WindowInsets.statusBars).fillMaxWidth().padding(start = Tokens.x2, end = Tokens.x4, top = Tokens.x5),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                BotaoIcone(Icones.arrowLeft, tr("Voltar")) { nav.voltar() }
                Texto(tr("Tutorial"), Tokens.tipoTitle1, modifier = Modifier.weight(1f))
            }
            Texto(
                if (f.completo) tr("Seu celular já recebe música do PC. Dá para rever qualquer passo quando quiser.")
                else tr("Do pareamento até a música tocar aqui. O app marca sozinho o que deu certo."),
                Tokens.tipoCallout,
                cores.textMuted,
                linhas = 4,
                modifier = Modifier.padding(start = Tokens.x4, end = Tokens.x4, top = Tokens.x2, bottom = Tokens.x4),
            )
        }
        for (p in PassoGuia.entries) {
            if (p == PassoGuia.Escolher) item(key = "opcional") { Texto(tr("Se quiser"), Tokens.tipoHeadline, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x5, bottom = Tokens.x1)) }
            item(key = p.name) {
                CartaoPasso(p, f, aberto == p.name, { escolhido = if (aberto == p.name) "" else p.name }) { DentroDoPasso(p, f, nav) }
            }
        }
        item(key = "duvidas") {
            Texto(tr("Dúvidas rápidas"), Tokens.tipoHeadline, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x6, bottom = Tokens.x1))
            Duvida(
                Icones.lightbulb,
                tr("Como o Audiophile funciona"),
                listOf(
                    tr("No Spotify a música fica no servidor deles. Aqui ela é sua: são arquivos no seu computador."),
                    tr("O PC procura, baixa, arruma e toca. O celular toca a coleção do PC pela rede e guarda as que você mais ouve."),
                ),
            )
            Duvida(
                Icones.smartphone,
                tr("Ouvir no celular sem baixar"),
                listOf(
                    tr("A coleção inteira do PC aparece no celular e toca na hora, sem baixar antes. Em casa vai o arquivo original; fora, uma versão leve."),
                    tr("As 200 mais ouvidas e as “Amei” ficam guardadas no celular, em boa qualidade, e tocam até no avião. “Baixar no celular”, no menu de um álbum ou de uma música, guarda mais."),
                    tr("O PC precisa estar ligado, com o Audiophile aberto. Enquanto ele estiver aberto, o computador não dorme; a tela pode apagar."),
                ),
            )
            Duvida(
                Icones.wifi,
                tr("O celular fora de casa"),
                listOf(
                    tr("O celular acha o PC sozinho, em qualquer rede, sem abrir porta no roteador. O que está baixado toca mesmo sem rede."),
                    tr("Quando as duas redes não deixam a ligação direta, a música passa, cifrada, por um servidor de apoio, a até 96 kbps. Aí as baixadas esperam o caminho direto."),
                    tr("Em “Diagnóstico da conexão”, no celular, dá para ver por onde a música chega e quanto ela gastou neste mês."),
                ),
            )
        }
        item(key = "opinar") {
            Column(Modifier.padding(Tokens.x4)) {
                Texto(tr("Travou em algum passo? Conte onde foi: ajuda a arrumar para quem vem depois."), Tokens.tipoCallout, cores.textMuted, linhas = 4)
                Spacer(Modifier.height(Tokens.x3))
                Row { Chip(tr("Contar"), false) { Ui.abrirFeedback() } }
            }
        }
    }
}

private fun titulo(p: PassoGuia): String =
    when (p) {
        PassoGuia.Parear -> tr("Parear com o PC")
        PassoGuia.Receber -> if (estado.prefs.pcOuve) tr("Tocar uma música do PC") else tr("Receber a primeira música")
        PassoGuia.Escolher -> if (estado.prefs.pcOuve) tr("Escolher o que fica baixado") else tr("Escolher o que vem")
        PassoGuia.Fora -> tr("Usar fora de casa")
    }

@Composable
private fun CartaoPasso(p: PassoGuia, f: FatosGuia, aberto: Boolean, tocar: () -> Unit, dentro: @Composable () -> Unit) {
    val feito = f.feito(p)
    val fundo by animateColorAsState(if (feito) Tokens.tomOk.copy(alpha = 0.16f) else cores.peca, tween(Tokens.msFade), label = "bola")
    Column(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x1).fillMaxWidth().clip(RoundedCornerShape(Tokens.raioCard)).background(cores.surfaceRaised)) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 60.dp).toque(0.99f, titulo(p) + if (feito) ", " + tr("Feito") else "", acao = tocar).padding(horizontal = Tokens.x4, vertical = Tokens.x3),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.size(30.dp).clip(CircleShape).background(fundo), contentAlignment = Alignment.Center) {
                if (feito) Icon(Icones.check, null, Modifier.size(16.dp), tint = Tokens.tomOk)
                else if (p.opcional) Icon(if (p == PassoGuia.Escolher) Icones.listChecks else Icones.wifiOff, null, Modifier.size(15.dp), tint = cores.textMuted)
                else Texto("${p.ordinal + 1}", Tokens.tipoCallout, cores.textMuted, peso = 700)
            }
            Spacer(Modifier.width(Tokens.x3))
            Texto(titulo(p), Tokens.tipoHeadline, linhas = 2, modifier = Modifier.weight(1f))
            Icon(if (aberto) Icones.chevronDown else Icones.chevronRight, null, Modifier.size(20.dp), tint = cores.textFaint)
        }
        AnimatedVisibility(aberto) { Column(Modifier.padding(start = Tokens.x4, end = Tokens.x4, bottom = Tokens.x4)) { dentro() } }
    }
}

@Composable
private fun Porque(texto: String) = Texto(texto, Tokens.tipoCallout, cores.textMuted, linhas = 8)

/** O que o app vê agora. */
@Composable
private fun Vendo(icone: ImageVector, texto: String, cor: androidx.compose.ui.graphics.Color = cores.text) {
    Row(Modifier.padding(top = Tokens.x3)) {
        Icon(icone, null, Modifier.padding(top = 2.dp).size(16.dp), tint = cor)
        Spacer(Modifier.width(Tokens.x2))
        Texto(texto, Tokens.tipoCallout, linhas = 8, modifier = Modifier.weight(1f))
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Botoes(conteudo: @Composable () -> Unit) {
    FlowRow(Modifier.padding(top = Tokens.x4), horizontalArrangement = Arrangement.spacedBy(Tokens.x2), verticalArrangement = Arrangement.spacedBy(Tokens.x2)) { conteudo() }
}

@Composable
private fun SeNaoDer(texto: String) = Texto(texto, Tokens.tipoCaption, cores.textFaint, linhas = 8, modifier = Modifier.padding(top = Tokens.x3))

@Composable
private fun DentroDoPasso(p: PassoGuia, f: FatosGuia, nav: Navegacao) {
    val pc = estado.pc
    val ctx = LocalContext.current
    val feito = f.feito(p)
    when (p) {
        PassoGuia.Parear -> {
            Porque(tr("É o PC que procura, baixa e guarda a música. O celular pede e ouve por ele."))
            when {
                feito -> Vendo(Icones.circleCheck, trf("Pareado com {pc}.", "pc" to (pc.info?.nome ?: tr("PC"))), Tokens.tomOk)
                pc.ligacao == Ligacao.Revogado -> Vendo(Icones.circleAlert, tr("O PC tirou o acesso deste celular. Esqueça o PC e pareie de novo."), Tokens.tomWarn)
                pc.ligacao == Ligacao.Pendente -> Vendo(Icones.clock, tr("Falta permitir este celular no PC: abra Aparelhos por lá."), Tokens.tomWarn)
                pc.ligacao == Ligacao.Conectando -> Vendo(Icones.clock, tr("Chamando o PC…"))
                pc.pareado -> Vendo(Icones.circleAlert, tr("O PC não respondeu por esta rede. Veja se ele está ligado, com o Audiophile aberto, e tente de novo daqui a pouco."), Tokens.tomWarn)
                else -> Vendo(Icones.qrCode, tr("No PC, abra Aparelhos. Depois leia daqui o código que aparece lá."))
            }
            Botoes {
                if (!pc.pareado) Chip(tr("Ler o QR do PC"), true) { nav.abrir(Tela.LerQr) }
                Chip(if (pc.pareado) tr("Abrir o PC") else tr("Outros jeitos de parear"), false) { nav.abrir(Tela.Pc) }
            }
            if (!feito) SeNaoDer(tr("Não pareou? Deixe os dois no mesmo Wi-Fi, com o app aberto nos dois, e gere um código novo."))
        }
        PassoGuia.Receber -> if (estado.prefs.pcOuve) {
            Porque(tr("A coleção inteira do PC aparece aqui e toca na hora, sem baixar antes."))
            val tem = estado.colecao?.faixas?.any { it.doPc } == true
            when {
                !f.feito(PassoGuia.Parear) -> Vendo(Icones.clock, tr("Primeiro pareie com o PC."))
                f.recebeu -> Vendo(Icones.circleCheck, tr("A música do PC já toca neste celular."), Tokens.tomOk)
                feito -> Vendo(Icones.circleCheck, tr("Fica para quando o PC tiver música: ela aparece aqui sozinha."), Tokens.tomOk)
                tem -> Vendo(Icones.music, tr("Abra a sua biblioteca e toque em qualquer música."))
                else -> Vendo(Icones.clock, tr("O PC ainda não tem música, e tudo bem: quando chegar alguma por lá, ela aparece aqui sozinha."))
            }
            if (f.feito(PassoGuia.Parear) && !feito) {
                Botoes {
                    if (tem) Chip(tr("Abrir a biblioteca"), true) { nav.ir(Aba.Biblioteca) } else Chip(tr("Fica para depois"), false) { Guia.adiarReceber() }
                }
                SeNaoDer(tr("Não toca? Veja se o PC está ligado, com o Audiophile aberto."))
            }
        } else {
            Porque(tr("A música chega como arquivo e toca sem internet."))
            val s = pc.sync
            when {
                !f.feito(PassoGuia.Parear) -> Vendo(Icones.clock, tr("Primeiro pareie com o PC."))
                pc.sincronizando && (s == null || s.arquivos == 0uL) -> Vendo(Icones.refreshCw, tr("O PC está montando a lista…"), acento)
                s != null -> {
                    Vendo(Icones.download, Sincronizacao.linhaArquivos(s), acento)
                    val alvo = if (s.bytes > 0u) (s.bytesFeitos.toDouble() / s.bytes.toDouble()).toFloat().coerceIn(0f, 1f) else 0f
                    val fr by animateFloatAsState(alvo, tween(600), label = "sync-guia")
                    Box(Modifier.padding(top = Tokens.x3).fillMaxWidth().height(4.dp).clip(CircleShape).background(cores.peca)) {
                        Box(Modifier.fillMaxWidth(fr).fillMaxHeight().background(acento))
                    }
                }
                f.recebeu -> Vendo(Icones.circleCheck, tr("A música do PC já está neste celular."), Tokens.tomOk)
                feito -> Vendo(Icones.circleCheck, tr("Fica para quando o PC tiver música: ela vem sozinha na próxima sincronização."), Tokens.tomOk)
                pc.erroSync != null -> Vendo(Icones.circleAlert, trf("A última tentativa parou: {motivo}", "motivo" to pc.erroSync), Tokens.tomWarn)
                pc.adiadaPeloRelay -> Vendo(Icones.clock, tr("A música grande espera o caminho direto. No mesmo Wi-Fi do PC ela vem na hora."), Tokens.tomWarn)
                pc.quandoSync > 0 -> Vendo(Icones.clock, tr("O PC ainda não tem música para mandar, e tudo bem: quando chegar alguma por lá, ela vem sozinha."))
                else -> Vendo(Icones.download, tr("Toque em Sincronizar agora e deixe o app aberto na primeira vez."))
            }
            if (f.feito(PassoGuia.Parear) && !pc.sincronizando) {
                Botoes {
                    Chip(tr("Sincronizar agora"), !feito) {
                        estado.prefs.sincronizar = true
                        Sincronizacao.agoraPeloUsuario(ctx)
                    }
                    if (!feito && pc.quandoSync > 0 && pc.erroSync == null) Chip(tr("Fica para depois"), false) { Guia.adiarReceber() }
                }
            }
            if (!feito && f.feito(PassoGuia.Parear)) SeNaoDer(tr("Não começa? Veja se o PC está ligado, com o Audiophile aberto, e se os dois estão no mesmo Wi-Fi."))
        }
        PassoGuia.Escolher -> {
            Porque(
                if (estado.prefs.pcOuve) tr("As 200 mais ouvidas e as “Amei” ficam guardadas e tocam até sem internet. Dá para mudar a quantidade, somar artistas, álbuns e playlists, e pôr um limite de espaço.")
                else tr("Vem tudo, até você escolher. Dá para receber só alguns artistas, álbuns ou playlists e poupar espaço."),
            )
            if (feito) Vendo(Icones.circleCheck, if (estado.prefs.pcOuve) trf("Fica baixado: {escolha}.", "escolha" to pc.escolha.atual?.let { resumoDaEscolha(it) }.orEmpty()) else tr("Este celular recebe só o que você escolheu."), Tokens.tomOk)
            if (pc.pareado) Botoes { Chip(tituloDaEscolha(), !feito) { nav.abrir(Tela.Escolha) } }
            else Vendo(Icones.clock, tr("Primeiro pareie com o PC."))
        }
        PassoGuia.Fora -> ForaDeCasa(f, feito)
    }
}

/** Só se marca quando o PC respondeu pelos dados móveis. */
@Composable
private fun ForaDeCasa(f: FatosGuia, feito: Boolean) {
    val ctx = LocalContext.current
    val escopo = rememberCoroutineScope()
    var movel by remember { mutableStateOf(Guia.redeMovel(ctx)) }
    var testando by remember { mutableStateOf(false) }
    var falhou by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        while (true) {
            movel = Guia.redeMovel(ctx)
            delay(1500)
        }
    }
    Porque(
        if (estado.prefs.pcOuve) tr("A coleção do PC também toca longe de casa, mais leve para poupar os dados. Este teste confere se o PC responde pelos dados móveis.")
        else tr("O que já está no celular toca em qualquer lugar. Este teste é para pedir e receber música longe de casa."),
    )
    when {
        feito -> Vendo(Icones.circleCheck, tr("O PC já respondeu pelos dados móveis."), Tokens.tomOk)
        !f.feito(PassoGuia.Parear) -> Vendo(Icones.clock, tr("Primeiro pareie com o PC."))
        testando -> Vendo(Icones.refreshCw, tr("Chamando o PC…"), acento)
        falhou -> Vendo(Icones.circleAlert, tr("O PC não respondeu por esta rede. Veja se ele está ligado, com o Audiophile aberto, e tente de novo daqui a pouco."), Tokens.tomWarn)
        movel -> Vendo(Icones.wifiOff, tr("Você está nos dados móveis. O teste gasta quase nada."))
        else -> Vendo(Icones.wifiOff, tr("Desligue o Wi-Fi do celular por um minuto para testar."))
    }
    if (!feito && movel && !testando && f.feito(PassoGuia.Parear)) {
        Botoes {
            Chip(tr("Testar agora"), true) {
                testando = true
                falhou = false
                escopo.launch {
                    falhou = !estado.pc.responde()
                    testando = false
                }
            }
        }
    }
}

@Composable
private fun Duvida(icone: ImageVector, titulo: String, textos: List<String>) {
    var aberta by rememberSaveable(titulo) { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 52.dp).toque(0.99f, titulo) { aberta = !aberta }.padding(horizontal = Tokens.x4, vertical = Tokens.x2),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(icone, null, Modifier.size(20.dp), tint = if (aberta) acento else cores.textMuted)
            Spacer(Modifier.width(Tokens.x3))
            Texto(titulo, Tokens.tipoBody, linhas = 2, modifier = Modifier.weight(1f))
            Icon(if (aberta) Icones.chevronDown else Icones.chevronRight, null, Modifier.size(20.dp), tint = cores.textFaint)
        }
        AnimatedVisibility(aberta) {
            Column(Modifier.padding(start = 48.dp, end = Tokens.x4, bottom = Tokens.x3), verticalArrangement = Arrangement.spacedBy(Tokens.x2)) {
                for (x in textos) Texto(x, Tokens.tipoCallout, cores.textMuted, linhas = 8)
            }
        }
    }
}

/** O lembrete único do Início. */
@Composable
fun CartaoGuia(nav: Navegacao) {
    val forma = RoundedCornerShape(Tokens.raioCard)
    Column(
        Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x3).fillMaxWidth().clip(forma).background(acento.copy(alpha = 0.10f)).border(Tokens.tracoHairline, acento.copy(alpha = 0.3f), forma).padding(Tokens.x4)
    ) {
        Texto(tr("Quer uma mão para começar?"), Tokens.tipoHeadline, linhas = 2)
        Spacer(Modifier.height(Tokens.x1))
        Texto(tr("O tutorial liga este celular ao seu PC e traz a primeira música. Depois, ele fica em Você › Tutorial."), Tokens.tipoCallout, cores.textMuted, linhas = 6)
        Spacer(Modifier.height(Tokens.x3))
        Row(horizontalArrangement = Arrangement.spacedBy(Tokens.x2)) {
            Chip(tr("Começar"), true) { nav.abrir(Tela.Guia) }
            Chip(tr("Agora não"), false) { Guia.lembrete = false }
        }
    }
}
