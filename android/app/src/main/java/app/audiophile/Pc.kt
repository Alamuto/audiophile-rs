package app.audiophile

import android.content.Context
import android.os.Build
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.audiophile.ui.Ui
import app.audiophile.ui.plural
import java.io.File
import java.time.Instant
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import uniffi.audiophile_nucleo.AndamentoSync
import uniffi.audiophile_nucleo.Aparelho
import uniffi.audiophile_nucleo.ErroAparelho
import uniffi.audiophile_nucleo.FimSync
import uniffi.audiophile_nucleo.OuvinteEventos
import uniffi.audiophile_nucleo.OuvinteSync
import uniffi.audiophile_nucleo.PcInfo
import uniffi.audiophile_nucleo.RedeAparelho
import uniffi.audiophile_nucleo.SaidaConfirmada
import uniffi.audiophile_nucleo.abrirAparelho
import uniffi.audiophile_nucleo.esquecerPc
import uniffi.audiophile_nucleo.interromperSync
import uniffi.audiophile_nucleo.parearAparelho
import uniffi.audiophile_nucleo.pcPareado
import uniffi.audiophile_nucleo.quemAtualizar

/** Como está a ligação com o PC, para a aba PC e o selo do Início. */
enum class Ligacao(val rotuloPt: String) {
    SemPc(trChave("Nenhum PC pareado")),
    Conectando(trChave("Conectando…")),
    Pendente(trChave("Esperando o PC permitir")),
    Ok(trChave("Conectado")),
    Fora(trChave("PC fora do ar")),
    Revogado(trChave("O PC tirou o acesso")),;

    /** R7.12: traduzido ao desenhar (o enum nasce antes do idioma). */
    val rotulo: String get() = app.audiophile.tr(rotuloPt)
}

/** Por onde se procura o PC. Só a bancada muda: ela não sai do computador (docs/BANCADA-CELULAR.md). */
internal var redeDoAparelho = RedeAparelho.INTERNET

/** Onde o PC atende, ao parear: vazio, ele é achado pela rede. Só a bancada muda. */
internal var enderecosDoPc = emptyList<String>()

/**
 * O PC, visto do celular: parear (QR, link ou colar), pedir música, acompanhar os pedidos pelos eventos,
 * controlar o que toca no PC, receber a música sincronizada e mandar estatísticas e playlists. Tudo pelo
 * `Aparelho` do núcleo (o mesmo caminho do `audiophile aparelho`), em JSON do fio.
 */
class Pc(private val ctx: Context, private val e: Estado) {
    private val pasta = File(ctx.filesDir, "aparelho").apply { mkdirs() }.absolutePath
    var info by mutableStateOf<PcInfo?>(runCatching { pcPareado(pasta) }.getOrNull())
        private set
    private var ligacaoDeAgora by mutableStateOf(if (info == null) Ligacao.SemPc else Ligacao.Conectando)
    var ligacao: Ligacao
        get() = ligacaoDeAgora
        set(v) {
            ligacaoDeAgora = v
            if (v != Ligacao.Conectando) sumiu = v != Ligacao.Ok
        }

    /** A última tentativa falhou: continua `true` durante as novas tentativas, para a tela não piscar. */
    var sumiu by mutableStateOf(false)
        private set
    var caminho by mutableStateOf("")
        private set

    /** "celular" ou "pc": o lado que tem de atualizar para os dois conversarem (vazio: conversam). */
    var atualize by mutableStateOf("")
        private set

    /** O `eu` desta tentativa já respondeu (a vigia não derruba uma ligação que acabou de dar certo). */
    @Volatile private var conectado = false
    var permissoes by mutableStateOf<List<String>>(emptyList())
        private set
    var pedidos by mutableStateOf<List<JSONObject>>(emptyList())
        private set
    private val espelho = ListaDoPc<JSONObject>({ it.optString("id") }) { pedidos = it }
    var naFila by mutableIntStateOf(0)
        private set

    /** Por que a fila ainda espera, quando o PC já respondeu ("o PC não está conectado ao Soulseek"). */
    var motivoFila by mutableStateOf<String?>(null)
        private set
    var tocandoNoPc by mutableStateOf<JSONObject?>(null)
        private set
    var sync by mutableStateOf<AndamentoSync?>(null)
        private set
    var ultimoSync by mutableStateOf<FimSync?>(null)
        private set

    /** Uma rodada em andamento (antes do primeiro andamento: o PC montando a lista). */
    var sincronizando by mutableStateOf(false)
        private set

    /** Bytes por segundo, suavizado (para o "faltam ~N min"). */
    var velocidadeSync by mutableStateOf(0L)
        private set

    /** Por que a última rodada não foi até o fim (some quando uma vai). */
    var erroSync by mutableStateOf<String?>(null)
        private set

    /** Quando acabou a última rodada (ms). */
    var quandoSync by mutableStateOf(0L)
        private set

    // uma rodada por vez; um pedido no meio de uma vira mais uma rodada no fim dela (antes eram rodadas
    // juntas, que gravavam na mesma parte e nenhuma recebia nada)
    private val travaSync = Mutex()

    @Volatile private var outraRodada = false

    /** Chegou coisa nova durante a rodada: mais uma no fim dela. */
    fun pedirOutraRodada() {
        outraRodada = true
    }
    var erro by mutableStateOf<String?>(null)
        private set

    /** O que este aparelho recebe: a escolha, o catálogo do PC e a prévia. */
    val escolha = Escolha(this, e, ctx, pasta)

    /** A pasta da rodada em andamento, para poder pará-la quando a escolha muda. */
    @Volatile private var pastaDaRodada: String? = null

    /**
     * A pessoa está conferindo o que sai do celular: com música chegando, a conta mudaria a cada segundo e a
     * confirmação não valeria mais. A rodada para (o que chegou fica) e nenhuma começa até soltar.
     */
    @Volatile private var segurando = false

