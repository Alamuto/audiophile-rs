package app.audiophile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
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
import androidx.compose.ui.unit.dp
import app.audiophile.estado
import app.audiophile.mensagemRemota
import app.audiophile.runCatching
import app.audiophile.semRepetir
import app.audiophile.tema.Icones
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.acentoTexto
import app.audiophile.tema.cores
import app.audiophile.tr
import app.audiophile.trf
import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject
import uniffi.audiophile_nucleo.estados

/** Como ordenar as fontes encontradas (o PC manda do melhor para o pior pela nota dele). */
private enum class OrdemFontes(val rotulo: () -> String) {
    Nota({ tr("Melhor nota") }),
    Qualidade({ tr("Qualidade") }),
    Rapidez({ tr("Mais rápida") }),
    Completa({ tr("Mais faixas") }),
    Tamanho({ tr("Menor") }),
}

private fun ordenar(c: List<JSONObject>, o: OrdemFontes): List<JSONObject> =
    when (o) {
        OrdemFontes.Nota -> c
        OrdemFontes.Qualidade -> c.sortedWith(compareByDescending<JSONObject> { it.optInt("bits") }.thenByDescending { it.optInt("taxa") }.thenByDescending { it.optDouble("nota", 0.0) })
        // vaga livre primeiro, depois a menor fila, depois a maior velocidade
        OrdemFontes.Rapidez ->
            c.sortedWith(
                compareByDescending<JSONObject> { it.optJSONObject("fonte")?.optBoolean("vaga_livre") == true }
                    .thenBy { it.optJSONObject("fonte")?.optInt("fila") ?: Int.MAX_VALUE }
                    .thenByDescending { it.optJSONObject("fonte")?.optDouble("velocidade", 0.0) ?: 0.0 },
            )
        OrdemFontes.Completa -> c.sortedWith(compareByDescending<JSONObject> { it.optInt("faixas") }.thenByDescending { it.optDouble("nota", 0.0) })
        OrdemFontes.Tamanho -> c.sortedBy { it.optDouble("tamanho_mb", 0.0) }
    }

private val finais = setOf("pronto", "concluido", "no_celular", "cancelado", "erro", "sem_resultado", "na_wishlist")

/**
 * Um pedido no PC, ao vivo: estado, andamento, aviso de qualidade e, quando há escolha, os candidatos
 * com a nota, a confiança e a fonte de cada um (o que o PC mostra, aqui no bolso).
 */
