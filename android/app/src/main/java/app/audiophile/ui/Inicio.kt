package app.audiophile.ui

import app.audiophile.trChave
import app.audiophile.trf
import app.audiophile.tr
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.unit.dp
import app.audiophile.Colecao
import app.audiophile.estado
import app.audiophile.tema.Icones
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.LocalPaleta
import app.audiophile.tema.acento
import app.audiophile.tema.cores
import java.util.Calendar

private fun saudacao(): String =
    when (Calendar.getInstance().get(Calendar.HOUR_OF_DAY)) {
        in 5..11 -> tr("Bom dia")
        in 12..17 -> tr("Boa tarde")
        else -> tr("Boa noite")
    }

/** As seções fixas do Início, na ordem padrão (R7.4); o usuário reordena, esconde e põe da biblioteca (`pl:`, `ge:`, `ar:`). */
val PADRAO_INICIO = listOf("atalhos", "recentes", "do_pc", "seu_ano", "playlists", "adicionados", "artistas", "mais_tocados", "redescobrir", "hires", "generos", "resumo")

private val NOMES_INICIO = mapOf(
    "atalhos" to trChave("Atalhos"), "recentes" to trChave("Tocados recentemente"), "do_pc" to trChave("Chegou do PC"), "seu_ano" to trChave("Seu ano em música"),
    "playlists" to trChave("Suas playlists"), "adicionados" to trChave("Adicionados recentemente"), "artistas" to trChave("Seus artistas"), "mais_tocados" to trChave("Mais tocados"),
    "redescobrir" to trChave("Para redescobrir"), "hires" to trChave("Em alta resolução"), "generos" to trChave("Mais dos seus gêneros"), "resumo" to trChave("Números da coleção"),
)

/** A ordem guardada completada com as seções padrão que faltam (perto de onde ficam na ordem padrão). */
fun ordemInicio(guardada: List<String>): List<String> {
    val o = guardada.toMutableList()
    for ((i, k) in PADRAO_INICIO.withIndex()) {
        if (k in o) continue
        val antes = PADRAO_INICIO.take(i).lastOrNull { it in o }
        o.add(antes?.let { o.indexOf(it) + 1 } ?: 0, k)
    }
    return o
}

private fun filtroAceita(f: String, k: String) =
    when (f) {
        "albuns" -> k in setOf("recentes", "do_pc", "adicionados", "mais_tocados", "redescobrir", "hires", "generos") || k.startsWith("ge:") || k.startsWith("ar:")
        "artistas" -> k == "artistas" || k.startsWith("ar:")
        "playlists" -> k == "playlists" || k.startsWith("pl:")
        else -> true
    }

private fun nomeSecao(c: Colecao, k: String): String =
    when {
        k.startsWith("pl:") -> estado.playlists.firstOrNull { it.id.toString() == k.drop(3) }?.nome ?: tr("Playlist")
        k.startsWith("ge:") || k.startsWith("ar:") -> k.drop(3)
        else -> NOMES_INICIO[k]?.let { tr(it) } ?: k
    }

