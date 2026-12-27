package app.audiophile.ui

import android.net.Uri
import android.os.Environment
import android.provider.DocumentsContract
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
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
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import app.audiophile.AcaoDaBarra
import app.audiophile.AcentoEscolhido
import app.audiophile.Idioma
import app.audiophile.ModoCapas
import app.audiophile.ModoGanho
import app.audiophile.Registro
import app.audiophile.TemaEscolhido
import app.audiophile.TocarDe
import app.audiophile.estado
import app.audiophile.nomeIdioma
import app.audiophile.runCatching
import app.audiophile.tema.Combinacao
import app.audiophile.tema.Icones
import app.audiophile.tema.Tato
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.acentoTexto
import app.audiophile.tema.cores
import app.audiophile.tema.tato
import app.audiophile.tr
import app.audiophile.trChave
import app.audiophile.trf
import app.audiophile.vale
import kotlin.math.roundToInt
import uniffi.audiophile_nucleo.versao

/** De um URI de árvore do seletor do sistema ao caminho que o núcleo varre. */
fun caminhoDaArvore(uri: Uri): String? {
    val id = runCatching { DocumentsContract.getTreeDocumentId(uri) }.getOrNull() ?: return null
    val (vol, resto) = id.split(':', limit = 2).let { it[0] to it.getOrElse(1) { "" } }
    val raiz = if (vol == "primary") Environment.getExternalStorageDirectory().absolutePath else "/storage/$vol"
    return if (resto.isEmpty()) raiz else "$raiz/$resto"
}

/**
 * As configurações: todas as do Auxio (aparência, biblioteca, reprodução), as do PC e as novas (tato,
 * sons, movimento reduzido, bit-perfect, diagnóstico). Cada uma diz o que faz numa linha.
 */