    suspend fun segurarSync() {
        segurando = true
        // a rodada larga em até 250 ms e ainda conta ao PC o que chegou (o pedido se repete: se ela estava só
        // começando, o primeiro não valeu)
        withTimeoutOrNull(10_000) {
            while (true) {
                interromperSync(pastaDaRodada ?: break)
                delay(200)
            }
        }
    }

    fun soltarSync() {
        segurando = false
    }

    private suspend fun esperarSoltar() {
        while (segurando) delay(100)
    }

    /**
     * A escolha mudou (aqui ou no PC): a rodada com a lista velha para (o que já chegou fica) e outra começa
     * com a nova; sem rodada, agenda uma.
     */
    fun escolhaMudou() {
        if (!e.prefs.sincronizar) return
        if (sincronizando) {
            outraRodada = true
            pastaDaRodada?.let { interromperSync(it) }
        } else Sincronizacao.agendar(ctx, e.prefs, agora = true)
    }

    private var ap: Aparelho? = null
    private var eventos: Job? = null

    val pareado: Boolean get() = info != null

    fun pode(p: String) = p in permissoes

    /** Dá para ouvir a coleção do PC agora. */
    val podeOuvir: Boolean get() = ligacao == Ligacao.Ok && pode("ouvir") && !e.streaming.pcAntigo

    suspend fun aparelhoOuNulo(): Aparelho? = if (info == null) null else runCatching { aparelho() }.getOrNull()

    // ── ligação ──

    /** Abre (ou reabre) o aparelho e passa a seguir os eventos. Chamado na abertura e ao voltar a rede. */
    fun conectar() {
        if (info == null || eventos?.isActive == true) return
        Registro.foraDaAcao { seguirOPc() }
    }

    private fun seguirOPc() {
        eventos =
            e.escopo.launch {
                var espera = 2_000L
                while (isActive && info != null) {
                    ligacao = if (ligacao == Ligacao.Ok) Ligacao.Ok else Ligacao.Conectando
                    // Uma tentativa que demora é o PC fora de alcance: as faixas que não estão aqui ficam indisponíveis
                    // e a fila pula para as que estão, em vez de esperar (no 4G a tentativa presa deixava tudo em
                    // "Conectando", com cara de tocável; relato 9).
                    conectado = false
                    val vigia =
                        launch {
                            delay(VIGIA_MS)
                            if (ligacao != Ligacao.Ok || !conectado) ligacao = Ligacao.Fora
                        }
                    val a = runCatching { aparelho() }.getOrNull()
                    val ok = a != null && withTimeoutOrNull(LIMITE_MS) { eu(a) } == true
                    vigia.cancel()
                    // dormiu ou trocou de PC no meio da tentativa: não é o PC fora de alcance
                    ensureActive()
                    if (a == null || !ok && ligacao == Ligacao.Conectando) {
                        ligacao = Ligacao.Fora
                    } else {
                        if (ok) {
                            esvaziarFila(a)
                            recarregarPedidos()
                            lerCaminho(a)
                            escolha.verOferta()
                            // as telas da coleção dizem o que está escolhido para baixar
                            if (e.prefs.pcOuve && caminho != "relay") e.escopo.launch { escolha.carregarCatalogo() }
                            runCatching { a.seguirEventos(Ouvinte()) }.onFailure { tratar(it) }
                            espera = 2_000L
                        }
                    }
                    ensureActive()
                    Registro.i("pc.ligacao", "estado" vale ligacao, "de_novo_em_s" vale espera / 1000, "caminho" vale chave(caminho))
                    if (ligacao == Ligacao.Revogado) break
                    // a rede mudou (redeMudou): tenta já, sem esperar o resto da espera
                    if (withTimeoutOrNull(espera) { acordar.receive() } != null) espera = 2_000L
                    else espera = (espera * 2).coerceAtMost(if (e.tocador.esperandoPc) 8_000L else 60_000L)
                }
            }
        // aberto com o app fora da tela (o trabalho da sincronia, o widget): também tem hora para fechar
        reavaliarSono()
    }

    /** A música está parada à espera do PC: não deixa para daqui a um minuto. */
    fun tentarJa() {
        conectar()
        acordar.trySend(Unit)
    }

    private val acordar = Channel<Unit>(Channel.CONFLATED)

    /**
     * O Android avisou que a rede mudou (entrou no Wi-Fi, caiu para o 4G). O iroh não percebe sozinho no
     * Android: sem o aviso ficava minutos no relay ao chegar em casa. Avisa o núcleo e acorda a reconexão.
     */
    fun redeMudou() {
        if (info == null) return
        e.escopo.launch {
            Registro.i("pc.rede_mudou", "na_frente" vale naFrente, "aberta" vale aberta)
            // dormindo no fundo: só acorda se a música espera o PC (a sincronia adiada abre a conexão dela)
            if (!naFrente && !aberta && !uso().esperandoPc) {
                retomarSeAdiada()
                return@launch
            }
            ap?.let { runCatching { it.redeMudou() } }
            e.streaming.redeMudou()
            acordar.trySend(Unit)
            conectar()
            retomarSeAdiada()
            // a rede nova pode ter IPv6: tenta sair do relay já, sem esperar a música tocar
            delay(3_000)
            ap?.let { a -> runCatching { a.tentarDireto() } }
        }
    }

    /**
     * O app voltou para a frente. No Android 15 a rede do app em segundo plano é cortada
     * (`blocked=APP_BACKGROUND` no netpolicy): a conexão cai e as tentativas de fundo falham. Ao voltar, a
     * reconexão podia estar numa espera de até 60 s; agora tenta já (e o iroh refaz os caminhos).
     */
    fun voltouAFrente() {
        naFrente = true
        reavaliarSono()
        if (info == null) return
        when {
            // dormia: abre do zero, já pelos caminhos da rede de agora
            !aberta -> {
                Registro.i("pc.acordou")
                conectar()
                retomarSeAdiada()
            }
            // uma rodada de fundo deixou a conexão aberta, sem ninguém seguindo os eventos
            eventos?.isActive != true && ligacao == Ligacao.Ok -> conectar()
            ligacao != Ligacao.Ok -> redeMudou()
        }
    }