@Composable
fun TelaInicio(c: Colecao, nav: Navegacao, pad: PaddingValues) {
    val lista = rememberLazyListState()
    val p = estado.prefs
    var filtro by remember { mutableStateOf("tudo") }
    var personalizar by remember { mutableStateOf(false) }
    var menuSecao by remember { mutableStateOf<String?>(null) }
    val ordem = ordemInicio(p.inicioOrdem)
    LaunchedEffect(Unit) { if (!app.audiophile.Feedback.cartao) app.audiophile.Guia.talvezLembrar() }
    // um véu do acento no topo, que acompanha a capa que toca
    Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to acento.copy(alpha = 0.22f), 0.35f to cores.bg))) {
        LazyColumn(Modifier.fillMaxSize(), lista, contentPadding = pad) {
            item(key = "topo") {
                Row(
                    Modifier.windowInsetsPadding(WindowInsets.statusBars).fillMaxWidth().padding(start = Tokens.x4, end = Tokens.x4, top = Tokens.x5, bottom = Tokens.x1),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Texto(saudacao(), Tokens.tipoTitle1, modifier = Modifier.weight(1f))
                    SeloPc(nav)
                    BotaoIcone(Icones.slidersHorizontal, tr("Personalizar o Início")) { personalizar = true }
                    BotaoIcone(Icones.settings, tr("Configurações")) { nav.abrir(Tela.Configuracoes) }
                }
            }
            if (mostrarAvisoAtualizacao()) item(key = "atualizacao") { AvisoAtualizacao() }
            if (app.audiophile.Feedback.cartao) item(key = "opiniao") { CartaoOpiniao() }
            else if (app.audiophile.Guia.lembrete) item(key = "guia") { CartaoGuia(nav) }
            if (estado.varredura != null) item(key = "varrendo") { Varrendo() }
            if (c.vazia) {
                item(key = "vazio") { SemMusica() }
                return@LazyColumn
            }
            item(key = "pilulas") {
                LazyRow(contentPadding = PaddingValues(horizontal = Tokens.x4), horizontalArrangement = Arrangement.spacedBy(Tokens.x2), modifier = Modifier.padding(top = Tokens.x2)) {
                    items(listOf("tudo" to tr("Tudo"), "albuns" to tr("Álbuns"), "artistas" to tr("Artistas"), "playlists" to tr("Playlists"))) { (k, nome) -> Chip(nome, filtro == k) { filtro = k } }
                }
            }
            val segurar = { k: String -> { menuSecao = k } }
            for (k in ordem) {
                if (k in p.inicioOcultas || !filtroAceita(filtro, k)) continue
                secaoInicio(c, nav, k, segurar(k))
            }
            item(key = "personalizar") {
                Row(Modifier.fillMaxWidth().padding(top = Tokens.x6), horizontalArrangement = Arrangement.Center) {
                    Chip(tr("Personalizar o Início"), false) { personalizar = true }
                }
            }
        }
    }
    if (personalizar) FolhaPersonalizarInicio(c) { personalizar = false }
    menuSecao?.let { k ->
        Folha("MenuDaSecao", { menuSecao = null }) {
            Texto(nomeSecao(c, k), Tokens.tipoHeadline, modifier = Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2))
            LinhaMenu(Icones.pin, tr("Pôr no topo")) { p.inicioOrdem = listOf(k) + ordem.filter { it != k }; menuSecao = null }
            LinhaMenu(Icones.eyeOff, tr("Esconder do Início")) { p.inicioOcultas = p.inicioOcultas + k; menuSecao = null }
            if (':' in k) LinhaMenu(Icones.x, tr("Tirar do Início")) { p.inicioOrdem = ordem.filter { it != k }; menuSecao = null }
            LinhaMenu(Icones.slidersHorizontal, tr("Personalizar o Início")) { menuSecao = null; personalizar = true }
        }
    }
}

