package app.audiophile.ui

import app.audiophile.vale
import app.audiophile.tr
import app.audiophile.trChave
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.media3.common.Player
import app.audiophile.AcaoDaBarra
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.windowInsetsTopHeight
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import app.audiophile.Colecao
import app.audiophile.QualAlbum
import app.audiophile.estado
import app.audiophile.tema.Icones
import app.audiophile.tema.Tato
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.cores
import app.audiophile.tema.tato
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

enum class Aba(val rotuloPt: String, val icone: ImageVector) {
    Inicio(trChave("Início"), Icones.house),
    Buscar(trChave("Buscar"), Icones.search),
    Biblioteca(trChave("Sua biblioteca"), Icones.library),
    Voce(trChave("Você"), Icones.circleUserRound),;

    /** R7.12: traduzido ao desenhar (o enum nasce antes do idioma). */
    val rotulo: String get() = app.audiophile.tr(rotuloPt)
}

sealed interface Tela {
    data object Raiz : Tela

    // o que se abre é dito pela identidade: a coleção recarrega com a tela aberta, e uma posição viraria outra coisa
    data class Album(val qual: QualAlbum) : Tela {
        constructor(c: Colecao, i: Int) : this(c.qualAlbum(i))
    }

    data class Artista(val nome: String) : Tela {
        constructor(c: Colecao, i: Int) : this(c.artistas[i].nome)
    }

    /** R7.7: a página da faixa (letra, créditos, parecidas). */
    data class Faixa(val caminho: String) : Tela {
        constructor(c: Colecao, i: Int) : this(c.faixas[i].caminho)
    }

    data class Genero(val nome: String) : Tela {
        constructor(c: Colecao, i: Int) : this(c.info.generos[i].nome)
    }

    /** R7.6: uma categoria do Explorar ("chegou", "esquecidas", "nunca", "dec:1970"). */
    data class Categoria(val chave: String) : Tela

    data object Amadas : Tela

    data class Playlist(val id: Long) : Tela

    data object Estatisticas : Tela

    data object Configuracoes : Tela

    data class Pedido(val id: String) : Tela

    data class Faltando(val artista: String) : Tela

    data object LerQr : Tela

    /** R7.10: o PC mora dentro da aba Você. */
    data object Pc : Tela

    /** O que o celular recebe do PC, e as listas para escolher ("musicas", "albuns", "artistas", "playlists"). */
    data object Escolha : Tela

    /** A escolha já com a prévia aberta (a passagem para a 2.0). */
    data object EscolhaConferir : Tela

    data class EscolhaLista(val tipo: String) : Tela

    /** As músicas de um álbum do PC, para escolher só algumas. */
    data class EscolhaAlbum(val pasta: String) : Tela

    /** R11.8: por onde o celular fala com o PC, e por quê. */
    data object Conexao : Tela

    data object Historico : Tela

    data object Feedback : Tela

    data object Guia : Tela

    /** R8.5: importar o backup do Auxio Plus. */
    data object ImportarAuxio : Tela

    /** 1.0.1: o Descobrir saiu das abas e abre pelo botão do Início. */
    data object Descobrir : Tela

    /** 1.0.1: um grupo das configurações ("aparencia", "pc"…). */
    data class ConfigGrupo(val g: String) : Tela
}

/** O nome de uma tela para a trilha: o tipo dela, sem dizer qual álbum ou artista. */
fun nomeDaTela(t: Tela, aba: Aba): String =
    when (t) {
        Tela.Raiz -> aba.name
        is Tela.ConfigGrupo -> "Configuracoes ${t.g}"
        is Tela.EscolhaLista -> "Escolha ${t.tipo}"
        else -> t::class.java.name.substringAfterLast('$')
    }

/** Uma pilha de telas por aba, como no Spotify: trocar de aba não perde onde você estava. */
class Navegacao {
    var aba by mutableStateOf(Aba.Inicio)
        private set
    private val pilhas = Aba.entries.associateWith { mutableStateListOf<Tela>(Tela.Raiz) }
    private var ultima = 0