@Composable
fun TelaConfiguracoes(nav: Navegacao, pad: PaddingValues, grupo: String? = null) {
    val p = estado.prefs
    val ctx = LocalContext.current
    val escolherPasta = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        uri?.let { caminhoDaArvore(it) }?.let { cm ->
            p.pastas = (p.pastas + cm).distinct()
            estado.varrer()
        }
    }
    val excluirPasta = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        uri?.let { caminhoDaArvore(it) }?.let { cm ->
            p.excluidas = (p.excluidas + cm).distinct()
            estado.configurar()
            estado.recarregar()
        }
    }
    var escolha by remember { mutableStateOf<Escolha<*>?>(null) }

    LazyColumn(Modifier.fillMaxSize().background(cores.bg), contentPadding = pad) {
        item(key = "topo") {
            Row(Modifier.windowInsetsPadding(WindowInsets.statusBars).height(comLetra(56.dp)).padding(horizontal = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
                BotaoIcone(Icones.arrowLeft, tr("Voltar")) { nav.voltar() }
                Texto(grupo?.let { g -> GRUPOS.first { it.chave == g }.titulo.let(::tr) } ?: tr("Configurações"), Tokens.tipoHeadline)
            }
        }
        // 1.0.1: a primeira tela é só a lista dos grupos; cada grupo abre numa tela dele
        if (grupo == null) {
            items(GRUPOS, key = { "g-${it.chave}" }) { g -> Opcao(g.icone, tr(g.titulo), resumoDoGrupo(g.chave)) { nav.abrir(Tela.ConfigGrupo(g.chave)) } }
        }

        if (grupo == "aparencia") {
        item(key = "tema") { Opcao(Icones.moon, tr("Tema"), p.tema.rotulo) { escolha = Escolha(tr("Tema"), TemaEscolhido.entries, p.tema, { it.rotulo }) { p.tema = it } } }
        item(key = "cores") { Opcao(Icones.palette, tr("Cores"), p.cores.rotulo) { escolha = Escolha(tr("Cores"), Combinacao.entries, p.cores, { it.rotulo }) { p.cores = it } } }
        item(key = "acento") { Opcao(Icones.palette, tr("Cor de destaque"), p.acento.rotulo) { escolha = Escolha(tr("Cor de destaque"), AcentoEscolhido.entries, p.acento, { it.rotulo }) { p.acento = it } } }
        item(key = "cantos") { Interruptor(Icones.layoutGrid, tr("Cantos arredondados"), tr("Nas capas e nos cartões"), p.cantosRedondos) { p.cantosRedondos = it } }
        item(key = "capas") { Opcao(Icones.disc3, tr("Capas"), p.modoCapas.rotulo) { escolha = Escolha(tr("Capas"), ModoCapas.entries, p.modoCapas, { it.rotulo }) { p.modoCapas = it } } }
        item(key = "quadradas") { Interruptor(Icones.layoutGrid, tr("Capas quadradas"), tr("Corta as capas que não são quadradas, em vez de mostrar inteiras"), p.capasQuadradas) { p.capasQuadradas = it } }
        item(key = "abas") { Fichas() }
        item(key = "colab") {
            Interruptor(Icones.users, tr("Esconder colaboradores"), tr("Artistas que só participam de faixas ficam fora da lista de artistas"), p.esconderColaboradores) {
                p.esconderColaboradores = it
                estado.configurar()
                estado.recarregar()
            }
        }
        item(key = "barra") { Opcao(Icones.slidersHorizontal, tr("Botão do mini-player"), p.acaoDaBarra.rotulo) { escolha = Escolha(tr("Botão do mini-player"), AcaoDaBarra.entries, p.acaoDaBarra, { it.rotulo }) { p.acaoDaBarra = it } } }
        item(key = "filtros") { Interruptor(Icones.search, tr("Filtros na busca"), tr("Fichas de Faixas, Álbuns e Artistas nos resultados"), p.filtrosDaBusca) { p.filtrosDaBusca = it } }

        }
        if (grupo == "reproducao") {
        item(key = "rg") { Opcao(Icones.audioWaveform, tr("ReplayGain"), p.modoGanho.rotulo) { escolha = Escolha(tr("ReplayGain"), ModoGanho.entries, p.modoGanho, { it.rotulo }) { p.modoGanho = it; estado.tocador.reaplicarGanho() } } }
        if (p.modoGanho != ModoGanho.Desligado) {
            item(key = "preamp-com") { Deslizante(tr("Pré-amplificação com ReplayGain"), p.preAmpCom, -15f, 15f, "dB") { p.preAmpCom = it; estado.tocador.reaplicarGanho() } }
            item(key = "preamp-sem") { Deslizante(tr("Pré-amplificação sem ReplayGain"), p.preAmpSem, -15f, 15f, "dB") { p.preAmpSem = it; estado.tocador.reaplicarGanho() } }
        }
        item(key = "bp") {
            Interruptor(
                Icones.zap,
                tr("Bit-perfect no DAC USB"),
                tr("Android 14+: o DAC recebe a faixa na taxa e nos bits originais, sem mistura nem ganho. Vale a partir da próxima abertura do app."),
                p.bitPerfeito,
            ) { p.bitPerfeito = it; estado.tocador.reaplicarGanho() }
        }
        item(key = "letras") {
            Interruptor(
                Icones.micVocal,
                tr("Buscar letras na internet"),
                tr("Procura no LRCLIB a letra que falta e o tempo de cada palavra (vão só artista, título, álbum e duração) e guarda no app"),
                p.letrasOnline,
            ) { p.letrasOnline = it }
        }
        item(key = "fone") { Interruptor(Icones.headphones, tr("Tocar ao conectar o fone"), tr("Com fio, Bluetooth ou USB"), p.autoplayFone) { p.autoplayFone = it } }
        item(key = "lista") { Opcao(Icones.listMusic, tr("Ao tocar uma faixa de uma lista"), p.tocarNaLista.rotulo) { escolha = Escolha(tr("Ao tocar de uma lista, tocar…"), TocarDe.entries, p.tocarNaLista, { it.rotulo }) { p.tocarNaLista = it } } }
        item(key = "pai") { Opcao(Icones.disc3, tr("Ao tocar de um álbum ou artista"), p.tocarNoPai.rotulo) { escolha = Escolha(tr("Ao tocar de um álbum ou artista, tocar…"), TocarDe.entries, p.tocarNoPai, { it.rotulo }) { p.tocarNoPai = it } } }
        item(key = "emb") { Interruptor(Icones.shuffle, tr("Manter o embaralhado"), tr("Tocar outra lista continua embaralhando se já estava"), p.manterEmbaralhado) { p.manterEmbaralhado = it } }
        item(key = "ant") { Interruptor(Icones.skipBack, tr("Anterior volta ao começo"), tr("Depois de 3 segundos, “anterior” reinicia a faixa"), p.anteriorVolta) { p.anteriorVolta = it } }
        item(key = "rep") { Interruptor(Icones.repeat1, tr("Pausar ao repetir"), tr("No “repetir a faixa”, pausa no fim em vez de recomeçar"), p.pausarAoRepetir) { p.pausarAoRepetir = it } }
        item(key = "pausa") { Interruptor(Icones.pause, tr("Lembrar a pausa"), tr("Pular de faixa pausado continua pausado"), p.lembrarPausa) { p.lembrarPausa = it } }
        item(key = "sair") { Interruptor(Icones.x, tr("Parar ao fechar o app"), tr("Tirar o app dos recentes para a música"), p.pararAoFechar) { p.pararAoFechar = it } }

        }
        if (grupo == "biblioteca") {
        item(key = "pastas-t") { Subtitulo(tr("Pastas com música"), tr("Sem nenhuma, a pasta Música do aparelho. A pasta do PC sempre entra.")) }
        items(p.pastas, key = { "pa$it" }) { cm -> LinhaPasta(cm) { p.pastas = p.pastas - cm; estado.varrer() } }
        item(key = "pastas-add") { Opcao(Icones.folderPlus, tr("Adicionar pasta"), null) { escolherPasta.launch(null) } }
        item(key = "dest-sync") {
            // a música do PC: à vista em Música/Audiophile com a permissão; sem ela, na pasta privada do app
            val publica = estado.podeUsarPastaPublica()
            Opcao(
                Icones.folderOpen,
                tr("Música que vem do PC"),
                if (publica) estado.pastaSync else tr("Na pasta privada do app, que o Android esconde dos outros apps. Toque para permitir o acesso aos arquivos e ela vai para Música/Audiophile."),
            ) {
                if (!publica && android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R) {
                    val i =
                        android.content.Intent(
                            android.provider.Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                            android.net.Uri.parse("package:" + ctx.packageName),
                        )
                    runCatching { ctx.startActivity(i) }
                        .onFailure { ctx.startActivity(android.content.Intent(android.provider.Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION)) }
                } else if (publica) {
                    Ui.avisar(tr("Leva a música na próxima sincronização"))
                    app.audiophile.Sincronizacao.agendar(ctx, p, agora = true)
                }
            }
        }
        item(key = "excl-t") { Subtitulo(tr("Pastas excluídas"), tr("O que está nelas fica fora da coleção")) }
        items(p.excluidas, key = { "ex$it" }) { cm -> LinhaPasta(cm) { p.excluidas = p.excluidas - cm; estado.configurar(); estado.recarregar() } }
        item(key = "excl-add") { Opcao(Icones.folderX, tr("Excluir uma pasta"), null) { excluirPasta.launch(null) } }
        item(key = "observar") { Interruptor(Icones.eye, tr("Observar mudanças"), tr("Música nova ou apagada entra na coleção sozinha"), p.observar) { p.observar = it; estado.observar() } }
        item(key = "ocultos") { Interruptor(Icones.eyeOff, tr("Incluir ocultos"), tr("Arquivos e pastas que começam com ponto"), p.ocultos) { p.ocultos = it; estado.configurar(); estado.varrer() } }
        item(key = "somusica") { Interruptor(Icones.music, tr("Só música"), tr("Deixa de fora toques, alarmes, gravações e audiolivros"), p.soMusica) { p.soMusica = it; estado.configurar(); estado.recarregar() } }
        item(key = "sep") {
            Opcao(Icones.users, tr("Separadores de artistas"), p.separadores.joinToString("  ").ifBlank { tr("Os padrões ( ; / feat. & )") }) {
                Ui.texto =
                    PedidoTexto(tr("Separadores (um espaço entre eles)"), p.separadores.joinToString(" "), tr("Salvar")) { t ->
                        p.separadores = t.split(' ').filter { it.isNotBlank() }
                        estado.configurar()
                        estado.recarregar()
                    }
            }
        }
        item(key = "ord-album") { OrdemFaixas(tr("Faixas no álbum"), listOf("Disco", "Alfabetica", "MaisTocados"), p.ordemFaixasDoAlbum) { p.ordemFaixasDoAlbum = it }.let { e -> Opcao(Icones.disc3, e.titulo, rotuloOrdem(p.ordemFaixasDoAlbum)) { escolha = e } } }
        item(key = "ord-artista") { OrdemFaixas(tr("Faixas do artista (tocar tudo)"), listOf("MaisTocados", "Ano", "Alfabetica", "Recentes"), p.ordemFaixasDoArtista) { p.ordemFaixasDoArtista = it }.let { e -> Opcao(Icones.userRound, e.titulo, rotuloOrdem(p.ordemFaixasDoArtista)) { escolha = e } } }
        item(key = "ord-genero") { OrdemFaixas(tr("Faixas do gênero (tocar tudo)"), listOf("Alfabetica", "MaisTocados", "Ano", "Recentes"), p.ordemFaixasDoGenero) { p.ordemFaixasDoGenero = it }.let { e -> Opcao(Icones.tags, e.titulo, rotuloOrdem(p.ordemFaixasDoGenero)) { escolha = e } } }
        item(key = "artigos") { Interruptor(Icones.arrowUpDown, tr("Ordenar sem artigos"), tr("“The Beatles” fica no B"), p.ordenarSemArtigos) { p.ordenarSemArtigos = it } }
        item(key = "varrer") { Opcao(Icones.refreshCw, tr("Procurar música agora"), null) { estado.varrer(); Ui.avisar(tr("Procurando música nova")) } }
        item(key = "refazer") {
            Opcao(Icones.rotateCcw, tr("Ler tudo de novo"), tr("Relê as etiquetas de todos os arquivos")) {
                Ui.confirmar = Triple(tr("Ler tudo de novo?"), tr("Pode levar alguns minutos numa coleção grande. Contagens e amadas ficam.")) { estado.varrer(tudo = true) }
            }
        }

        item(key = "auxio") { Opcao(Icones.upload, tr("Trazer do Auxio Plus"), tr("Estatísticas, playlists e configurações do backup dele")) { nav.abrir(Tela.ImportarAuxio) } }

        }
        if (grupo == "ouvir") ajustesDeOuvir(nav, ctx) { escolha = it }
        if (grupo == "pc") {
        item(key = "est") { Interruptor(Icones.chartBar, tr("Estatísticas junto com o PC"), tr("Na sincronização, as daqui vão ao PC e o que tocou no PC entra nas daqui"), p.enviarEstatisticas) { p.enviarEstatisticas = it } }
        item(key = "pls") { Interruptor(Icones.listMusic, tr("Mandar playlists ao PC"), tr("As playlists daqui aparecem no PC"), p.enviarPlaylists) { p.enviarPlaylists = it } }
        item(key = "tasker") { Interruptor(Icones.zap, tr("Pedidos do Tasker"), tr("Outros apps do celular podem mandar o PC buscar e baixar música"), p.pedidosDoTasker) { p.pedidosDoTasker = it } }
        item(key = "pc") { Opcao(Icones.monitor, tr("Pareamento e sincronização"), estado.pc.info?.nome ?: tr("Nenhum PC")) { nav.irPc() } }

        }
        if (grupo == "aparencia") secao(tr("Idioma e toque"))
        if (grupo == "aparencia") {
        item(key = "idioma") {
            Escolha(tr("Idioma"), listOf("sistema") + Idioma.oferecidos().map { it.first }, p.idioma, ::nomeIdioma) { p.idioma = it; Idioma.definir(it) }
                .let { e -> Opcao(Icones.languages, e.titulo, nomeIdioma(p.idioma)) { escolha = e } }
        }
        item(key = "tato") { Interruptor(Icones.smartphone, tr("Vibração ao tocar"), tr("Toques curtos ao confirmar, arrastar e soltar"), p.tato) { p.tato = it } }
        item(key = "sons") { Interruptor(Icones.volume2, tr("Sons da interface"), tr("Cliques discretos (−26 dB); mudos no bit-perfect"), p.sons) { p.sons = it } }
        item(key = "mov") { Interruptor(Icones.sparkles, tr("Menos movimento"), tr("Sem desfoque nem animações longas"), p.movimentoReduzido) { p.movimentoReduzido = it } }

        }
        if (grupo == "sobre") {
        item(key = "versao") { Opcao(Icones.info, tr("Audiophile"), "Versão ${ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName} · núcleo ${runCatching { versao() }.getOrDefault("?")}") {} }
        item(key = "diag") {
            Opcao(Icones.messageSquareHeart, tr("Feedback"), tr("Conte um problema, uma ideia ou o que achou")) { nav.abrir(Tela.Feedback) }
        }
        item(key = "dados") { ChaveDados() }
        item(key = "copias") { CopiasDaBiblioteca() }
        item(key = "licencas") { Opcao(Icones.textQuote, tr("Licenças"), tr("Figtree (OFL), Lucide (ISC), Media3, ZXing, CameraX (Apache 2.0)")) {} }
        }
        if (grupo == "atualizacoes") {
            item(key = "atu-estado") { EstadoAtualizacao() }
            item(key = "atu-abrir") { Interruptor(Icones.refreshCw, tr("Procurar ao abrir"), tr("Uma vez por dia, no GitHub do Audiophile; só avisa se houver versão nova"), p.atualizarAoAbrir) { p.atualizarAoAbrir = it } }
        }
    }
    escolha?.let { e -> FolhaEscolha(e) { escolha = null } }
}