private fun LazyListScope.secaoInicio(c: Colecao, nav: Navegacao, k: String, segurar: () -> Unit) {
    when {
        k == "atalhos" -> item(key = "atalhos") { Atalhos(c, nav) }
        k == "recentes" -> prateleira(tr("Tocados recentemente"), c.albunsRecentes.take(12), segurar) { CartaoAlbum(c, it, 140.dp) { nav.abrir(Tela.Album(c, it)) } }
        k == "do_pc" -> {
            val doPc = c.albunsNovos.filter { c.albuns[it].faixas.firstOrNull()?.let { f -> c.faixas[f.toInt()].caminho.startsWith(estado.pastaSync) } == true }
            prateleira(tr("Chegou do PC"), doPc.take(16), segurar) { CartaoAlbum(c, it, 140.dp, "Do PC · ${c.albuns[it].artista}") { nav.abrir(Tela.Album(c, it)) } }
        }
        k == "seu_ano" -> item(key = "seu-ano") { CartaoSeuAno(nav) }
        k == "playlists" -> {
            val pls = estado.playlists
            if (pls.isNotEmpty()) {
                prateleira(tr("Suas playlists"), pls.indices.take(16).toList(), segurar) { i ->
                    val pl = pls[i]
                    CartaoPlaylist(c, pl.nome, pl.faixas, 140.dp) { nav.abrir(Tela.Playlist(pl.id)) }
                }
            }
        }
        k == "adicionados" -> prateleira(tr("Adicionados recentemente"), c.albunsNovos.take(16), segurar) { CartaoAlbum(c, it, 140.dp) { nav.abrir(Tela.Album(c, it)) } }
        k == "artistas" -> prateleira(tr("Seus artistas"), c.artistasPrincipais.take(16), segurar) { CartaoArtista(c, it, 120.dp) { nav.abrir(Tela.Artista(c, it)) } }
        k == "mais_tocados" -> prateleira(tr("Mais tocados"), c.albunsMaisTocados.take(16), segurar) {
            CartaoAlbum(c, it, 140.dp, plural(c.albuns[it].tocadas.toInt(), tr("vez"), tr("vezes"))) { nav.abrir(Tela.Album(c, it)) }
        }
        k == "redescobrir" -> prateleira(tr("Para redescobrir"), c.albunsEsquecidos.take(16), segurar) { CartaoAlbum(c, it, 140.dp) { nav.abrir(Tela.Album(c, it)) } }
        k == "hires" -> prateleira(tr("Em alta resolução"), c.albunsHiRes.take(16), segurar) { CartaoAlbum(c, it, 140.dp, c.albuns[it].qualidade) { nav.abrir(Tela.Album(c, it)) } }
        k == "generos" -> for (g in c.generosMaisOuvidos.take(3)) {
            // uma prateleira por gênero, dos três que você mais ouve
            val nome = c.info.generos[g].nome
            val albuns = c.info.generos[g].faixas.map { c.faixas[it.toInt()].album.toInt() }.distinct().sortedByDescending { c.albuns[it].tocadas }
            prateleira(trf("Mais de {nome}", "nome" to nome), albuns.take(16), segurar) { CartaoAlbum(c, it, 140.dp) { nav.abrir(Tela.Album(c, it)) } }
        }
        k == "resumo" -> item(key = "resumo") { Resumo(c) }
        k.startsWith("pl:") -> {
            val pl = estado.playlists.firstOrNull { it.id.toString() == k.drop(3) } ?: return
            val albuns = pl.faixas.mapNotNull { c.porCaminho[it]?.let { f -> c.faixas[f].album.toInt() } }.distinct()
            prateleira(pl.nome, albuns.take(16), segurar) { CartaoAlbum(c, it, 140.dp) { nav.abrir(Tela.Album(c, it)) } }
        }
        k.startsWith("ge:") -> {
            val g = c.info.generos.indexOfFirst { it.nome == k.drop(3) }
            if (g < 0) return
            val albuns = c.info.generos[g].faixas.map { c.faixas[it.toInt()].album.toInt() }.distinct()
            prateleira(k.drop(3), albuns.take(16), segurar) { CartaoAlbum(c, it, 140.dp) { nav.abrir(Tela.Album(c, it)) } }
        }
        k.startsWith("ar:") -> {
            val albuns = c.albuns.indices.filter { c.albuns[it].artista.equals(k.drop(3), ignoreCase = true) }
            prateleira(k.drop(3), albuns.take(16), segurar) { CartaoAlbum(c, it, 140.dp) { nav.abrir(Tela.Album(c, it)) } }
        }
    }
}

