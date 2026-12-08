package app.audiophile.ui

import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import app.audiophile.Colecao
import app.audiophile.Origem
import app.audiophile.estado
import app.audiophile.tema.Icones
import app.audiophile.tema.LocalPaleta
import app.audiophile.tema.Tato
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.cores
import app.audiophile.tema.estilo
import app.audiophile.tema.tato
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.audiophile_nucleo.InfoTocar

/** Abre a folha de ações de uma faixa (toque longo nas listas, "..." no player). */
fun acoesDaFaixa(c: Colecao, i: Int) {
    Ui.acoes = Alvo.Faixa(c.faixas[i].caminho)
}

private class Acao(val icone: ImageVector, val rotulo: String, val fazer: () -> Unit)

/**
 * A folha de ações, como a do Spotify: cabeçalho com a capa, depois as ações. A mais: "pedir versão
 * melhor ao PC" e "detalhes" (formato, bits, taxa, ReplayGain, caminho).
 */
@Composable
fun FolhaAcoes(c: Colecao, alvo: Alvo) {
    val ctx = LocalContext.current
    val t = estado.tocador
    val pc = estado.pc
    val fechar = { Ui.acoes = null }
    var capa: String? = null
    var titulo = ""
    var sub = ""
    var redonda = false
    val caminhos: List<String>
    val lista = mutableListOf<Acao>()

    when (alvo) {
        is Alvo.Faixa -> {
            val i = c.porCaminho[alvo.caminho] ?: return
            val f = c.faixas[i]
            val al = c.albuns[f.album.toInt()]
            capa = f.capa ?: al.capa
            titulo = f.titulo
            sub = f.artistas.joinToString(", ")
            caminhos = listOf(f.caminho)
            lista += Acao(if (f.amada) Icones.heartFill else Icones.heart, if (f.amada) "Tirar das amadas" else "Amar") { estado.amar(caminhos, !f.amada) }
            lista += Acao(Icones.listStart, "Tocar a seguir") { t.aSeguir(caminhos); Ui.avisar("Toca a seguir") }
            lista += Acao(Icones.listEnd, "Adicionar à fila") { t.naFila(caminhos); Ui.avisar("Na fila") }
            lista += Acao(Icones.listPlus, "Adicionar a uma playlist") { Ui.paraPlaylist = caminhos }
            lista += Acao(Icones.disc3, "Ir para o álbum") { Ui.player = false; Ui.nav?.abrir(Tela.Album(f.album.toInt())) }
            c.artistaPorNome[f.artistas.firstOrNull() ?: al.artista]?.let { a ->
                lista += Acao(Icones.userRound, "Ir para o artista") { Ui.player = false; Ui.nav?.abrir(Tela.Artista(a)) }
            }
            lista += Acao(Icones.fileMusic, "Ver a faixa") { Ui.player = false; Ui.nav?.abrir(Tela.Faixa(i)) }
            lista += Acao(Icones.externalLink, "Compartilhar") { compartilhar(ctx, "${f.titulo} — $sub (${al.titulo})") }
            val oculta = f.caminho in estado.prefs.faixasOcultas
            lista += Acao(if (oculta) Icones.eye else Icones.eyeOff, if (oculta) "Mostrar a faixa de novo" else "Ocultar faixa") { alternarOculta(f.caminho) }
            lista += Acao(Icones.info, "Detalhes") { Ui.detalhes = f.caminho }
            if (pc.pareado) lista += Acao(Icones.sparkles, "Pedir versão melhor ao PC") { pc.biblioteca("melhorar", al.artista, al.titulo) }
        }
        is Alvo.Album -> {
            val al = c.albuns.getOrNull(alvo.i) ?: return
            val fx = c.faixasDoAlbum(alvo.i)
            capa = al.capa
            titulo = al.titulo
            sub = al.artista
            caminhos = fx.map { c.faixas[it].caminho }
            val todas = fx.all { c.faixas[it].amada }
            lista += Acao(Icones.play, "Tocar") { t.tocar(fx, 0, de = origemDe(c, alvo)) }
            lista += Acao(Icones.shuffle, "Tocar embaralhado") { t.tocar(fx, fx.indices.random(), embaralhar = true, de = origemDe(c, alvo)) }
            lista += Acao(if (todas) Icones.heartFill else Icones.heart, if (todas) "Tirar todas das amadas" else "Amar todas") { estado.amar(caminhos, !todas) }
            lista += Acao(Icones.listStart, "Tocar a seguir") { t.aSeguir(caminhos); Ui.avisar("O álbum toca a seguir") }
            lista += Acao(Icones.listEnd, "Adicionar à fila") { t.naFila(caminhos); Ui.avisar("Álbum na fila") }
            lista += Acao(Icones.listPlus, "Adicionar a uma playlist") { Ui.paraPlaylist = caminhos }
            c.artistaPorNome[al.artista]?.let { a -> lista += Acao(Icones.userRound, "Ir para o artista") { Ui.nav?.abrir(Tela.Artista(a)) } }
            Fixar.album(c, alvo.i)?.let { k -> lista += acaoFixar(k) }
            lista += Acao(Icones.externalLink, "Compartilhar") { compartilhar(ctx, "${al.titulo} — ${al.artista}") }
            if (pc.pareado) {
                lista += Acao(Icones.sparkles, "Pedir versão melhor ao PC") { pc.biblioteca("melhorar", al.artista, al.titulo) }
                lista += Acao(Icones.download, "Pedir as faixas que faltam") { pc.biblioteca("completar", al.artista, al.titulo) }
            }
        }
        is Alvo.Artista -> {
            val a = c.artistas.getOrNull(alvo.i) ?: return
            val fx = a.albuns.flatMap { c.faixasDoAlbum(it.toInt()) }
            capa = c.capaDoArtista(a)
            titulo = a.nome
            sub = "Artista"
            redonda = true
            caminhos = fx.map { c.faixas[it].caminho }
            lista += Acao(Icones.play, "Tocar") { t.tocar(fx, 0, de = origemDe(c, alvo)) }
            lista += Acao(Icones.shuffle, "Tocar embaralhado") { t.tocar(fx, fx.indices.random(), embaralhar = true, de = origemDe(c, alvo)) }
            lista += Acao(Icones.listStart, "Tocar a seguir") { t.aSeguir(caminhos); Ui.avisar("Toca a seguir") }
            lista += Acao(Icones.listEnd, "Adicionar à fila") { t.naFila(caminhos); Ui.avisar("Na fila") }
            lista += Acao(Icones.listPlus, "Adicionar a uma playlist") { Ui.paraPlaylist = caminhos }
            Fixar.artista(c, alvo.i)?.let { k -> lista += acaoFixar(k) }
            lista += Acao(Icones.externalLink, "Compartilhar") { compartilhar(ctx, a.nome) }
            if (pc.pareado) lista += Acao(Icones.download, "Pedir ao PC o que falta dele") { Ui.nav?.let { it.ir(Aba.Pc); it.abrir(Tela.Faltando(a.nome)) } }
        }
        is Alvo.Playlist -> {
            val p = estado.playlists.firstOrNull { it.id == alvo.id } ?: return
            val fx = p.faixas.mapNotNull { c.porCaminho[it] }
            capa = fx.firstNotNullOfOrNull { c.faixas[it].capa ?: c.albuns[c.faixas[it].album.toInt()].capa }
            titulo = p.nome
            sub = "Playlist · ${plural(p.faixas.size, "faixa", "faixas")}"
            caminhos = p.faixas
            lista += Acao(Icones.play, "Tocar") { t.tocar(fx, 0, de = origemDe(c, alvo)) }
            lista += Acao(Icones.shuffle, "Tocar embaralhado") { if (fx.isNotEmpty()) t.tocar(fx, fx.indices.random(), embaralhar = true, de = origemDe(c, alvo)) }
            lista += Acao(Icones.listStart, "Tocar a seguir") { t.aSeguir(caminhos); Ui.avisar("Toca a seguir") }
            lista += Acao(Icones.listEnd, "Adicionar à fila") { t.naFila(caminhos); Ui.avisar("Na fila") }
            lista += acaoFixar(Fixar.playlist(p.id))
            lista += Acao(Icones.pencil, "Renomear") {
                Ui.texto = PedidoTexto("Renomear playlist", p.nome, "Renomear") { n -> estado.playlist { it.renomearPlaylist(p.id, n); "Renomeada" } }
            }
            lista += Acao(Icones.trash2, "Apagar playlist") {
                Ui.confirmar =
                    Triple("Apagar “${p.nome}”?", "As faixas continuam na biblioteca; só a playlist some.") {
                        estado.playlist { it.apagarPlaylist(p.id); "Playlist apagada" }
                        Ui.nav?.let { n -> if (n.topo == Tela.Playlist(p.id)) n.voltar() }
                    }
            }
        }
        is Alvo.Faixas -> {
            titulo = alvo.titulo
            sub = plural(alvo.caminhos.size, "faixa", "faixas")
            caminhos = alvo.caminhos
            lista += Acao(Icones.listStart, "Tocar a seguir") { t.aSeguir(caminhos); Ui.avisar("Toca a seguir") }
            lista += Acao(Icones.listEnd, "Adicionar à fila") { t.naFila(caminhos); Ui.avisar("Na fila") }
            lista += Acao(Icones.listPlus, "Adicionar a uma playlist") { Ui.paraPlaylist = caminhos }
        }
    }

    Folha(fechar) {
        val view = LocalView.current
        Row(Modifier.padding(horizontal = Tokens.x4).padding(bottom = Tokens.x3), verticalAlignment = Alignment.CenterVertically) {
            Capa(capa, Modifier.size(52.dp), redonda = redonda, icone = if (alvo is Alvo.Playlist || alvo is Alvo.Faixas) Icones.listMusic else Icones.disc3)
            Spacer(Modifier.width(Tokens.x3))
            Column(Modifier.weight(1f)) {
                Texto(titulo, Tokens.tipoHeadline)
                Texto(sub, Tokens.tipoCaption, cores.textMuted)
            }
        }
        Box(Modifier.fillMaxWidth().height(Tokens.tracoHairline).background(cores.outline))
        Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = Tokens.x6)) {
            for (a in lista) {
                Row(
                    Modifier.fillMaxWidth().height(52.dp).toque(0.98f, a.rotulo) {
                        view.tato(Tato.Confirmar)
                        fechar()
                        a.fazer()
                    }.padding(horizontal = Tokens.x4),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(a.icone, null, Modifier.size(22.dp), tint = cores.textMuted)
                    Spacer(Modifier.width(Tokens.x4))
                    Texto(a.rotulo, Tokens.tipoBody)
                }
            }
        }
    }
}

