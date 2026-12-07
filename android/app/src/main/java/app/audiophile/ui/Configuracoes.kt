package app.audiophile.ui

import android.content.Intent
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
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
import app.audiophile.Diagnostico
import app.audiophile.ModoCapas
import app.audiophile.ModoGanho
import app.audiophile.TemaEscolhido
import app.audiophile.TocarDe
import app.audiophile.estado
import app.audiophile.tema.Icones
import app.audiophile.tema.Tato
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.acento
import app.audiophile.tema.cores
import app.audiophile.tema.tato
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
fun TelaConfiguracoes(nav: Navegacao, pad: PaddingValues) {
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
            Row(Modifier.windowInsetsPadding(WindowInsets.statusBars).height(56.dp).padding(horizontal = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
                BotaoIcone(Icones.arrowLeft, "Voltar") { nav.voltar() }
                Texto("Configurações", Tokens.tipoHeadline)
            }
        }

        secao("Aparência")
        item(key = "tema") { Opcao(Icones.moon, "Tema", p.tema.rotulo) { escolha = Escolha("Tema", TemaEscolhido.entries, p.tema, { it.rotulo }) { p.tema = it } } }
        item(key = "acento") { Opcao(Icones.palette, "Cor de destaque", p.acento.rotulo) { escolha = Escolha("Cor de destaque", AcentoEscolhido.entries, p.acento, { it.rotulo }) { p.acento = it } } }
        item(key = "cantos") { Interruptor(Icones.layoutGrid, "Cantos arredondados", "Nas capas e nos cartões", p.cantosRedondos) { p.cantosRedondos = it } }
        item(key = "capas") { Opcao(Icones.disc3, "Capas", p.modoCapas.rotulo) { escolha = Escolha("Capas", ModoCapas.entries, p.modoCapas, { it.rotulo }) { p.modoCapas = it } } }
        item(key = "quadradas") { Interruptor(Icones.layoutGrid, "Capas quadradas", "Corta as capas que não são quadradas, em vez de mostrar inteiras", p.capasQuadradas) { p.capasQuadradas = it } }
        item(key = "abas") { Fichas() }
        item(key = "colab") {
            Interruptor(Icones.users, "Esconder colaboradores", "Artistas que só participam de faixas ficam fora da lista de artistas", p.esconderColaboradores) {
                p.esconderColaboradores = it
                estado.configurar()
                estado.recarregar()
            }
        }
        item(key = "barra") { Opcao(Icones.slidersHorizontal, "Botão do mini-player", p.acaoDaBarra.rotulo) { escolha = Escolha("Botão do mini-player", AcaoDaBarra.entries, p.acaoDaBarra, { it.rotulo }) { p.acaoDaBarra = it } } }
        item(key = "filtros") { Interruptor(Icones.search, "Filtros na busca", "Fichas de Faixas, Álbuns e Artistas nos resultados", p.filtrosDaBusca) { p.filtrosDaBusca = it } }

        secao("Reprodução")
        item(key = "rg") { Opcao(Icones.audioWaveform, "ReplayGain", p.modoGanho.rotulo) { escolha = Escolha("ReplayGain", ModoGanho.entries, p.modoGanho, { it.rotulo }) { p.modoGanho = it; estado.tocador.reaplicarGanho() } } }
        if (p.modoGanho != ModoGanho.Desligado) {
            item(key = "preamp-com") { Deslizante("Pré-amplificação com ReplayGain", p.preAmpCom, -15f, 15f, "dB") { p.preAmpCom = it; estado.tocador.reaplicarGanho() } }
            item(key = "preamp-sem") { Deslizante("Pré-amplificação sem ReplayGain", p.preAmpSem, -15f, 15f, "dB") { p.preAmpSem = it; estado.tocador.reaplicarGanho() } }
        }
        item(key = "bp") {
            Interruptor(
                Icones.zap,
                "Bit-perfect no DAC USB",
                "Android 14+: o DAC recebe a faixa na taxa e nos bits originais, sem mistura nem ganho. Vale a partir da próxima abertura do app.",
                p.bitPerfeito,
            ) { p.bitPerfeito = it; estado.tocador.reaplicarGanho() }
        }
        item(key = "letras") {
            Interruptor(
                Icones.micVocal,
                "Buscar letras na internet",
                "Quando a faixa não tem letra, procura no LRCLIB (vão só artista, título, álbum e duração) e guarda no app",
                p.letrasOnline,
            ) { p.letrasOnline = it }
        }
        item(key = "fone") { Interruptor(Icones.headphones, "Tocar ao conectar o fone", "Com fio, Bluetooth ou USB", p.autoplayFone) { p.autoplayFone = it } }
        item(key = "lista") { Opcao(Icones.listMusic, "Ao tocar uma faixa de uma lista", p.tocarNaLista.rotulo) { escolha = Escolha("Ao tocar de uma lista, tocar…", TocarDe.entries, p.tocarNaLista, { it.rotulo }) { p.tocarNaLista = it } } }
        item(key = "pai") { Opcao(Icones.disc3, "Ao tocar de um álbum ou artista", p.tocarNoPai.rotulo) { escolha = Escolha("Ao tocar de um álbum ou artista, tocar…", TocarDe.entries, p.tocarNoPai, { it.rotulo }) { p.tocarNoPai = it } } }
        item(key = "emb") { Interruptor(Icones.shuffle, "Manter o embaralhado", "Tocar outra lista continua embaralhando se já estava", p.manterEmbaralhado) { p.manterEmbaralhado = it } }
        item(key = "ant") { Interruptor(Icones.skipBack, "Anterior volta ao começo", "Depois de 3 segundos, “anterior” reinicia a faixa", p.anteriorVolta) { p.anteriorVolta = it } }
        item(key = "rep") { Interruptor(Icones.repeat1, "Pausar ao repetir", "No “repetir a faixa”, pausa no fim em vez de recomeçar", p.pausarAoRepetir) { p.pausarAoRepetir = it } }
        item(key = "pausa") { Interruptor(Icones.pause, "Lembrar a pausa", "Pular de faixa pausado continua pausado", p.lembrarPausa) { p.lembrarPausa = it } }
        item(key = "sair") { Interruptor(Icones.x, "Parar ao fechar o app", "Tirar o app dos recentes para a música", p.pararAoFechar) { p.pararAoFechar = it } }

        secao("Biblioteca")
        item(key = "pastas-t") { Subtitulo("Pastas com música", "Sem nenhuma, a pasta Música do aparelho. A pasta do PC sempre entra.") }
        items(p.pastas, key = { "pa$it" }) { cm -> LinhaPasta(cm) { p.pastas = p.pastas - cm; estado.varrer() } }
        item(key = "pastas-add") { Opcao(Icones.folderPlus, "Adicionar pasta", null) { escolherPasta.launch(null) } }
        item(key = "excl-t") { Subtitulo("Pastas excluídas", "O que está nelas fica fora da coleção") }
        items(p.excluidas, key = { "ex$it" }) { cm -> LinhaPasta(cm) { p.excluidas = p.excluidas - cm; estado.configurar(); estado.recarregar() } }
        item(key = "excl-add") { Opcao(Icones.folderX, "Excluir uma pasta", null) { excluirPasta.launch(null) } }
        item(key = "observar") { Interruptor(Icones.eyeOff, "Observar mudanças", "Música nova ou apagada entra na coleção sozinha", p.observar) { p.observar = it; estado.observar() } }
        item(key = "ocultos") { Interruptor(Icones.eyeOff, "Incluir ocultos", "Arquivos e pastas que começam com ponto", p.ocultos) { p.ocultos = it; estado.configurar(); estado.varrer() } }
        item(key = "somusica") { Interruptor(Icones.music, "Só música", "Deixa de fora toques, alarmes, gravações e audiolivros", p.soMusica) { p.soMusica = it; estado.configurar(); estado.recarregar() } }
        item(key = "sep") {
            Opcao(Icones.users, "Separadores de artistas", p.separadores.joinToString("  ").ifBlank { "Os padrões ( ; / feat. & )" }) {
                Ui.texto =
                    PedidoTexto("Separadores (um espaço entre eles)", p.separadores.joinToString(" "), "Salvar") { t ->
                        p.separadores = t.split(' ').filter { it.isNotBlank() }
                        estado.configurar()
                        estado.recarregar()
                    }
            }
        }
        item(key = "ord-album") { OrdemFaixas("Faixas no álbum", listOf("Disco", "Alfabetica", "MaisTocados"), p.ordemFaixasDoAlbum) { p.ordemFaixasDoAlbum = it }.let { e -> Opcao(Icones.disc3, e.titulo, rotuloOrdem(p.ordemFaixasDoAlbum)) { escolha = e } } }
        item(key = "ord-artista") { OrdemFaixas("Faixas do artista (tocar tudo)", listOf("MaisTocados", "Ano", "Alfabetica", "Recentes"), p.ordemFaixasDoArtista) { p.ordemFaixasDoArtista = it }.let { e -> Opcao(Icones.userRound, e.titulo, rotuloOrdem(p.ordemFaixasDoArtista)) { escolha = e } } }
        item(key = "ord-genero") { OrdemFaixas("Faixas do gênero (tocar tudo)", listOf("Alfabetica", "MaisTocados", "Ano", "Recentes"), p.ordemFaixasDoGenero) { p.ordemFaixasDoGenero = it }.let { e -> Opcao(Icones.tags, e.titulo, rotuloOrdem(p.ordemFaixasDoGenero)) { escolha = e } } }
        item(key = "artigos") { Interruptor(Icones.arrowUpDown, "Ordenar sem artigos", "“The Beatles” fica no B", p.ordenarSemArtigos) { p.ordenarSemArtigos = it } }
        item(key = "varrer") { Opcao(Icones.refreshCw, "Procurar música agora", null) { estado.varrer(); Ui.avisar("Procurando música nova") } }
        item(key = "refazer") {
            Opcao(Icones.rotateCcw, "Ler tudo de novo", "Relê as etiquetas de todos os arquivos") {
                Ui.confirmar = Triple("Ler tudo de novo?", "Pode levar alguns minutos numa coleção grande. Contagens e amadas ficam.") { estado.varrer(tudo = true) }
            }
        }

        secao("PC")
        item(key = "est") { Interruptor(Icones.chartBar, "Mandar estatísticas ao PC", "Contagens e amadas vão na sincronização (o PC junta com as dele)", p.enviarEstatisticas) { p.enviarEstatisticas = it } }
        item(key = "pls") { Interruptor(Icones.listMusic, "Mandar playlists ao PC", "As playlists daqui aparecem no PC", p.enviarPlaylists) { p.enviarPlaylists = it } }
        item(key = "pc") { Opcao(Icones.monitor, "Pareamento e sincronização", estado.pc.info?.nome ?: "Nenhum PC") { nav.ir(Aba.Pc) } }

        secao("Interface")
        item(key = "tato") { Interruptor(Icones.smartphone, "Vibração ao tocar", "Toques curtos ao confirmar, arrastar e soltar", p.tato) { p.tato = it } }
        item(key = "sons") { Interruptor(Icones.volume2, "Sons da interface", "Cliques discretos (−26 dB); mudos no bit-perfect", p.sons) { p.sons = it } }
        item(key = "mov") { Interruptor(Icones.sparkles, "Menos movimento", "Sem desfoque nem animações longas", p.movimentoReduzido) { p.movimentoReduzido = it } }

        secao("Sobre")
        item(key = "versao") { Opcao(Icones.info, "Audiophile", "Versão ${ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName} · núcleo ${runCatching { versao() }.getOrDefault("?")}") {} }
        item(key = "diag") {
            Opcao(Icones.circleAlert, "Relatório de diagnóstico", if (Diagnostico.temFalha(ctx)) "Há uma falha registrada" else "Nenhuma falha registrada") {
                ctx.startActivity(Intent.createChooser(Diagnostico.relatorio(ctx), "Mandar o relatório").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }
        }
        item(key = "licencas") { Opcao(Icones.textQuote, "Licenças", "Inter (OFL), Lucide (ISC), Media3, ZXing, CameraX (Apache 2.0)") {} }
    }
    escolha?.let { e -> FolhaEscolha(e) { escolha = null } }
}