    val pilha: List<Tela> get() = pilhas.getValue(aba)
    val topo: Tela get() = pilha.last()
    val podeVoltar: Boolean get() = pilha.size > 1 || aba != Aba.Inicio

    /** Para a animação: +1 entrando, −1 voltando, 0 trocando de aba. */
    var sentido = 0
        private set

    fun abrir(t: Tela) {
        sentido = 1
        pilhas.getValue(aba).add(t)
    }

    fun voltar() {
        val p = pilhas.getValue(aba)
        sentido = -1
        if (p.size > 1) p.removeAt(p.lastIndex) else aba = Aba.Inicio
    }

    fun ir(a: Aba) {
        sentido = 0
        // tocar de novo na aba em que já está volta ao começo dela
        if (a == aba) pilhas.getValue(a).let { while (it.size > 1) it.removeAt(it.lastIndex) } else aba = a
        ultima++
    }

    /** R7.10: o PC fica dentro da aba Você (abre a tela dele por cima, se já não estiver). */
    fun irPc() {
        if (aba != Aba.Voce) {
            aba = Aba.Voce
            ultima++
        }
        if (topo != Tela.Pc) abrir(Tela.Pc)
    }

    /** Em texto, para voltar a ela depois de girar, de trocar a letra do sistema ou de o Android tirar o app da memória. */
    fun guardar(): ArrayList<String> = ArrayList(listOf(aba.name) + Aba.entries.map { a -> pilhas.getValue(a).drop(1).joinToString("\u001e", transform = ::escrita) })

    companion object {
        fun de(v: List<String>) =
            Navegacao().apply {
                aba = Aba.entries.firstOrNull { it.name == v.firstOrNull() } ?: Aba.Inicio
                for ((a, s) in Aba.entries.zip(v.drop(1))) pilhas.getValue(a).addAll(s.split('\u001e').mapNotNull(::lida))
            }

        val Guarda = androidx.compose.runtime.saveable.listSaver<Navegacao, String>({ it.guardar() }, ::de)
    }
}

private val TELAS_SEM_DADOS =
    listOf(
        Tela.Amadas, Tela.Estatisticas, Tela.Configuracoes, Tela.LerQr, Tela.Pc, Tela.Escolha, Tela.EscolhaConferir, Tela.Conexao, Tela.Historico, Tela.Feedback, Tela.Guia,
        Tela.ImportarAuxio, Tela.Descobrir,
    ).associateBy { it::class.java.name.substringAfterLast('$') }

/** Uma tela em texto: o tipo e o que ela mostra. */
internal fun escrita(t: Tela): String =
    when (t) {
        is Tela.Album -> listOf("Album", t.qual.titulo, t.qual.artista, t.qual.faixa)
        is Tela.Artista -> listOf("Artista", t.nome)
        is Tela.Faixa -> listOf("Faixa", t.caminho)
        is Tela.Genero -> listOf("Genero", t.nome)
        is Tela.Categoria -> listOf("Categoria", t.chave)
        is Tela.Playlist -> listOf("Playlist", "${t.id}")
        is Tela.Pedido -> listOf("Pedido", t.id)
        is Tela.Faltando -> listOf("Faltando", t.artista)
        is Tela.EscolhaLista -> listOf("EscolhaLista", t.tipo)
        is Tela.EscolhaAlbum -> listOf("EscolhaAlbum", t.pasta)
        is Tela.ConfigGrupo -> listOf("ConfigGrupo", t.g)
        Tela.Raiz, Tela.Amadas, Tela.Estatisticas, Tela.Configuracoes, Tela.LerQr, Tela.Pc, Tela.Escolha, Tela.EscolhaConferir, Tela.Conexao, Tela.Historico, Tela.Feedback, Tela.Guia,
        Tela.ImportarAuxio, Tela.Descobrir -> listOf(t::class.java.name.substringAfterLast('$'))
    }.joinToString("\u001f")

