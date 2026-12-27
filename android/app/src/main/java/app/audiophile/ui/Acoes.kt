package app.audiophile.ui

import app.audiophile.Registro
import app.audiophile.trf
import app.audiophile.tr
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
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import app.audiophile.Colecao
import app.audiophile.Escolha
import app.audiophile.Origem
import app.audiophile.estado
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
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.audiophile_nucleo.InfoTocar

/** Abre a folha de ações de uma faixa (toque longo nas listas, "..." no player). */
fun acoesDaFaixa(c: Colecao, i: Int) {
    Ui.acoes = Alvo.Faixa(c.faixas[i].caminho)
}

/** Uma linha da folha; com `pagina`, abre uma segunda página (o timer para dormir) em vez de agir. */
internal class Acao(val icone: ImageVector, val rotulo: String, val sub: String? = null, val pagina: List<Acao>? = null, val marcada: Boolean = false, val fazer: () -> Unit = {})

/**
 * R7.10: o timer para dormir, igual ao do computador: 5, 15, 30, 45 e 60 minutos, no fim da faixa, e
 * desligar quando está ligado.
 */
private fun paginaDormir(): List<Acao> {
    val t = estado.tocador
    val l = mutableListOf<Acao>()
    for (m in listOf(5, 15, 30, 45, 60)) l += Acao(Icones.timer, "$m minutos") { t.dormir(m); Ui.avisar(trf("Pausa em {m} minutos", "m" to m)) }
    l += Acao(Icones.music, tr("No fim da faixa"), marcada = t.dormirFimDaFaixa) { t.dormir(0); Ui.avisar(tr("Pausa no fim da faixa")) }
    if (t.rotuloDormir() != null) l += Acao(Icones.x, tr("Desligar o timer")) { t.dormir(null); Ui.avisar(tr("Timer desligado")) }
    return l
}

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
            // R7.10: a mesma lista, na mesma ordem e com os mesmos ícones do menu ⋯ do computador
            val salva = estado.playlists.firstOrNull { it.nome == SALVOS }?.faixas?.contains(f.caminho) == true
            lista += Acao(if (f.amada) Icones.heartFill else Icones.heart, if (f.amada) tr("Tirar do Amei") else tr("Amar")) { estado.amar(caminhos, !f.amada) }
            lista += Acao(Icones.listPlus, tr("Adicionar à playlist")) { Ui.paraPlaylist = caminhos }
            lista += Acao(if (salva) Icones.bookmarkCheck else Icones.bookmark, if (salva) tr("Salva em Salvos") else tr("Salvar")) { if (!salva) salvarNosSalvos(caminhos) }
            lista += Acao(Icones.listStart, tr("Tocar a seguir")) { t.aSeguir(caminhos); Ui.avisar(tr("Toca a seguir")) }
            lista += Acao(Icones.listEnd, tr("Adicionar à fila")) { t.naFila(caminhos); Ui.avisar(tr("Na fila")) }
            if (f.doPc || pc.escolha.escolhido(musicaDaEscolha(c, i))) lista += acaoBaixar(musicaDaEscolha(c, i), f.local != null)
            if (pc.pareado) lista += Acao(Icones.sparkles, tr("Procurar versão melhor"), tr("o PC procura e manda")) { pc.biblioteca("melhorar", al.artista, al.titulo) }
            lista += Acao(Icones.radio, tr("Começar rádio")) { t.radio(f.caminho); Ui.avisar(trf("Rádio de {titulo}", "titulo" to f.titulo)) }
            lista += Acao(Icones.timer, tr("Timer para dormir"), t.rotuloDormir(), pagina = paginaDormir())
            val oculta = f.caminho in estado.prefs.faixasOcultas
            lista += Acao(if (oculta) Icones.eye else Icones.eyeOff, if (oculta) tr("Mostrar a faixa de novo") else tr("Ocultar faixa")) { alternarOculta(f.caminho) }
            lista += Acao(Icones.share2, tr("Compartilhar")) { compartilhar(ctx, "${f.titulo} — $sub (${al.titulo})") }
            lista += Acao(Icones.disc3, tr("Ir para o álbum")) { Ui.player = false; Ui.nav?.abrir(Tela.Album(c, f.album.toInt())) }
            c.artistaPorNome[f.artistas.firstOrNull() ?: al.artista]?.let { a ->
                lista += Acao(Icones.userRound, tr("Ir para o artista")) { Ui.player = false; Ui.nav?.abrir(Tela.Artista(c, a)) }
            }
            lista += Acao(Icones.fileMusic, tr("Créditos")) { Ui.player = false; Ui.nav?.abrir(Tela.Faixa(c, i)) }
            lista += Acao(Icones.info, tr("Detalhes")) { Ui.detalhes = f.caminho }
        }
        is Alvo.Album -> {
            val ia = c.ondeAlbum(alvo.qual) ?: return
            val al = c.albuns[ia]
            val fx = c.faixasDoAlbum(ia)
            capa = al.capa
            titulo = al.titulo
            sub = al.artista
            caminhos = fx.map { c.faixas[it].caminho }
            val todas = fx.all { c.faixas[it].amada }
            lista += Acao(Icones.play, tr("Tocar")) { t.tocar(c, fx, 0, de = origemDe(c, alvo)) }
            lista += Acao(Icones.shuffle, tr("Tocar embaralhado")) { t.tocar(c, fx, fx.indices.random(), embaralhar = true, de = origemDe(c, alvo)) }
            lista += Acao(if (todas) Icones.heartFill else Icones.heart, if (todas) tr("Tirar todas das amadas") else tr("Amar todas")) { estado.amar(caminhos, !todas) }
            lista += Acao(Icones.listStart, tr("Tocar a seguir")) { t.aSeguir(caminhos); Ui.avisar(tr("O álbum toca a seguir")) }
            lista += Acao(Icones.listEnd, tr("Adicionar à fila")) { t.naFila(caminhos); Ui.avisar(tr("Álbum na fila")) }
            lista += Acao(Icones.listPlus, tr("Adicionar à playlist")) { Ui.paraPlaylist = caminhos }
            c.artistaPorNome[al.artista]?.let { a -> lista += Acao(Icones.userRound, tr("Ir para o artista")) { Ui.nav?.abrir(Tela.Artista(c, a)) } }
            Fixar.album(c, ia)?.let { k -> lista += acaoFixar(k) }
            lista += Acao(Icones.share2, tr("Compartilhar")) { compartilhar(ctx, "${al.titulo} — ${al.artista}") }
            if (pc.pareado) {
                if (estado.prefs.pcOuve) baixarDoAlvo(c, alvo)?.let { lista.add(2, it) }
                else lista += Acao(Icones.monitor, tr("Receber o álbum completo do PC")) { pc.receberAlbum(al.artista, al.titulo) }
                lista += Acao(Icones.sparkles, tr("Pedir versão melhor ao PC")) { pc.biblioteca("melhorar", al.artista, al.titulo) }
                lista += Acao(Icones.download, tr("Baixar as faixas que faltam (Soulseek)")) { pc.biblioteca("completar", al.artista, al.titulo) }
            }
        }
        is Alvo.Artista -> {
            val ir = c.artistaPorNome[alvo.nome] ?: return
            val a = c.artistas[ir]
            val fx = a.albuns.flatMap { c.faixasDoAlbum(it.toInt()) }
            capa = c.capaDoArtista(a)
            titulo = a.nome
            sub = tr("Artista")
            redonda = true
            caminhos = fx.map { c.faixas[it].caminho }
            lista += Acao(Icones.play, tr("Tocar")) { t.tocar(c, fx, 0, de = origemDe(c, alvo)) }
            lista += Acao(Icones.shuffle, tr("Tocar embaralhado")) { t.tocar(c, fx, fx.indices.random(), embaralhar = true, de = origemDe(c, alvo)) }
            lista += Acao(Icones.listStart, tr("Tocar a seguir")) { t.aSeguir(caminhos); Ui.avisar(tr("Toca a seguir")) }
            lista += Acao(Icones.listEnd, tr("Adicionar à fila")) { t.naFila(caminhos); Ui.avisar(tr("Na fila")) }
            lista += Acao(Icones.listPlus, tr("Adicionar à playlist")) { Ui.paraPlaylist = caminhos }
            Fixar.artista(c, ir)?.let { k -> lista += acaoFixar(k) }
            lista += Acao(Icones.share2, tr("Compartilhar")) { compartilhar(ctx, a.nome) }
            baixarDoAlvo(c, alvo)?.let { lista.add(2, it) }
            if (pc.pareado) lista += Acao(Icones.plus, tr("Pedir ao PC o que falta dele")) { Ui.nav?.let { it.ir(Aba.Voce); it.abrir(Tela.Faltando(a.nome)) } }
        }
        is Alvo.Playlist -> {
            val p = estado.playlists.firstOrNull { it.id == alvo.id } ?: return
            val fx = p.faixas.mapNotNull { c.porCaminho[it] }
            capa = fx.firstNotNullOfOrNull { c.faixas[it].capa ?: c.albuns[c.faixas[it].album.toInt()].capa }
            titulo = p.nome
            sub = "Playlist · ${plural(p.faixas.size, tr("faixa"), tr("faixas"))}"
            caminhos = p.faixas
            lista += Acao(Icones.play, tr("Tocar")) { t.tocar(c, fx, 0, de = origemDe(c, alvo)) }
            lista += Acao(Icones.shuffle, tr("Tocar embaralhado")) { if (fx.isNotEmpty()) t.tocar(c, fx, fx.indices.random(), embaralhar = true, de = origemDe(c, alvo)) }
            lista += Acao(Icones.listStart, tr("Tocar a seguir")) { t.aSeguir(caminhos); Ui.avisar(tr("Toca a seguir")) }
            lista += Acao(Icones.listEnd, tr("Adicionar à fila")) { t.naFila(caminhos); Ui.avisar(tr("Na fila")) }
            baixarDoAlvo(c, alvo)?.let { lista.add(2, it) }
            lista += acaoFixar(Fixar.playlist(p.id))
            lista += Acao(Icones.pencil, tr("Renomear")) {
                Ui.texto = PedidoTexto(tr("Renomear playlist"), p.nome, tr("Renomear")) { n -> estado.playlist { it.renomearPlaylist(p.id, n); tr("Renomeada") } }
            }
            lista += Acao(Icones.trash2, tr("Apagar playlist")) {
                Ui.confirmar =
                    Triple(trf("Apagar “{nome}”?", "nome" to p.nome), tr("As faixas continuam na biblioteca; só a playlist some.")) {
                        estado.playlist { it.apagarPlaylist(p.id); tr("Playlist apagada") }
                        Ui.nav?.let { n -> if (n.topo == Tela.Playlist(p.id)) n.voltar() }
                    }
            }
        }
        is Alvo.Esteira -> {
            caminhos = emptyList()
            val de = alvo.de
            var al: Int? = null
            val art: String
            when (de) {
                is Alvo.Faixa -> {
                    val i = c.porCaminho[de.caminho] ?: return
                    val f = c.faixas[i]
                    al = f.album.toInt()
                    capa = f.capa ?: c.albuns[f.album.toInt()].capa
                    titulo = f.titulo
                    art = c.albuns[f.album.toInt()].artista
                }
                is Alvo.Album -> {
                    al = c.ondeAlbum(de.qual) ?: return
                    val a = c.albuns[al]
                    capa = a.capa
                    titulo = a.titulo
                    art = a.artista
                }
                is Alvo.Artista -> {
                    val a = c.artistaPorNome[de.nome]?.let { c.artistas[it] } ?: return
                    capa = c.capaDoArtista(a)
                    redonda = true
                    titulo = a.nome
                    art = a.nome
                }
                else -> return
            }
            sub = tr("Esteira do PC")
            val artValido = art.isNotBlank() && !art.equals("Vários artistas", ignoreCase = true)
            val discografia = Acao(Icones.disc3, if (de is Alvo.Artista) tr("Completar a discografia") else trf("Completar a discografia de {art}", "art" to art)) {
                Ui.player = false
                Ui.nav?.let { it.ir(Aba.Voce); it.abrir(Tela.Faltando(art)) }
            }
            if (!pc.pareado) {
                lista += Acao(Icones.monitor, tr("Parear com o PC"), tr("a esteira roda lá")) { Ui.player = false; Ui.nav?.irPc() }
            } else if (al != null) {
                val a = c.albuns[al]
                val melhor = Acao(Icones.sparkles, tr("Procurar versão melhor")) { pc.biblioteca("melhorar", a.artista, a.titulo) }
                val completar = Acao(Icones.download, tr("Completar o álbum")) { pc.biblioteca("completar", a.artista, a.titulo) }
                if (de is Alvo.Faixa) { lista += melhor; lista += completar } else { lista += completar; lista += melhor }
                if (artValido) lista += discografia
            } else {
                if (artValido) lista += discografia
                val ar = c.artistas[c.artistaPorNome.getValue((de as Alvo.Artista).nome)]
                val albuns = ar.albuns.map { c.albuns[it.toInt()] }
                if (albuns.isNotEmpty()) {
                    lista += Acao(Icones.download, if (albuns.size == 1) tr("Completar o álbum") else trf("Completar os {size} álbuns", "size" to albuns.size)) {
                        for (x in albuns) pc.biblioteca("completar", x.artista, x.titulo)
                    }
                    lista += Acao(Icones.sparkles, tr("Procurar versão melhor de tudo")) {
                        for (x in albuns) pc.biblioteca("melhorar", x.artista, x.titulo)
                    }
                }
            }
        }
        is Alvo.Faixas -> {
            titulo = alvo.titulo
            sub = plural(alvo.caminhos.size, tr("faixa"), tr("faixas"))
            caminhos = alvo.caminhos
            lista += Acao(Icones.listStart, tr("Tocar a seguir")) { t.aSeguir(caminhos); Ui.avisar(tr("Toca a seguir")) }
            lista += Acao(Icones.listEnd, tr("Adicionar à fila")) { t.naFila(caminhos); Ui.avisar(tr("Na fila")) }
            lista += Acao(Icones.listPlus, tr("Adicionar à playlist")) { Ui.paraPlaylist = caminhos }
        }
    }

    // a segunda página (o timer): o mesmo cabeçalho, as opções e "voltar"
    var pagina by remember(alvo) { mutableStateOf<Pair<String, List<Acao>>?>(null) }
    Folha("Acoes_" + alvo.javaClass.simpleName, fechar) {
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
            val p = pagina
            if (p != null) {
                Row(
                    Modifier.fillMaxWidth().height(comLetra(52.dp)).toque(0.98f, tr("Voltar")) { view.tato(Tato.Tique); pagina = null }.padding(horizontal = Tokens.x4),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(Icones.chevronLeft, null, Modifier.size(22.dp), tint = cores.text)
                    Spacer(Modifier.width(Tokens.x4))
                    Texto(p.first, Tokens.tipoBody, peso = 600)
                }
            }
            for (a in p?.second ?: lista) {
                Row(
                    Modifier.fillMaxWidth().height(comLetra(52.dp)).toque(0.98f, a.rotulo) {
                        view.tato(Tato.Confirmar)
                        if (a.pagina != null) {
                            pagina = a.rotulo to a.pagina
                        } else {
                            fechar()
                            a.fazer()
                        }
                    }.padding(horizontal = Tokens.x4),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(a.icone, null, Modifier.size(22.dp), tint = if (a.marcada) acento else cores.textMuted)
                    Spacer(Modifier.width(Tokens.x4))
                    Texto(a.rotulo, Tokens.tipoBody, if (a.marcada) acentoTexto else cores.text, modifier = Modifier.weight(1f))
                    if (a.sub != null) Texto(a.sub, Tokens.tipoCaption, if (a.pagina != null) acentoTexto else cores.textMuted)
                    if (a.pagina != null) {
                        Spacer(Modifier.width(Tokens.x2))
                        Icon(Icones.chevronRight, null, Modifier.size(18.dp), tint = cores.textMuted)
                    }
                }
            }
        }
    }
}

