package app.audiophile

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.audiophile.tocar.CacheDeSom
import app.audiophile.tocar.DeOnde
import java.io.IOException
import java.time.LocalDate
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject
import uniffi.audiophile_nucleo.Aparelho
import uniffi.audiophile_nucleo.FaixaInfo
import uniffi.audiophile_nucleo.PreferenciaDeSom
import uniffi.audiophile_nucleo.SituacaoDoPc
import uniffi.audiophile_nucleo.Som

/** As qualidades de som pela rede, da melhor para a mais leve (os nomes do fio). */
enum class Qualidade(val fio: String, val kbps: Int, val rotuloPt: String) {
    Original("original", 0, trChave("Original")),
    Opus256("opus256", 256, "Opus 256"),
    Opus160("opus160", 160, "Opus 160"),
    Opus96("opus96", 96, "Opus 96"),
    Opus64("opus64", 64, "Opus 64");

    val rotulo: String get() = tr(rotuloPt)

    companion object {
        fun de(fio: String) = entries.firstOrNull { it.fio == fio }
    }
}

/** De onde sai o som da faixa que está tocando. */
data class SomDeAgora(val id: String, val qualidade: Qualidade?, val lugar: String, val doCache: Boolean)

/** Os dados do mês: o que foi ouvido pela rede do celular e o que passou pelo relay. */
data class DadosDoMes(val mes: String, val moveis: Long, val relay: Long)

/**
 * A coleção do PC no celular (R11): lê o que há lá, toca pela rede pelo proxy local do núcleo, guarda o que foi ouvido e
 * conta os dados. Quem decide de onde sai o som é [origem], na hora em que o player abre a faixa.
 */
class Streaming(private val ctx: Context, private val e: Estado) {
    private val prefs get() = e.prefs
    val cache = CacheDeSom(ctx, tetoDoCache())

    @Volatile private var som: Som? = null

    @Volatile private var aparelho: Aparelho? = null

    /** O PC respondeu e não sabe mandar a coleção: o app de lá é anterior à 2.0. */
    var pcAntigo by mutableStateOf(prefs.pcAntigo)
        private set
    var lendo by mutableStateOf(false)
        private set
    var situacao by mutableStateOf(SituacaoDoPc(false, 0u, 0u, 0u, ""))
        private set

    /** As faixas (IDs) inteiras no cache: tocam sem o PC. */
    var guardadas by mutableStateOf<Set<String>>(emptySet())
        private set
    var agora by mutableStateOf<SomDeAgora?>(null)
        private set
    var dados by mutableStateOf(lerDados())
        private set

    /** Quantas vezes o som parou para carregar (nos últimos minutos): cada uma desce um nível de qualidade. */
    private val pausas = ArrayDeque<Long>()
    var pausasNaSessao by mutableIntStateOf(0)
        private set

    private fun tetoDoCache() = prefs.cacheGb.coerceIn(1, 200).toLong() shl 30

    fun mudarCache(gb: Int) {
        prefs.cacheGb = gb
        e.escopo.launch(Dispatchers.IO) {
            cache.mudarTeto(tetoDoCache())
            lerGuardadas()
        }
    }

    suspend fun esvaziarCache() =
        withContext(Dispatchers.IO) {
            cache.esvaziar()
            lerGuardadas()
        }

    private suspend fun lerGuardadas() {
        val g = withContext(Dispatchers.IO) { runCatching { cache.inteiras().keys }.getOrDefault(emptySet()) }
        withContext(Dispatchers.Main) { if (g != guardadas) guardadas = g }
    }

    // ── a coleção do PC ──

    private val trava = Mutex()

    @Volatile private var deNovo = false

    /** O PC respondeu: liga o som e lê o que mudou na coleção. */
    fun ligar(a: Aparelho) {
        if (aparelho !== a) {
            aparelho = a
            som = null
        }
        e.escopo.launch { atualizar() }
        e.tocador.pcVoltou()
    }

    /** A conexão vai fechar: o proxy era dela. O próximo som abre outra. */
    fun dormir() {
        som?.let { contarDados(it) }
        aparelho = null
        som = null
    }

    suspend fun prepararSom(): Som? {
        som?.let { return it }
        val a = aparelho ?: e.pc.aparelhoOuNulo()?.also { aparelho = it } ?: return null
        return trava.withLock { som ?: runCatching { a.ligarSom() }.onFailure { Registro.w("som", it) }.getOrNull()?.also { som = it } }
    }