private fun compartilhar(ctx: android.content.Context, texto: String) {
    val i = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, texto)
    ctx.startActivity(Intent.createChooser(i, "Compartilhar").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
}

/** "Adicionar a uma playlist": nova no topo, depois as do aparelho (sem repetir faixas). */
@Composable
fun FolhaParaPlaylist(caminhos: List<String>) {
    val view = LocalView.current
    Folha({ Ui.paraPlaylist = null }) {
        Texto("Adicionar a uma playlist", Tokens.tipoTitle2, modifier = Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2))
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = 480.dp)) {
            item {
                LinhaSimples(Icones.listPlus, "Nova playlist", null) {
                    Ui.paraPlaylist = null
                    Ui.texto =
                        PedidoTexto("Nova playlist", "", "Criar") { nome ->
                            estado.playlist { it.criarPlaylist(nome, caminhos); "Playlist “$nome” criada" }
                        }
                }
            }
            items(estado.playlists, key = { it.id }) { p ->
                LinhaSimples(Icones.listMusic, p.nome, plural(p.faixas.size, "faixa", "faixas")) {
                    view.tato(Tato.Confirmar)
                    Ui.paraPlaylist = null
                    estado.playlist { b ->
                        val n = b.adicionarAPlaylist(p.id, caminhos, true)
                        if (n == 0u) "Já estava em “${p.nome}”" else "Adicionada a “${p.nome}”"
                    }
                }
            }
        }
        Spacer(Modifier.height(Tokens.x6))
    }
}