private fun musicaDaEscolha(c: Colecao, i: Int): Escolha.OQue.Musica {
    val f = c.faixas[i]
    val al = c.albuns[f.album.toInt()]
    return Escolha.OQue.Musica(f.titulo, al.titulo, al.artista)
}

/** O "Baixar no celular" de um álbum, artista ou playlist que tem algo do PC. */
internal fun baixarDoAlvo(c: Colecao, alvo: Alvo): Acao? {
    if (!estado.prefs.pcOuve) return null
    val (q, fx) =
        when (alvo) {
            is Alvo.Album -> c.ondeAlbum(alvo.qual)?.let { i -> Escolha.OQue.Album(c.albuns[i].titulo, c.albuns[i].artista) to c.faixasDoAlbum(i) }
            is Alvo.Artista -> c.artistaPorNome[alvo.nome]?.let { c.artistas[it] }?.let { a -> Escolha.OQue.Artista(a.nome) to a.albuns.flatMap { c.faixasDoAlbum(it.toInt()) } }
            is Alvo.Playlist -> estado.playlists.firstOrNull { it.id == alvo.id }?.let { p -> p.faixas.mapNotNull { c.porCaminho[it] }.let { v -> Escolha.OQue.Playlist(p.nome, v.map { musicaDaEscolha(c, it) }) to v } }
            else -> null
        } ?: return null
    if (fx.none { c.faixas[it].doPc }) return null
    return acaoBaixar(q, fx.all { c.faixas[it].let { f -> !f.doPc || f.local != null } })
}