/** R11: as cópias que o app fez sozinho antes de mudar a estrutura da biblioteca, e a volta a uma delas. */
@Composable
private fun CopiasDaBiblioteca() {
    val ctx = LocalContext.current
    val pasta = ctx.filesDir.absolutePath
    val copias = remember { runCatching { uniffi.audiophile_nucleo.copiasDaBiblioteca(pasta) }.getOrDefault(emptyList()) }
    for (c in copias) {
        val dia = java.text.DateFormat.getDateTimeInstance(java.text.DateFormat.MEDIUM, java.text.DateFormat.SHORT).format(java.util.Date(c.quando * 1000))
        Opcao(Icones.history, trf("Voltar à cópia de {dia}", "dia" to dia), trf("A biblioteca do celular como estava · {mb}", "mb" to android.text.format.Formatter.formatShortFileSize(ctx, c.bytes.toLong()))) {
            Ui.confirmar =
                Triple(
                    trf("Voltar à cópia de {dia}?", "dia" to dia),
                    tr("O app reabre com as playlists, as “Amei” e as estatísticas daquele dia. A biblioteca de agora também fica guardada. Os arquivos de música não mudam."),
                ) {
                    runCatching { uniffi.audiophile_nucleo.voltarACopia(pasta, c.arquivo) }
                        .onSuccess {
                            // só um processo novo troca o banco: nada pode estar com ele aberto
                            ctx.startActivity(android.content.Intent.makeRestartActivityTask(ctx.packageManager.getLaunchIntentForPackage(ctx.packageName)!!.component))
                            Runtime.getRuntime().exit(0)
                        }
                        .onFailure { Registro.e("copia.voltar", it); Ui.avisarErro(tr("Não deu para voltar à cópia")) }
                }
        }
    }
}