@Composable
fun LinhaSimples(icone: ImageVector, titulo: String, sub: String?, acao: () -> Unit) {
    Row(Modifier.fillMaxWidth().height(60.dp).toque(0.98f, titulo, acao = acao).padding(horizontal = Tokens.x4), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(44.dp).clip(RoundedCornerShape(4.dp)).background(cores.surfaceOverlay), contentAlignment = Alignment.Center) {
            Icon(icone, null, Modifier.size(22.dp), tint = cores.textMuted)
        }
        Spacer(Modifier.width(Tokens.x3))
        Column(Modifier.weight(1f)) {
            Texto(titulo, Tokens.tipoBody)
            if (sub != null) Texto(sub, Tokens.tipoCaption, cores.textMuted)
        }
    }
}

/** Os detalhes de uma faixa: o que o Spotify nunca mostra. */
@Composable
fun DialogoDetalhes(c: Colecao, caminho: String) {
    val i = c.porCaminho[caminho] ?: return
    val f = c.faixas[i]
    val al = c.albuns[f.album.toInt()]
    var info by remember { mutableStateOf<InfoTocar?>(null) }
    LaunchedEffect(caminho) { info = withContext(Dispatchers.IO) { estado.bib?.infoTocar(caminho) } }
    Dialogo({ Ui.detalhes = null }) {
        Texto(f.titulo, Tokens.tipoTitle2, linhas = 2)
        Spacer(Modifier.height(Tokens.x3))
        val tam = File(caminho).length()
        val linhas =
            listOfNotNull(
                "Artistas" to f.artistas.joinToString(", "),
                "Álbum" to al.titulo,
                if (f.ano > 0u) "Ano" to "${f.ano}" else null,
                "Faixa" to "${f.numero}${if (f.disco > 1u) " · disco ${f.disco}" else ""}",
                if (f.generos.isNotEmpty()) "Gêneros" to f.generos.joinToString(", ") else null,
                "Duração" to duracao(f.duracaoMs.toLong()),
                "Qualidade" to (info?.let { x -> "${x.formato.uppercase()} · ${if (x.bits > 0u) "${x.bits} bits · " else ""}${x.taxa} Hz" } ?: f.qualidade),
                info?.rgFaixaGanho?.let { "ReplayGain faixa" to "%+.2f dB".format(it) },
                info?.rgAlbumGanho?.let { "ReplayGain álbum" to "%+.2f dB".format(it) },
                "Tamanho" to "%.1f MB".format(tam / 1_048_576.0),
                "Tocada" to plural(f.tocadas.toInt(), "vez", "vezes"),
                "Arquivo" to caminho,
            )
        for ((k, v) in linhas) {
            Row(Modifier.padding(vertical = 3.dp)) {
                Texto(k, Tokens.tipoCaption, cores.textMuted, modifier = Modifier.width(120.dp))
                Texto(v, Tokens.tipoCaption, linhas = 3, modifier = Modifier.weight(1f))
            }
        }
        Spacer(Modifier.height(Tokens.x4))
        BotoesDialogo(null, "Fechar", { Ui.detalhes = null }) {}
    }
}

