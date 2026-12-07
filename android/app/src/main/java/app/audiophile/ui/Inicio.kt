package app.audiophile.ui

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
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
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
import app.audiophile.tema.acento
import app.audiophile.tema.cores
import java.util.Calendar

private fun saudacao(): String =
    when (Calendar.getInstance().get(Calendar.HOUR_OF_DAY)) {
        in 5..11 -> "Bom dia"
        in 12..17 -> "Boa tarde"
        else -> "Boa noite"
    }

@Composable
fun TelaInicio(c: Colecao, nav: Navegacao, pad: PaddingValues) {
    val lista = rememberLazyListState()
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
                    BotaoIcone(Icones.chartBar, "Suas estatísticas") { nav.abrir(Tela.Estatisticas) }
                    BotaoIcone(Icones.settings, "Configurações") { nav.abrir(Tela.Configuracoes) }
                }
            }
            if (estado.varredura != null) item(key = "varrendo") { Varrendo() }
            if (c.vazia) {
                item(key = "vazio") { SemMusica() }
                return@LazyColumn
            }
            item(key = "atalhos") { Atalhos(c, nav) }
            prateleira("Tocados recentemente", c.albunsRecentes.take(12)) { CartaoAlbum(c, it, 140.dp) { nav.abrir(Tela.Album(it)) } }
            val doPc = c.albunsNovos.filter { c.albuns[it].faixas.firstOrNull()?.let { f -> c.faixas[f.toInt()].caminho.startsWith(estado.pastaSync) } == true }
            prateleira("Chegou do PC", doPc.take(16)) { CartaoAlbum(c, it, 140.dp, "Do PC · ${c.albuns[it].artista}") { nav.abrir(Tela.Album(it)) } }
            item(key = "seu-ano") { CartaoSeuAno(nav) }
            prateleira("Adicionados recentemente", c.albunsNovos.take(16)) { CartaoAlbum(c, it, 140.dp) { nav.abrir(Tela.Album(it)) } }
            prateleira("Seus artistas", c.artistasPrincipais.take(16)) { CartaoArtista(c, it, 120.dp) { nav.abrir(Tela.Artista(it)) } }
            prateleira("Mais tocados", c.albunsMaisTocados.take(16)) {
                CartaoAlbum(c, it, 140.dp, plural(c.albuns[it].tocadas.toInt(), "vez", "vezes")) { nav.abrir(Tela.Album(it)) }
            }
            prateleira("Para redescobrir", c.albunsEsquecidos.take(16)) { CartaoAlbum(c, it, 140.dp) { nav.abrir(Tela.Album(it)) } }
            prateleira("Em alta resolução", c.albunsHiRes.take(16)) {
                CartaoAlbum(c, it, 140.dp, c.albuns[it].qualidade) { nav.abrir(Tela.Album(it)) }
            }
            // uma prateleira por gênero, dos três que você mais ouve
            for (g in c.generosMaisOuvidos.take(3)) {
                val nome = c.info.generos[g].nome
                val albuns = c.info.generos[g].faixas.map { c.faixas[it.toInt()].album.toInt() }.distinct().sortedByDescending { c.albuns[it].tocadas }
                prateleira("Mais de $nome", albuns.take(16)) { CartaoAlbum(c, it, 140.dp) { nav.abrir(Tela.Album(it)) } }
            }
            item(key = "resumo") { Resumo(c) }
        }
    }
}