    fun saiuDaFrente() {
        naFrente = false
        reavaliarSono()
    }

    // ── dormir: com o app fora da tela e nada em uso, a conexão fecha ──

    private var naFrente = false

    /** Há conexão, ou alguém tentando abrir uma. */
    private val aberta: Boolean get() = ap != null || eventos?.isActive == true
    private var sono: Job? = null
    private var esperaDoSono = 0L

    /** Chamadas ao PC em andamento (um pedido do Tasker, por exemplo): a conexão não fecha no meio de uma. */
    private val chamadas = AtomicInteger()

    private fun uso() =
        if (naFrente) UsoDaConexao(true)
        else UsoDaConexao(false, sincronizando, e.tocador.tocandoDoPc, e.tocador.paradaPeloPc, ligacao == Ligacao.Pendente)

    /** Algo que decide o sono mudou (a tela, o player, a rodada). Na linha principal. */
    fun reavaliarSono() = Registro.foraDaAcao {
        if (info == null) return@foraDaAcao
        val u = uso()
        val t = quantoAteDormir(u)
        if (t == null) {
            sono?.cancel()
            sono = null
            // a música do PC voltou a tocar pelo fone ou pela notificação, com o app ainda fora da tela
            if (u.tocandoDoPc && eventos?.isActive != true && ligacao != Ligacao.Revogado) conectar()
            return@foraDaAcao
        }
        if (!aberta || sono?.isActive == true && esperaDoSono == t) return@foraDaAcao
        sono?.cancel()
        esperaDoSono = t
        sono =
            e.escopo.launch {
                delay(t)
                while (chamadas.get() > 0 || e.streaming.lendo) delay(5_000)
                sono = null
                if (quantoAteDormir(uso()) != null) dormir()
            }
    }

    private fun dormir() {
        Registro.i("pc.dorme")
        eventos?.cancel()
        eventos = null
        e.streaming.dormir()
        // o que se sabia do alcance fica: "Conectado" vira "ainda não se sabe", e "fora do ar" continua fora
        if (ligacao == Ligacao.Ok) ligacao = Ligacao.Conectando
        caminho = ""
        if (e.prefs.sincronizar && haPedidoACaminho(pedidos.map { it.optString("state") })) Sincronizacao.verPedidos(ctx)
        // à parte: voltar para a frente cancela o sono, não o fechamento. Quem abrir de novo espera a trava, porque
        // dois pontos com a mesma identidade se atrapalham
        e.escopo.launch {
            travaAp.withLock {
                val a = ap ?: return@withLock
                ap = null
                withContext(Dispatchers.IO) { withTimeoutOrNull(5_000) { runCatching { a.fechar() } } }
            }
        }
    }

    /** A rodada esperava o caminho direto: tenta de novo (a rede mudou, ou o caminho virou direto). */
    private fun retomarSeAdiada() {
        if (adiadaPeloRelay && e.prefs.sincronizar) Sincronizacao.agendar(ctx, e.prefs, agora = true)
    }

    private suspend fun lerCaminho(a: Aparelho) {
        val c = runCatching { a.caminho() }.getOrDefault("")
        if (c != caminho) {
            Registro.i("pc.caminho", "antes" vale chave(caminho), "depois" vale chave(c))
            caminho = c
            if (c == "direto") retomarSeAdiada()
        }
    }

    /**
     * "direto" ou "relay" acompanha a conexão (o iroh troca de caminho sozinho no meio dela). Só enquanto
     * a tela do PC está aberta: é o único lugar que mostra, e assim o app não acorda a cada 3 s o dia todo.
     */
    suspend fun acompanharCaminho() {
        while (true) {
            ap?.let { lerCaminho(it) }
            delay(3_000)
        }
    }

    private val travaAp = Mutex()

    private suspend fun aparelho(): Aparelho =
        travaAp.withLock {
            ap?.let { return it }
            val a = abrirAparelho(pasta, redeDoAparelho)
            ap = a
            meuId = runCatching { a.id() }.getOrNull()
            // aberto por uma tarefa de fundo: alguém tem de fechar depois
            e.escopo.launch { reavaliarSono() }
            a
        }

    /** Usa o aparelho sem que o sono feche a conexão no meio. */
    private suspend fun <T> usando(f: suspend (Aparelho) -> T): T {
        chamadas.incrementAndGet()
        try {
            return f(aparelho())
        } finally {
            chamadas.decrementAndGet()
        }
    }

    /** R7.10: o ID deste aparelho para o PC (o que o PC mostra em Aparelhos). */
    var meuId by mutableStateOf<String?>(null)

    /** R7.10: os amigos do Soulseek do PC e o seu nome lá (só leitura). */
    var amigos by mutableStateOf<List<JSONObject>>(emptyList())
    var usuarioSlsk by mutableStateOf("")

    suspend fun lerAmigos() {
        val r = runCatching { chamar(JSONObject().put("op", "amigos")) }.getOrNull() ?: return
        usuarioSlsk = r.optString("user")
        amigos = r.optJSONArray("friends")?.let { a -> (0 until a.length()).map { a.getJSONObject(it) } }?.semRepetir { it.optString("name") } ?: emptyList()
    }

    /** O PC responde agora, por esta rede? (o teste do tutorial) */
    suspend fun responde(): Boolean {
        val ok = withTimeoutOrNull(45_000) { runCatching { eu(aparelho()) }.getOrDefault(false) } == true
        if (ok) conectar()
        return ok
    }