@Composable
fun Dialogo(aoFechar: () -> Unit, conteudo: @Composable () -> Unit) {
    Dialog(aoFechar) {
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(Tokens.raioLarge)).background(cores.surfaceRaised).padding(Tokens.x5)) { conteudo() }
    }
}

@Composable
fun BotoesDialogo(cancelar: String?, ok: String, aoCancelar: () -> Unit, aoOk: () -> Unit) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
        if (cancelar != null) {
            Texto(cancelar, Tokens.tipoCallout, cores.textMuted, peso = 600, modifier = Modifier.toque(0.95f, cancelar, acao = aoCancelar).padding(Tokens.x3))
            Spacer(Modifier.width(Tokens.x2))
        }
        Box(
            Modifier.clip(RoundedCornerShape(Tokens.raioPill)).background(acento).toque(0.95f, ok) {
                aoOk()
                aoCancelar()
            }.padding(horizontal = Tokens.x5, vertical = Tokens.x3)
        ) {
            Texto(ok, Tokens.tipoCallout, LocalPaleta.current.sobreAcento, peso = 600)
        }
    }
}

/** Pede um texto (nome de playlist, link do PC). */
@Composable
fun DialogoTexto(p: PedidoTexto) {
    var v by remember(p) { mutableStateOf(p.inicial) }
    val foco = remember { FocusRequester() }
    val fechar = { Ui.texto = null }
    val ok = {
        val s = v.trim()
        if (s.isNotEmpty()) p.aoConfirmar(s)
    }
    Dialogo(fechar) {
        Texto(p.titulo, Tokens.tipoTitle2)
        Spacer(Modifier.height(Tokens.x4))
        BasicTextField(
            v,
            { v = it },
            Modifier.fillMaxWidth().clip(RoundedCornerShape(Tokens.raioMedium)).background(cores.surfaceOverlay).padding(Tokens.x3).focusRequester(foco),
            textStyle = estilo(Tokens.tipoBody, cores.text),
            singleLine = true,
            cursorBrush = SolidColor(acento),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { ok(); fechar() }),
        )
        Spacer(Modifier.height(Tokens.x5))
        BotoesDialogo("Cancelar", p.rotulo, fechar, ok)
    }
    LaunchedEffect(Unit) { foco.requestFocus() }
}