@Composable
fun TelaPedido(id: String, nav: Navegacao, pad: PaddingValues) {
    val pc = estado.pc
    var p by remember { mutableStateOf<JSONObject?>(pc.pedidos.firstOrNull { it.optString("id") == id }) }
    var erro by remember { mutableStateOf<String?>(null) }
    var ordem by remember { mutableStateOf(OrdemFontes.Nota) }
    LaunchedEffect(id) {
        while (true) {
            val r = runCatching { pc.busca(id) }
            r.onSuccess {
                p = it
                erro = null
            }
            r.onFailure { erro = mensagemRemota(it) ?: tr("O PC não respondeu") }
            val est = p?.optString("state")
            delay(if (est == "buscando" || est == "baixando") 1500 else 4000)
        }
    }
    val x = p
    val est = x?.optString("state") ?: ""
    val tom = remember(est) { runCatching { estados().firstOrNull { it.nome == est }?.tom }.getOrNull() }
    val cor = if (estado.prefs.pcOuve && est in PRONTOS_NO_PC) Tokens.tomOk else corDoTom(tom)
    val candidatos = ordenar(x?.optJSONArray("candidates")?.let { a -> List(a.length()) { a.getJSONObject(it) } }?.semRepetir { it.optString("id") } ?: emptyList(), ordem)

    LazyColumn(Modifier.fillMaxSize().background(cores.bg), contentPadding = pad) {
        item(key = "topo") {
            Row(Modifier.windowInsetsPadding(WindowInsets.statusBars).height(comLetra(56.dp)).padding(horizontal = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
                BotaoIcone(Icones.arrowLeft, tr("Voltar")) { nav.voltar() }
                Texto(tr("Pedido"), Tokens.tipoHeadline)
            }
        }
        if (x == null) {
            item(key = "carregando") { Texto(erro ?: tr("Lendo o pedido no PC…"), Tokens.tipoCallout, cores.textMuted, modifier = Modifier.padding(Tokens.x4)) }
            return@LazyColumn
        }
        item(key = "cabeca") {
            Column(Modifier.padding(horizontal = Tokens.x4)) {
                Texto(x.optString("title").ifBlank { x.optString("query") }, Tokens.tipoTitle1, linhas = 3)
                Spacer(Modifier.height(Tokens.x2))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(10.dp).clip(CircleShape).background(cor))
                    Spacer(Modifier.width(Tokens.x2))
                    Texto(if (estado.prefs.pcOuve && est in PRONTOS_NO_PC) tr("Pronto para ouvir") else app.audiophile.traduzirMensagem(x.optString("label")), Tokens.tipoCallout, cor, peso = 600)
                    if (est == "buscando") Texto(tr(" · procurando no Soulseek"), Tokens.tipoCallout, cores.textMuted)
                }
                x.optString("error").takeIf { it.isNotBlank() && it != "null" }?.let { Texto(it, Tokens.tipoCallout, Tokens.tomError, linhas = 4, modifier = Modifier.padding(top = Tokens.x2)) }
                x.optJSONObject("quality_warning")?.let { q ->
                    Row(Modifier.padding(top = Tokens.x3).clip(RoundedCornerShape(Tokens.raioSmall)).background(Tokens.tomWarn.copy(alpha = 0.15f)).padding(Tokens.x3), verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icones.circleAlert, null, Modifier.size(18.dp), tint = Tokens.tomWarn)
                        Spacer(Modifier.width(Tokens.x2))
                        Texto(q.optString("label").ifBlank { tr("Qualidade suspeita no espectro") }, Tokens.tipoCaption, linhas = 3)
                    }
                }
                x.optJSONObject("progress")?.let { g ->
                    val total = g.optLong("total")
                    Spacer(Modifier.height(Tokens.x3))
                    val vel = g.optLong("speed")
                    Texto(
                        trf("{a} de {b} arquivos", "a" to g.optInt("files_done"), "b" to g.optInt("files")) + " · ${"%.1f".format(g.optLong("bytes") / 1_048_576.0)} de ${"%.1f".format(total / 1_048_576.0)} MB" +
                            (if (vel > 0) " · ${"%.0f".format(vel / 1024.0)} KB/s" else ""),
                        Tokens.tipoCaption,
                        cores.textMuted,
                        numeros = true,
                    )
                    Box(Modifier.padding(top = Tokens.x1).fillMaxWidth().height(4.dp).clip(CircleShape).background(cores.surfaceOverlay)) {
                        if (total > 0) Box(Modifier.fillMaxWidth((g.optLong("bytes").toFloat() / total).coerceIn(0f, 1f)).fillMaxHeight().background(cor))
                    }
                }
            }
        }
        // o que chegou, para tocar daqui sem baixar
        val c = estado.colecao
        val faixas = x.optJSONArray("faixas")?.let { a -> List(a.length()) { a.getString(it) } } ?: emptyList()
        val aqui = if (c == null) emptyList() else faixas.mapNotNull { c.porCaminho[app.audiophile.Streaming.PREFIXO + it] }.sortedWith(compareBy({ c.faixas[it].disco }, { c.faixas[it].numero }))
        if (estado.prefs.pcOuve && faixas.isNotEmpty()) {
            item(key = "ouvir") {
                Column(Modifier.padding(horizontal = Tokens.x4).padding(top = Tokens.x4)) {
                    if (aqui.isNotEmpty()) BotaoGrande(Icones.play, tr("Tocar"), true) { c?.let { estado.tocador.tocar(it, aqui, 0, de = app.audiophile.Origem(tr("Tocando do pedido"), x.optString("title"))) } }
                    else Texto(tr("Chegou no PC. As faixas aparecem aqui em instantes."), Tokens.tipoCaption, cores.textMuted, linhas = 2)
                }
            }
        }
        if (estado.prefs.pcOuve && est !in setOf("cancelado", "erro", "no_celular") && x.has("no_celular")) {
            item(key = "no-celular") {
                Column(Modifier.padding(horizontal = Tokens.x4).padding(top = Tokens.x3)) {
                    LinhaChave(tr("Baixar no celular também"), x.optBoolean("no_celular")) { v ->
                        p = JSONObject(x.toString()).put("no_celular", v)
                        pc.pedidoNoCelular(id, v)
                    }
                }
            }
        }
        item(key = "acoes") {
            FlowRow(Modifier.padding(Tokens.x4), horizontalArrangement = Arrangement.spacedBy(Tokens.x2), verticalArrangement = Arrangement.spacedBy(Tokens.x2)) {
                if (est !in finais) Chip(tr("Cancelar"), false) { pc.acaoPedido("cancelar", id, tr("Pedido cancelado")) }
                if (est in setOf("erro", "sem_resultado", "cancelado")) Chip(tr("Tentar de novo"), true) { pc.acaoPedido("tentar_de_novo", id, tr("Tentando de novo")) }
                if (est == "quarentena") Chip(tr("Aceitar assim mesmo"), true) { pc.acaoPedido("aceitar_quarentena", id, tr("Aceito")) }
                if (est == "sem_resultado") Chip(tr("Lista de desejos"), false) { pc.acaoPedido("para_wishlist", id, tr("Na lista de desejos: o PC tenta de tempos em tempos")) }
                if (est in setOf("baixando", "na_fila")) Chip(tr("Trocar a fonte"), false) { pc.acaoPedido("trocar_fonte", id, tr("Procurando outra fonte")) }
            }
        }
        if (candidatos.isNotEmpty()) {
            item(key = "cand-t") {
                Texto(
                    if (est == "escolhendo" || est == "buscando") tr("Escolha a fonte") else tr("Fontes encontradas"),
                    Tokens.tipoTitle2,
                    modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x2, bottom = Tokens.x2),
                )
            }
            item(key = "cand-ordem") {
                Row(
                    Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Tokens.x4, vertical = Tokens.x1),
                    horizontalArrangement = Arrangement.spacedBy(Tokens.x2),
                ) {
                    OrdemFontes.entries.forEach { o -> Chip(o.rotulo(), o == ordem) { ordem = o } }
                }
            }
            items(candidatos, key = { "c" + it.optString("id") }) { k -> Candidato(k, est == "escolhendo" || est == "buscando") { pc.escolher(id, k.optString("id")) } }
        } else if (est == "buscando") {
            item(key = "procurando") { Texto(tr("Os resultados aparecem aqui conforme chegam."), Tokens.tipoCallout, cores.textMuted, modifier = Modifier.padding(Tokens.x4)) }
        }
    }
}