/** Os grupos da primeira tela das configurações (1.0.1: antes era tudo numa lista só). */
class GrupoConfig(val chave: String, val titulo: String, val icone: ImageVector)

val GRUPOS =
    listOf(
        GrupoConfig("aparencia", trChave("Aparência e idioma"), Icones.palette),
        GrupoConfig("reproducao", trChave("Reprodução"), Icones.audioWaveform),
        GrupoConfig("biblioteca", trChave("Biblioteca"), Icones.library),
        GrupoConfig("ouvir", trChave("Ouvir a coleção do PC"), Icones.cloud),
        GrupoConfig("pc", trChave("PC e sincronização"), Icones.monitor),
        GrupoConfig("atualizacoes", trChave("Atualizações"), Icones.download),
        GrupoConfig("sobre", trChave("Sobre"), Icones.info),
    )

@Composable
private fun resumoDoGrupo(g: String): String {
    val p = estado.prefs
    return when (g) {
        "aparencia" -> listOf(p.tema.rotulo, p.acento.rotulo, nomeIdioma(p.idioma)).joinToString(" · ")
        "reproducao" -> listOf(tr("ReplayGain") + ": " + p.modoGanho.rotulo, if (p.bitPerfeito) tr("bit-perfect") else null).filterNotNull().joinToString(" · ")
        "biblioteca" -> if (p.pastas.isEmpty()) tr("Pasta Música do aparelho") else plural(p.pastas.size, tr("pasta"), tr("pastas"))
        "ouvir" -> trf("Em casa: {a} · fora: {b}", "a" to app.audiophile.Qualidade.de(p.somEmCasa)?.rotulo, "b" to app.audiophile.Qualidade.de(p.somFora)?.rotulo)
        "pc" -> estado.pc.info?.nome ?: tr("Nenhum PC")
        "atualizacoes" ->
            when (val s = app.audiophile.Atualizador.situacao) {
                is app.audiophile.Atualizador.Situacao.Disponivel -> trf("Versão {v} disponível", "v" to s.v.nome)
                else -> trf("Versão {v}", "v" to app.audiophile.Atualizador.versaoInstalada(LocalContext.current))
            }
        else -> tr("Versão, feedback e licenças")
    }
}