    /** Quem sou eu para o PC; `true` se está permitido. */
    private suspend fun eu(a: Aparelho): Boolean =
        runCatching { JSONObject(a.chamar("""{"op":"eu"}""", Registro.op.toUInt())) }
            .map { j ->
                conectado = true
                atualize = runCatching { quemAtualizar(j.toString()) }.getOrDefault("")
                if (atualize.isNotEmpty()) Registro.w("pc.versoes", null, "atualizar" vale chave(atualize))
                permissoes = j.optJSONArray("permissoes")?.let { arr -> List(arr.length()) { arr.getString(it) } } ?: emptyList()
                val antes = ligacao
                ligacao =
                    when (j.optString("estado")) {
                        "permitido" -> Ligacao.Ok
                        "pendente" -> Ligacao.Pendente
                        else -> Ligacao.Revogado
                    }
                if (ligacao == Ligacao.Ok) Guia.falou(ctx)
                if (ligacao == Ligacao.Ok) withContext(Dispatchers.Main) { e.streaming.ligar(a) }
                if (ligacao == Ligacao.Ok && withContext(Dispatchers.Main) { escolha.aoLerEu(j) }) escolhaMudou()
                // o PC acabou de permitir: a primeira sincronização vai já (ligada no pareamento, 14b)
                if (antes == Ligacao.Pendente && ligacao == Ligacao.Ok && e.prefs.sincronizar) Sincronizacao.agendar(ctx, e.prefs, agora = true)
                ligacao == Ligacao.Ok
            }
            .getOrElse {
                tratar(it)
                false
            }

    private fun tratar(x: Throwable) {
        // a conexão fechou porque a daqui mandou (dormir, trocar de PC): não diz nada do PC
        if (x is CancellationException && x !is TimeoutCancellationException) return
        Registro.w("pc.falhou", x, "ligacao" vale ligacao, "codigo" vale chave((x as? ErroAparelho.Remoto)?.codigo))
        Registro.falhou(x)
        if (x is ErroAparelho.Remoto) {
            // só "revogado", "pendente" e "sem contato" (o núcleo daqui não alcançou o PC) mudam a ligação.
            // O resto o PC respondeu e é sobre o pedido ("o PC não está conectado ao Soulseek"): vai no aviso
            // de quem chamou, sem dizer que o PC caiu.
            when {
                x.codigo == "revoked" -> { ligacao = Ligacao.Revogado; erro = mensagemRemota(x) }
                x.codigo == "pending_approval" -> { ligacao = Ligacao.Pendente; erro = mensagemRemota(x) }
                else -> {
                    if (x.codigo == "unavailable" && x.mensagem.startsWith(SEM_CONTATO)) ligacao = Ligacao.Fora
                    lerFila()
                }
            }
        } else {
            ligacao = Ligacao.Fora
        }
    }

    private inner class Ouvinte : OuvinteEventos {
        override fun inicio(ultimo: Long, recarregar: Boolean) {
            if (recarregar) e.escopo.launch { recarregarPedidos() }
        }

        override fun evento(json: String): Boolean {
            val j = runCatching { JSONObject(json) }.getOrNull() ?: return true
            e.escopo.launch { aoEvento(j) }
            return info != null
        }
    }

    private suspend fun aoEvento(j: JSONObject) {
        when (j.optString("type")) {
            "request.state" -> {
                val id = j.optString("id")
                // o evento traz só o estado; o pedido inteiro vem de uma leitura
                val novo = espelho.atualizar(id) { runCatching { chamar(JSONObject().put("op", "pedido").put("id", id)) }.getOrNull() }
                if (j.optString("state") in setOf("pronto", "concluido", "sincronizando")) {
                    // a coleção daqui já ganha as faixas novas, para tocar sem baixar
                    e.streaming.mudouNoPc()
                    Ui.avisar(trf(if (e.prefs.pcOuve) trChave("Pronto para ouvir: {x}") else trChave("Chegou no PC: {x}"), "x" to (novo?.optString("title")?.ifBlank { null } ?: j.optString("label"))))
                    if (e.prefs.sincronizar) Sincronizacao.agendar(ctx, e.prefs, agora = true)
                }
            }
            // a escolha de um aparelho mudou: se é a deste, lê a nova e troca a rodada em andamento
            "selection.changed" -> if (j.optString("id") == meuId) eu(aparelho())
            "notice" -> Ui.avisar(listOf(j.optString("title"), j.optString("message")).filter { it.isNotBlank() }.joinToString(": "))
            "library.changed" -> {
                e.streaming.mudouNoPc()
                if (e.prefs.sincronizar) Sincronizacao.agendar(ctx, e.prefs, agora = false)
            }
        }
    }

    /** Uma operação no PC; a resposta (o `dados`) em JSON. Erros sobem como [ErroAparelho]. */
    suspend fun chamar(op: JSONObject): JSONObject {
        val r = Registro.op.toUInt().let { n -> usando { it.chamar(op.toString(), n) } }
        return runCatching { JSONObject(r) }.getOrElse { JSONObject().put("valor", r) }
    }

    /** Operações que mudam algo: sem rede, entram na fila do aparelho e vão quando o PC voltar. */
    fun enviar(op: JSONObject, ok: String, aoAceitar: () -> Unit = {}) {
        Registro.i("pc.pediu", "qual" vale chave(op.optString("op")))
        e.escopo.launch {
            val r = runCatching { Registro.op.toUInt().let { n -> usando { it.chamarOuEnfileirar(op.toString(), n) } } }
            r.onSuccess {
                if (it.naFila != null) {
                    if (ap != null) lerFila() else naFila += 1
                    aoAceitar()
                    Ui.avisar(tr("Sem conexão: vai quando o PC voltar"))
                } else {
                    aoAceitar()
                    Ui.avisar(ok)
                    recarregarPedidos()
                }
            }
            r.onFailure {
                tratar(it)
                Ui.avisarErro(mensagemRemota(it) ?: tr("O PC não respondeu"))
            }
        }
    }

    private suspend fun esvaziarFila(a: Aparelho) {
        val entregues = runCatching { a.esvaziarFila(Registro.op.toUInt()) }.getOrDefault(emptyList())
        if (entregues.isNotEmpty()) Ui.avisar(trf("{size} pedido(s) da fila entregue(s) ao PC", "size" to entregues.size))
        lerFila()
    }