/** A grade de atalhos do topo (2 colunas), como no Spotify: o que você ouviu por último e as amadas. */
@Composable
private fun Atalhos(c: Colecao, nav: Navegacao) {
    val albuns = (c.albunsRecentes + c.albunsNovos).distinct().take(if (c.amadas.isEmpty()) 8 else 7)
    data class Item(val titulo: String, val capa: String?, val amadas: Boolean, val abrir: () -> Unit)
    val itens = buildList {
        if (c.amadas.isNotEmpty()) add(Item("Faixas amadas", null, true) { nav.abrir(Tela.Amadas) })
        albuns.forEach { i -> add(Item(c.albuns[i].titulo, c.albuns[i].capa, false) { nav.abrir(Tela.Album(i)) }) }
    }
    Column(Modifier.padding(horizontal = Tokens.x4).padding(top = Tokens.x3), verticalArrangement = Arrangement.spacedBy(Tokens.x2)) {
        for (par in itens.chunked(2)) {
            Row(horizontalArrangement = Arrangement.spacedBy(Tokens.x2)) {
                for (it in par) {
                    Row(
                        Modifier.weight(1f).height(56.dp).clip(RoundedCornerShape(Tokens.raioSmall)).background(cores.surfaceOverlay).toque(0.97f, it.titulo, acao = it.abrir),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (it.amadas) CapaAmadas(Modifier.size(56.dp)) else Capa(it.capa, Modifier.size(56.dp), raio = 0.dp)
                        Spacer(Modifier.width(Tokens.x2))
                        Texto(it.titulo, Tokens.tipoCaption, peso = 600, linhas = 2, modifier = Modifier.padding(end = Tokens.x2))
                    }
                }
                if (par.size == 1) Spacer(Modifier.weight(1f))
            }
        }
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
            "${plural(c.albuns.size, "álbum", "álbuns")} · ${plural(c.faixas.size, "faixa", "faixas")} · ${duracaoLonga(c.duracaoTotalMs)}",
            Tokens.tipoCaption,
            cores.textFaint,
            numeros = true,
        )
        if (hiRes > 0) Texto("$hiRes em alta resolução · tudo no aparelho, sem internet", Tokens.tipoCaption, cores.textFaint)
    }
}

@Composable
fun Varrendo() {
    val v = estado.varredura ?: return
    val texto =
        if (v.total > 0) "Lendo a sua música · ${v.feitos} de ${v.total}" else "Procurando música no aparelho…"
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
            "Sua música, sem anúncios e sem internet",
            "O Audiophile toca os arquivos que estão no aparelho, na qualidade original. Deixe ele ler a pasta Música.",
            "Permitir acesso",
        ) { estado.pedirPermissao() }
    } else if (estado.varredura == null) {
        Vazio(
            Icones.folderOpen,
            "Nenhuma música por aqui ainda",
            "Copie músicas para a pasta Música do aparelho, ou pareie com o PC para trazer a sua coleção.",
            "Procurar de novo",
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
    Box(Modifier.size(Tokens.alvoMin).toque(0.9f, "PC: ${pc.ligacao.rotulo}") { nav.ir(Aba.Pc) }, contentAlignment = Alignment.Center) {
        Icon(Icones.monitor, "PC: ${pc.ligacao.rotulo}", Modifier.size(22.dp), tint = cores.text)
        Box(Modifier.align(Alignment.TopEnd).padding(top = 12.dp, end = 10.dp).size(8.dp).clip(androidx.compose.foundation.shape.CircleShape).background(cor))
    }
}

/** O cartão "Seu ano em música" (o Wrapped, mas o ano todo e só no aparelho). */
@Composable
private fun CartaoSeuAno(nav: Navegacao) {
    val ano = Calendar.getInstance().get(Calendar.YEAR)
    Row(
        Modifier.padding(horizontal = Tokens.x4).padding(top = Tokens.x6).fillMaxWidth().height(88.dp)
            .clip(RoundedCornerShape(Tokens.raioCard))
            .background(Brush.linearGradient(listOf(acento, acento.copy(alpha = 0.35f), cores.surfaceRaised)))
            .toque(0.98f, "Abrir suas estatísticas") { nav.abrir(Tela.Estatisticas) }
            .padding(horizontal = Tokens.x4),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Texto("Seu $ano em música", Tokens.tipoHeadline, androidx.compose.ui.graphics.Color.White)
            Texto("O que, quanto e quando você ouviu", Tokens.tipoCaption, androidx.compose.ui.graphics.Color.White.copy(alpha = 0.8f))
        }
        Icon(Icones.chartBar, null, Modifier.size(28.dp), tint = androidx.compose.ui.graphics.Color.White)
    }
}
