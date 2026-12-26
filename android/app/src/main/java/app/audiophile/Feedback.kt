package app.audiophile

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.BatteryManager
import android.os.Build
import android.os.PowerManager
import android.os.SystemClock
import android.provider.Settings
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.audiophile.ui.Ui
import app.audiophile.ui.nomeDaTela
import java.io.File
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import uniffi.audiophile_nucleo.AndamentoRelato
import uniffi.audiophile_nucleo.CampoRelato
import uniffi.audiophile_nucleo.Correio
import uniffi.audiophile_nucleo.ErroRelato
import uniffi.audiophile_nucleo.EstadoRelatos
import uniffi.audiophile_nucleo.GravidadeRelato
import uniffi.audiophile_nucleo.RascunhoRelato
import uniffi.audiophile_nucleo.RelatoPronto
import uniffi.audiophile_nucleo.TipoRelato
import uniffi.audiophile_nucleo.codigoDaFaixa

/** Uma pergunta do formulário: `paraMim` vai no relato (quem lê é o desenvolvedor), o título e a dica são da tela. */
class Pergunta(val tipo: TipoRelato, val paraMim: String, val titulo: String, val dica: String)

/**
 * O Feedback do celular: o formulário, a fila e o envio direto ao receptor, com a mesma limpeza do PC (no
 * núcleo). Nada sai sem a prévia, a não ser o relatório de queda de quem ligou os dados anônimos.
 */
object Feedback {
    private const val DE_NOVO = 30 * 60_000L
    private const val DIAS_CARTAO = 7

    val PERGUNTAS =
        listOf(
            Pergunta(TipoRelato.PROBLEMA, "O que aconteceu", trChave("O que aconteceu?"), trChave("A busca ficou girando e não trouxe nada")),
            Pergunta(TipoRelato.PROBLEMA, "O que estava fazendo", trChave("O que você estava fazendo?"), trChave("Tinha acabado de entrar na conta e procurei um álbum")),
            Pergunta(TipoRelato.PROBLEMA, "O que esperava", trChave("O que você esperava?"), trChave("Opcional")),
            Pergunta(TipoRelato.IDEIA, "O que queria fazer", trChave("O que você queria fazer?"), trChave("Ouvir uma playlist sem as faixas ao vivo")),
            Pergunta(TipoRelato.IDEIA, "Por quê", trChave("Por que isso ajudaria?"), trChave("Opcional")),
            Pergunta(TipoRelato.OPINIAO, "Comentário", trChave("O que está funcionando e o que atrapalha?"), trChave("Escreva do seu jeito")),
            Pergunta(TipoRelato.OPINIAO, "O que mais faz falta", trChave("O que mais faz falta, vindo do Spotify ou de outro app?"), trChave("Opcional")),
        )

    private lateinit var ctx: Context

    /** Uma compilação de teste nunca fala com o receptor de verdade: só com um falso (`adb reverse tcp:8799`). */
    private val deTeste get() = ctx.applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE != 0
    private const val RECEPTOR_FALSO = "http://127.0.0.1:8799"

    private val correio by lazy { Correio.novo(ctx.filesDir.absolutePath, if (deTeste) RECEPTOR_FALSO else "") }
    private val inicioMs = SystemClock.elapsedRealtime()

    var envios by mutableStateOf<EstadoRelatos?>(null)
        private set

    // ── o formulário (vive no processo: sair da tela não apaga o que foi escrito) ──
    var tipo by mutableStateOf(TipoRelato.PROBLEMA)
    var gravidade by mutableStateOf<GravidadeRelato?>(null)
    var nota by mutableStateOf<Int?>(null)
    val textos = mutableStateListOf(*Array(PERGUNTAS.size) { "" })
    var contato by mutableStateOf("")
    var comMusicas by mutableStateOf(false)

    /** Montando ou mandando: os botões esperam. */
    var ocupado by mutableStateOf(false)
        private set

    /** O relato na prévia; `enviado`: só para ler. */
    class Previa(val relato: RelatoPronto, val linhas: List<String>, val enviado: Boolean)

    var previa by mutableStateOf<Previa?>(null)

    /** A queda da sessão anterior, até a pessoa responder. */
    var queda by mutableStateOf<String?>(null)
        private set

    private fun arquivoQueda(c: Context) = File(c.filesDir, "feedback/queda.txt")