    /** Lê do PC o que mudou, e manda o que tocou e o "Amei". Um pedido no meio de uma leitura vira outra no fim dela. */
    suspend fun atualizar() {
        val a = aparelho ?: return
        val b = e.bib ?: return
        if (lendo) {
            deNovo = true
            return
        }
        lendo = true
        try {
            prepararSom()
            do {
                deNovo = false
                val r = runCatching { b.atualizarDoPc(a) }.onFailure { Registro.w("coleção do PC", it) }.getOrNull() ?: break
                if (pcAntigo == r.suportado) {
                    pcAntigo = !r.suportado
                    prefs.pcAntigo = pcAntigo
                }
                if (!r.suportado) break
                Registro.i("coleção do PC: ${r.recebidas} recebidas, ${r.sairam} saíram, ${r.total} no total")
                if (r.mudou) e.recarregar()
                runCatching { b.mandarAoPc(a) }.onFailure { Registro.w("mandar ao PC", it) }
            } while (deNovo)
            lerSituacao()
        } finally {
            lendo = false
        }
    }

    private var adiada: Job? = null

    /** A coleção do PC mudou (evento): espera ela sossegar e lê. */
    fun mudouNoPc() {
        adiada?.cancel()
        adiada =
            e.escopo.launch {
                delay(5_000)
                atualizar()
            }
    }

    /** O que tocou aqui e o "Amei" vão já, se o PC está ligado; senão, na próxima vez. */
    fun mandar() {
        val a = aparelho ?: return
        val b = e.bib ?: return
        if (pcAntigo || e.pc.ligacao != Ligacao.Ok) return
        e.escopo.launch { runCatching { b.mandarAoPc(a) }.onFailure { Registro.w("mandar ao PC", it) } }
    }

    suspend fun lerSituacao() {
        val b = e.bib ?: return
        situacao = withContext(Dispatchers.IO) { b.situacaoDoPc() }
        lerGuardadas()
    }

    fun esquecer() {
        aparelho = null
        som = null
        pcAntigo = false
        prefs.pcAntigo = false
        agora = null
        e.escopo.launch {
            withContext(Dispatchers.IO) {
                runCatching { e.bib?.esquecerPc() }.onFailure { Registro.e("esquecer o PC", it) }
                cache.esvaziar()
            }
            lerSituacao()
            e.recarregar()
        }
    }

    // ── o que dá para tocar agora ──

    /** Toca neste momento: tem o arquivo, está no cache, ou o PC está ao alcance. */
    fun tocavel(f: FaixaInfo): Boolean = noCelular(f) || alcance || f.caminho.removePrefix(PREFIXO) in guardadas

    /** O arquivo está no aparelho (veio do PC ou é dele). */
    fun noCelular(f: FaixaInfo): Boolean = !f.doPc || f.local != null

    /** O PC responde, ou ainda se está vendo se responde (ao abrir o app, nada fica cinza à toa). */
    val alcance: Boolean get() = e.pc.podeOuvir || e.pc.ligacao == Ligacao.Conectando && !e.pc.sumiu

    // ── de onde sai o som (roda na linha de carga do player) ──

    /** De que conteúdo saiu o começo de cada faixa aberta há pouco: o resto tem de sair do mesmo. */
    private val abertas = LinkedHashMap<String, String>()

    /** Bloqueia por pouco tempo: o player abre cada faixa numa linha dele. [meio]: continua uma leitura já começada. */
    fun origem(id: String, meio: Boolean): DeOnde {
        val antes = synchronized(abertas) { abertas[id] }.takeIf { meio }
        val o = decidir(id, antes)
        // guarda antes de recusar: a leitura recomeçada já sai do novo. Sem isto, o PC sumir no meio de uma faixa que
        // tinha baixado recusava toda reabertura (o "antes" continuava o da rede) e a faixa nunca mais tocava.
        synchronized(abertas) {
            abertas.remove(id)
            abertas[id] = o.conteudo
            if (abertas.size > 16) abertas.remove(abertas.keys.first())
        }
        if (antes != null && o.conteudo != antes) throw app.audiophile.tocar.TrocouDeFonte()
        return o
    }