/** "Baixar no celular", ou "Não baixar mais" no que já está escolhido. [aqui]: já está tudo no aparelho. */
private fun acaoBaixar(q: Escolha.OQue, aqui: Boolean): Acao {
    val esc = estado.pc.escolha
    if (esc.escolhido(q)) return Acao(Icones.circleCheck, tr("Não baixar mais"), tr("escolhido por você"), marcada = true) { esc.baixar(q, false) }
    // já veio pelas mais ouvidas ou pelas "Amei": escolher aqui é garantir que não saia
    return Acao(Icones.download, if (aqui) tr("Manter sempre no celular") else tr("Baixar no celular")) { esc.baixar(q) }
}

private fun compartilhar(ctx: android.content.Context, texto: String) {
    val i = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, texto)
    ctx.startActivity(Intent.createChooser(i, tr("Compartilhar")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
}

/** "Adicionar a uma playlist": nova no topo, depois as do aparelho (sem repetir faixas). */
@Composable
fun FolhaParaPlaylist(caminhos: List<String>) {
    val view = LocalView.current
    Folha("ParaPlaylist", { Ui.paraPlaylist = null }) {
        Texto(tr("Adicionar à playlist"), Tokens.tipoTitle2, modifier = Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2))
        // R7.10: "+ Nova playlist" se digita aqui mesmo e cria na hora, sem sair do modal (nunca com o
        // nome da música: começa vazio)
        var criando by remember { mutableStateOf(false) }
        var nome by remember { mutableStateOf("") }
        val criar = {
            val n = nome.trim()
            if (n.isNotEmpty()) {
                view.tato(Tato.Confirmar)
                Ui.paraPlaylist = null
                estado.playlist { it.criarPlaylist(n, caminhos); "Playlist “$n” criada com ${plural(caminhos.size, tr("faixa"), tr("faixas"))}" }
            }
        }
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = 480.dp)) {
            item {
                if (!criando) {
                    LinhaSimples(Icones.listPlus, tr("Nova playlist"), null) {
                        view.tato(Tato.Tique)
                        criando = true
                    }
                } else {
                    val foco = remember { FocusRequester() }
                    LaunchedEffect(Unit) { foco.requestFocus() }
                    Row(Modifier.fillMaxWidth().padding(horizontal = Tokens.x4, vertical = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icones.listPlus, null, Modifier.size(22.dp), tint = acento)
                        Spacer(Modifier.width(Tokens.x3))
                        Box(Modifier.weight(1f).clip(RoundedCornerShape(Tokens.raioMedium)).background(cores.surfaceOverlay).padding(Tokens.x3)) {
                            if (nome.isEmpty()) Texto(tr("Nome da playlist"), Tokens.tipoBody, cores.textMuted)
                            BasicTextField(
                                nome,
                                { nome = it; Registro.digitou("playlist_nova", it) },
                                Modifier.fillMaxWidth().focusRequester(foco).semantics { contentDescription = tr("Nome da playlist") },
                                textStyle = estilo(Tokens.tipoBody, cores.text),
                                singleLine = true,
                                cursorBrush = SolidColor(acento),
                                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                                keyboardActions = KeyboardActions(onDone = { gesto("teclado.concluiu") { criar() } }),
                            )
                        }
                        Spacer(Modifier.width(Tokens.x2))
                        Box(
                            Modifier.clip(RoundedCornerShape(50)).background(if (nome.isBlank()) cores.surfaceOverlay else acento).toque(0.95f, tr("Criar")) { criar() }.padding(horizontal = Tokens.x4, vertical = Tokens.x2),
                        ) {
                            Texto(tr("Criar"), Tokens.tipoCallout, if (nome.isBlank()) cores.textMuted else LocalPaleta.current.sobreAcento, peso = 600)
                        }
                    }
                }
            }
            items(estado.playlists, key = { it.id }) { p ->
                LinhaSimples(Icones.listMusic, p.nome, plural(p.faixas.size, tr("faixa"), tr("faixas"))) {
                    view.tato(Tato.Confirmar)
                    Ui.paraPlaylist = null
                    estado.playlist { b ->
                        val n = b.adicionarAPlaylist(p.id, caminhos, true)
                        if (n == 0u) trf("Já estava em “{nome}”", "nome" to p.nome) else trf("Adicionada a “{nome}”", "nome" to p.nome)
                    }
                }
            }
        }
        Spacer(Modifier.height(Tokens.x6))
    }
}