    /** Fica no disco: o processo pode ter voltado em segundo plano, sem ninguém para responder. */
    fun guardarQueda(c: Context, texto: String) {
        runCatching { arquivoQueda(c).apply { parentFile?.mkdirs() }.writeText(texto) }
    }

    private fun esquecerQueda() {
        queda = null
        arquivoQueda(ctx).delete()
    }

    fun iniciar(c: Context) {
        ctx = c
        estado.escopo.launch {
            val q = withContext(Dispatchers.IO) { runCatching { arquivoQueda(c).takeIf { it.exists() }?.readText() }.getOrNull() }
            if (!q.isNullOrBlank()) {
                if (estado.prefs.dadosAnonimos) mandarQueda(q, sozinho = true) else queda = q
            }
            while (true) {
                atualizar()
                delay(DE_NOVO)
            }
        }
    }

    /** Manda a fila, pergunta o andamento e relê o estado. */
    private suspend fun atualizar() {
        envios = withContext(Dispatchers.IO) { runCatching { correio.estado() }.getOrNull() } ?: return
        envios = withContext(Dispatchers.IO) { runCatching { correio.entregar(); correio.estado() }.getOrNull() } ?: return
    }

    /** O cartão do Início: uma vez só, depois de uma semana de uso. */
    val cartao: Boolean
        get() = envios?.let { !it.cartaoVisto && it.desde > 0 && System.currentTimeMillis() / 1000 - it.desde >= DIAS_CARTAO * 86_400L } == true

    fun cartaoVisto() = mudar { it.cartaoVisto() }

    fun novoCodigo() = mudar { it.novoCodigo() }

    fun esquecer(id: String) = mudar { it.esquecer(id) }

    private fun mudar(f: (Correio) -> Unit) {
        estado.escopo.launch { envios = withContext(Dispatchers.IO) { runCatching { f(correio); correio.estado() }.getOrNull() } ?: envios }
    }

    /** "Relatar isso" num aviso de erro. */
    fun relatar(erro: String) {
        tipo = TipoRelato.PROBLEMA
        textos[0] = trf("Apareceu este erro: {erro}", "erro" to erro)
        Ui.abrirFeedback()
    }

    // ── montar ──

