package app.audiophile.ui

import app.audiophile.trf
import app.audiophile.tr
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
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
import androidx.compose.foundation.lazy.items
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
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import app.audiophile.Colecao
import app.audiophile.Ligacao
import app.audiophile.estado
import app.audiophile.tema.Icones
import app.audiophile.tema.LocalPaleta
import app.audiophile.tema.Tato
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.cores
import app.audiophile.tema.tato
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.audiophile_nucleo.Ouvida

/** Pedidos que ainda estão andando no PC (o cartão do PC conta estes). */
private val ANDANDO = setOf("novo", "buscando", "escolhendo", "na_fila", "baixando", "verificando", "importando", "convertendo", "sincronizando")

/** O nome deste aparelho: o que você escolheu, ou o modelo. */
fun nomeDoAparelho(): String = estado.prefs.nomeAparelho.ifBlank { android.os.Build.MODEL.ifBlank { tr("Celular") } }

/**
 * R7.10: a aba Você. Perfil deste aparelho (nome, editar, copiar o ID de pareamento), o cartão do PC
 * (que antes era uma aba), os amigos do Soulseek pelo PC, Histórico, Estatísticas, Configurações e
 * Novidades.
 */
@Composable
fun TelaVoce(c: Colecao, nav: Navegacao, pad: PaddingValues) {
    val pc = estado.pc
    val ctx = LocalContext.current
    val view = LocalView.current
    LaunchedEffect(pc.ligacao) {
        if (pc.pareado) pc.conectar()
        if (pc.ligacao == Ligacao.Ok) pc.lerAmigos()
    }
    var recentes by remember { mutableStateOf<List<Ouvida>>(emptyList()) }
    LaunchedEffect(estado.versao) {
        recentes = withContext(Dispatchers.IO) { runCatching { estado.bib?.historico(3u) }.getOrNull() ?: emptyList() }
    }
    LazyColumn(Modifier.fillMaxSize().background(cores.bg), contentPadding = pad) {
        item(key = "topo") {
            Row(
                Modifier.windowInsetsPadding(WindowInsets.statusBars).fillMaxWidth().padding(start = Tokens.x4, end = Tokens.x2, top = Tokens.x5, bottom = Tokens.x2),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Texto(tr("Você"), Tokens.tipoTitle1, modifier = Modifier.weight(1f))
                BotaoIcone(Icones.settings, tr("Configurações")) { nav.abrir(Tela.Configuracoes) }
            }
        }
        // perfil: o nome deste aparelho e o ID que o PC vê
        item(key = "perfil") {
            val nome = nomeDoAparelho()
            Row(Modifier.fillMaxWidth().padding(horizontal = Tokens.x4, vertical = Tokens.x3), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(72.dp).clip(CircleShape).background(acento), contentAlignment = Alignment.Center) {
                    Texto(nome.take(1).uppercase(), Tokens.tipoTitle1, LocalPaleta.current.sobreAcento)
                }
                Spacer(Modifier.width(Tokens.x4))
                Column(Modifier.weight(1f)) {
                    Texto(nome, Tokens.tipoTitle2, linhas = 1)
                    val id = pc.meuId
                    Texto(if (id != null) trf("ID {v}…", "v" to id.take(12)) else tr("Este celular"), Tokens.tipoCaption, cores.textMuted)
                    Spacer(Modifier.height(Tokens.x2))
                    Row(horizontalArrangement = Arrangement.spacedBy(Tokens.x2)) {
                        Pilula(Icones.pencil, tr("Editar")) {
                            Ui.texto = PedidoTexto(tr("Nome deste aparelho"), nome, tr("Salvar")) { n ->
                                estado.prefs.nomeAparelho = n.trim()
                                null
                            }
                        }
                        if (id != null) {
                            Pilula(Icones.copy, tr("Copiar ID")) {
                                view.tato(Tato.Confirmar)
                                (ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager).setPrimaryClip(ClipData.newPlainText("ID do aparelho", id))
                                Ui.avisar(tr("ID copiado"))
                            }
                        }
                    }
                }
            }
        }
        // o cartão do PC (no lugar do "plano" do dicionário)
        item(key = "pc") { CartaoPc { nav.abrir(Tela.Pc) } }
        if (pc.pareado && pc.amigos.isNotEmpty()) {
            item(key = "amigos-t") { TituloSecao(tr("Amigos no Soulseek"), if (pc.usuarioSlsk.isNotBlank()) trf("você é {u}", "u" to pc.usuarioSlsk) else null) }
            items(pc.amigos.take(8), key = { "am" + it.optString("name") }) { a -> LinhaAmigo(a) }
            if (pc.amigos.size > 8) item(key = "amigos-mais") { Texto(trf("e mais {v} no PC", "v" to pc.amigos.size - 8), Tokens.tipoCaption, cores.textMuted, modifier = Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2)) }
        }
        item(key = "secoes") {
            Spacer(Modifier.height(Tokens.x4))
            val ultima = recentes.firstOrNull()
            LinhaVoce(Icones.history, tr("Histórico"), ultima?.let { trf("Por último: {titulo} · {v}", "titulo" to it.titulo, "v" to quandoCurto(it.quando)) } ?: tr("O que você ouviu, por dia")) { nav.abrir(Tela.Historico) }
            LinhaVoce(Icones.chartBar, tr("Estatísticas"), tr("Seu ano em música, artistas e horários")) { nav.abrir(Tela.Estatisticas) }
            LinhaVoce(Icones.settings, tr("Configurações e privacidade"), null) { nav.abrir(Tela.Configuracoes) }
            LinhaVoce(Icones.megaphone, tr("Novidades"), tr("O que mudou em cada versão")) { nav.abrir(Tela.Novidades) }
        }
    }
}

