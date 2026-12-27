package app.audiophile.ui

import app.audiophile.runCatching
import app.audiophile.trChave
import app.audiophile.tr
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import app.audiophile.Colecao
import app.audiophile.estado
import app.audiophile.tema.Icones
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.acentoTexto
import app.audiophile.tema.cores
import java.util.Calendar
import java.util.TimeZone
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.audiophile_nucleo.Contagem
import uniffi.audiophile_nucleo.Estatisticas

/** O período das estatísticas. */
enum class Periodo(val rotuloPt: String) { Semanas(trChave("4 semanas")), Meses(trChave("6 meses")), Ano(trChave("Este ano")), Sempre(trChave("Desde sempre"));

    /** R7.12: traduzido ao desenhar (o enum nasce antes do idioma). */
    val rotulo: String get() = app.audiophile.tr(rotuloPt)
}

private fun desde(p: Periodo): Long {
    val c = Calendar.getInstance()
    when (p) {
        Periodo.Semanas -> c.add(Calendar.DAY_OF_YEAR, -28)
        Periodo.Meses -> c.add(Calendar.MONTH, -6)
        Periodo.Ano -> c.set(c.get(Calendar.YEAR), Calendar.JANUARY, 1, 0, 0, 0)
        Periodo.Sempre -> return 0
    }
    return c.timeInMillis / 1000
}

/**
 * As estatísticas do aparelho: o "Wrapped" do Spotify, mas a qualquer hora, de qualquer período, e com
 * o que ele não conta (a hora do dia, o dia da semana, a maior sequência de dias).
 */
@Composable
fun TelaEstatisticas(c: Colecao, nav: Navegacao, pad: PaddingValues) {
    var periodo by rememberSaveable { mutableStateOf(Periodo.Ano) }
    var e by remember { mutableStateOf<Estatisticas?>(null) }
    LaunchedEffect(periodo, estado.versao) {
        val fuso = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000L
        e = withContext(Dispatchers.IO) { runCatching { estado.bib?.estatisticas(desde(periodo), fuso, 10u) }.getOrNull() }
    }
    LazyColumn(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to acento.copy(alpha = 0.3f), 0.3f to cores.bg)), contentPadding = pad) {
        item(key = "topo") {
            Row(Modifier.windowInsetsPadding(WindowInsets.statusBars).height(comLetra(56.dp)).padding(horizontal = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
                BotaoIcone(Icones.arrowLeft, tr("Voltar")) { nav.voltar() }
                Texto(tr("Suas estatísticas"), Tokens.tipoHeadline)
            }
        }
        item(key = "periodo") {
            LazyRow(contentPadding = PaddingValues(horizontal = Tokens.x4, vertical = Tokens.x2), horizontalArrangement = Arrangement.spacedBy(Tokens.x2)) {
                items(Periodo.entries, key = { it }) { p -> Chip(p.rotulo, p == periodo) { periodo = p } }
            }
        }
        val x = e
        if (x == null) return@LazyColumn
        if (x.reproducoes == 0u) {
            item(key = "nada") { Vazio(Icones.chartBar, tr("Nada tocado neste período"), tr("Ouça algumas faixas até a metade e elas passam a contar aqui.")) }
            return@LazyColumn
        }
        item(key = "numeros") {
            Column(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x3)) {
                Texto("${x.ms.toLong() / 60_000}", Tokens.tipoDisplay, numeros = true)
                Texto(tr("minutos ouvidos"), Tokens.tipoCallout, cores.textMuted)
                Spacer(Modifier.height(Tokens.x4))
                val numeros = listOf(
                    "${x.reproducoes}" to tr("reproduções"),
                    "${x.faixasDistintas}" to tr("faixas únicas"),
                    "${x.diasSeguidos}" to if (x.diasSeguidos == 1u) tr("dia seguido") else tr("dias seguidos"),
                )
                // três lado a lado não cabem com a letra grande: sobravam só as reticências
                if (LocalDensity.current.fontScale > 1.3f) {
                    Column(verticalArrangement = Arrangement.spacedBy(Tokens.x3)) { for ((n, o) in numeros) Numero(n, o, Modifier.fillMaxWidth()) }
                } else {
                    Row(horizontalArrangement = Arrangement.spacedBy(Tokens.x3)) { for ((n, o) in numeros) Numero(n, o, Modifier.weight(1f)) }
                }
            }
        }
        ranking(tr("Seus artistas"), x.artistas) { k ->
            val i = c.artistaPorNome[k.chave]
            Triple(i?.let { c.capaDoArtista(c.artistas[it]) }, true) { i?.let { nav.abrir(Tela.Artista(c, it)) } }
        }
        ranking(tr("Seus álbuns"), x.albuns) { k ->
            val i = c.albuns.indices.firstOrNull { c.albuns[it].titulo == k.chave }
            Triple(i?.let { c.albuns[it].capa }, false) { i?.let { nav.abrir(Tela.Album(c, it)) } }
        }
        ranking(tr("Suas faixas"), x.faixas) { k ->
            val i = c.porCaminho[k.chave]
            Triple(i?.let { c.faixas[it].capa ?: c.albuns[c.faixas[it].album.toInt()].capa }, false) { i?.let { estado.tocador.tocar(c, listOf(it)) } }
        }
        item(key = "hora") {
            Grafico(tr("Quando você ouve"), x.porHora.map { it.toInt() }, (0..23).map { if (it % 6 == 0) "${it}h" else "" })
        }
        item(key = "dia") {
            Grafico(tr("Dias da semana"), x.porDia.map { it.toInt() }, listOf("D", "S", "T", "Q", "Q", "S", "S"))
        }
        item(key = "rodape") {
            Texto(
                tr("Conta uma reprodução quando a faixa toca até a metade (ou 4 minutos). Tudo fica no aparelho") +
                    (if (estado.pc.pareado && estado.prefs.enviarEstatisticas) tr(" e vai para o PC na sincronização; o que tocou no PC também entra aqui.") else "."),
                Tokens.tipoCaption,
                cores.textFaint,
                linhas = 3,
                modifier = Modifier.padding(Tokens.x4),
            )
        }
    }
}