    private fun decidir(id: String, antes: String?): DeOnde {
        val f = e.bib?.faixaDoPc(PREFIXO + id) ?: throw IOException("a faixa não está mais na coleção do PC")
        // baixou enquanto tocava pela rede: esta vez acaba pela rede, sem interromper
        f.local?.takeIf { antes == null || antes == it || e.pc.sumiu }?.let { if (java.io.File(it).isFile) return DeOnde.Arquivo(it).also { marcar(id, null, "", false) } }
        val inteiras = (cache.cache?.getKeys() ?: emptySet()).filter { it.startsWith("$id@") && it.endsWith("@${f.rev}") && cache.inteira(it) }
        val guardada = inteiras.mapNotNull { k -> Qualidade.de(k.split('@')[1])?.let { it to k } }.minByOrNull { it.first }
        // já se sabe que o PC não responde: não adianta esperar o proxy insistir
        if (e.pc.sumiu) {
            guardada?.let { return usarGuardada(id, it) }
            throw IOException("sem contato com o PC")
        }
        val s = runBlocking { withTimeoutOrNull(15_000) { prepararSom() } }
        if (s == null) {
            guardada?.let { return usarGuardada(id, it) }
            throw IOException("sem contato com o PC")
        }
        val novo = emUso != id
        // com a conexão ainda nascendo não se sabe se é em casa: espera um pouco, para a primeira faixa não sair pior
        if (novo) aparelho?.let { ap -> for (k in 1..15) if (ap.lugar().isEmpty()) Thread.sleep(200) else break }
        val fl = s.fluxo(id, preferencia(), pausasRecentes(), novo)
        val q = Qualidade.de(fl.qualidade) ?: Qualidade.Opus160
        // já ouvida inteira, nesta qualidade ou numa melhor: não gasta rede
        if (guardada != null && (guardada.first <= q || fl.lugar.isEmpty())) return usarGuardada(id, guardada)
        emUso = id
        marcar(id, q, fl.lugar, false)
        return DeOnde.Rede(fl.url, "$id@${fl.qualidade}@${f.rev}")
    }

    /** A conversão no PC acabou: agora se sabe o tamanho, e dá para pular. Espera até 3 min; `continua` diz se ainda vale a pena. Bloqueia. */
    fun esperarInteira(id: String, continua: () -> Boolean): Boolean {
        val s = som ?: return false
        repeat(360) {
            if (!continua()) return false
            val url = s.fluxo(id, preferencia(), pausasRecentes(), false).url
            val c = java.net.URL(url).openConnection() as java.net.HttpURLConnection
            val tam =
                runCatching {
                    c.requestMethod = "HEAD"
                    c.readTimeout = 20_000
                    c.contentLengthLong
                }.getOrDefault(-1L)
            c.disconnect()
            if (tam > 0) return true
            Thread.sleep(500)
        }
        return false
    }

    private fun usarGuardada(id: String, g: Pair<Qualidade, String>): DeOnde {
        emUso = id
        marcar(id, g.first, "", true)
        return DeOnde.Guardada(g.second)
    }

    /** A última faixa aberta: outro trecho dela sai do mesmo arquivo. */
    @Volatile private var emUso = ""

    /** O que se decidiu para cada faixa aberta há pouco (a próxima da fila abre antes de tocar). */
    private val decididas = LinkedHashMap<String, SomDeAgora>()

    private fun marcar(id: String, q: Qualidade?, lugar: String, doCache: Boolean) {
        val s = SomDeAgora(id, q, lugar, doCache)
        synchronized(decididas) {
            decididas.remove(id)
            decididas[id] = s
            if (decididas.size > 16) decididas.remove(decididas.keys.first())
        }
        e.escopo.launch { if (e.tocador.idAtual == id) agora = s }
    }

    private fun preferencia() = PreferenciaDeSom(prefs.somEmCasa, prefs.somFora, prefs.economizarDados && redeMedida())

    /** Dados móveis, ou um Wi-Fi que o Android sabe que é pago (o celular de outra pessoa). */
    fun redeMedida(): Boolean = ctx.getSystemService(ConnectivityManager::class.java)?.isActiveNetworkMetered ?: false

    fun semRede(): Boolean {
        val cm = ctx.getSystemService(ConnectivityManager::class.java) ?: return false
        val c = cm.getNetworkCapabilities(cm.activeNetwork ?: return true) ?: return true
        return !c.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
    }

    fun redeMudou() {
        som?.esquecerVelocidade()
        synchronized(pausas) { pausas.clear() }
    }

    private fun pausasRecentes(): UInt {
        val limite = SystemClock.elapsedRealtime() - 5 * 60_000
        return synchronized(pausas) {
            while (pausas.isNotEmpty() && pausas.first() < limite) pausas.removeFirst()
            pausas.size.toUInt()
        }
    }