private fun rotuloOrdem(o: String) =
    when (o) {
        "Disco" -> tr("Na ordem do disco")
        "Alfabetica" -> tr("Alfabética")
        "MaisTocados" -> tr("Mais tocadas primeiro")
        "Recentes" -> tr("Tocadas há pouco primeiro")
        "Ano" -> tr("Por ano")
        else -> o
    }

private fun OrdemFaixas(titulo: String, opcoes: List<String>, atual: String, mudar: (String) -> Unit) = Escolha(titulo, opcoes, atual, ::rotuloOrdem, mudar)

/** Uma escolha entre opções, numa folha (tema, acento, ReplayGain...). */
class Escolha<T>(val titulo: String, val opcoes: List<T>, val atual: T, val rotulo: (T) -> String, val aoEscolher: (T) -> Unit)

@Composable
private fun <T> FolhaEscolha(e: Escolha<T>, fechar: () -> Unit) {
    val view = LocalView.current
    Folha("Escolha", fechar) {
        Texto(e.titulo, Tokens.tipoTitle2, modifier = Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2))
        Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = Tokens.x6)) {
            for (o in e.opcoes) {
                Row(
                    Modifier.fillMaxWidth().height(comLetra(52.dp)).toque(0.98f, e.rotulo(o)) {
                        view.tato(Tato.Confirmar)
                        e.aoEscolher(o)
                        fechar()
                    }.padding(horizontal = Tokens.x4),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (o is Combinacao) {
                        // o fundo e o destaque da combinação, na mesma bolinha
                        Box(Modifier.size(24.dp).clip(CircleShape).background(o.escuro.surfaceOverlay), Alignment.Center) { Box(Modifier.size(12.dp).clip(CircleShape).background(o.destaque)) }
                        Spacer(Modifier.width(Tokens.x3))
                    }
                    if (o is AcentoEscolhido && o != AcentoEscolhido.DaCapa) {
                        Box(Modifier.size(20.dp).clip(CircleShape).background(Color(o.cor)))
                        Spacer(Modifier.width(Tokens.x3))
                    }
                    Texto(e.rotulo(o), Tokens.tipoBody, if (o == e.atual) acentoTexto else cores.text, modifier = Modifier.weight(1f))
                    if (o == e.atual) Icon(Icones.check, null, Modifier.size(20.dp), tint = acento)
                }
            }
        }
    }
}