@Composable
fun LinhaSimples(icone: ImageVector, titulo: String, sub: String?, acao: () -> Unit) {
    Row(Modifier.fillMaxWidth().height(comLetra(60.dp)).toque(0.98f, titulo, acao = acao).padding(horizontal = Tokens.x4), verticalAlignment = Alignment.CenterVertically) {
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
        // R11: a faixa do PC tem o arquivo só se foi baixada
        val arquivo = if (f.doPc) f.local else caminho
        val tam = arquivo?.let { File(it).length() } ?: 0L
        val linhas =
            listOfNotNull(
                tr("Artistas") to f.artistas.joinToString(", "),
                tr("Álbum") to al.titulo,
                if (f.ano > 0u) tr("Ano") to "${f.ano}" else null,
                tr("Faixa") to "${f.numero}${if (f.disco > 1u) trf(" · disco {n}", "n" to f.disco) else ""}",
                if (f.generos.isNotEmpty()) tr("Gêneros") to f.generos.joinToString(", ") else null,
                tr("Duração") to duracao(f.duracaoMs.toLong()),
                tr("Qualidade") to (info?.let { x -> "${x.formato.uppercase()} · ${if (x.bits > 0u) "${x.bits} bits · " else ""}${x.taxa} Hz" } ?: f.qualidade),
                info?.rgFaixaGanho?.let { tr("ReplayGain faixa") to "%+.2f dB".format(it) },
                info?.rgAlbumGanho?.let { tr("ReplayGain álbum") to "%+.2f dB".format(it) },
                if (tam > 0) tr("Tamanho") to "%.1f MB".format(tam / 1_048_576.0) else null,
                tr("Tocada") to plural(f.tocadas.toInt(), tr("vez"), tr("vezes")),
                tr("Arquivo") to (arquivo ?: tr("Só no PC: toca pela rede")),
            )
        for ((k, v) in linhas) {
            Row(Modifier.padding(vertical = 3.dp)) {
                Texto(k, Tokens.tipoCaption, cores.textMuted, modifier = Modifier.width(120.dp))
                Texto(v, Tokens.tipoCaption, linhas = 3, modifier = Modifier.weight(1f))
            }
        }
        Spacer(Modifier.height(Tokens.x4))
        BotoesDialogo(null, tr("Fechar"), { Ui.detalhes = null }) {}
    }
}

