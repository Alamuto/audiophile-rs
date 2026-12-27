package app.audiophile.ui

import android.content.Context
import android.text.format.Formatter
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import app.audiophile.Ligacao
import app.audiophile.Qualidade
import app.audiophile.Registro
import app.audiophile.estado
import app.audiophile.runCatching
import app.audiophile.tema.Icones
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.cores
import app.audiophile.tr
import app.audiophile.trf
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

private val CACHES = listOf(1, 2, 5, 10, 20, 50)

private fun aviso(q: Qualidade): String =
    when (q) {
        Qualidade.Original -> tr("O arquivo do PC, sem mexer")
        else -> trf("Perto de {mb} MB por hora", "mb" to q.kbps * 450 / 1000)
    }

/** Configurações › Ouvir a coleção do PC (R11.3). */
internal fun LazyListScope.ajustesDeOuvir(nav: Navegacao, ctx: Context, escolher: (Escolha<*>) -> Unit) {
    val p = estado.prefs
    val s = estado.streaming
    item(key = "ouvir-estado") { AvisoDoPc() }
    item(key = "som-casa") {
        val q = Qualidade.de(p.somEmCasa) ?: Qualidade.Original
        Opcao(Icones.house, tr("Som em casa"), "${q.rotulo} · ${aviso(q)}") {
            escolher(Escolha(tr("Som em casa"), Qualidade.entries, q, { it.rotulo }) { p.somEmCasa = it.fio })
        }
    }
    item(key = "som-fora") {
        val q = Qualidade.de(p.somFora) ?: Qualidade.Opus160
        Opcao(Icones.globe, tr("Som fora de casa"), "${q.rotulo} · ${aviso(q)}") {
            escolher(Escolha(tr("Som fora de casa"), Qualidade.entries, q, { it.rotulo }) { p.somFora = it.fio })
        }
    }
    item(key = "som-explica") {
        Texto(
            tr("É o máximo: se a rede não der conta, a próxima faixa vem mais leve. Pelo relay, a música vai a até 96 kbps."),
            Tokens.tipoCaption, cores.textMuted, linhas = 4, modifier = Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2),
        )
    }
    item(key = "economia") {
        Interruptor(Icones.gauge, tr("Economia de dados"), tr("Nos dados móveis, a música vem a até 96 kbps"), p.economizarDados) { p.economizarDados = it }
    }
    item(key = "cache") {
        Opcao(
            Icones.hardDrive,
            tr("Guardar o que eu ouço"),
            trf("Até {gb} GB; {usado} em uso. O que está guardado toca sem o PC", "gb" to p.cacheGb, "usado" to Formatter.formatShortFileSize(ctx, s.cache.bytes)),
        ) { escolher(Escolha(tr("Guardar o que eu ouço"), CACHES, p.cacheGb, { "$it GB" }) { s.mudarCache(it) }) }
    }
    item(key = "cache-limpa") {
        Opcao(Icones.trash2, tr("Esvaziar o que está guardado"), tr("As músicas baixadas ficam")) {
            Ui.confirmar =
                Triple(tr("Esvaziar o que está guardado?"), tr("Só o que ficou guardado ao ouvir pela rede. As músicas baixadas e as suas continuam no celular.")) {
                    estado.escopo.launch {
                        s.esvaziarCache()
                        Ui.avisar(tr("Esvaziado"))
                    }
                }
        }
    }
    item(key = "dados-mes") {
        val d = s.dados
        Opcao(
            Icones.chartBar,
            tr("Dados neste mês"),
            trf("{a} na rede do celular · {b} pelo relay", "a" to Formatter.formatShortFileSize(ctx, d.moveis), "b" to Formatter.formatShortFileSize(ctx, d.relay)),
        ) {}
    }
    item(key = "diagnostico-conexao") { Opcao(Icones.activity, tr("Diagnóstico da conexão"), tr("Por onde o celular fala com o PC, e por quê")) { nav.abrir(Tela.Conexao) } }
}