internal fun LazyListScope.secao(t: String) {
    item(key = "s-$t") { Texto(t, Tokens.tipoHeadline, acentoTexto, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x6, bottom = Tokens.x2)) }
}

@Composable
internal fun Subtitulo(t: String, sub: String) {
    Column(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2)) {
        Texto(t, Tokens.tipoBody)
        Texto(sub, Tokens.tipoCaption, cores.textMuted, linhas = 2)
    }
}

@Composable
internal fun Opcao(icone: ImageVector, titulo: String, valor: String?, acao: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).toque(0.99f, titulo, acao = acao).padding(horizontal = Tokens.x4, vertical = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
        Icon(icone, null, Modifier.size(22.dp), tint = cores.textMuted)
        Spacer(Modifier.width(Tokens.x4))
        Column(Modifier.weight(1f)) {
            Texto(titulo, Tokens.tipoBody)
            if (valor != null) Texto(valor, Tokens.tipoCaption, cores.textMuted, linhas = 2)
        }
    }
}

@Composable
internal fun Interruptor(icone: ImageVector, titulo: String, sub: String?, valor: Boolean, mudar: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).toque(0.99f, titulo) { mudar(!valor) }.padding(horizontal = Tokens.x4, vertical = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
        Icon(icone, null, Modifier.size(22.dp), tint = cores.textMuted)
        Spacer(Modifier.width(Tokens.x4))
        Column(Modifier.weight(1f)) {
            Texto(titulo, Tokens.tipoBody)
            if (sub != null) Texto(sub, Tokens.tipoCaption, cores.textMuted, linhas = 5)
        }
        Spacer(Modifier.width(Tokens.x3))
        Chave(valor, mudar)
    }
}