    /**
     * Manda de novo o que ficou na fila com o PC ligado (o PC respondeu "tente depois", como sem Soulseek).
     * Antes, só ia ao reconectar: com o PC sempre ligado, o pedido podia esperar horas.
     */
    suspend fun tentarFila() {
        val a = ap ?: return
        if (ligacao != Ligacao.Ok || a.fila().isEmpty()) return
        esvaziarFila(a)
    }

    /** Quantos esperam e o porquê (o erro da última tentativa, quando o PC respondeu). */
    private fun lerFila() {
        val itens = ap?.fila() ?: return
        naFila = itens.size
        motivoFila =
            itens.firstNotNullOfOrNull { runCatching { JSONObject(it).optString("erro") }.getOrNull()?.takeIf { s -> s.isNotBlank() && !s.startsWith(SEM_CONTATO) } }
                ?.let { traduzirMensagem(it, maiuscula = false) }
    }

    suspend fun recarregarPedidos() {
        espelho.recarregar {
            val r = runCatching { chamar(JSONObject().put("op", "pedidos").put("limite", 60)) }.getOrNull()
            r?.optJSONArray("requests")?.let { arr -> List(arr.length()) { arr.getJSONObject(it) } }
        }
    }

    // ── parear ──

    /** Pareia com o link do QR (`audiophile:parear?...`), sem perguntar: as telas chamam [pedirParaParear]. */
    fun parear(link: String, aoTerminar: (String?) -> Unit) {
        e.escopo.launch {
            // sem a rede de casa ainda dá para parear pelo relay: a resposta, seja qual for, não impede
            if (!e.redeLocal) kotlinx.coroutines.suspendCancellableCoroutine { c -> e.pedirRedeLocal(false) { if (c.isActive) c.resumeWith(Result.success(Unit)) } }
            val nome = e.prefs.nomeAparelho.ifBlank { Build.MODEL.ifBlank { tr("Celular") } }
            val r = runCatching { parearAparelho(pasta, redeDoAparelho, link.trim(), nome, "celular", enderecosDoPc, Registro.op.toUInt()) }
            r.onSuccess {
                val velho = ap
                // outro PC: a coleção, a escolha e o som do anterior não valem para este
                if (info?.chave.let { k -> k != null && k != it.aparelho.pc().chave }) {
                    espelho.esvaziar()
                    permissoes = emptyList()
                    escolha.esquecer()
                    e.streaming.esquecer()
                }
                if (velho != null) e.escopo.launch(Dispatchers.IO) { runCatching { velho.fechar() } }
                ap = it.aparelho
                meuId = runCatching { it.aparelho.id() }.getOrNull()
                info = it.aparelho.pc()
                ligacao = Ligacao.Pendente
                // receber a música vem ligado no pareamento (questionário da R6, 14b); dá para desligar na aba PC
                e.prefs.sincronizar = true
                Sincronizacao.agendar(ctx, e.prefs, agora = false)
                eventos?.cancel()
                eventos = null
                conectar()
                aoTerminar(null)
            }
            r.onFailure { Registro.w("pc.nao_pareou", it); aoTerminar(mensagemRemota(it) ?: it.message ?: tr("Não deu para parear")) }
        }
    }

    fun esquecer() {
        eventos?.cancel()
        eventos = null
        val a = ap
        ap = null
        e.escopo.launch {
            withContext(Dispatchers.IO) {
                runCatching { a?.fechar() }
                runCatching { esquecerPc(pasta) }
            }
            info = null
            ligacao = Ligacao.SemPc
            espelho.esvaziar()
            permissoes = emptyList()
            escolha.esquecer()
            e.streaming.esquecer()
            Sincronizacao.cancelar(ctx)
        }
    }

    // ── pedidos ──

    /** "Pedir": o PC busca e baixa sozinho o melhor candidato de confiança (`auto`); sem um, pede a escolha. */
    /** [aoAceitar]: só quando o PC aceitou (ou o pedido entrou na fila) — a tela limpa o campo aí, não antes. */
    fun pedir(consulta: String, tipo: String, perdas: Boolean = false, noCelular: Boolean = false, aoAceitar: () -> Unit = {}) =
        enviar(
            JSONObject().put("op", "pedir").put("consulta", consulta).put("tipo", tipo).put("auto", true).put("permitir_perdas", perdas).put("no_celular", noCelular)
                .put("chave", chave(consulta + if (perdas) "|perdas" else "", tipo)),
            trf("Pedido ao PC: {consulta}", "consulta" to consulta),
            aoAceitar,
        )

    fun pedirCandidato(candidato: String, rotulo: String) =
        enviar(JSONObject().put("op", "pedir").put("candidato", candidato).put("chave", chave(candidato, "c")), trf("Pedido ao PC: {rotulo}", "rotulo" to rotulo))

    fun acaoPedido(op: String, id: String, ok: String) = enviar(JSONObject().put("op", op).put("id", id), ok)

    /** "Baixar no celular também", num pedido já feito. */
    fun pedidoNoCelular(id: String, sim: Boolean) =
        enviar(
            JSONObject().put("op", "pedido_no_celular").put("id", id).put("sim", sim),
            if (sim) tr("Baixa no celular quando chegar no PC") else tr("Fica só no PC, pronto para ouvir"),
        )

    fun escolher(id: String, candidato: String) =
        enviar(JSONObject().put("op", "escolher").put("id", id).put("candidato", candidato), tr("Escolha mandada ao PC"))

    /** "Pedir versão melhor" / "completar o álbum": o PC acha o álbum por artista + álbum. */
    fun biblioteca(acao: String, artista: String, album: String) =
        enviar(
            JSONObject().put("op", "biblioteca").put("acao", acao).put("artista", artista).put("album", album),
            if (acao == "melhorar") trf("Pedido ao PC: versão melhor de {album}", "album" to album) else trf("Pedido ao PC: completar {album}", "album" to album),
        )