/** "Personalizar o Início": ligar e desligar, mudar a ordem e pôr seções da biblioteca. */
@Composable
private fun FolhaPersonalizarInicio(c: Colecao, aoFechar: () -> Unit) {
    val p = estado.prefs
    var adicionar by remember { mutableStateOf(false) }
    Folha("PersonalizarInicio", aoFechar, cheia = true) {
        Row(Modifier.fillMaxWidth().padding(horizontal = Tokens.x4, vertical = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
            Texto(tr("Personalizar o Início"), Tokens.tipoTitle2, modifier = Modifier.weight(1f))
            Chip(tr("Pronto"), true, aoFechar)
        }
        Texto(tr("Toque para mostrar ou esconder; as setas mudam a ordem."), Tokens.tipoCaption, cores.textMuted, modifier = Modifier.padding(horizontal = Tokens.x4))
        Spacer(Modifier.height(Tokens.x2))
        val ordem = ordemInicio(p.inicioOrdem)
        LazyColumn(Modifier.weight(1f, fill = false)) {
            items(ordem.size, key = { ordem[it] }) { n ->
                val k = ordem[n]
                val visivel = k !in p.inicioOcultas
                Row(Modifier.fillMaxWidth().height(comLetra(52.dp)).padding(horizontal = Tokens.x4), verticalAlignment = Alignment.CenterVertically) {
                    Icon(if (visivel) Icones.eye else Icones.eyeOff, null, Modifier.size(20.dp).toque(0.9f, if (visivel) tr("Esconder") else tr("Mostrar")) {
                        p.inicioOcultas = if (visivel) p.inicioOcultas + k else p.inicioOcultas - k
                    }, tint = if (visivel) acento else cores.textFaint)
                    Spacer(Modifier.width(Tokens.x3))
                    Texto(nomeSecao(c, k), Tokens.tipoBody, if (visivel) cores.text else cores.textFaint, modifier = Modifier.weight(1f))
                    if (n > 0) BotaoIcone(Icones.chevronUp, tr("Subir"), cores.textMuted, 20.dp) {
                        val l = ordem.toMutableList(); l.add(n - 1, l.removeAt(n)); p.inicioOrdem = l
                    }
                    if (n < ordem.lastIndex) BotaoIcone(Icones.chevronDown, tr("Descer"), cores.textMuted, 20.dp) {
                        val l = ordem.toMutableList(); l.add(n + 1, l.removeAt(n)); p.inicioOrdem = l
                    }
                    if (':' in k) BotaoIcone(Icones.x, tr("Tirar"), cores.textMuted, 20.dp) { p.inicioOrdem = ordem.filter { it != k } }
                }
            }
        }
        Row(Modifier.fillMaxWidth().padding(Tokens.x4), horizontalArrangement = Arrangement.Center) {
            Chip(tr("+ Adicionar da biblioteca"), false) { adicionar = true }
        }
    }
    if (adicionar) {
        val ordem = ordemInicio(p.inicioOrdem)
        val opcoes = buildList {
            estado.playlists.forEach { add(Triple("pl:${it.id}", it.nome, Icones.listMusic)) }
            c.generosMaisOuvidos.take(10).forEach { add(Triple("ge:${c.info.generos[it].nome}", c.info.generos[it].nome, Icones.tags)) }
            c.artistasPrincipais.take(10).forEach { add(Triple("ar:${c.info.artistas[it].nome}", c.info.artistas[it].nome, Icones.userRound)) }
        }.filter { it.first !in ordem }
        Folha("AdicionarSecao", { adicionar = false }) {
            Texto(tr("Adicionar ao Início"), Tokens.tipoHeadline, modifier = Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2))
            if (opcoes.isEmpty()) Texto(tr("Tudo da biblioteca já está no Início."), Tokens.tipoCallout, cores.textMuted, modifier = Modifier.padding(Tokens.x4))
            LazyColumn {
                items(opcoes.size) { i ->
                    val (k, nome, icone) = opcoes[i]
                    LinhaMenu(icone, nome) { p.inicioOrdem = listOf(ordem.first(), k) + ordem.drop(1); adicionar = false }
                }
            }
        }
    }
}

/** Uma linha de menu numa folha: ícone e texto. */
@Composable
fun LinhaMenu(icone: androidx.compose.ui.graphics.vector.ImageVector, texto: String, acao: () -> Unit) {
    Row(Modifier.fillMaxWidth().height(comLetra(52.dp)).toque(0.98f, texto, acao = acao).padding(horizontal = Tokens.x4), verticalAlignment = Alignment.CenterVertically) {
        Icon(icone, null, Modifier.size(22.dp), tint = cores.textMuted)
        Spacer(Modifier.width(Tokens.x4))
        Texto(texto, Tokens.tipoBody)
    }
}