@Composable
fun Dialogo(aoFechar: () -> Unit, conteudo: @Composable () -> Unit) {
    Dialog({ gesto("dialogo.fechou_por_fora") { aoFechar() } }) {
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(Tokens.raioLarge)).background(cores.surfaceRaised).verticalScroll(rememberScrollState()).padding(Tokens.x5)) { conteudo() }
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
            { v = it; Registro.digitou("dialogo", it) },
            Modifier.fillMaxWidth().clip(RoundedCornerShape(Tokens.raioMedium)).background(cores.surfaceOverlay).padding(Tokens.x3).focusRequester(foco).semantics { contentDescription = p.titulo },
            textStyle = estilo(Tokens.tipoBody, cores.text),
            singleLine = true,
            cursorBrush = SolidColor(acento),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { gesto("teclado.concluiu") { ok(); fechar() } }),
        )
        Spacer(Modifier.height(Tokens.x5))
        BotoesDialogo(tr("Cancelar"), p.rotulo, fechar, ok)
    }
    LaunchedEffect(Unit) { foco.requestFocus() }
}

@Composable
fun DialogoConfirmar(p: Triple<String, String, () -> Unit>) {
    val (titulo, texto, acao) = p
    // fecha só este: a ação pode ter aberto outra pergunta
    val fechar = { if (Ui.confirmar === p) Ui.confirmar = null }
    Dialogo(fechar) {
        Texto(titulo, Tokens.tipoTitle2, linhas = 2)
        Spacer(Modifier.height(Tokens.x2))
        Texto(texto, Tokens.tipoCallout, cores.textMuted, linhas = 6)
        Spacer(Modifier.height(Tokens.x5))
        BotoesDialogo(tr("Cancelar"), tr("Confirmar"), fechar, acao)
    }
}

/** O "Tocando de..." do topo do player para o que se tocou a partir de `alvo`. */
fun origemDe(c: Colecao, alvo: Alvo): Origem? =
    when (alvo) {
        is Alvo.Album -> Origem(tr("Tocando do álbum"), alvo.qual.titulo)
        is Alvo.Artista -> Origem(tr("Tocando do artista"), alvo.nome)
        is Alvo.Playlist -> estado.playlists.firstOrNull { it.id == alvo.id }?.let { Origem(tr("Tocando da playlist"), it.nome) }
        is Alvo.Faixas -> Origem(tr("Tocando"), alvo.titulo)
        is Alvo.Esteira -> origemDe(c, alvo.de)
        is Alvo.Faixa -> null
    }

/** R7.9: fixar no topo da biblioteca (ou desafixar). */
private fun acaoFixar(k: String) =
    if (Fixar.tem(k)) Acao(Icones.pinOff, tr("Desafixar da biblioteca")) { Fixar.alternar(k) } else Acao(Icones.pin, tr("Fixar na biblioteca")) { Fixar.alternar(k) }