    /** 1.0.1: o álbum inteiro da coleção do PC neste aparelho, já na próxima sincronização (que começa agora). */
    fun receberAlbum(artista: String, album: String) {
        e.escopo.launch {
            // num aparelho que ainda não recebeu nada, a primeira rodada monta a escolha do zero e apagava este álbum dela
            if (!escolha.prontaParaReceber()) return@launch Ui.avisarErro(tr("O PC não respondeu"))
            val r = runCatching { chamar(JSONObject().put("op", "receber_album").put("artista", artista).put("album", album)) }
            r.onFailure {
                tratar(it)
                Ui.avisarErro(mensagemRemota(it) ?: tr("O PC não respondeu"))
            }
            val j = r.getOrNull() ?: return@launch
            if (!j.optBoolean("found")) {
                Ui.avisar(trf("{album} não está na coleção do PC", "album" to album))
                return@launch
            }
            val k = uniffi.audiophile_nucleo.chaveAlbum(artista, album)
            if (k.isNotEmpty()) e.prefs.albunsInteiros = (e.prefs.albunsInteiros + k).distinct()
            // pedir um álbum liga o receber, como em "Baixar": desligado, a rodada não fazia nada e ele nunca vinha
            if (!e.prefs.sincronizar) {
                e.prefs.sincronizar = true
                Sincronizacao.agendar(ctx, e.prefs, agora = false)
            }
            Ui.avisar(trf("Recebendo {album} inteiro do PC ({n})", "album" to album, "n" to plural(j.optInt("tracks"), tr("faixa"), tr("faixas"))))
            Sincronizacao.agoraPeloUsuario(ctx)
        }
    }

    /** Evita pedir duas vezes o mesmo no mesmo dia (8 a 80 caracteres). */
    private fun chave(a: String, b: String): String {
        val dia = System.currentTimeMillis() / 86_400_000L
        return "cel-${(a.lowercase() + "|" + b + "|" + dia).hashCode().toUInt().toString(16)}-${a.length}".take(80).padEnd(8, '0')
    }

    /** Busca no PC (Soulseek): cria a busca e devolve o ID do pedido. */
    suspend fun buscar(consulta: String, tipo: String, perdas: Boolean): String =
        chamar(JSONObject().put("op", "buscar").put("consulta", consulta).put("tipo", tipo).put("permitir_perdas", perdas)).optString("id")

    suspend fun busca(id: String): JSONObject = chamar(JSONObject().put("op", "busca").put("id", id).put("limite", 100))

    // ── tocar no PC ──

    fun controlar(op: String, extra: JSONObject.() -> Unit = {}) {
        e.escopo.launch {
            runCatching { chamar(JSONObject().put("op", op).apply(extra)) }.onFailure {
                Ui.avisarErro(mensagemRemota(it) ?: tr("O PC não respondeu"))
            }
            lerTocando()
        }
    }

    suspend fun lerTocando() {
        tocandoNoPc = runCatching { chamar(JSONObject().put("op", "tocando")) }.getOrNull()
    }

    // ── mandar estatísticas e playlists (o phone-stats v1 e a ponte de playlists) ──

    suspend fun enviarEstatisticas(): Boolean {
        val b = e.bib ?: return false
        val c = e.colecao ?: return false
        val hist = withContext(Dispatchers.IO) { runCatching { b.estatisticas(0, 0, 100_000u) }.getOrNull() } ?: return false
        val plays = JSONArray()
        for (f in c.faixas) {
            if (f.tocadas == 0u) continue
            plays.put(
                JSONObject()
                    .put("artist", f.artistas.joinToString(", "))
                    .put("album", c.albuns[f.album.toInt()].titulo)
                    .put("title", f.titulo)
                    .put("duration_ms", f.duracaoMs.toLong())
                    .put("count", f.tocadas.toInt())
                    .put("seconds", f.tocadas.toLong() * f.duracaoMs.toLong() / 1000)
                    .put("last", if (f.tocadaEm > 0) Instant.ofEpochSecond(f.tocadaEm).toString() else JSONObject.NULL)
            )
        }
        val favs = JSONArray()
        for (i in c.amadas) {
            val f = c.faixas[i]
            favs.put(JSONObject().put("artist", f.artistas.joinToString(", ")).put("album", c.albuns[f.album.toInt()].titulo).put("title", f.titulo).put("duration_ms", f.duracaoMs.toLong()))
        }
        val dados = JSONObject().put("v", 1).put("exported", Instant.now().toString()).put("plays", plays).put("favorites", favs).put("total_ms", hist.ms.toLong())
        return runCatching { chamar(JSONObject().put("op", "estatisticas_aparelho").put("dados", dados)) }.isSuccess
    }

    /**
     * 1.0.1: as reproduções do PC entram no histórico daqui (marcadas como do PC), em lotes, a partir da
     * última que já veio. As estatísticas do celular passam a contar as duas.
     */
    suspend fun receberHistoricoPc(): Int {
        val b = e.bib ?: return 0
        var total = 0
        repeat(20) {
            val desde = withContext(Dispatchers.IO) { b.historicoPcUltimo() }
            val r = runCatching { chamar(JSONObject().put("op", "historico_pc").put("desde", desde).put("limite", 5000)) }.getOrNull() ?: return total
            val n = withContext(Dispatchers.IO) { runCatching { b.importarHistoricoPc(r.toString()).toInt() }.getOrDefault(0) }
            total += n
            if (n == 0 || !r.optBoolean("more")) {
                if (total > 0) withContext(Dispatchers.Main) { e.recarregar() }
                return total
            }
        }
        if (total > 0) withContext(Dispatchers.Main) { e.recarregar() }
        return total
    }