/** `null`: um texto de outra versão do app, que esta não conhece. */
internal fun lida(s: String): Tela? {
    val v = s.split('\u001f')
    val a = v.getOrNull(1) ?: return TELAS_SEM_DADOS[v[0]]
    return when (v[0]) {
        "Album" -> if (v.size == 4) Tela.Album(QualAlbum(a, v[2], v[3])) else null
        "Artista" -> Tela.Artista(a)
        "Faixa" -> Tela.Faixa(a)
        "Genero" -> Tela.Genero(a)
        "Categoria" -> Tela.Categoria(a)
        "Playlist" -> a.toLongOrNull()?.let { Tela.Playlist(it) }
        "Pedido" -> Tela.Pedido(a)
        "Faltando" -> Tela.Faltando(a)
        "EscolhaLista" -> Tela.EscolhaLista(a)
        "EscolhaAlbum" -> Tela.EscolhaAlbum(a)
        "ConfigGrupo" -> Tela.ConfigGrupo(a)
        else -> null
    }
}

/** A tela do que ainda está na coleção; o que saiu dela com a tela aberta deixa um aviso no lugar. */
@Composable
private fun SeAchar(i: Int?, tela: @Composable (Int) -> Unit) {
    if (i != null) return tela(i)
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Vazio(Icones.disc3, app.audiophile.tr("Nada aqui"), "") }
}