@Composable
private fun Candidato(k: JSONObject, escolher: Boolean, aoEscolher: () -> Unit) {
    val conf = k.optString("confianca")
    val corConf = when (conf) { "alta" -> Tokens.tomOk; "media" -> Tokens.tomWarn; else -> Tokens.tomError }
    Column(
        Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x1).fillMaxWidth().clip(RoundedCornerShape(Tokens.raioCard)).background(cores.surfaceRaised)
            .then(if (escolher) Modifier.toque(0.98f, tr("Escolher esta fonte"), alvo = app.audiophile.cod("fonte", k.optString("id")), acao = aoEscolher) else Modifier)
            .padding(Tokens.x3)
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                val ano = k.optInt("ano").takeIf { it > 0 }?.let { " ($it)" } ?: ""
                Texto(k.optString("album") + ano, Tokens.tipoBody, peso = 600, linhas = 2)
                Texto(k.optString("artista"), Tokens.tipoCaption, cores.textMuted)
            }
            Column(horizontalAlignment = Alignment.End) {
                Texto("%.0f".format(k.optDouble("nota", 0.0)), Tokens.tipoTitle2, acentoTexto, numeros = true)
                Texto(trf("confiança {conf}", "conf" to conf), Tokens.tipoMicro, corConf)
            }
        }
        Spacer(Modifier.height(Tokens.x2))
        Row(horizontalArrangement = Arrangement.spacedBy(Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
            val bits = k.optInt("bits")
            val taxa = k.optInt("taxa")
            val q = listOfNotNull(k.optString("formato").uppercase().ifBlank { null }, if (bits > 0 && taxa > 0) "$bits/${taxa / 1000}" else null).joinToString(" ")
            Etiqueta(q, destaque = bits > 16)
            val f = k.optInt("faixas")
            val esp = k.optInt("faixas_esperadas")
            Texto(if (esp > 0) trf("{f} de {esp} faixas", "f" to f, "esp" to esp) else plural(f, tr("faixa"), tr("faixas")), Tokens.tipoCaption, cores.textMuted, numeros = true)
            Texto("${"%.0f".format(k.optDouble("tamanho_mb", 0.0))} MB", Tokens.tipoCaption, cores.textMuted, numeros = true)
            if (k.optBoolean("na_colecao")) Etiqueta(tr("já tem"))
        }
        k.optJSONObject("fonte")?.let { s ->
            Spacer(Modifier.height(Tokens.x1))
            val vaga = if (s.optBoolean("vaga_livre")) tr("vaga livre") else trf("fila {n}", "n" to s.optInt("fila"))
            Texto("${s.optString("usuario")} · $vaga · ${"%.0f".format(s.optDouble("velocidade", 0.0) / 1024)} KB/s", Tokens.tipoMicro, cores.textFaint, numeros = true)
        }
        val avisos = k.optJSONArray("avisos") ?: JSONArray()
        for (n in 0 until avisos.length()) {
            Texto("· " + avisos.optString(n), Tokens.tipoCaption, Tokens.tomWarn, linhas = 2)
        }
    }
}