    private fun tipoDaRede(): String {
        val cm = ctx.getSystemService(ConnectivityManager::class.java)
        val n = cm?.getNetworkCapabilities(cm.activeNetwork) ?: return "nenhuma"
        val nomes =
            listOf(
                NetworkCapabilities.TRANSPORT_WIFI to "Wi-Fi",
                NetworkCapabilities.TRANSPORT_CELLULAR to "dados móveis",
                NetworkCapabilities.TRANSPORT_ETHERNET to "cabo",
                NetworkCapabilities.TRANSPORT_VPN to "VPN",
            )
        return nomes.filter { n.hasTransport(it.first) }.joinToString(" + ") { it.second }.ifEmpty { "outra" } +
            if (n.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)) "" else " (sem internet confirmada)"
    }

    /** A rede de agora não cobra por dado (o "só no Wi-Fi" da sincronia vale). */
    private fun semCota(): Boolean {
        val cm = ctx.getSystemService(ConnectivityManager::class.java) ?: return false
        return cm.getNetworkCapabilities(cm.activeNetwork)?.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) == true
    }

    private fun carregando(): Boolean = ctx.getSystemService(BatteryManager::class.java)?.isCharging == true

    /** A escolha em contagens: quantos artistas, discos e playlists, nunca quais. */
    private fun resumoDaEscolha(e: Selecao?): String {
        if (e == null) return "não lida"
        if (e.tudo) return "tudo"
        return listOfNotNull(
            "mais ouvidas ${e.maisMusicas}".takeIf { e.maisMusicas > 0 },
            "discos mais ouvidos ${e.maisTocadas}".takeIf { e.maisTocadas > 0 },
            "Amei".takeIf { e.curtidas },
            "pedidos".takeIf { e.pedidos },
            "artistas ${e.artistas.size}".takeIf { e.artistas.isNotEmpty() },
            "álbuns ${e.albuns.size}".takeIf { e.albuns.isNotEmpty() },
            "playlists ${e.playlists.size}".takeIf { e.playlists.isNotEmpty() },
            "músicas ${e.musicas.size}".takeIf { e.musicas.isNotEmpty() },
            "playlists de músicas ${e.playlistsMusicas.size}".takeIf { e.playlistsMusicas.isNotEmpty() },
            "limite ${e.limiteMb} MB".takeIf { e.limiteMb > 0 },
        ).joinToString(", ").ifEmpty { "vazia" }
    }

    /** O estado do app em contagens e chaves: nada que diga quem é a pessoa ou o que ela ouve. */
    private fun retrato(): List<CampoRelato> {
        val p = estado.prefs
        val pc = estado.pc
        val c = estado.colecao
        fun sim(v: Boolean) = if (v) "sim" else "não"
        val energia = ctx.getSystemService(PowerManager::class.java)
        val s = estado.streaming
        return listOf(
            "app" to "celular",
            "tela" to (Ui.nav?.let { nomeDaTela(it.topo, it.aba) } ?: "?"),
            "faixas" to (c?.faixas?.size ?: 0).toString(),
            "álbuns" to (c?.albuns?.size ?: 0).toString(),
            "acesso às músicas" to sim(estado.permissao),
            "acesso à pasta pública" to sim(estado.podeUsarPastaPublica()),
            "pastas escolhidas" to p.pastas.size.toString(),
            "PC pareado" to sim(pc.pareado),
            "ligação com o PC" to pc.ligacao.name,
            "caminho até o PC" to pc.caminho.ifBlank { "nenhum" },
            "permissões no PC" to pc.permissoes.joinToString(", "),
            "pedidos na fila" to pc.naFila.toString(),
            "motivo da fila" to pc.motivoFila.orEmpty(),
            "sincronia ligada" to sim(p.sincronizar),
            "sincronia só no Wi-Fi" to sim(p.sincronizarSoWifi),
            "sincronizando agora" to sim(pc.sincronizando),
            "sincronia adiada pelo relay" to sim(pc.adiadaPeloRelay),
            "erro da sincronia" to pc.erroSync.orEmpty(),
            "última sincronia há (min)" to if (pc.quandoSync > 0) ((System.currentTimeMillis() - pc.quandoSync) / 60_000).toString() else "nenhuma nesta sessão",
            "última sincronia completa há (min)" to if (p.ultimaSyncCompleta > 0) ((System.currentTimeMillis() - p.ultimaSyncCompleta) / 60_000).toString() else "nunca",
            "motivo de não sincronizar" to runCatching { Sincronizacao.motivoParada(ctx, p, pc, semCota(), carregando()) }.getOrDefault("?"),
            "escolha" to resumoDaEscolha(pc.escolha.atual),
            "faixas do PC com arquivo no celular" to s.situacao.noCelular.toString(),
            "dessas, baixadas pela sincronia" to (s.situacao.noCelular - s.situacao.proprias).toString(),
            "dessas, de pastas próprias" to s.situacao.proprias.toString(),
            "faixas no catálogo do PC" to s.situacao.faixas.toString(),
            "faixas inteiras no cache" to s.guardadas.size.toString(),
            "rede" to runCatching { tipoDaRede() }.getOrDefault("?"),
            "economia de bateria" to sim(energia?.isPowerSaveMode == true),
            "livre da otimização de bateria" to sim(energia?.isIgnoringBatteryOptimizations(ctx.packageName) == true),
            "bit-perfect" to if (p.bitPerfeito) estado.tocador.saida ?: "ligado, sem DAC" else "desligado",
            "ReplayGain" to p.modoGanho.name,
            "espaço livre (GB)" to (ctx.filesDir.usableSpace / 1_000_000_000).toString(),
            "aberto há (min)" to ((SystemClock.elapsedRealtime() - inicioMs) / 60_000).toString(),
        ).map { CampoRelato(it.first, it.second) }
    }

    /** O resto do estado, que vai no começo do registro: o aparelho, a tela e o que a pessoa mudou do padrão. */
    private fun detalhe(): List<CampoRelato> {
        val m = ctx.resources.displayMetrics
        val f = ctx.resources.configuration
        val c = estado.colecao
        fun campos(x: Array<Campo>) = x.joinToString(", ") { "${it.first} ${it.second.valor}" }
        return listOf(
            "ajustes diferentes do padrão" to estado.prefs.mudadas().joinToString("; ") { "${it.first}=${it.second}" },
            "tela do aparelho" to "${m.widthPixels}x${m.heightPixels} px, ${m.densityDpi} dpi, letra ${f.fontScale}, ${f.screenWidthDp}x${f.screenHeightDp} dp",
            "energia" to campos(Sistema.energia()),
            "memória" to campos(Sistema.memoria()),
            "artistas" to (c?.artistas?.size ?: 0).toString(),
            "gêneros" to (c?.info?.generos?.size ?: 0).toString(),
            "playlists" to estado.playlists.size.toString(),
            "amadas" to (c?.amadas?.size ?: 0).toString(),
            "fila" to "${estado.tocador.pos + 1} de ${estado.tocador.caminhos.size}",
            "pedidos por estado" to estado.pc.pedidos.groupingBy { it.optString("state") }.eachCount().entries.joinToString(", ") { "${it.key} ${it.value}" },
            "paradas para carregar" to estado.streaming.pausasNaSessao.toString(),
            "assinatura do Android" to "${Build.VERSION.SECURITY_PATCH}, processadores ${Runtime.getRuntime().availableProcessors()}",
        ).map { CampoRelato(it.first, it.second) }
    }

    /** Código → música, só quando a pessoa marcou os nomes. */
    private fun legenda(c: Colecao?): List<CampoRelato> =
        c?.faixas.orEmpty().map { CampoRelato(codigoDaFaixa(it.caminho), "${it.titulo} (${it.artistas.joinToString(", ")})") }

    /** Os nomes que não podem sair: aparelhos, pessoas e playlists. */
    private fun nomes(): List<String> =
        listOfNotNull(
            estado.prefs.nomeAparelho,
            estado.pc.info?.nome,
            estado.pc.usuarioSlsk,
            runCatching { Settings.Global.getString(ctx.contentResolver, Settings.Global.DEVICE_NAME) }.getOrNull()?.takeIf { it != Build.MODEL },
        ) + estado.pc.amigos.map { it.optString("name") } + estado.playlists.map { it.nome }

    private fun musicas(c: Colecao?): List<String> =
        (c?.faixas.orEmpty().flatMap { it.artistas + it.titulo } + c?.albuns.orEmpty().flatMap { listOf(it.titulo, it.artista) }).distinct()

    private fun rascunho() =
        RascunhoRelato(
            tipo = tipo,
            gravidade = gravidade.takeIf { tipo == TipoRelato.PROBLEMA },
            nota = nota?.takeIf { tipo == TipoRelato.OPINIAO }?.toUByte(),
            contato = contato,
            campos = PERGUNTAS.withIndex().filter { it.value.tipo == tipo }.map { CampoRelato(it.value.paraMim, textos[it.index]) },
            comDados = estado.prefs.dadosAnonimos,
            comMusicas = comMusicas && tipo == TipoRelato.PROBLEMA,
            registro = null,
            retrato = retrato(),
            detalhe = detalhe(),
            legenda = emptyList(),
            sistema = Diagnostico.sistema(),
            idioma = Idioma.atual,
            nomes = emptyList(),
            musicas = emptyList(),
        )

    private suspend fun montar(r: RascunhoRelato): Result<RelatoPronto> {
        val c = estado.colecao
        val nomes = nomes()
        val pedidos = estado.pc.pedidos.map { it.optString("title") }
        return withContext(Dispatchers.IO) { runCatching { correio.montar(r.copy(nomes = nomes, musicas = musicas(c) + pedidos, legenda = if (r.comMusicas) legenda(c) else emptyList())) } }
    }

    private suspend fun montarQueda(texto: String): Result<RelatoPronto> {
        // os nomes das músicas são procurados no registro: espera a coleção. Se ela não vem (pode ser a causa da
        // queda), vão só os passos e o rastro, que não têm nomes
        val chegou = CompletableDeferred<Unit>()
        estado.aoCarregar { chegou.complete(Unit) }
        val tem = withTimeoutOrNull(20_000) { chegou.await() } != null
        return montar(
            RascunhoRelato(
                tipo = TipoRelato.QUEDA,
                gravidade = null,
                nota = null,
                contato = "",
                campos = emptyList(),
                // a pessoa mandou este, ou deixou a chave ligada
                comDados = true,
                comMusicas = false,
                registro = if (tem) texto else semDetalhes(texto),
                // o estado do app é o de agora, não o da queda
                retrato = listOf(CampoRelato("app", "celular")),
                detalhe = detalhe(),
                legenda = emptyList(),
                sistema = Diagnostico.sistema(),
                idioma = Idioma.atual,
                nomes = emptyList(),
                musicas = emptyList(),
            )
        )
    }

    private val LINHA = Regex("""^\d\d/\d\d \d\d:\d\d:\d\d\.\d{3} (\S+)( \S+\.\d+ )?""")

    private fun semDetalhes(t: String): String {
        var noRastro = false
        return t.lineSequence().filter { l ->
            val g = LINHA.find(l)?.groupValues
            val tipo = g?.get(1)
            if (tipo != null) noRastro = tipo == "QUEDA"
            // o formato de hoje já nasce sem nomes; o das versões até a 2.6 só nos passos
            noRastro || tipo == "PASSO" || !g?.get(2).isNullOrEmpty()
        }.joinToString("\n")
    }

    private fun falhou(x: Throwable) {
        Ui.avisar(
            if (x is ErroRelato.Pessoal) trf("Não mandei: sobrou algo pessoal no relato ({o}). Desligue os dados anônimos e tente de novo.", "o" to x.oQue)
            else trf("Não deu: {e}", "e" to x.message)
        )
    }

    private suspend fun mostrar(r: RelatoPronto, enviado: Boolean) {
        previa = Previa(r, withContext(Dispatchers.Default) { r.previa().lines() }, enviado)
    }

    // ── ações ──

    fun rever() {
        if (ocupado) return
        val r = rascunho()
        if (r.nota == null && r.campos.all { it.texto.isBlank() }) {
            Ui.avisar(tr("Escreva ao menos uma frase para eu entender."))
            return
        }
        ocupado = true
        estado.escopo.launch {
            montar(r).onSuccess { mostrar(it, false) }.onFailure(::falhou)
            ocupado = false
        }
    }

    fun ver(id: String) {
        estado.escopo.launch { withContext(Dispatchers.IO) { correio.ler(id) }?.let { mostrar(it, true) } }
    }

    fun enviar() {
        val p = previa?.takeIf { !it.enviado } ?: return
        if (ocupado) return
        ocupado = true
        previa = null
        estado.escopo.launch {
            guardarEEntregar(p.relato) { if (p.relato.tipo() == TipoRelato.QUEDA) esquecerQueda() else limpar(p.relato.tipo()) }
            ocupado = false
        }
    }

    /** Guarda na fila e entrega já; sem internet, sai sozinho depois. `guardado` vem antes da entrega: fechar o app no meio não manda de novo. */
    private suspend fun guardarEEntregar(r: RelatoPronto, guardado: () -> Unit) {
        withContext(Dispatchers.IO) { runCatching { correio.guardar(r) } }.onFailure {
            falhou(it)
            return
        }
        guardado()
        atualizar()
        val x = envios?.envios?.firstOrNull { it.id == r.id() }
        Ui.avisar(
            when (x?.andamento) {
                AndamentoRelato.RECEBIDO -> trf("Recebido, obrigado. O número do seu relato é {n}; o andamento aparece em Meus envios.", "n" to x.numero)
                AndamentoRelato.RECUSADO -> tr("O relato foi recusado. Salve em arquivo e mande do seu jeito.")
                else -> tr("Sem resposta agora. O relato ficou guardado e sai sozinho quando der.")
            }
        )
    }

    private fun limpar(t: TipoRelato) {
        for ((i, p) in PERGUNTAS.withIndex()) if (p.tipo == t) textos[i] = ""
        gravidade = null
        nota = null
        comMusicas = false
    }

    private suspend fun mandarQueda(texto: String, sozinho: Boolean) {
        if (sozinho) Ui.avisar(tr("O app fechou sozinho da última vez. Estou mandando o relatório anônimo, como você pediu."))
        montarQueda(texto).onSuccess { guardarEEntregar(it, ::esquecerQueda) }.onFailure {
            falhou(it)
            // não repete a cada abertura o que nunca vai passar
            esquecerQueda()
        }
    }

    /** A resposta ao aviso de queda: mandar já, ver antes, ou não. */
    fun responderQueda(mandar: Boolean, ver: Boolean = false) {
        val q = queda ?: return
        queda = null
        if (!mandar && !ver) return esquecerQueda()
        estado.escopo.launch {
            if (ver) montarQueda(q).onSuccess { mostrar(it, false) }.onFailure(::falhou) else mandarQueda(q, sozinho = false)
        }
    }
}