    /** O som parou para carregar no meio de uma faixa da rede. */
    fun parouParaCarregar() {
        synchronized(pausas) { pausas.addLast(SystemClock.elapsedRealtime()) }
        pausasNaSessao++
        Registro.i("o som parou para carregar (${agora?.qualidade}, ${agora?.lugar})")
    }

    // ── o que o player conta ──

    /** Começou uma faixa (ou parou: `null`): o PC sabe o que toca e já prepara as próximas. */
    fun tocando(atual: String?, proximas: List<String>) {
        val id = atual?.takeIf { it.startsWith(PREFIXO) }?.removePrefix(PREFIXO)
        agora = id?.let { synchronized(decididas) { decididas[it] } }
        val a = aparelho ?: return
        if (!e.pc.podeOuvir) return
        val daRede = agora?.let { it.qualidade != null && !it.doCache } ?: false
        val q = agora?.qualidade?.takeIf { daRede } ?: Qualidade.de(prefs.somFora) ?: Qualidade.Opus160
        val ids = proximas.filter { it.startsWith(PREFIXO) && e.colecao?.let { c -> c.porCaminho[it]?.let { i -> c.faixas[i].local } } == null }.map { it.removePrefix(PREFIXO) }
        val op = JSONObject().put("op", "preparar").put("tocando", id ?: "").put("de_fora", daRede).put("faixas", JSONArray(ids)).put("qualidade", q.fio)
        e.escopo.launch { runCatching { a.chamar(op.toString()) } }
    }

    private var volta = 0

    /** A cada ~10 s de música: conta os dados e, preso no relay, tenta o caminho direto (1 vez por minuto). */
    fun passo() {
        val s = som ?: return
        contarDados(s)
        // tocou de verdade uma música do PC: é a prova do tutorial
        if (agora != null) Guia.recebeu()
        if (++volta % 6 == 0) {
            val a = aparelho ?: return
            e.escopo.launch {
                if (a.lugar() == "relay") a.tentarDireto()
                lerGuardadas()
            }
        }
    }

    // ── os dados do mês ──

    private var contados = 0L to 0L
    private var contadoSom: Som? = null

    private fun lerDados(): DadosDoMes {
        val mes = LocalDate.now().toString().take(7)
        val p = prefs.dadosDoMes.split(' ')
        return if (p.size == 3 && p[0] == mes) DadosDoMes(mes, p[1].toLongOrNull() ?: 0, p[2].toLongOrNull() ?: 0) else DadosDoMes(mes, 0, 0)
    }

    private fun contarDados(s: Som) {
        val n = s.numeros()
        val (d0, r0) = if (contadoSom === s) contados else 0L to 0L
        contadoSom = s
        contados = n.bytesDiretos.toLong() to n.bytesRelay.toLong()
        val diretos = contados.first - d0
        val relay = contados.second - r0
        if (diretos + relay <= 0) return
        val antes = lerDados()
        val medida = redeMedida()
        val d = antes.copy(moveis = antes.moveis + if (medida) diretos + relay else 0, relay = antes.relay + relay)
        prefs.dadosDoMes = "${d.mes} ${d.moveis} ${d.relay}"
        dados = d
    }

    val numeros get() = som?.numeros()

    // ── capas ──

    private val vagas = Semaphore(2)
    private val pedidas = HashMap<String, Deferred<String?>>()
    private val falharam = HashMap<String, Long>()

    /** Traz do PC a capa que falta aqui. Devolve o arquivo, ou `null` se não deu (tenta de novo depois de 1 min). */
    suspend fun capa(hash: String, grande: Boolean): String? {
        val a = aparelho ?: return null
        if (!e.pc.podeOuvir) return null
        val chave = "$hash/$grande"
        val d =
            synchronized(pedidas) {
                if ((falharam[chave] ?: 0) > SystemClock.elapsedRealtime()) return null
                pedidas.getOrPut(chave) {
                    e.escopo.async(Dispatchers.IO) {
                        val b = runCatching { vagas.withPermit { a.capaDoPc(hash, if (grande) 512u else 256u) } }.getOrNull()
                        val p = b?.let { e.bib?.guardarCapa(hash, grande, it) }
                        synchronized(pedidas) {
                            pedidas.remove(chave)
                            if (p == null) falharam[chave] = SystemClock.elapsedRealtime() + 60_000
                        }
                        p
                    }
                }
            }
        return d.await()
    }

    companion object {
        const val PREFIXO = "pc:/"
    }
}