@Composable
private fun Pilula(icone: ImageVector, rotulo: String, acao: () -> Unit) {
    Row(
        Modifier.heightIn(min = 36.dp).clip(RoundedCornerShape(50)).background(cores.surfaceRaised).toque(0.95f, rotulo, acao = acao).padding(horizontal = Tokens.x3),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icone, null, Modifier.size(14.dp), tint = cores.text)
        Spacer(Modifier.width(Tokens.x1))
        Texto(rotulo, Tokens.tipoCaption, peso = 600)
    }
}

@Composable
private fun CartaoPc(abrir: () -> Unit) {
    val pc = estado.pc
    val cor =
        when (pc.ligacao) {
            Ligacao.Ok -> Tokens.tomOk
            Ligacao.Pendente, Ligacao.Conectando -> Tokens.tomWarn
            Ligacao.SemPc -> cores.textMuted
            else -> Tokens.tomError
        }
    Row(
        Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2)
            .fillMaxWidth()
            .clip(RoundedCornerShape(Tokens.raioCard))
            .background(cores.surfaceRaised)
            .toque(0.98f, tr("Abrir o PC"), acao = abrir)
            .padding(Tokens.x4),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(48.dp).clip(RoundedCornerShape(Tokens.raioMedium)).background(acento.copy(alpha = 0.16f)), contentAlignment = Alignment.Center) {
            Icon(Icones.laptop, null, Modifier.size(26.dp), tint = acento)
        }
        Spacer(Modifier.width(Tokens.x3))
        Column(Modifier.weight(1f)) {
            Texto(if (pc.pareado) pc.info?.nome ?: tr("PC") else tr("Parear com o PC"), Tokens.tipoHeadline)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(8.dp).clip(CircleShape).background(cor))
                Spacer(Modifier.width(Tokens.x2))
                val sub =
                    if (!pc.pareado) tr("Pedidos, sincronia e controle do PC")
                    else buildString {
                        append(pc.ligacao.rotulo)
                        val ativos = pc.pedidos.count { it.optString("state") in ANDANDO }
                        if (ativos > 0) append(" · ${plural(ativos, tr("pedido"), tr("pedidos"))} andando")
                        if (pc.naFila > 0) append(trf(" · {n} na fila", "n" to pc.naFila))
                    }
                Texto(sub, Tokens.tipoCaption, cores.textMuted, linhas = 1)
            }
        }
        Icon(Icones.chevronRight, null, Modifier.size(20.dp), tint = cores.textMuted)
    }
}

@Composable
private fun TituloSecao(titulo: String, sub: String?) {
    Row(Modifier.fillMaxWidth().padding(start = Tokens.x4, end = Tokens.x4, top = Tokens.x5, bottom = Tokens.x2), verticalAlignment = Alignment.Bottom) {
        Texto(titulo, Tokens.tipoTitle2, modifier = Modifier.weight(1f))
        if (sub != null) Texto(sub, Tokens.tipoCaption, cores.textMuted)
    }
}