@Composable
fun DialogoConfirmar(titulo: String, texto: String, acao: () -> Unit) {
    val fechar = { Ui.confirmar = null }
    Dialogo(fechar) {
        Texto(titulo, Tokens.tipoTitle2, linhas = 2)
        Spacer(Modifier.height(Tokens.x2))
        Texto(texto, Tokens.tipoCallout, cores.textMuted, linhas = 4)
        Spacer(Modifier.height(Tokens.x5))
        BotoesDialogo("Cancelar", "Confirmar", fechar, acao)
    }
}

/** O "Tocando de..." do topo do player para o que se tocou a partir de `alvo`. */
fun origemDe(c: Colecao, alvo: Alvo): Origem? =
    when (alvo) {
        is Alvo.Album -> c.albuns.getOrNull(alvo.i)?.let { Origem("Tocando do álbum", it.titulo) }
        is Alvo.Artista -> c.artistas.getOrNull(alvo.i)?.let { Origem("Tocando do artista", it.nome) }
        is Alvo.Playlist -> estado.playlists.firstOrNull { it.id == alvo.id }?.let { Origem("Tocando da playlist", it.nome) }
        is Alvo.Faixas -> Origem("Tocando", alvo.titulo)
        is Alvo.Faixa -> null
    }

/** R7.9: fixar no topo da biblioteca (ou desafixar). */
private fun acaoFixar(k: String) =
    if (Fixar.tem(k)) Acao(Icones.pinOff, "Desafixar da biblioteca") { Fixar.alternar(k) } else Acao(Icones.pin, "Fixar na biblioteca") { Fixar.alternar(k) }