private fun rotuloOrdem(o: String) =
    when (o) {
        "Disco" -> "Na ordem do disco"
        "Alfabetica" -> "Alfabética"
        "MaisTocados" -> "Mais tocadas primeiro"
        "Recentes" -> "Tocadas há pouco primeiro"
        "Ano" -> "Por ano"
        else -> o
    }

private fun OrdemFaixas(titulo: String, opcoes: List<String>, atual: String, mudar: (String) -> Unit) = Escolha(titulo, opcoes, atual, ::rotuloOrdem, mudar)

/** Uma escolha entre opções, numa folha (tema, acento, ReplayGain...). */
class Escolha<T>(val titulo: String, val opcoes: List<T>, val atual: T, val rotulo: (T) -> String, val aoEscolher: (T) -> Unit)

@Composable
private fun <T> FolhaEscolha(e: Escolha<T>, fechar: () -> Unit) {
    val view = LocalView.current
    Folha(fechar) {
        Texto(e.titulo, Tokens.tipoTitle2, modifier = Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2))
        Column(Modifier.padding(bottom = Tokens.x6)) {
            for (o in e.opcoes) {
                Row(
                    Modifier.fillMaxWidth().height(52.dp).toque(0.98f, e.rotulo(o)) {
                        view.tato(Tato.Confirmar)
                        e.aoEscolher(o)
                        fechar()
                    }.padding(horizontal = Tokens.x4),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (o is AcentoEscolhido && o != AcentoEscolhido.DaCapa) {
                        Box(Modifier.size(20.dp).clip(CircleShape).background(Color(o.cor)))
                        Spacer(Modifier.width(Tokens.x3))
                    }
                    Texto(e.rotulo(o), Tokens.tipoBody, if (o == e.atual) acento else cores.text, modifier = Modifier.weight(1f))
                    if (o == e.atual) Icon(Icones.check, null, Modifier.size(20.dp), tint = acento)
                }
            }
        }
    }
}