@Composable
private fun LinhaAmigo(a: org.json.JSONObject) {
    val nome = a.optString("name")
    val visto = a.optLong("seen")
    val nota = a.optString("note")
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).padding(horizontal = Tokens.x4, vertical = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(40.dp).clip(CircleShape).background(corDoGenero(nome).copy(alpha = 0.35f)), contentAlignment = Alignment.Center) {
            Texto(nome.take(1).uppercase(), Tokens.tipoHeadline)
        }
        Spacer(Modifier.width(Tokens.x3))
        Column(Modifier.weight(1f)) {
            Texto(nome, Tokens.tipoBody, peso = 600, linhas = 1)
            val partes = listOfNotNull(nota.takeIf { it.isNotBlank() }, if (visto > 0) trf("visto {q}", "q" to quandoCurto(visto)) else tr("ainda não visto"))
            Texto(partes.joinToString(" · "), Tokens.tipoCaption, cores.textMuted, linhas = 1)
        }
        if (a.optBoolean("trusted")) Icon(Icones.lock, tr("De confiança"), Modifier.size(16.dp), tint = cores.textMuted)
    }
}

@Composable
private fun LinhaVoce(icone: ImageVector, titulo: String, sub: String?, acao: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 64.dp).toque(0.99f, titulo, acao = acao).padding(horizontal = Tokens.x4, vertical = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
        Icon(icone, null, Modifier.size(24.dp), tint = cores.text)
        Spacer(Modifier.width(Tokens.x4))
        Column(Modifier.weight(1f)) {
            Texto(titulo, Tokens.tipoBody, peso = 600)
            if (sub != null) Texto(sub, Tokens.tipoCaption, cores.textMuted, linhas = 1)
        }
        Icon(Icones.chevronRight, null, Modifier.size(20.dp), tint = cores.textMuted)
    }
}

private val diaLongo: DateTimeFormatter
    get() = if (app.audiophile.Idioma.atual.startsWith("pt")) DateTimeFormatter.ofPattern("EEEE, d 'de' MMMM", Locale.forLanguageTag("pt-BR"))
    else DateTimeFormatter.ofPattern("EEEE, MMMM d", Locale.ENGLISH)
private val hora = DateTimeFormatter.ofPattern("HH:mm")

/** "agora", "há 5 min", "hoje 14:02", "ontem", "12/11". */
fun quandoCurto(s: Long): String {
    val agora = System.currentTimeMillis() / 1000
    val d = agora - s
    if (d < 60) return tr("agora")
    if (d < 3600) return trf("há {n} min", "n" to d / 60)
    val z = ZoneId.systemDefault()
    val dia = Instant.ofEpochSecond(s).atZone(z)
    val hoje = LocalDate.now(z)
    return when (dia.toLocalDate()) {
        hoje -> trf("hoje {h}", "h" to dia.format(hora))
        hoje.minusDays(1) -> tr("ontem")
        else -> dia.format(DateTimeFormatter.ofPattern("dd/MM"))
    }
}

private fun rotuloDia(d: LocalDate): String {
    val hoje = LocalDate.now()
    return when (d) {
        hoje -> tr("Hoje")
        hoje.minusDays(1) -> tr("Ontem")
        else -> d.format(diaLongo).replaceFirstChar { it.uppercase() }
    }
}