    suspend fun enviarPlaylists(): Boolean {
        val b = e.bib ?: return false
        val c = e.colecao
        val pls = withContext(Dispatchers.IO) { runCatching { b.playlists() }.getOrNull() } ?: return false
        val arr = JSONArray()
        for (p in pls) {
            val m3u = buildString {
                append("#EXTM3U\n")
                for (cm in p.faixas) {
                    // o PC casa pela linha #EXTINF (artista - título); o caminho é o do celular
                    val f = c?.porCaminho?.get(cm)?.let { c.faixas[it] }
                    if (f != null) append("#EXTINF:${f.duracaoMs.toLong() / 1000},${f.artistas.joinToString(", ")} - ${f.titulo}\n")
                    append(cm).append('\n')
                }
            }
            arr.put(JSONObject().put("nome", p.nome).put("m3u8", m3u))
        }
        return runCatching { chamar(JSONObject().put("op", "playlists_aparelho").put("dados", JSONObject().put("playlists", arr))) }.isSuccess
    }

    // ── sincronizar (no WorkManager; aqui o trabalho em si) ──

    /** Uma rodada (ou, se já há uma, mais uma no fim dela). `null`: não deu (sem PC ou erro). */
    suspend fun sincronizarAgora(pelaPessoa: Boolean = false): FimSync? {
        if (!travaSync.tryLock()) {
            outraRodada = true
            return ultimoSync
        }
        try {
            withContext(Dispatchers.Main) { sincronizando = true }
            var f: FimSync?
            do {
                esperarSoltar()
                outraRodada = false
                f = rodadaSync(pelaPessoa)
            } while (f != null && (outraRodada || f.interrompida))
            return f
        } finally {
            withContext(NonCancellable + Dispatchers.Main) {
                sincronizando = false
                velocidadeSync = 0L
                reavaliarSono()
            }
            travaSync.unlock()
        }
    }

    /**
     * A rodada automática não vai pelo relay: medido, o relay público rende perto de 0,1 MB/s (20 MB em
     * 3 min; uma primeira sincronia de 20 GB levaria mais de 2 dias, gastando a cota de 6 h/dia do Android
     * para trabalho em primeiro plano). Espera o caminho direto; "Sincronizar agora" vai assim mesmo.
     */
    var adiadaPeloRelay by mutableStateOf(false)
        private set

    private suspend fun soPeloRelay(a: Aparelho): Boolean {
        if (runCatching { a.caminho() }.getOrDefault("") == "") eu(a)
        // logo depois de conectar o iroh costuma estar no relay e passar ao direto em 1–3 s
        repeat(10) {
            val c = runCatching { a.caminho() }.getOrDefault("")
            if (c != "relay") return false
            delay(1_000)
        }
        return true
    }

    /** Chegou ou saiu arquivo e a biblioteca ainda não foi varrida (a rodada parou no meio). */
    private var porVarrer = false

    /** A pessoa mandou tirar o que ficou retido ([FimSync.retidos]): vale para a próxima rodada. */
    @Volatile private var confirmarRetidos = false

    /** Tirar também o que o PC não tem mais ([FimSync.mantidos]): vai para as versões, guardadas por 30 dias. */
    fun tirarMantidos() {
        confirmarRetidos = true
        Sincronizacao.agoraPeloUsuario(ctx)
    }

    /** Os bytes livres onde a música do PC fica. */
    fun espacoLivre(): ULong? =
        runCatching { android.os.StatFs(java.io.File(e.pastaSync).let { if (it.exists()) it else ctx.filesDir }.path).availableBytes.toULong() }.getOrNull()

    /** O que veio do PC para este aparelho: quantas músicas e quantos bytes (`indice.json` da recepção). */
    suspend fun baixado(): Pair<Int, Long> =
        withContext(Dispatchers.IO) {
            runCatching {
                val j = JSONObject(java.io.File(e.pastaSync, ".audiophile/indice.json").readText()).getJSONObject("arquivos")
                var n = 0
                var b = 0L
                for (k in j.keys()) {
                    b += j.getJSONArray(k).getLong(0)
                    if (k.substringAfterLast('.').lowercase() !in SEM_SOM) n++
                }
                n to b
            }.getOrDefault(0 to 0L)
        }

    /** "Tirar do celular": o que o PC não manda mais e passou da trava de remoção grande. */
    fun tirarRetidos() {
        val u = ultimoSync ?: return
        // o "sim" vale para o que foi mostrado: esta escolha, até este tanto. Um PC antigo não diz a escolha
        if (u.escolha.isEmpty()) confirmarRetidos = true else e.prefs.saidaConfirmada = "${u.escolha} ${u.retidos}"
        Sincronizacao.agoraPeloUsuario(ctx)
    }