private fun LazyListScope.secao(t: String) {
    item(key = "s-$t") { Texto(t, Tokens.tipoHeadline, acento, modifier = Modifier.padding(start = Tokens.x4, top = Tokens.x6, bottom = Tokens.x2)) }
}

@Composable
private fun Subtitulo(t: String, sub: String) {
    Column(Modifier.padding(horizontal = Tokens.x4, vertical = Tokens.x2)) {
        Texto(t, Tokens.tipoBody)
        Texto(sub, Tokens.tipoCaption, cores.textMuted, linhas = 2)
    }
}

@Composable
private fun Opcao(icone: ImageVector, titulo: String, valor: String?, acao: () -> Unit) {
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
private fun Interruptor(icone: ImageVector, titulo: String, sub: String?, valor: Boolean, mudar: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).toque(0.99f, titulo) { mudar(!valor) }.padding(horizontal = Tokens.x4, vertical = Tokens.x2), verticalAlignment = Alignment.CenterVertically) {
        Icon(icone, null, Modifier.size(22.dp), tint = cores.textMuted)
        Spacer(Modifier.width(Tokens.x4))
        Column(Modifier.weight(1f)) {
            Texto(titulo, Tokens.tipoBody)
            if (sub != null) Texto(sub, Tokens.tipoCaption, cores.textMuted, linhas = 3)
        }
        Spacer(Modifier.width(Tokens.x3))
        Chave(valor, mudar)
    }
}