/** R7.10: o Histórico: cada vez que algo tocou neste celular, agrupado por dia. */
@Composable
fun TelaHistorico(c: Colecao, nav: Navegacao, pad: PaddingValues) {
    var h by remember { mutableStateOf<List<Ouvida>?>(null) }
    LaunchedEffect(estado.versao) {
        h = withContext(Dispatchers.IO) { runCatching { estado.bib?.historico(500u) }.getOrNull() ?: emptyList() }
    }
    val z = ZoneId.systemDefault()
    val porDia = remember(h) { (h ?: emptyList()).groupBy { Instant.ofEpochSecond(it.quando).atZone(z).toLocalDate() } }
    LazyColumn(Modifier.fillMaxSize().background(cores.bg), contentPadding = pad) {
        item(key = "topo") {
            Row(Modifier.windowInsetsPadding(WindowInsets.statusBars).height(56.dp).padding(horizontal = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
                BotaoIcone(Icones.arrowLeft, tr("Voltar")) { nav.voltar() }
                Texto(tr("Histórico"), Tokens.tipoHeadline)
            }
        }
        if (h != null && porDia.isEmpty()) {
            item(key = "vazio") { Texto(tr("Nada tocado ainda. O que você ouvir aparece aqui, por dia."), Tokens.tipoBody, cores.textMuted, linhas = 3, modifier = Modifier.padding(Tokens.x4)) }
        }
        for ((dia, lista) in porDia) {
            item(key = "d$dia") {
                Row(Modifier.fillMaxWidth().padding(start = Tokens.x4, end = Tokens.x4, top = Tokens.x5, bottom = Tokens.x1), verticalAlignment = Alignment.Bottom) {
                    Texto(rotuloDia(dia), Tokens.tipoTitle2, modifier = Modifier.weight(1f))
                    val min = lista.sumOf { it.tocadoMs.toLong() } / 60_000
                    Texto("${plural(lista.size, tr("faixa"), tr("faixas"))} · $min min", Tokens.tipoCaption, cores.textMuted)
                }
            }
            items(lista.size, key = { "h$dia-$it" }) { k ->
                val o = lista[k]
                val i = c.porCaminho[o.caminho]
                Row(Modifier.fillMaxWidth().heightIn(min = 64.dp).toque(0.99f, o.titulo, { if (i != null) Ui.acoes = Alvo.Faixa(o.caminho) }) {
                    if (i != null) estado.tocador.tocarDaLista(lista.mapNotNull { c.porCaminho[it.caminho] }.distinct(), i, de = app.audiophile.Origem(tr("Tocando do histórico"), rotuloDia(dia)))
                }.padding(horizontal = Tokens.x4, vertical = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
                    val capa = i?.let { c.faixas[it].capa ?: c.albuns[c.faixas[it].album.toInt()].capa }
                    Capa(capa, Modifier.size(48.dp))
                    Spacer(Modifier.width(Tokens.x3))
                    Column(Modifier.weight(1f)) {
                        Texto(o.titulo.ifBlank { o.caminho.substringAfterLast('/') }, Tokens.tipoBody, if (i == null) cores.textMuted else cores.text, linhas = 1)
                        Texto(o.artistas, Tokens.tipoCaption, cores.textMuted, linhas = 1)
                    }
                    Texto(Instant.ofEpochSecond(o.quando).atZone(z).format(hora), Tokens.tipoCaption, cores.textMuted)
                }
            }
        }
    }
}

/** R7.10: Novidades: o que mudou em cada versão (escrito aqui, sem ir à internet). */
private val NOVIDADES
    get() =
    listOf(
        tr("R7.10 · Você") to listOf(tr("A aba PC virou o cartão do PC dentro de Você"), tr("Perfil com nome e ID de pareamento"), tr("Amigos do Soulseek, Histórico por dia e estas Novidades"), tr("Menu ⋯ igual ao do computador e nova playlist sem sair do modal")),
        tr("R7.9 · Biblioteca") to listOf(tr("Fixe álbuns, artistas, playlists e gêneros no topo"), tr("Modo Organizar: subir, descer, fixar e desafixar")),
        tr("R7.8 · Tocando e fila") to listOf(tr("Fila em blocos: embaralhe, repita ou tire um bloco inteiro"), tr("Cinco atalhos embaixo do player"), tr("Segure o mini-player para as ações da faixa")),
        tr("R7.7 · Páginas") to listOf(tr("Página do artista com abas"), tr("Página da faixa com letra, créditos e parecidas"), tr("Ocultar faixas")),
        tr("R7.6 · Buscar e Explorar") to listOf(tr("Abas de resultado e categorias para explorar")),
        tr("R7.5 · Descobrir") to listOf(tr("Um feed da sua coleção com prévias que começam no clímax")),
        tr("R7.4 · Início") to listOf(tr("Início personalizável: escolha e ordene as seções")),
        tr("R7.1 · Design") to listOf(tr("Nova fonte (Figtree), cantos maiores e ícones que dizem o que fazem")),
    )

@Composable
fun TelaNovidades(nav: Navegacao, pad: PaddingValues) {
    LazyColumn(Modifier.fillMaxSize().background(cores.bg), contentPadding = pad) {
        item(key = "topo") {
            Row(Modifier.windowInsetsPadding(WindowInsets.statusBars).height(56.dp).padding(horizontal = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
                BotaoIcone(Icones.arrowLeft, tr("Voltar")) { nav.voltar() }
                Texto(tr("Novidades"), Tokens.tipoHeadline)
            }
        }
        items(NOVIDADES, key = { it.first }) { (versao, itens) ->
            Column(Modifier.fillMaxWidth().padding(horizontal = Tokens.x4, vertical = Tokens.x3)) {
                Texto(versao, Tokens.tipoTitle2)
                Spacer(Modifier.height(Tokens.x2))
                for (t in itens) {
                    Row(Modifier.padding(vertical = 3.dp)) {
                        Box(Modifier.padding(top = 8.dp).size(6.dp).clip(CircleShape).background(acento))
                        Spacer(Modifier.width(Tokens.x3))
                        Texto(t, Tokens.tipoBody, cores.textMuted, linhas = 3)
                    }
                }
            }
        }
    }
}