/** Por que não dá para ouvir a coleção do PC agora, se não dá. */
@Composable
internal fun AvisoDoPc() {
    val pc = estado.pc
    if (pc.pareado && !estado.redeLocal) Quadro {
        Texto(tr("O Android está bloqueando a rede de casa para o Audiophile. Sem essa permissão, a música do PC só chega pela internet."), Tokens.tipoCallout, linhas = 8, modifier = Modifier.padding(bottom = Tokens.x3))
        BotaoPequeno(tr("Permitir acesso")) { estado.pedirRedeLocal(true) {} }
    }
    val s = estado.streaming
    val t =
        when {
            !pc.pareado -> tr("Pareie com o PC para ouvir daqui toda a coleção de lá.")
            s.pcAntigo -> tr("O Audiophile do PC é anterior à 2.0 e não manda a coleção. Atualize o programa no PC: até lá, tudo continua como era.")
            pc.ligacao == Ligacao.Ok && !pc.pode("ouvir") -> tr("O PC não deixa este celular ouvir a coleção. No PC, abra Aparelhos e ligue \"Ouvir\" para ele.")
            else -> return
        }
    Row(
        Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2).fillMaxWidth().clip(RoundedCornerShape(Tokens.raioCard)).background(cores.surfaceRaised).padding(Tokens.x4),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icones.info, null, Modifier.size(22.dp), tint = acento)
        Spacer(Modifier.width(Tokens.x3))
        Texto(t, Tokens.tipoCallout, linhas = 5)
    }
}

@Composable
private fun Quadro(conteudo: @Composable () -> Unit) {
    Column(
        Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2).fillMaxWidth().clip(RoundedCornerShape(Tokens.raioCard)).background(cores.surfaceRaised).animateContentSize(Tokens.smooth()).padding(Tokens.x4)
    ) { conteudo() }
}

@Composable
private fun Linha(k: String, v: String?) {
    if (v == null) return
    Row(Modifier.fillMaxWidth().padding(vertical = Tokens.x1)) {
        Texto(k, Tokens.tipoCallout, cores.textMuted, linhas = 2, modifier = Modifier.weight(1f))
        Spacer(Modifier.width(Tokens.x3))
        Texto(v, Tokens.tipoCallout, linhas = 2, numeros = true)
    }
}

/** De que lado falta IPv6, se falta: é o que mais ajuda a sair do relay. `null`: os dois têm, ou ainda não se sabe. */
private fun faltaIpv6(aqui: JSONObject?, pc: JSONObject?): String? {
    val la = pc?.optJSONObject("rede")
    if (aqui == null || la == null || !aqui.optBoolean("udp") || !la.optBoolean("udp")) return null
    val noPc =
        when (pc.optString("ipv6")) {
            "desligado" -> tr("O IPv6 está desligado no Windows do PC. Lá, abra Configurações › Aparelhos e toque em Ligar IPv6: ajuda a conexão direta.")
            "desligado_tudo" -> tr("O IPv6 está desligado no Windows inteiro do PC. Ligado, ajuda a conexão direta.")
            "sem_endereco" -> tr("O PC está sem IPv6: quem dá é o roteador ou a operadora. Com ele, a conexão direta fica mais fácil.")
            else -> null
        }
    return noPc ?: if (la.optBoolean("ipv6") && !aqui.optBoolean("ipv6")) tr("O PC tem IPv6, mas a rede deste celular não. Em outra rede, o direto pode funcionar.") else null
}

private fun simNao(v: Boolean) = if (v) tr("Sim") else tr("Não")