    private suspend fun rodadaSync(pelaPessoa: Boolean): FimSync? {
        val a = runCatching { aparelho() }.getOrNull() ?: return null
        // nada em massa pelo relay (R11): longe do PC se ouve, e o que é para baixar espera o caminho direto. Com um
        // PC anterior à 2.0 não dá para ouvir, então vale o de antes: a pessoa mandou, ou é um pedido já pronto lá
        runCatching { recarregarPedidos() }
        val pedidoEsperando = pedidos.any { it.optString("state") == "sincronizando" && it.optString("origin") == "celular" }
        val relay = (e.prefs.pcOuve || !pelaPessoa && !pedidoEsperando) && soPeloRelay(a)
        withContext(Dispatchers.Main) { adiadaPeloRelay = relay }
        if (relay) {
            Registro.i("sincronia.adiada", "motivo" vale fixo("relay"))
            return null
        }
        if (!escolha.prontaParaReceber()) {
            withContext(Dispatchers.Main) { erroSync = tr("O PC não respondeu") }
            return null
        }
        // a rodada é a hora de mandar de novo o que esperava (o estado da tela muda na linha principal)
        withContext(Dispatchers.Main) { tentarFila() }
        val confirmada = e.prefs.saidaConfirmada.split(' ').takeIf { it.size == 2 && it[0].isNotEmpty() }?.let { SaidaConfirmada(it[0], it[1].toULongOrNull() ?: 0uL) }
        val tirarRetidos = confirmarRetidos
        confirmarRetidos = false
        var medidaEm = 0L
        var medidaBytes = 0uL
        // o andamento chega de outra linha e entra na fila da principal: um que chegue depois do fim não
        // pode trazer de volta o "Recebendo"
        var terminou = false
        val fim =
            runCatching {
                // o que já está na pasta da música por outro caminho não vem de novo (retorno 1.0)
                val inteiros = e.prefs.albunsInteiros.toSet()
                // a pasta pode ter mudado de lugar (permissão dada, outra pasta escolhida): leva o que já veio
                val pasta = e.levarPastaSync()
                esperarSoltar()
                pastaDaRodada = pasta
                val alheios = withContext(Dispatchers.IO) { e.bib?.albunsAlheios(pasta) ?: emptyMap() }.filterKeys { it !in inteiros }
                a.sincronizar(
                    pasta,
                    tirarRetidos,
                    confirmada,
                    alheios,
                    espacoLivre(),
                    object : OuvinteSync {
                        override fun andamento(x: AndamentoSync) {
                            e.escopo.launch {
                                if (terminou) return@launch
                                // velocidade a cada ~2 s, suavizada (o "faltam" não pula)
                                val agora = android.os.SystemClock.elapsedRealtime()
                                if (medidaEm == 0L || x.bytesFeitos < medidaBytes) {
                                    medidaEm = agora
                                    medidaBytes = x.bytesFeitos
                                } else if (agora - medidaEm >= 2000) {
                                    val v = (x.bytesFeitos - medidaBytes).toLong() * 1000 / (agora - medidaEm)
                                    velocidadeSync = if (velocidadeSync == 0L) v else (velocidadeSync * 2 + v) / 3
                                    medidaEm = agora
                                    medidaBytes = x.bytesFeitos
                                }
                                sync = x
                            }
                        }
                    },
                    Registro.op.toUInt(),
                )
            }
        pastaDaRodada = null
        withContext(Dispatchers.Main) {
            terminou = true
            sync = null
        }
        fim.onFailure {
            tratar(it)
            val msg = mensagemRemota(it) ?: tr("o PC não respondeu")
            withContext(Dispatchers.Main) { erroSync = msg.replaceFirstChar { c -> c.uppercase() } }
        }
        val f = fim.getOrNull() ?: return null
        Registro.i(
            "sincronia.fim", "baixados" vale f.baixados.toLong(), "iguais" vale f.iguais.toLong(), "adotados" vale f.adotados.toLong(), "bytes" vale f.bytes.toLong(),
            "albuns_novos" vale f.albunsNovos.toLong(), "removidos" vale f.removidos.toLong(), "interrompida" vale f.interrompida,
        )
        if (f.baixados > 0u || f.removidos > 0u) porVarrer = true
        // a próxima rodada já vem, com a escolha nova: a varredura e o resto ficam para o fim dela
        if (f.interrompida) return f
        withContext(Dispatchers.Main) {
            ultimoSync = f
            erroSync = null
            quandoSync = System.currentTimeMillis()
            e.prefs.ultimaSyncCompleta = quandoSync
        }
        // rodada inteira e com música: o passo do tutorial. As contas da rodada incluem os arquivos internos
        // (`.audiofilo`), capas e letras, então quem responde é a pasta
        if (withContext(Dispatchers.IO) { Guia.temMusica(e.pastaSync) }) withContext(Dispatchers.Main) { Guia.recebeu() }
        if (porVarrer) {
            porVarrer = false
            e.varrer()
        }
        // as playlists do PC chegam como Playlists/*.m3u8: viram playlists aqui (confere os arquivos no disco)
        val pls = withContext(Dispatchers.IO) { runCatching { e.bib?.takeIf { !it.situacaoDoPc().lida }?.importarPlaylistsDoPc(e.pastaSync)?.toInt() ?: 0 }.getOrDefault(0) }
        if (pls > 0) withContext(Dispatchers.Main) { e.recarregar() }
        if (e.prefs.enviarEstatisticas) {
            enviarEstatisticas()
            receberHistoricoPc()
        }
        if (e.prefs.enviarPlaylists) enviarPlaylists()
        return f
    }
}

/**
 * A mensagem de erro do PC no idioma daqui. O protocolo manda em português (as frases estão nos catálogos,
 * tools/i18n/extrair.py as acha); o detalhe técnico depois de ": " fica como veio quando não tem tradução.
 */
/** O que vem junto e não é música. */
private val SEM_SOM = setOf("jpg", "jpeg", "png", "webp", "lrc", "m3u8", "m3u", "json", "txt", "cue", "log")

/** O começo da mensagem do núcleo quando não alcança o PC (sync/src/aparelho.rs, `sem_rede`). */
private const val SEM_CONTATO = "sem contato com o PC"

/** Tentativa de achar o PC que passa disto conta como PC fora de alcance (continua tentando). */
private const val VIGIA_MS = 20_000L

/** O núcleo desiste de uma tentativa em até 90 s; isto é só a rede de segurança se ele não voltar. */
private const val LIMITE_MS = 100_000L

fun mensagemRemota(t: Throwable): String? = (t as? ErroAparelho.Remoto)?.mensagem?.let { traduzirMensagem(it) }

/** Os estados de um pedido, que o PC manda por extenso em português: aqui para terem tradução. */
internal val ESTADOS_DO_PEDIDO =
    listOf(
        trChave("Novo"),
        trChave("Buscando"),
        trChave("Esperando escolha"),
        trChave("Na fila"),
        trChave("Baixando"),
        trChave("Verificando"),
        trChave("Organizando"),
        trChave("Convertendo"),
        trChave("Enviando ao celular"),
        trChave("No celular"),
        trChave("Concluído"),
        trChave("Pronto"),
        trChave("Sem resultado"),
        trChave("Na wishlist"),
        trChave("Quarentena"),
        trChave("Cancelado"),
        trChave("Erro"),
    )

fun traduzirMensagem(m: String, maiuscula: Boolean = true): String {
    val inteira = tr(m)
    val r = if (inteira != m) inteira else m.split(": ").joinToString(": ") { tr(it) }
    return if (maiuscula) r.replaceFirstChar { it.uppercase() } else r
}