/** A grade de atalhos do topo (2 colunas), como no Spotify: o que você ouviu por último e as amadas. */
@Composable
private fun Atalhos(c: Colecao, nav: Navegacao) {
    val albuns = (c.albunsRecentes + c.albunsNovos).distinct().take(if (c.amadas.isEmpty()) 7 else 6)
    data class Item(val titulo: String, val capa: String?, val amadas: Boolean, val descobrir: Boolean = false, val abrir: () -> Unit)
    val itens = buildList {
        // 1.0.1: o Descobrir mora aqui, num botão quadrado, e não mais numa aba
        add(Item(tr("Descobrir"), null, false, descobrir = true) { nav.abrir(Tela.Descobrir) })
        if (c.amadas.isNotEmpty()) add(Item(tr("Faixas amadas"), null, true) { nav.abrir(Tela.Amadas) })
        albuns.forEach { i -> add(Item(c.albuns[i].titulo, c.albuns[i].capa, false) { nav.abrir(Tela.Album(c, i)) }) }
    }
    Column(Modifier.padding(horizontal = Tokens.x4).padding(top = Tokens.x3), verticalArrangement = Arrangement.spacedBy(Tokens.x2)) {
        for (par in itens.chunked(2)) {
            Row(horizontalArrangement = Arrangement.spacedBy(Tokens.x2)) {
                for (it in par) {
                    Row(
                        Modifier.weight(1f).height(comLetra(56.dp)).clip(RoundedCornerShape(Tokens.raioSmall)).background(cores.surfaceOverlay).toque(0.97f, it.titulo, acao = it.abrir),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        when {
                            it.descobrir -> CapaDescobrir(Modifier.size(56.dp))
                            it.amadas -> CapaAmadas(Modifier.size(56.dp))
                            else -> Capa(it.capa, Modifier.size(56.dp), raio = 0.dp)
                        }
                        Spacer(Modifier.width(Tokens.x2))
                        Texto(it.titulo, Tokens.tipoCaption, peso = 600, linhas = 2, modifier = Modifier.padding(end = Tokens.x2))
                    }
                }
                if (par.size == 1) Spacer(Modifier.weight(1f))
            }
        }
    }
}

/** O botão do Descobrir: o acento em degradê com a bússola. */
@Composable
fun CapaDescobrir(modifier: Modifier) {
    Box(
        modifier.background(Brush.linearGradient(listOf(cores.surfaceRaised, acento.copy(alpha = 0.55f), acento))),
        contentAlignment = Alignment.Center,
    ) {
        Icon(Icones.compass, null, Modifier.fillMaxWidth(0.42f), tint = androidx.compose.ui.graphics.Color.White)
    }
}

/** A "capa" das faixas amadas: o acento em degradê com um coração. */
@Composable
fun CapaAmadas(modifier: Modifier) {
    Box(
        modifier.background(Brush.linearGradient(listOf(acento, acento.copy(alpha = 0.45f), cores.surfaceRaised))),
        contentAlignment = Alignment.Center,
    ) {
        Icon(Icones.heartFill, null, Modifier.fillMaxWidth(0.4f), tint = androidx.compose.ui.graphics.Color.White)
    }
}

@Composable
private fun Resumo(c: Colecao) {
    val hiRes = c.albunsHiRes.size
    Column(Modifier.fillMaxWidth().padding(Tokens.x4).padding(top = Tokens.x6), horizontalAlignment = Alignment.CenterHorizontally) {
        Texto(
            "${plural(c.albuns.size, tr("álbum"), tr("álbuns"))} · ${plural(c.faixas.size, tr("faixa"), tr("faixas"))} · ${duracaoLonga(c.duracaoTotalMs)}",
            Tokens.tipoCaption,
            cores.textFaint,
            numeros = true,
        )
        if (hiRes > 0) Texto(if (estado.prefs.pcOuve) trf("{hiRes} em alta resolução", "hiRes" to hiRes) else trf("{hiRes} em alta resolução · tudo no aparelho, sem internet", "hiRes" to hiRes), Tokens.tipoCaption, cores.textFaint)
    }
}