/** Por que está no relay, com o que se sabe dos dois lados. */
private fun motivoDoRelay(aqui: JSONObject?, la: JSONObject?): String {
    val dificil = { r: JSONObject? -> r != null && r.optBoolean("nat_dificil", false) }
    val semUdp = { r: JSONObject? -> r != null && r.has("udp") && !r.optBoolean("udp") }
    return when {
        semUdp(aqui) -> tr("A rede em que o celular está bloqueia a conexão direta (UDP). É comum em Wi-Fi de empresa, escola e hotel.")
        semUdp(la) -> tr("A rede do PC bloqueia a conexão direta (UDP). Veja o firewall do PC e do roteador.")
        dificil(aqui) && dificil(la) -> tr("A operadora do celular e a internet do PC dividem o mesmo endereço entre muitos clientes (CGNAT), e uma não acha a outra.")
        dificil(aqui) -> tr("A operadora do celular troca de porta a cada conexão. No Wi-Fi costuma dar direto.")
        dificil(la) -> tr("O roteador do PC troca de porta a cada conexão. Ligar o UPnP nele costuma resolver.")
        else -> tr("Os dois lados ainda procuram um caminho direto. O app tenta de novo a cada minuto enquanto toca.")
    }
}

/** R11.8: em que camada a ligação está, por quê, e as medidas. */
@Composable
fun TelaConexao(nav: Navegacao, pad: PaddingValues) {
    val pc = estado.pc
    val s = estado.streaming
    val ctx = LocalContext.current
    val escopo = app.audiophile.ui.escopoDaTela()
    var d by remember { mutableStateOf<JSONObject?>(null) }
    var kbps by remember { mutableStateOf<Int?>(null) }
    var medindo by remember { mutableStateOf(false) }
    var erro by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(pc.ligacao) {
        while (true) {
            if (pc.ligacao == Ligacao.Ok) pc.aparelhoOuNulo()?.let { a -> runCatching { JSONObject(a.diagnostico(Registro.op.toUInt())) }.onSuccess { d = it } }
            delay(5_000)
        }
    }
    val lugar = if (pc.ligacao == Ligacao.Ok) d?.optString("lugar").orEmpty() else ""
    val aqui = d?.optJSONObject("aqui")
    val la = d?.optJSONObject("pc")?.optJSONObject("rede")
    LazyColumn(Modifier.fillMaxSize().background(cores.bg), contentPadding = pad) {
        item(key = "topo") { Topo(tr("Diagnóstico da conexão"), nav) }
        item(key = "aviso") { AvisoDoPc() }
        item(key = "camada") {
            Quadro {
                AnimatedContent(lugar to pc.ligacao, label = "camada") { (l, lig) ->
                    val (icone, cor, titulo, texto) =
                        when {
                            lig != Ligacao.Ok -> Camada(Icones.wifiOff, Tokens.tomError, lig.rotulo, tr("O PC precisa estar ligado, com internet e com o Audiophile aberto."))
                            l == "local" -> Camada(Icones.house, Tokens.tomOk, tr("Em casa"), tr("O celular e o PC estão na mesma rede. A música vem direto, sem passar pela internet."))
                            l == "direto" -> Camada(Icones.globe, Tokens.tomOk, tr("Direto pela internet"), tr("O celular achou o PC de fora de casa, sem ninguém no meio."))
                            l == "relay" -> Camada(Icones.cloud, Tokens.tomWarn, tr("Pelo relay"), motivoDoRelay(aqui, la) + "\n" + tr("A música passa cifrada por um servidor de apoio, a até 96 kbps. Baixar em massa espera o caminho direto."))
                            else -> Camada(Icones.loaderCircle, cores.textMuted, tr("Vendo o caminho…"), "")
                        }
                    Row {
                        Box(Modifier.size(44.dp).clip(CircleShape).background(cor.copy(alpha = 0.18f)), contentAlignment = Alignment.Center) { Icon(icone, null, Modifier.size(22.dp), tint = cor) }
                        Spacer(Modifier.width(Tokens.x3))
                        Column(Modifier.weight(1f)) {
                            Texto(titulo, Tokens.tipoHeadline)
                            if (texto.isNotEmpty()) Texto(texto, Tokens.tipoCallout, cores.textMuted, linhas = 9, modifier = Modifier.padding(top = Tokens.x1))
                        }
                    }
                }
            }
        }
        // em casa, ou já direto, não falta nada
        val falta = if (lugar == "relay") faltaIpv6(aqui, d?.optJSONObject("pc")) else null
        if (falta != null) {
            item(key = "ipv6") {
                Quadro {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icones.info, null, Modifier.size(22.dp), tint = acento)
                        Spacer(Modifier.width(Tokens.x3))
                        Texto(falta, Tokens.tipoCallout, linhas = 6)
                    }
                }
            }
        }
        item(key = "medidas") {
            Quadro {
                Texto(tr("Medidas"), Tokens.tipoHeadline, modifier = Modifier.padding(bottom = Tokens.x2))
                val n = s.numeros
                Linha(tr("Endereço em uso"), when (d?.optString("ip")) { "ipv6" -> "IPv6"; "ipv4" -> "IPv4"; else -> null })
                Linha(tr("Ida e volta até o PC"), d?.takeIf { !it.isNull("atraso_ms") }?.let { "${it.optLong("atraso_ms")} ms" })
                Linha(tr("Velocidade medida"), (kbps ?: n?.velocidadeKbps?.toInt()?.takeIf { it > 0 })?.let { if (it >= 1000) "%.1f Mbit/s".format(it / 1000.0) else "$it kbit/s" })
                Linha(tr("Espera até a última faixa começar"), n?.ultimoInicioMs?.toInt()?.takeIf { it > 0 }?.let { "$it ms" })
                Linha(tr("Paradas para carregar, desde que abriu"), "${s.pausasNaSessao}")
                Linha(tr("Quedas retomadas sem parar a música"), n?.let { "${it.retomadas}" })
                Linha(tr("Ouvido pela rede, desde que abriu"), n?.let { Formatter.formatShortFileSize(ctx, (it.bytesDiretos + it.bytesRelay).toLong()) })
                erro?.let { Texto(it, Tokens.tipoCaption, Tokens.tomError, linhas = 3) }
                Spacer(Modifier.height(Tokens.x3))
                BotaoGrande(if (medindo) Icones.loaderCircle else Icones.gauge, if (medindo) tr("Medindo…") else tr("Medir agora"), false) {
                    if (medindo) return@BotaoGrande
                    val a = pc.info ?: return@BotaoGrande
                    medindo = true
                    erro = null
                    escopo.launch {
                        // pelo relay a medida é menor: ele é de todos
                        val bytes = if (lugar == "relay") 256_000uL else 4_000_000uL
                        runCatching { pc.aparelhoOuNulo()?.medirVelocidade(bytes, Registro.op.toUInt()) }
                            .onSuccess { v -> kbps = v?.toInt() }
                            .onFailure { erro = trf("{nome} não respondeu à medida", "nome" to a.nome) }
                        medindo = false
                    }
                }
            }
        }
        item(key = "lados") {
            for ((nome, r) in listOf(tr("Este celular") to aqui, (pc.info?.nome ?: tr("PC")) to la)) {
                if (r == null) continue
                Quadro {
                    Texto(nome, Tokens.tipoHeadline, modifier = Modifier.padding(bottom = Tokens.x2))
                    Linha(tr("Conexão direta liberada (UDP)"), simNao(r.optBoolean("udp")))
                    Linha("IPv6", simNao(r.optBoolean("ipv6")))
                    Linha(tr("Rede difícil de achar de fora"), if (r.isNull("nat_dificil")) tr("Ainda não se sabe") else simNao(r.optBoolean("nat_dificil")))
                    Linha(tr("Porta aberta no roteador"), simNao(r.optBoolean("porta_aberta")))
                    Linha(tr("Relay em uso"), r.optString("relay").takeIf { it.isNotEmpty() && it != "null" }?.let { h -> h.substringBefore('.') + if (r.isNull("relay_ms")) "" else " · ${r.optLong("relay_ms")} ms" })
                }
            }
        }
    }
}

private data class Camada(val icone: androidx.compose.ui.graphics.vector.ImageVector, val cor: androidx.compose.ui.graphics.Color, val titulo: String, val texto: String)