@Composable
private fun Numero(valor: String, rotulo: String, m: Modifier) {
    Column(m.clip(RoundedCornerShape(Tokens.raioCard)).background(cores.surfaceRaised).padding(Tokens.x3)) {
        Texto(valor, Tokens.tipoTitle2, numeros = true)
        Texto(rotulo, Tokens.tipoCaption, cores.textMuted)
    }
}

private fun androidx.compose.foundation.lazy.LazyListScope.ranking(
    titulo: String,
    linhas: List<Contagem>,
    resolver: (Contagem) -> Triple<String?, Boolean, () -> Unit>,
) {
    if (linhas.isEmpty()) return
    item(key = "r-$titulo") { Texto(titulo, Tokens.tipoTitle2, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x6, bottom = Tokens.x2)) }
    val max = linhas.maxOf { it.vezes }.toFloat().coerceAtLeast(1f)
    itemsIndexed(linhas.take(5), key = { n, k -> "r-$titulo-$n-${k.chave}" }) { n, k ->
        val (capa, redonda, abrir) = resolver(k)
        val vezes = plural(k.vezes.toInt(), tr("vez"), tr("vezes"))
        val minutos = "${k.ms.toLong() / 60_000} min"
        // com letra grande a contagem ao lado comia o nome inteiro: ela desce, e a linha cresce o que precisar
        val embaixo = estado.letraGrande
        Row(
            Modifier.fillMaxWidth().then(if (embaixo) Modifier.heightIn(min = comLetra(64.dp)) else Modifier.height(comLetra(64.dp)))
                .toque(0.98f, k.nome, acao = abrir).padding(horizontal = Tokens.x4, vertical = if (embaixo) Tokens.x2 else 0.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Texto("${n + 1}", Tokens.tipoHeadline, if (n == 0) acentoTexto else cores.textMuted, numeros = true, modifier = Modifier.width(28.dp))
            Capa(capa, Modifier.size(48.dp), redonda = redonda, icone = if (redonda) Icones.userRound else Icones.disc3)
            Spacer(Modifier.width(Tokens.x3))
            Column(Modifier.weight(1f)) {
                Texto(k.nome, Tokens.tipoBody)
                Spacer(Modifier.height(4.dp))
                val f by animateFloatAsState(k.vezes.toFloat() / max, Tokens.smooth(), label = "barra")
                Box(Modifier.fillMaxWidth().height(4.dp).clip(RoundedCornerShape(2.dp)).background(cores.surfaceOverlay)) {
                    Box(Modifier.fillMaxWidth(f).fillMaxHeight().background(if (n == 0) acento else cores.textMuted))
                }
                if (embaixo) Texto("$vezes · $minutos", Tokens.tipoCaption, cores.textMuted, linhas = 2, numeros = true, modifier = Modifier.padding(top = 4.dp))
            }
            if (!embaixo) {
                Spacer(Modifier.width(Tokens.x3))
                Column(horizontalAlignment = Alignment.End) {
                    Texto(vezes, Tokens.tipoCaption, numeros = true)
                    Texto(minutos, Tokens.tipoMicro, cores.textFaint, numeros = true)
                }
            }
        }
    }
}

@Composable
private fun Grafico(titulo: String, valores: List<Int>, rotulos: List<String>) {
    val max = (valores.maxOrNull() ?: 0).coerceAtLeast(1)
    val pico = valores.indexOf(valores.maxOrNull() ?: 0)
    Column(Modifier.padding(horizontal = Tokens.x4).padding(top = Tokens.x6)) {
        Texto(titulo, Tokens.tipoTitle2)
        Spacer(Modifier.height(Tokens.x3))
        Row(Modifier.fillMaxWidth().height(120.dp), horizontalArrangement = Arrangement.spacedBy(3.dp), verticalAlignment = Alignment.Bottom) {
            for ((n, v) in valores.withIndex()) {
                val f by animateFloatAsState(v.toFloat() / max, Tokens.smooth(), label = "coluna")
                Box(
                    Modifier.weight(1f).fillMaxHeight(f.coerceAtLeast(0.02f)).clip(RoundedCornerShape(topStart = 3.dp, topEnd = 3.dp))
                        .background(if (n == pico) acento else cores.surfaceOverlay)
                )
            }
        }
        Spacer(Modifier.height(Tokens.x1))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(3.dp)) {
            // o rótulo ocupa também as colunas sem rótulo que vêm depois: numa só (24 horas), "12h" não cabe
            var n = 0
            while (n < rotulos.size) {
                val fim = (n + 1 until rotulos.size).firstOrNull { rotulos[it].isNotEmpty() } ?: rotulos.size
                Texto(rotulos[n], Tokens.tipoMicro, cores.textFaint, modifier = Modifier.weight((fim - n).toFloat()))
                n = fim
            }
        }
    }
}