@Composable
fun App() {
    val ctxMov = androidx.compose.ui.platform.LocalContext.current
    app.audiophile.tema.Tokens.reduzido = estado.prefs.movimentoReduzido ||
        android.provider.Settings.Global.getFloat(ctxMov.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    val nav = androidx.compose.runtime.saveable.rememberSaveable(saver = Navegacao.Guarda) { Navegacao() }
    Ui.nav = nav
    // a conexão nasce no relay e passa ao direto em segundos: a faixa pausada já fica pronta na qualidade do caminho novo
    androidx.compose.runtime.LaunchedEffect(estado.pc.ligacao) {
        if (estado.pc.ligacao == app.audiophile.Ligacao.Ok) {
            repeat(5) {
                kotlinx.coroutines.delay(2_000)
                estado.tocador.adiantar()
            }
        }
    }
    androidx.compose.runtime.LaunchedEffect(Ui.pendente) {
        Ui.pendente?.let {
            Ui.pendente = null
            it()
        }
    }
    val c = estado.colecao
    val guardado = rememberSaveableStateHolder()
    AnotarTelas()
    AoVoltar(nav.podeVoltar) { nav.voltar() }

    val tocando = estado.tocador.atual != null
    // a faixa saiu da coleção com o player aberto: sem isto ele seguia "aberto" sem aparecer, e o voltar não fazia nada
    LaunchedEffect(tocando, c != null) {
        if (c != null && !tocando) {
            Ui.player = false
            Ui.letra = false
        }
    }
    val barra = comLetra(64.dp) + WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val baixo = barra + (if (tocando) comLetra(60.dp) + 4.dp else 0.dp) + Tokens.x4
    val pad = PaddingValues(bottom = baixo)

    Box(Modifier.fillMaxSize().background(cores.bg)) {
        val chave = Triple(nav.aba, nav.pilha.size, nav.topo)
        AnimatedContent(
            targetState = chave,
            transitionSpec = {
                when (nav.sentido) {
                    1 -> (slideInHorizontally(Tokens.smooth()) { it / 4 } + fadeIn(tween(Tokens.msFade))) togetherWith
                        fadeOut(tween(Tokens.msFadeShort))
                    -1 -> fadeIn(tween(Tokens.msFade)) togetherWith
                        (slideOutHorizontally(Tokens.smooth()) { it / 4 } + fadeOut(tween(Tokens.msFadeShort)))
                    else -> fadeIn(tween(Tokens.msFade)) togetherWith fadeOut(tween(Tokens.msFadeShort))
                }
            },
            label = "telas",
        ) { (aba, n, tela) ->
            guardado.SaveableStateProvider("$aba/$n/$tela") {
                if (c == null) {
                    // 1.0.3: a coleção ainda vem do núcleo; um sinal de vida em vez da tela preta
                    Box(Modifier.fillMaxSize(), contentAlignment = androidx.compose.ui.Alignment.Center) {
                        androidx.compose.material3.CircularProgressIndicator(color = app.audiophile.tema.acento, strokeWidth = 3.dp)
                    }
                } else {
                    when (tela) {
                        Tela.Raiz ->
                            when (aba) {
                                Aba.Inicio -> TelaInicio(c, nav, pad)
                                Aba.Buscar -> TelaBuscar(c, nav, pad)
                                Aba.Biblioteca -> TelaBiblioteca(c, nav, pad)
                                Aba.Voce -> TelaVoce(c, nav, pad)
                            }
                        is Tela.Album -> SeAchar(c.ondeAlbum(tela.qual)) { TelaAlbum(c, it, nav, pad) }
                        is Tela.Artista -> SeAchar(c.artistaPorNome[tela.nome]) { TelaArtista(c, it, nav, pad) }
                        is Tela.Faixa -> SeAchar(c.porCaminho[tela.caminho]) { TelaFaixa(c, it, nav, pad) }
                        is Tela.Genero -> SeAchar(c.ondeGenero(tela.nome)) { TelaGenero(c, it, nav, pad) }
                        is Tela.Categoria -> TelaCategoria(c, tela.chave, nav, pad)
                        Tela.Amadas -> TelaAmadas(c, nav, pad)
                        is Tela.Playlist -> TelaPlaylist(c, tela.id, nav, pad)
                        Tela.Estatisticas -> TelaEstatisticas(c, nav, pad)
                        Tela.Descobrir -> TelaDescobrir(c, nav, pad)
                        is Tela.ConfigGrupo -> TelaConfiguracoes(nav, pad, tela.g)
                        Tela.Configuracoes -> TelaConfiguracoes(nav, pad)
                        is Tela.Pedido -> TelaPedido(tela.id, nav, pad)
                        is Tela.Faltando -> TelaFaltando(tela.artista, nav, pad)
                        Tela.LerQr -> TelaLerQr(nav)
                        Tela.Pc -> TelaPc(c, nav, pad)
                        Tela.Escolha -> TelaEscolha(nav, pad)
                        Tela.EscolhaConferir -> TelaEscolha(nav, pad, conferirJa = true)
                        is Tela.EscolhaLista -> TelaEscolhaLista(tela.tipo, nav, pad)
                        is Tela.EscolhaAlbum -> TelaEscolhaAlbum(tela.pasta, nav, pad)
                        Tela.Conexao -> TelaConexao(nav, pad)
                        Tela.Historico -> TelaHistorico(c, nav, pad)
                        Tela.ImportarAuxio -> TelaImportarAuxio(nav, pad)
                        Tela.Feedback -> TelaFeedback(nav, pad)
                        Tela.Guia -> TelaGuia(nav, pad)
                    }
                }
            }
        }

        // 1.0.1: o topo da tela: o que rola não passa por baixo do relógio e dos ícones da barra de status
        // (as capas e os títulos "vazavam" ali). No Descobrir, que é capa de ponta a ponta, só um véu.
        Box(
            Modifier.align(Alignment.TopCenter)
                .fillMaxWidth()
                .windowInsetsTopHeight(WindowInsets.statusBars)
                .background(
                    when (nav.topo) {
                        Tela.Descobrir -> Color.Black.copy(alpha = 0.25f)
                        // as páginas com o degradê da capa no topo têm a barra delas, que fica opaca ao rolar
                        is Tela.Album, is Tela.Artista, is Tela.Playlist, is Tela.Genero, is Tela.Faixa, is Tela.Categoria, Tela.Amadas -> Color.Transparent
                        else -> cores.bg
                    }
                )
        )

        // o pé da tela: o conteúdo some num degradê atrás do mini-player e da barra de abas
        Column(
            Modifier.align(Alignment.BottomCenter)
                .fillMaxWidth()
                .background(Brush.verticalGradient(0f to Color.Transparent, 0.3f to cores.bg.copy(alpha = 0.88f), 0.55f to cores.bg))
                .padding(top = Tokens.x6)
        ) {
            AnimatedVisibility(
                c != null && tocando,
                enter = slideInVertically(Tokens.bouncy()) { it } + fadeIn(),
                exit = slideOutVertically(Tokens.smooth()) { it } + fadeOut(),
            ) {
                if (c != null) MiniPlayer(c)
            }
            Ui.Aviso(Modifier)
            BarraAbas(nav)
        }

        // o player cheio sobe do mini-player
        AnimatedVisibility(
            c != null && tocando && Ui.player,
            enter = slideInVertically(Tokens.smooth()) { it } + fadeIn(tween(Tokens.msFade)),
            exit = slideOutVertically(Tokens.smooth()) { it } + fadeOut(tween(Tokens.msFade)),
        ) {
            if (c != null) PlayerCheio(c)
        }
        if (c != null) {
            if (Ui.fila) FolhaFila(c)
            Ui.acoes?.let { FolhaAcoes(c, it) }
            Ui.detalhes?.let { DialogoDetalhes(c, it) }
        }
        Ui.paraPlaylist?.let { FolhaParaPlaylist(it) }
        Ui.texto?.let { DialogoTexto(it) }
        var ofertaFechada by remember { mutableStateOf(false) }
        if (estado.pc.escolha.oferta && !ofertaFechada) FolhaOferta20(nav) { ofertaFechada = true }
        Ui.confirmar?.let { DialogoConfirmar(it) }

        app.audiophile.Feedback.previa?.let { FolhaPrevia(it) }

        // R7.12: a primeira execução guiada, por cima de tudo (quem já tinha dado acesso não vê)
        var boasVindas by remember { mutableStateOf(!estado.prefs.boasVindasVistas && !estado.permissao) }
        // sem as boas-vindas na frente, o lembrete do tutorial conta a partir de agora
        androidx.compose.runtime.LaunchedEffect(boasVindas) { if (!boasVindas) app.audiophile.Guia.convidado() }
        AnimatedVisibility(boasVindas, enter = fadeIn(tween(Tokens.msFade)), exit = fadeOut(tween(Tokens.msFade))) {
            BoasVindas(nav) {
                estado.prefs.boasVindasVistas = true
                boasVindas = false
            }
        }
        if (!boasVindas && app.audiophile.Feedback.queda != null) DialogoQueda()
    }
}

@Composable
private fun BarraAbas(nav: Navegacao) {
    val view = LocalView.current
    Row(
        Modifier.fillMaxWidth()
            .windowInsetsPadding(WindowInsets.navigationBars)
            .height(comLetra(64.dp)),
        horizontalArrangement = Arrangement.SpaceEvenly,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        for (a in Aba.entries) {
            val ativa = nav.aba == a
            Column(
                Modifier.weight(1f).fillMaxHeight().toque(0.9f, a.rotulo) {
                    view.tato(Tato.Tique)
                    nav.ir(a)
                }.semantics { selected = ativa },
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                Icon(a.icone, null, Modifier.size(24.dp), tint = if (ativa) cores.text else cores.textMuted)
                Spacer(Modifier.height(4.dp))
                Texto(a.rotulo, Tokens.tipoMicro, if (ativa) cores.text else cores.textMuted, peso = if (ativa) 600 else 450)
            }
        }
    }
}

/** O mini-player: a cor vem da capa; arrastar para os lados troca de faixa, como no Spotify. */
@Composable
private fun MiniPlayer(c: Colecao) {
    val t = estado.tocador
    val i = t.atual ?: return
    val f = c.faixas.getOrNull(i) ?: return
    val a = c.albuns[f.album.toInt()]
    val cor = coresDaCapa(a.capa)
    val view = LocalView.current
    val escopo = app.audiophile.ui.escopoDaTela()
    val dx = remember { Animatable(0f) }
    val limite = with(LocalDensity.current) { 72.dp.toPx() }

    Box(
        Modifier.padding(horizontal = Tokens.x2)
            .fillMaxWidth()
            .height(comLetra(60.dp))
            .clip(RoundedCornerShape(Tokens.raioMedium))
            .background(cor.fundo)
            // R7.8: segurar abre as ações da faixa
            .toque(0.99f, tr("Abrir o player"), longo = { view.tato(Tato.Contexto); Ui.acoes = Alvo.Faixa(f.caminho) }) { Ui.player = true }
            .pointerInput(Unit) {
                detectVerticalDragGestures { ch, d ->
                    if (d < -12) {
                        ch.consume()
                        if (!Ui.player) gesto("gesto.abriu_player") { Ui.player = true }
                    }
                }
            }
            .pointerInput(i) {
                detectHorizontalDragGestures(
                    onDragEnd = {
                        val v = dx.value
                        if (abs(v) > limite) {
                            view.tato(Tato.Soltar)
                            gesto("gesto.trocou_faixa", "proxima" vale (v < 0)) { if (v < 0) t.proxima() else t.anterior() }
                        }
                        escopo.launch { dx.animateTo(0f, Tokens.snappy()) }
                    },
                    onDragCancel = { escopo.launch { dx.animateTo(0f, Tokens.snappy()) } },
                ) { ch, d ->
                    ch.consume()
                    escopo.launch { dx.snapTo(dx.value + d) }
                }
            },
    ) {
        Row(
            Modifier.fillMaxSize().offset { IntOffset(dx.value.roundToInt(), 0) }.padding(start = Tokens.x2),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Capa(a.capa, Modifier.size(44.dp), raio = 4.dp)
            Spacer(Modifier.width(Tokens.x3))
            Column(Modifier.weight(1f)) {
                Texto(f.titulo, Tokens.tipoCallout, Color.White, peso = 600)
                // o que impede a música de tocar toma o lugar do artista
                Texto(if (t.esperandoPc) tr("Esperando o PC…") else t.erro ?: f.artistas.joinToString(", "), Tokens.tipoCaption, Color.White.copy(alpha = 0.72f))
            }
            // R7.8: o "+" (pôr numa playlist) fica sempre; o outro botão é o escolhido nos ajustes
            // com a letra muito grande, o título fica com o lugar dele (o "+" está também no player cheio)
            if (!estado.letraGrande) BotaoIcone(Icones.circlePlus, tr("Adicionar a uma playlist"), Color.White) {
                view.tato(Tato.Tique)
                Ui.paraPlaylist = listOf(f.caminho)
            }
            when (estado.prefs.acaoDaBarra) {
                AcaoDaBarra.Amar ->
                    BotaoIcone(if (f.amada) Icones.heartFill else Icones.heart, if (f.amada) tr("Tirar das amadas") else tr("Amar"), if (f.amada) cor.acento else Color.White) {
                        view.tato(Tato.Confirmar)
                        estado.amar(listOf(f.caminho), !f.amada)
                    }
                AcaoDaBarra.Proxima -> BotaoIcone(Icones.skipForward, tr("Próxima"), Color.White) { view.tato(Tato.Tique); t.proxima() }
                AcaoDaBarra.Repetir ->
                    BotaoIcone(if (t.repetir == Player.REPEAT_MODE_ONE) Icones.repeat1 else Icones.repeat, tr("Repetir"), if (t.repetir != Player.REPEAT_MODE_OFF) cor.acento else Color.White) {
                        view.tato(Tato.Tique)
                        t.alternarRepetir()
                    }
                AcaoDaBarra.Embaralhar -> BotaoIcone(Icones.shuffle, tr("Embaralhar"), if (t.embaralhado) cor.acento else Color.White) { view.tato(Tato.Tique); t.alternarEmbaralhar() }
            }
            BotaoIcone(if (t.tocando) Icones.pause else Icones.play, if (t.tocando) tr("Pausar") else tr("Tocar"), Color.White) {
                view.tato(Tato.Confirmar)
                t.alternar()
            }
        }
        // o andamento: uma linha fina no pé do cartão
        val frac = if (t.durMs > 0) (t.posMs.toFloat() / t.durMs).coerceIn(0f, 1f) else 0f
        Box(Modifier.align(Alignment.BottomStart).padding(horizontal = Tokens.x2).fillMaxWidth().height(2.dp).clip(RoundedCornerShape(1.dp)).background(Color.White.copy(alpha = 0.25f))) {
            Box(Modifier.fillMaxWidth(frac).fillMaxHeight().background(Color.White))
        }
    }
}