@Composable
private fun LinhaPasta(caminho: String, tirar: () -> Unit) {
    Row(Modifier.fillMaxWidth().height(comLetra(52.dp)).padding(start = Tokens.x4 + 22.dp + Tokens.x4, end = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
        Icon(Icones.folderOpen, null, Modifier.size(18.dp), tint = cores.textMuted)
        Spacer(Modifier.width(Tokens.x2))
        Texto(caminho.removePrefix(Environment.getExternalStorageDirectory().absolutePath).ifBlank { "/" }, Tokens.tipoCallout, modifier = Modifier.weight(1f))
        BotaoIcone(Icones.x, trf("Tirar {caminho}", "caminho" to caminho), cores.textMuted, 18.dp, tirar)
    }
}

/** Um controle deslizante em passos de 0,5 dB. */
@Composable
private fun Deslizante(titulo: String, valor: Float, min: Float, max: Float, unidade: String, mudar: (Float) -> Unit) {
    val view = LocalView.current
    var v by remember(valor) { mutableStateOf(valor) }
    Column(Modifier.padding(start = Tokens.x4 + 22.dp + Tokens.x4, end = Tokens.x4, top = Tokens.x1, bottom = Tokens.x2)) {
        Row {
            Texto(titulo, Tokens.tipoCallout, modifier = Modifier.weight(1f))
            Texto("%+.1f $unidade".format(v), Tokens.tipoCallout, acentoTexto, numeros = true)
        }
        BoxWithConstraints(
            Modifier.fillMaxWidth().height(32.dp)
                .pointerInput(Unit) {
                    fun para(x: Float) = ((min + (x / size.width).coerceIn(0f, 1f) * (max - min)) * 2).roundToInt() / 2f
                    detectTapGestures { o -> v = para(o.x); gesto("gesto.barra", "opcao" vale Registro.daTela(titulo), "valor" vale v) { mudar(v) }; view.tato(Tato.Tique) }
                }
                .pointerInput(Unit) {
                    fun para(x: Float) = ((min + (x / size.width).coerceIn(0f, 1f) * (max - min)) * 2).roundToInt() / 2f
                    detectHorizontalDragGestures(onDragEnd = { gesto("gesto.barra", "opcao" vale Registro.daTela(titulo), "valor" vale v) { mudar(v) }; view.tato(Tato.Soltar) }) { ch, _ ->
                        ch.consume()
                        val n = para(ch.position.x)
                        if (n != v) view.tato(Tato.Tique)
                        v = n
                    }
                },
            contentAlignment = Alignment.CenterStart,
        ) {
            val f = (v - min) / (max - min)
            Box(Modifier.fillMaxWidth().height(4.dp).clip(CircleShape).background(cores.surfaceOverlay)) {
                Box(Modifier.fillMaxWidth(f).fillMaxHeight().background(acento))
            }
            Box(Modifier.offset { IntOffset((f * constraints.maxWidth - 9.dp.toPx()).roundToInt(), 0) }.size(18.dp).clip(CircleShape).background(acento))
        }
    }
}

/** As fichas da biblioteca: quais aparecem e em que ordem (home_tabs). */
@Composable
private fun Fichas() {
    val p = estado.prefs
    Column(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icones.library, null, Modifier.size(22.dp), tint = cores.textMuted)
            Spacer(Modifier.width(Tokens.x4))
            Column {
                Texto(tr("Fichas da biblioteca"), Tokens.tipoBody)
                Texto(tr("Toque para mostrar ou esconder; as setas mudam a ordem"), Tokens.tipoCaption, cores.textMuted)
            }
        }
        Spacer(Modifier.height(Tokens.x2))
        val ordem = p.abas + Filtro.entries.map { it.name }.filter { it !in p.abas }
        for ((n, nome) in ordem.withIndex()) {
            val f = Filtro.entries.firstOrNull { it.name == nome } ?: continue
            val visivel = nome in p.abas
            Row(Modifier.padding(start = 22.dp + Tokens.x4).height(comLetra(44.dp)), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Tokens.x1)) {
                Chip(f.rotulo, visivel) {
                    p.abas = if (visivel) (p.abas - nome).ifEmpty { p.abas } else ordem.filter { it in p.abas || it == nome }
                }
                Spacer(Modifier.weight(1f))
                if (visivel && n > 0) BotaoIcone(Icones.chevronLeft, tr("Para a esquerda"), cores.textMuted, 18.dp) {
                    val l = p.abas.toMutableList()
                    val k = l.indexOf(nome)
                    if (k > 0) { l.add(k - 1, l.removeAt(k)); p.abas = l }
                }
                if (visivel && n < p.abas.lastIndex) BotaoIcone(Icones.chevronRight, tr("Para a direita"), cores.textMuted, 18.dp) {
                    val l = p.abas.toMutableList()
                    val k = l.indexOf(nome)
                    if (k < l.lastIndex) { l.add(k + 1, l.removeAt(k)); p.abas = l }
                }
            }
        }
    }
}