/** O que falta de um artista (MusicBrainz, consultado pelo PC), com "pedir" em cada álbum. */
@Composable
fun TelaFaltando(artista: String, nav: Navegacao, pad: PaddingValues) {
    val pc = estado.pc
    var r by remember { mutableStateOf<JSONObject?>(null) }
    var erro by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(artista) {
        runCatching { pc.chamar(JSONObject().put("op", "faltando").put("artista", artista)) }
            .onSuccess { r = it }
            .onFailure { erro = mensagemRemota(it) ?: tr("O PC não respondeu") }
    }
    val albuns = r?.optJSONArray("albums")?.let { a -> List(a.length()) { a.getJSONObject(it) } }?.semRepetir { it.optString("mbid") + it.optString("title") }
    LazyColumn(Modifier.fillMaxSize().background(cores.bg), contentPadding = pad) {
        item(key = "topo") {
            Row(Modifier.windowInsetsPadding(WindowInsets.statusBars).height(comLetra(56.dp)).padding(horizontal = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
                BotaoIcone(Icones.arrowLeft, tr("Voltar")) { nav.voltar() }
                Texto(trf("O que falta de {artista}", "artista" to artista), Tokens.tipoHeadline)
            }
        }
        when {
            erro != null -> item(key = "erro") { Texto(erro!!, Tokens.tipoCallout, Tokens.tomError, linhas = 3, modifier = Modifier.padding(Tokens.x4)) }
            albuns == null -> item(key = "carregando") { Texto(tr("O PC está consultando o MusicBrainz…"), Tokens.tipoCallout, cores.textMuted, modifier = Modifier.padding(Tokens.x4)) }
            albuns.isEmpty() -> item(key = "nada") { Vazio(Icones.check, tr("Você tem a discografia toda"), trf("Nenhum álbum de estúdio de {artista} falta na coleção do PC.", "artista" to artista)) }
            else ->
                items(albuns, key = { "m" + it.optString("mbid") + it.optString("title") }) { a ->
                    Row(Modifier.fillMaxWidth().padding(horizontal = Tokens.x4, vertical = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Texto(a.optString("title"), Tokens.tipoBody)
                            a.optInt("year").takeIf { it > 0 }?.let { Texto("$it", Tokens.tipoCaption, cores.textMuted) }
                        }
                        Chip(tr("Pedir"), false) { pc.pedir("$artista ${a.optString("title")}", "album") }
                    }
                }
        }
    }
}