@Composable
fun Varrendo() {
    val v = estado.varredura ?: return
    val texto =
        when {
            v.total > 0 -> trf("Lendo a sua música · {feitos} de {total}", "feitos" to v.feitos, "total" to v.total)
            v.feitos > 0 -> trf("Procurando música no aparelho · {n} arquivos até agora", "n" to v.feitos)
            else -> tr("Procurando música no aparelho…")
        }
    Column(Modifier.fillMaxWidth().padding(horizontal = Tokens.x4, vertical = Tokens.x3)) {
        Texto(texto, Tokens.tipoCaption, cores.textMuted, numeros = true)
        Spacer(Modifier.height(Tokens.x2))
        val frac = if (v.total > 0) v.feitos.toFloat() / v.total else 0f
        Box(Modifier.fillMaxWidth().height(3.dp).clip(RoundedCornerShape(2.dp)).background(cores.surfaceOverlay)) {
            Box(Modifier.fillMaxWidth(frac).height(3.dp).background(acento))
        }
    }
}

@Composable
fun SemMusica() {
    if (!estado.permissao) {
        Vazio(
            Icones.music,
            tr("Sua música, sem anúncios e sem internet"),
            tr("O Audiophile toca os arquivos que estão no aparelho, na qualidade original. Deixe ele ler a pasta Música."),
            tr("Permitir acesso"),
        ) { estado.pedirPermissao() }
    } else if (estado.varredura == null) {
        Vazio(
            Icones.folderOpen,
            tr("Nenhuma música por aqui ainda"),
            tr("Copie músicas para a pasta Música do aparelho, ou pareie com o PC para trazer a sua coleção."),
            tr("Procurar de novo"),
        ) { estado.varrer() }
    }
}

/** O selo do PC no topo do Início: some sem PC; a cor diz se está conectado. */
@Composable
private fun SeloPc(nav: Navegacao) {
    val pc = estado.pc
    if (!pc.pareado) return
    val cor =
        when (pc.ligacao) {
            app.audiophile.Ligacao.Ok -> Tokens.tomOk
            app.audiophile.Ligacao.Pendente, app.audiophile.Ligacao.Conectando -> Tokens.tomWarn
            else -> Tokens.tomError
        }
    Box(Modifier.size(Tokens.alvoMin).toque(0.9f, trf("PC: {rotulo}", "rotulo" to pc.ligacao.rotulo)) { nav.irPc() }, contentAlignment = Alignment.Center) {
        Icon(Icones.monitor, trf("PC: {rotulo}", "rotulo" to pc.ligacao.rotulo), Modifier.size(22.dp), tint = cores.text)
        Box(Modifier.align(Alignment.TopEnd).padding(top = 12.dp, end = 10.dp).size(8.dp).clip(androidx.compose.foundation.shape.CircleShape).background(cor))
    }
}

/** O cartão "Seu ano em música" (o Wrapped, mas o ano todo e só no aparelho). */
@Composable
private fun CartaoSeuAno(nav: Navegacao) {
    val ano = Calendar.getInstance().get(Calendar.YEAR)
    // o degradê vai para o lado contrário da tinta: o texto se lê em qualquer tema e com qualquer acento
    val tinta = LocalPaleta.current.sobreAcento
    val longe = androidx.compose.ui.graphics.lerp(acento, if (tinta == androidx.compose.ui.graphics.Color.White) androidx.compose.ui.graphics.Color.Black else androidx.compose.ui.graphics.Color.White, 0.35f)
    Row(
        Modifier.padding(horizontal = Tokens.x4).padding(top = Tokens.x6).fillMaxWidth().height(comLetra(88.dp))
            .clip(RoundedCornerShape(Tokens.raioCard))
            .background(Brush.linearGradient(listOf(acento, longe)))
            .toque(0.98f, tr("Abrir suas estatísticas")) { nav.abrir(Tela.Estatisticas) }
            .padding(horizontal = Tokens.x4),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Texto(trf("Seu {ano} em música", "ano" to ano), Tokens.tipoHeadline, tinta)
            Texto(tr("O que, quanto e quando você ouviu"), Tokens.tipoCaption, tinta)
        }
        Icon(Icones.chartBar, null, Modifier.size(28.dp), tint = tinta)
    }
}