@Composable
private fun LinhaPasta(caminho: String, tirar: () -> Unit) {
    Row(Modifier.fillMaxWidth().height(52.dp).padding(start = Tokens.x4 + 22.dp + Tokens.x4, end = Tokens.x1), verticalAlignment = Alignment.CenterVertically) {
        Icon(Icones.folderOpen, null, Modifier.size(18.dp), tint = cores.textMuted)
        Spacer(Modifier.width(Tokens.x2))
        Texto(caminho.removePrefix(Environment.getExternalStorageDirectory().absolutePath).ifBlank { "/" }, Tokens.tipoCallout, modifier = Modifier.weight(1f))
        BotaoIcone(Icones.x, "Tirar $caminho", cores.textMuted, 18.dp, tirar)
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
            Texto("%+.1f $unidade".format(v), Tokens.tipoCallout, acento, numeros = true)
        }
        BoxWithConstraints(
            Modifier.fillMaxWidth().height(32.dp)
                .pointerInput(Unit) {
                    fun para(x: Float) = ((min + (x / size.width).coerceIn(0f, 1f) * (max - min)) * 2).roundToInt() / 2f
                    detectTapGestures { o -> v = para(o.x); mudar(v); view.tato(Tato.Tique) }
                }
                .pointerInput(Unit) {
                    fun para(x: Float) = ((min + (x / size.width).coerceIn(0f, 1f) * (max - min)) * 2).roundToInt() / 2f
                    detectHorizontalDragGestures(onDragEnd = { mudar(v); view.tato(Tato.Soltar) }) { ch, _ ->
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
                Texto("Fichas da biblioteca", Tokens.tipoBody)
                Texto("Toque para mostrar ou esconder; as setas mudam a ordem", Tokens.tipoCaption, cores.textMuted)
            }
        }
        Spacer(Modifier.height(Tokens.x2))
        val ordem = p.abas + Filtro.entries.map { it.name }.filter { it !in p.abas }
        for ((n, nome) in ordem.withIndex()) {
            val f = Filtro.entries.firstOrNull { it.name == nome } ?: continue
            val visivel = nome in p.abas
            Row(Modifier.padding(start = 22.dp + Tokens.x4).height(44.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Tokens.x1)) {
                Chip(f.rotulo, visivel) {
                    p.abas = if (visivel) (p.abas - nome).ifEmpty { p.abas } else ordem.filter { it in p.abas || it == nome }
                }
                Spacer(Modifier.weight(1f))
                if (visivel && n > 0) BotaoIcone(Icones.chevronLeft, "Para a esquerda", cores.textMuted, 18.dp) {
                    val l = p.abas.toMutableList()
                    val k = l.indexOf(nome)
                    if (k > 0) { l.add(k - 1, l.removeAt(k)); p.abas = l }
                }
                if (visivel && n < p.abas.lastIndex) BotaoIcone(Icones.chevronRight, "Para a direita", cores.textMuted, 18.dp) {
                    val l = p.abas.toMutableList()
                    val k = l.indexOf(nome)
                    if (k < l.lastIndex) { l.add(k + 1, l.removeAt(k)); p.abas = l }
                }
            }
        }
    }
}
