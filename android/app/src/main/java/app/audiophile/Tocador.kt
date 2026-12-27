package app.audiophile

import app.audiophile.tocar.porQueTrocou
import android.content.Context
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.Tracks
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DecoderReuseEvaluation
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.Renderer
import androidx.media3.exoplayer.analytics.AnalyticsListener
import androidx.media3.exoplayer.audio.AudioRendererEventListener
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.session.MediaSession
import app.audiophile.tocar.BitPerfeito
import app.audiophile.tocar.ComDuracao
import app.audiophile.tocar.FilaConferida
import app.audiophile.tocar.FabricaConferida
import app.audiophile.tocar.FonteDoPc
import app.audiophile.tocar.GanhoDasFaixas
import app.audiophile.tocar.ProcessadorGanho
import app.audiophile.tocar.RenderizadorDeAudio
import app.audiophile.tocar.SaidaMedida
import app.audiophile.tocar.SemColarFontes
import app.audiophile.tocar.nomeDaSaida
import app.audiophile.tocar.nomeDoFormato
import app.audiophile.tocar.trocouDeFonte
import app.audiophile.tocar.uriDoPc
import java.io.File
import kotlin.math.min
import kotlin.math.pow
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.audiophile_nucleo.InfoTocar
import uniffi.audiophile_nucleo.LetraInfo

/**
 * O que toca: um ExoPlayer do processo inteiro. A interface fala com ele por aqui; a notificação, a
 * tela de bloqueio, o Android Auto e o Tasker falam pela sessão do [ServicoTocador], que embrulha o
 * mesmo player ([sessao]). O estado observável (fila, posição, tocando) é sempre lido do player, então
 * os dois lados nunca discordam.
 *
 * A fila guarda caminhos (o `mediaId` de cada item), não índices da coleção: uma varredura no meio da
 * música renumera a coleção e a fila continua certa. Embaralhar reordena a fila de verdade (e guarda a
 * ordem original para desembaralhar), para "tocar a seguir" e arrastar na fila valerem o que se vê.
 */
@OptIn(UnstableApi::class)
class Tocador(private val ctx: Context, private val e: Estado) {
    private val prefs get() = e.prefs
    private val guardado = ctx.getSharedPreferences("fila", Context.MODE_PRIVATE)
    val ganho = ProcessadorGanho()
    private val ganhos = GanhoDasFaixas(::calcularGanhoDe)
    val bitPerfeito = BitPerfeito(ctx)

    val player: ExoPlayer =
        ExoPlayer.Builder(ctx, Renderizadores(ctx, ganho, ganhos, ::anotarMedida, ::anotarFormato).setEnableAudioFloatOutput(prefs.bitPerfeito && Build.VERSION.SDK_INT >= 34))
            .setAudioAttributes(AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build(), true)
            .setHandleAudioBecomingNoisy(true)
            // a música pode vir da rede com a tela apagada
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .setMediaSourceFactory(DefaultMediaSourceFactory(FonteDoPc.Fabrica(ctx, { e.streaming.cache.cache }) { id, antes -> e.streaming.origem(id, antes) }, ComDuracao { duracaoDe(Streaming.PREFIXO + it) }).setLoadErrorHandlingPolicy(SemColarFontes()))
            // guarda até 5 min à frente: um túnel ou um elevador não param a música
            .setLoadControl(DefaultLoadControl.Builder().setBufferDurationsMs(60_000, 300_000, 1_500, 4_000).build())
            .build()

    /** O player que a sessão expõe: "anterior" e "próxima" seguem as configurações daqui. */
    val sessao: Player =
        object : ForwardingPlayer(player) {
            override fun play() = continuar()

            override fun seekToPrevious() = anterior()

            override fun seekToNext() = proxima()

            override fun seekToPreviousMediaItem() = anterior()

            override fun seekToNextMediaItem() = proxima()
        }

    var caminhos by mutableStateOf<List<String>>(emptyList())
        private set
    var pos by mutableIntStateOf(0)
        private set
    var tocando by mutableStateOf(false)
        private set
    var carregando by mutableStateOf(false)
        private set
    /** A hora exata de agora ([posMs] anda de 200 em 200 ms). Só na linha principal. */
    val posicao: Long get() = player.currentPosition

    var posMs by mutableLongStateOf(0L)
        private set
    var durMs by mutableLongStateOf(0L)
        private set
    var embaralhado by mutableStateOf(false)

    /** De onde veio a fila, para o topo do player ("Tocando da playlist"); nulo = deduz da fila. */
    var origem by mutableStateOf<Origem?>(null)
        private set
    var repetir by mutableIntStateOf(Player.REPEAT_MODE_OFF)
        private set
    var letra by mutableStateOf<LetraInfo?>(null)
        private set
    var info by mutableStateOf<InfoTocar?>(null)
        private set

    /** O ganho aplicado na faixa atual, em dB (`null`: sem ReplayGain). */
    var ganhoDb by mutableStateOf<Float?>(null)
        private set

    /** "bit-perfect: 96 kHz · 24 bits em <DAC>", quando o caminho está bit-perfect. */
    var saida by mutableStateOf<String?>(null)
        private set
    var erro by mutableStateOf<String?>(null)
        private set

    // ── R7.8: a fila em blocos (de onde cada faixa veio) ──

    /** O bloco de cada faixa da fila (pelo caminho) e o nome de cada bloco. */
    val blocoDe = androidx.compose.runtime.mutableStateMapOf<String, Int>()
    val nomeDoBloco = androidx.compose.runtime.mutableStateMapOf<Int, String>()
    private var blocoSeq = 0

    /** O bloco que se repete (ao chegar ao fim dele, volta ao começo dele). */
    var blocoRepetido by mutableStateOf<Int?>(null)
        private set

    private fun novoBloco(nome: String, lista: List<String>) {
        val b = ++blocoSeq
        nomeDoBloco[b] = nome
        for (c in lista) blocoDe[c] = b
    }

    /** O nome de um bloco novo de "tocar": quem mandou, ou o álbum/artista em comum, ou "Sua seleção". */
    private fun nomeDaLista(lista: List<String>, de: Origem?): String {
        de?.let { return it.nome }
        val c = e.colecao ?: return tr("Sua seleção")
        val fx = lista.mapNotNull { c.porCaminho[it] }.map { c.faixas[it] }
        val albuns = fx.map { it.album }.distinct()
        if (albuns.size == 1) return c.albuns[albuns[0].toInt()].titulo
        val artistas = fx.mapNotNull { it.artistas.firstOrNull() }.distinct()
        if (artistas.size == 1) return artistas[0]
        return if (lista.size == 1) tr("Uma faixa") else tr("Sua seleção")
    }

    /** As posições (na fila) da sequência do bloco `b` que contém `k`. */
    private fun trecho(k: Int): IntRange {
        val b = caminhos.getOrNull(k)?.let { blocoDe[it] } ?: return k..k
        var a = k
        var z = k
        while (a > 0 && blocoDe[caminhos[a - 1]] == b) a--
        while (z < caminhos.lastIndex && blocoDe[caminhos[z + 1]] == b) z++
        return a..z
    }

    /** Tira o que falta tocar de um bloco (a atual fica). */
    fun tirarBloco(b: Int) {
        for (k in caminhos.indices.reversed()) if (k > pos && blocoDe[caminhos[k]] == b) tirar(k)
        if (blocoRepetido == b) blocoRepetido = null
    }

    /** Sorteia de novo o que falta tocar do bloco (cada sequência dele, depois da atual). */
    fun embaralharBloco(b: Int) {
        var k = pos + 1
        while (k < caminhos.size) {
            if (blocoDe[caminhos[k]] != b) { k++; continue }
            val r = k..trecho(k).last
            val sorteio = r.shuffled()
            // põe, na ordem sorteada, cada item no fim do trecho: o trecho fica embaralhado
            for (de in sorteio.map { caminhos[it] }) {
                val agora = List(player.mediaItemCount) { player.getMediaItemAt(it).mediaId }
                val onde = (r.first..r.last).firstOrNull { agora[it] == de } ?: continue
                player.moveMediaItem(onde, r.last)
            }
            ler()
            k = r.last + 1
        }
    }

    fun repetirBloco(b: Int) {
        blocoRepetido = if (blocoRepetido == b) null else b
    }

    /** A ordem antes de embaralhar (os caminhos), para voltar a ela. */
    private var original: List<String> = emptyList()

    /** Faixa atual como índice da coleção de agora. */
    val atual: Int? get() = caminhos.getOrNull(pos)?.let { e.colecao?.porCaminho?.get(it) }

    /** A fila como índices da coleção (faixas que sumiram da coleção ficam de fora). */
    val fila: List<Int> get() = e.colecao?.porCaminho?.let { m -> caminhos.mapNotNull { m[it] } } ?: emptyList()

    private var relogio: Job? = null
    private var contado: Pair<String, Long>? = null

    init {
        player.addListener(
            object : Player.Listener {
                override fun onEvents(p: Player, ev: Player.Events) = ler()

                // R7.10: o timer "no fim da faixa" pausou: desliga
                override fun onPlayWhenReadyChanged(tocar: Boolean, motivo: Int) {
                    contarAoPc()
                    if (motivo == Player.PLAY_WHEN_READY_CHANGE_REASON_END_OF_MEDIA_ITEM && dormirFimDaFaixa) {
                        dormirFimDaFaixa = false
                        player.pauseAtEndOfMediaItems = false
                    }
                }

                override fun onMediaItemTransition(item: MediaItem?, motivo: Int) {
                    // a mesma faixa, reaberta no mesmo ponto: não acabou nem começou nada
                    if (reabrindo) return
                    contarSeTocou()
                    item?.let { Registro.i("som.faixa", "faixa" vale cod("faixa", it.mediaId), "pos" vale player.currentMediaItemIndex + 1, "de" vale player.mediaItemCount, "porque" vale porQueTrocou(motivo)) }
                    // R7.8: repetir só o bloco: a faixa que acabou era a última da sequência dele
                    val rb = blocoRepetido
                    if (rb != null && motivo == Player.MEDIA_ITEM_TRANSITION_REASON_AUTO) {
                        val k = player.currentMediaItemIndex
                        val antes = List(player.mediaItemCount) { player.getMediaItemAt(it).mediaId }
                        if (k > 0 && blocoDe[antes[k - 1]] == rb && blocoDe[antes[k]] != rb) {
                            var a = k - 1
                            while (a > 0 && blocoDe[antes[a - 1]] == rb) a--
                            player.seekTo(a, 0L)
                            return
                        }
                    }
                    // R7.7: a fila chegou sozinha numa faixa escondida: pula
                    if (motivo == Player.MEDIA_ITEM_TRANSITION_REASON_AUTO && item?.mediaId in prefs.faixasOcultas && player.hasNextMediaItem()) {
                        player.seekToNextMediaItem()
                        return
                    }
                    if (motivo == Player.MEDIA_ITEM_TRANSITION_REASON_REPEAT && prefs.pausarAoRepetir) player.pause()
                    buscaPendente?.cancel()
                    preparar(item?.mediaId)
                    contarAoPc()
                }

                override fun onPositionDiscontinuity(de: Player.PositionInfo, para: Player.PositionInfo, motivo: Int) {
                    // pulou (na tela, no fone, na notificação): carregar agora não é culpa da rede
                    if (motivo != Player.DISCONTINUITY_REASON_AUTO_TRANSITION) soava = false
                }

                override fun onPlaybackStateChanged(st: Int) {
                    // parou no meio para carregar (não vale o começo da faixa nem um pulo da pessoa)
                    if (st == Player.STATE_BUFFERING && soava && player.playWhenReady && idAtual != null) e.streaming.parouParaCarregar()
                    soava = st == Player.STATE_READY
                    if (st == Player.STATE_READY) {
                        esperandoPc = false
                        erro = null
                    }
                    // R7.8: o bloco repetido era o fim da fila
                    val rb = blocoRepetido ?: return
                    if (st == Player.STATE_ENDED && caminhos.lastOrNull()?.let { blocoDe[it] } == rb) {
                        player.seekTo(trecho(caminhos.lastIndex).first, 0L)
                        player.play()
                    }
                }

                override fun onPlayerError(x: PlaybackException) {
                    Registro.w("som.erro", x, "codigo" vale Dado("f", x.errorCodeName), "faixa" vale cod("faixa", player.currentMediaItem?.mediaId), "em_s" vale player.currentPosition / 1000)
                    // o arquivo baixou ou saiu do celular com a faixa tocando: recomeça a leitura, no mesmo ponto
                    if (trocouDeFonte(x)) {
                        reabrirAposErro()
                        return
                    }
                    if (idAtual != null && x.errorCode in ERROS_DE_REDE && semOPc()) return
                    naoToca(x.errorCodeName)
                }

                // o aparelho não sabe ler este formato: o Media3 não dá erro, a faixa "toca" muda com o relógio andando
                override fun onTracksChanged(t: Tracks) {
                    if (t.isEmpty || t.isTypeSupported(C.TRACK_TYPE_AUDIO) || app.audiophile.tocar.ganchosDoSom?.semLeitores == true) return
                    val tocava = player.playWhenReady
                    player.stop()
                    naoToca(PlaybackException.getErrorCodeName(PlaybackException.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED), tocava)
                }

                private var falhasSeguidas = 0

                override fun onIsPlayingChanged(toca: Boolean) {
                    if (toca) falhasSeguidas = 0
                }

                /** Diz e pula a faixa quebrada, em vez de parar a fila inteira. */
                private fun naoToca(codigo: String, seguir: Boolean = true) {
                    erro = trf("Não deu para tocar esta faixa ({e})", "e" to codigo)
                    // com "repetir todas" e nenhuma que toque, a fila daria voltas para sempre
                    if (seguir && ++falhasSeguidas < minOf(player.mediaItemCount, 20) && player.hasNextMediaItem()) {
                        player.seekToNextMediaItem()
                        player.prepare()
                        player.play()
                    }
                }
            }
        )
        player.addAnalyticsListener(
            object : AnalyticsListener {
                override fun onAudioInputFormatChanged(t: AnalyticsListener.EventTime, f: Format, r: DecoderReuseEvaluation?) {
                    entrada = "${f.sampleMimeType} ${f.sampleRate} Hz/${f.channelCount} canais"
                }

                override fun onAudioDecoderInitialized(t: AnalyticsListener.EventTime, nome: String, quando: Long, ms: Long) {
                    decodificador = nome
                }

                override fun onAudioTrackInitialized(t: AnalyticsListener.EventTime, c: AudioSink.AudioTrackConfig) {
                    pista = nomeDoFormato(c.encoding, c.sampleRate, Integer.bitCount(c.channelConfig)) + if (c.offload) ", offload" else ""
                }
            }
        )
        player.addAnalyticsListener(app.audiophile.tocar.RegistroDoPlayer())
        ouvirFones()
    }

    // ── o som, para o registro: relato de "estourado e acelerado" que o registro de antes não deixava explicar ──

    private var entrada = "?"
    internal var decodificador = "?"
        private set
    private var pista = "?"

    /** Vem da linha do áudio; as partes do player chegam pela principal, na ordem. */
    private fun anotarMedida(faixa: String?, formato: String, medida: String) {
        Handler(Looper.getMainLooper()).post {
            Registro.i("som.medido", "faixa" vale cod("faixa", faixa), "entra" vale Dado("f", entrada), "decodificador" vale Dado("f", decodificador), "sai" vale Dado("f", formato), "medida" vale Dado("f", medida))
        }
    }

    /** O decodificador disse float e entregou outra coisa (ou voltou a entregar float): o que se fez. Vem da linha do áudio. */
    private fun anotarFormato(decodificador: String, a: FilaConferida.Acao) {
        val feito =
            when (a) {
                FilaConferida.Acao.LIDO_COMO_16 -> fixo("disse_float_e_deu_16_bits_lido_como_16")
                FilaConferida.Acao.VOLTOU_A_FLOAT -> fixo("voltou_a_float")
                FilaConferida.Acao.NAO_MEXEU -> fixo("amostras_impossiveis_no_tempo_certo_nao_mexeu")
            }
        Handler(Looper.getMainLooper()).post {
            Registro.w("som.formato_corrigido", null, "faixa" vale cod("faixa", player.currentMediaItem?.mediaId), "decodificador" vale Dado("f", decodificador), "feito" vale feito)
        }
    }

    private var ritmo: Triple<MediaItem?, Long, Long>? = null
    private var ritmoVisto: MediaItem? = null
    private var ritmoFirme = false
    private var inicioDoRitmo = 0L

    /** 1,5 s de música têm de levar 1,5 s: o ritmo de verdade da saída, uma vez por faixa, com o que valia na hora. */
    private fun conferirRitmo() {
        val m = player.currentMediaItem
        if (m === ritmoVisto) return
        val agora = SystemClock.elapsedRealtime()
        val r = ritmo
        // outra faixa, ou pulou para trás: começa a contar daqui, e de novo enquanto o som ainda não saiu
        if (r == null || r.first !== m || player.currentPosition < r.third || !ritmoFirme && player.currentPosition - inicioDoRitmo < 300) {
            if (r == null || r.first !== m || player.currentPosition < r.third) {
                inicioDoRitmo = player.currentPosition
                ritmoFirme = false
            }
            ritmo = Triple(m, agora, player.currentPosition)
            return
        }
        ritmoFirme = true
        val passou = agora - r.second
        if (passou < 1_500) return
        ritmoVisto = m
        val g = if (ganho.ganho == 1f) "nenhum" else String.format(java.util.Locale.ROOT, "%.1f dB", 20 * kotlin.math.log10(ganho.ganho))
        val p = player.playbackParameters
        Registro.i(
            "som.na_saida", "faixa" vale cod("faixa", m?.mediaId), "pista" vale Dado("f", pista), "em" vale Dado("f", ondeSai()),
            "ritmo_por_cento" vale (player.currentPosition - r.third) * 100 / passou, "velocidade" vale p.speed, "tom" vale p.pitch, "ganho" vale Dado("f", g),
            "bit_perfect" vale (saida != null),
        )
    }

    private fun ondeSai(): String {
        if (Build.VERSION.SDK_INT < 33) return "?"
        val a = android.media.AudioAttributes.Builder().setUsage(android.media.AudioAttributes.USAGE_MEDIA).setContentType(android.media.AudioAttributes.CONTENT_TYPE_MUSIC).build()
        return runCatching { ctx.getSystemService(AudioManager::class.java).getAudioDevicesForAttributes(a).joinToString("+") { nomeDaSaida(it.type) } }.getOrDefault("?")
    }

    private fun ler() {
        val n = player.mediaItemCount
        val novos = List(n) { player.getMediaItemAt(it).mediaId }
        if (novos != caminhos) caminhos = novos
        pos = player.currentMediaItemIndex.coerceAtLeast(0)
        tocando = player.isPlaying
        carregando = player.playbackState == Player.STATE_BUFFERING
        repetir = player.repeatMode
        val d = player.duration
        // sem a duração do player, a da biblioteca (nunca a da faixa anterior)
        durMs = if (d != C.TIME_UNSET && d > 0) d else player.currentMediaItem?.let { duracaoDe(it.mediaId) } ?: 0L
        posMs = player.currentPosition
        if (tocando) seguir()
        salvar()
        e.pc.reavaliarSono()
        val chave = caminhos.getOrNull(pos) to tocando
        if (chave != ultimoWidget) {
            ultimoWidget = chave
            runCatching { app.audiophile.fora.Widget.atualizar(ctx) }
        }
    }

    private var ultimoWidget: Pair<String?, Boolean>? = null

    private fun seguir() = Registro.foraDaAcao {
        if (relogio?.isActive == true) return@foraDaAcao
        relogio =
            e.escopo.launch {
                var n = 0
                ritmo = null
                while (isActive && player.isPlaying) {
                    posMs = player.currentPosition
                    conferirRitmo()
                    if (++n % 20 == 0) salvar()
                    if (n % 50 == 0) {
                        e.streaming.passo()
                        adiantar()
                        refazerProxima()
                        conferirDuracao()
                    }
                    delay(200)
                }
            }
    }

    // ── a fila ──

    /** Toca `lista` (posições em [c], a coleção de quem mostrou a lista) a partir de `inicio`. */
    fun tocar(c: Colecao, lista: List<Int>, inicio: Int = 0, embaralhar: Boolean = false, de: Origem? = null) {
        if (lista.isEmpty()) return
        tocarCaminhos(lista.map { c.faixas[it].caminho }, inicio.coerceIn(lista.indices), embaralhar || (prefs.manterEmbaralhado && embaralhado), de)
    }

    fun tocarCaminhos(lista: List<String>, inicio: Int, embaralhar: Boolean, de: Origem? = null) {
        Registro.i("som.tocar_lista", "faixa" vale cod("faixa", lista.getOrNull(inicio)), "pos" vale inicio + 1, "de" vale lista.size, "embaralhar" vale embaralhar)
        contarSeTocou()
        erro = null
        origem = de
        blocoDe.clear()
        nomeDoBloco.clear()
        blocoRepetido = null
        novoBloco(nomeDaLista(lista, de), lista)
        podeSalvar = true
        original = lista
        embaralhado = embaralhar
        val ordem = if (embaralhar) listOf(lista[inicio]) + (lista.filterIndexed { i, _ -> i != inicio }).shuffled() else lista
        player.setMediaItems(ordem.map { item(it) }, if (embaralhar) 0 else inicio, 0L)
        player.prepare()
        player.play()
    }

    /**
     * Toca a faixa `i` vinda de uma lista na tela (`mostrada`), respeitando "ao tocar de uma lista" (ou
     * "de um álbum/artista", quando `doPai`). As posições são as de [c], a coleção que a tela desenhou: a de agora pode
     * ter mudado entre o desenho e o toque, e nela a mesma posição é outra música.
     */
    fun tocarDaLista(c: Colecao, mostrada: List<Int>, i: Int, doPai: Boolean = false, de: Origem? = null) {
        val f = c.faixas.getOrNull(i) ?: return
        val modo = if (doPai) prefs.tocarNoPai else prefs.tocarNaLista
        val lista =
            when (modo) {
                TocarDe.Mostrado -> mostrada
                TocarDe.Tudo -> c.faixas.indices.sortedWith(compareBy({ c.faixas[it].album }, { c.faixas[it].disco }, { c.faixas[it].numero }))
                TocarDe.Album -> c.faixasDoAlbum(f.album.toInt())
                TocarDe.Artista -> c.artistaPorNome[c.albuns[f.album.toInt()].artista]?.let { a -> c.artistas[a].faixas.map { it.toInt() } } ?: mostrada
                TocarDe.Genero -> f.generos.firstOrNull()?.let { g -> c.info.generos.firstOrNull { it.nome == g }?.faixas?.map { it.toInt() } } ?: mostrada
                TocarDe.SoEla -> listOf(i)
            }
        val inicio = lista.indexOf(i).takeIf { it >= 0 } ?: return tocar(c, listOf(i))
        // a origem só vale quando a fila é a lista mostrada; as outras o player deduz (álbum, artista)
        tocar(c, lista, inicio, de = if (modo == TocarDe.Mostrado) de else if (modo == TocarDe.Tudo) Origem(tr("Tocando"), tr("Todas as faixas")) else null)
    }

    /** "Tocar a seguir": logo depois da atual. */
    fun aSeguir(lista: List<String>) {
        if (lista.isEmpty()) return
        if (player.mediaItemCount == 0) return tocarCaminhos(lista, 0, false)
        novoBloco(tr("Tocar a seguir"), lista)
        player.addMediaItems(pos + 1, lista.map { item(it) })
        val atual = caminhos.getOrNull(pos)
        val k = original.indexOf(atual)
        original = if (k >= 0) original.take(k + 1) + lista + original.drop(k + 1) else original + lista
    }

    /** "Adicionar à fila": no fim. */
    fun naFila(lista: List<String>) {
        if (lista.isEmpty()) return
        if (player.mediaItemCount == 0) return tocarCaminhos(lista, 0, false)
        novoBloco(tr("Postas na fila"), lista)
        player.addMediaItems(lista.map { item(it) })
        original = original + lista
    }

    fun mover(de: Int, para: Int) {
        if (de == para || de !in caminhos.indices || para !in caminhos.indices) return
        player.moveMediaItem(de, para)
        if (!embaralhado) original = List(player.mediaItemCount) { player.getMediaItemAt(it).mediaId }
    }

    fun tirar(k: Int) {
        if (k !in caminhos.indices) return
        val c = caminhos[k]
        player.removeMediaItem(k)
        original = original - c
    }

    fun irParaItem(k: Int) {
        if (k !in caminhos.indices) return
        contarSeTocou()
        player.seekTo(k, 0L)
        if (!prefs.lembrarPausa) player.play()
    }

    /** Limpa o que vem depois da atual. */
    fun limparASeguir() {
        val n = player.mediaItemCount
        if (pos + 1 >= n) return
        // a ordem de antes de embaralhar também esquece o que saiu: senão, desembaralhar traria tudo de volta
        // de uma vez: tirar uma por uma copiava a lista inteira a cada faixa, e com milhares a tela congelava
        val fora = HashMap<String, Int>()
        for (i in pos + 1 until caminhos.size) fora.merge(caminhos[i], 1, Int::plus)
        original = original.filter { c ->
            val k = fora[c] ?: 0
            if (k > 0) fora[c] = k - 1
            k == 0
        }
        player.removeMediaItems(pos + 1, n)
    }

    // ── R7.10: timer para dormir (o mesmo do computador) ──

    /** Quando pausar (relógio, ms), ou `null`. */
    var dormirAte by mutableStateOf<Long?>(null)
        private set
    var dormirFimDaFaixa by mutableStateOf(false)
        private set
    private var dormirJob: Job? = null

    /** `null` desliga; `0` pausa no fim da faixa; senão, pausa daqui a tantos minutos. */
    fun dormir(minutos: Int?) {
        dormirJob?.cancel()
        dormirAte = null
        dormirFimDaFaixa = false
        player.pauseAtEndOfMediaItems = false
        when {
            minutos == null -> Unit
            minutos == 0 -> {
                dormirFimDaFaixa = true
                player.pauseAtEndOfMediaItems = true
            }
            else -> {
                val ate = System.currentTimeMillis() + minutos * 60_000L
                dormirAte = ate
                // o relógio não é a continuação do toque: a ação termina já, e não daqui a meia hora
                dormirJob = e.escopo.launch(AcaoNaTarefa()) {
                    while (isActive) {
                        val falta = ate - System.currentTimeMillis()
                        if (falta <= 0) break
                        delay(min(falta, 1_000L))
                    }
                    if (isActive) {
                        player.pause()
                        dormirAte = null
                    }
                }
            }
        }
    }

    /** "Timer para dormir · 23 min" / "· fim da faixa" (para o menu). */
    fun rotuloDormir(): String? =
        when {
            dormirFimDaFaixa -> tr("no fim da faixa")
            dormirAte != null -> "${((dormirAte!! - System.currentTimeMillis()) / 60_000L + 1).coerceAtLeast(1)} min"
            else -> null
        }

    /** R7.10: rádio de uma faixa: ela e as parecidas (sem as ocultas), num bloco "Rádio de …". */
    fun radio(caminho: String) {
        val b = e.bib ?: return
        e.escopo.launch {
            val p = withContext(Dispatchers.IO) { runCatching { b.parecidas(caminho, 50u, 7u, emptyList()) }.getOrDefault(emptyList()) }
                .filter { it != caminho && it !in prefs.faixasOcultas }
            val titulo = e.colecao?.let { c -> c.porCaminho[caminho]?.let { c.faixas[it].titulo } } ?: return@launch
            tocarCaminhos(listOf(caminho) + p, 0, prefs.manterEmbaralhado && embaralhado, Origem(tr("Tocando da rádio"), trf("Rádio de {v}", "v" to titulo)))
        }
    }

    // ── controles ──

    fun alternar() {
        if (player.mediaItemCount == 0) return
        Registro.i("som.alternar", "tocando" vale player.isPlaying)
        if (player.playbackState == Player.STATE_IDLE) player.prepare()
        if (player.playbackState == Player.STATE_ENDED) player.seekTo(0, 0L)
        if (player.isPlaying) player.pause() else continuar()
    }

    /** Deixa pronta no PC a versão melhor da faixa atual, se o caminho melhorou: é nela que a música continua depois de uma pausa. */
    fun adiantar() {
        player.currentMediaItem?.let { e.streaming.adiantar(it.mediaId) }
    }

    private var retomada: Job? = null

    /**
     * Toca, ou continua o que estava pausado. Se a faixa foi aberta pelo relay e agora o caminho é melhor, ela reabre antes,
     * no mesmo ponto: parada, a troca não corta nada. Só se o PC já a tem pronta; senão continua como estava.
     */
    fun continuar() {
        if (retomada?.isActive == true) return
        val c = player.currentMediaItem?.mediaId
        if (c == null || player.playWhenReady || emPrevia || !e.streaming.viriaMelhor(c)) return player.play()
        carregando = true
        retomada =
            e.escopo.launch {
                val pronta = e.streaming.prontaNaDeAgora(c)
                if (!pronta) Registro.i("som.sem_a_melhor_ainda", "faixa" vale cod("faixa", c))
                // enquanto isso a pessoa escolheu outra coisa
                if (player.currentMediaItem?.mediaId != c || player.playWhenReady) return@launch ler()
                if (pronta && e.streaming.valeRefazer(c, retomando = true)) reabrir(player.currentPosition)
                player.play()
            }
    }

    fun proxima() {
        if (player.mediaItemCount == 0) return
        Registro.i("som.proxima", "tem" vale player.hasNextMediaItem())
        contarSeTocou()
        if (player.hasNextMediaItem()) player.seekToNextMediaItem() else if (player.repeatMode == Player.REPEAT_MODE_ALL) player.seekTo(0, 0L) else return
        if (!prefs.lembrarPausa) player.play()
    }

    fun anterior() {
        if (player.mediaItemCount == 0) return
        Registro.i("som.anterior")
        // "anterior volta ao começo": depois de 3 s, a mesma faixa do começo
        if ((prefs.anteriorVolta && player.currentPosition > 3000) || !player.hasPreviousMediaItem()) {
            player.seekTo(0L)
        } else {
            contarSeTocou()
            player.seekToPreviousMediaItem()
        }
        posMs = player.currentPosition
        if (!prefs.lembrarPausa) player.play()
    }

    // ── prévias do Descobrir (R7.5): a fila de antes fica guardada e volta ao sair ──
    private var guardadaPrevia: Triple<List<MediaItem>, Int, Long>? = null
    var emPrevia by mutableStateOf(false)
        private set

    fun previa(caminho: String, inicioMs: Long) {
        if (guardadaPrevia == null) {
            guardadaPrevia = Triple((0 until player.mediaItemCount).map { player.getMediaItemAt(it) }, player.currentMediaItemIndex, player.currentPosition)
        }
        contarSeTocou()
        emPrevia = true
        podeSalvar = false
        player.setMediaItems(listOf(item(caminho)), 0, inicioMs)
        player.prepare()
        player.play()
    }

    /** Sai das prévias; com `devolver`, a fila de antes volta pausada onde estava. */
    fun sairDaPrevia(devolver: Boolean) {
        val g = guardadaPrevia
        guardadaPrevia = null
        if (!emPrevia) return
        emPrevia = false
        podeSalvar = true
        if (devolver) {
            player.pause()
            if (g != null && g.first.isNotEmpty()) {
                player.setMediaItems(g.first, g.second.coerceAtLeast(0), g.third)
                player.prepare()
            }
        }
    }

    fun irPara(ms: Long) {
        Registro.i("som.pular", "de_s" vale player.currentPosition / 1000, "para_s" vale ms / 1000)
        posMs = ms
        soava = false
        // convertida agora no PC: enquanto ele não termina, não se sabe o tamanho e não dá para pular. Espera e pula
        if (idAtual != null && player.playbackState != Player.STATE_IDLE && !player.isCurrentMediaItemSeekable) return pularQuandoDer(ms)
        player.seekTo(ms)
    }

    private var buscaPendente: Job? = null

    private fun pularQuandoDer(ms: Long) {
        val id = idAtual ?: return
        buscaPendente?.cancel()
        carregando = true
        buscaPendente =
            e.escopo.launch {
                val aviso = launch {
                    delay(1_500)
                    app.audiophile.ui.Ui.avisar(tr("O PC ainda está preparando esta faixa: pula assim que der"))
                }
                val tarefa = coroutineContext
                val deu = withContext(Dispatchers.IO) { runCatching { e.streaming.esperarInteira(id) { tarefa.isActive } }.getOrDefault(false) }
                aviso.cancel()
                if (!deu || idAtual != id) return@launch ler()
                // reabrir a faixa: agora com o tamanho, ela aceita pular
                reabrir(ms)
            }
    }

    /** O item com outro endereço (`?v=`): o player joga fora o que tinha carregado e abre a faixa do começo. */
    private fun deNovo(m: MediaItem): MediaItem {
        val v = (m.localConfiguration?.uri?.getQueryParameter("v")?.toIntOrNull() ?: 0) + 1
        return m.buildUpon().setUri(uriDoPc(m.mediaId.removePrefix(Streaming.PREFIXO)).buildUpon().appendQueryParameter("v", "$v").build()).build()
    }

    private var reabrindo = false

    /** Reabre a faixa atual neste ponto. */
    private fun reabrir(ms: Long) {
        val k = player.currentMediaItemIndex
        reabrindo = true
        try {
            player.replaceMediaItem(k, deNovo(player.getMediaItemAt(k)))
            player.seekTo(k, ms)
        } finally {
            reabrindo = false
        }
        player.prepare()
    }

    /**
     * O resto da faixa vem de outro arquivo, e acabou o que já estava carregado: recomeça a leitura no mesmo ponto. Vindo da
     * rede, só depois de o PC ter a faixa inteira; antes disso ela não aceita pular e recomeçaria do zero.
     */
    private fun reabrirAposErro() {
        val id = idAtual ?: return player.prepare()
        val c = player.currentMediaItem?.mediaId
        if (!e.streaming.vemDaRede(id) || player.currentPosition < 1_000) return player.prepare()
        carregando = true
        buscaPendente?.cancel()
        buscaPendente =
            e.escopo.launch {
                val tarefa = coroutineContext
                withContext(Dispatchers.IO) { runCatching { e.streaming.esperarInteira(id) { tarefa.isActive } } }
                if (player.currentMediaItem?.mediaId == c && player.playbackState == Player.STATE_IDLE) player.prepare()
            }
    }

    /**
     * A próxima da fila abre minutos antes de tocar. Se o caminho melhorou depois disso, abre de novo: ela ainda não começou,
     * e a que toca não é mexida. Perto do fim fica como está, para não haver silêncio entre as duas.
     */
    private fun refazerProxima() {
        val k = player.nextMediaItemIndex
        if (k == C.INDEX_UNSET || k == player.currentMediaItemIndex || durMs - posMs < 20_000) return
        val m = player.getMediaItemAt(k)
        if (!e.streaming.valeRefazer(m.mediaId, retomando = false)) return
        player.replaceMediaItem(k, deNovo(m))
        contarAoPc()
    }

    private var conferida: MediaItem? = null

    /** O que toca dura o que a coleção diz? Se não, pode ser outra música no lugar: fica no registro. */
    private fun conferirDuracao() {
        val m = player.currentMediaItem?.takeIf { it !== conferida } ?: return
        val (toca, diz) = player.duration to duracaoDe(m.mediaId)
        if (toca == C.TIME_UNSET || diz <= 0) return
        conferida = m
        if (kotlin.math.abs(toca - diz) > 3_000) Registro.w("som.duracao_diferente", null, "faixa" vale cod("faixa", m.mediaId), "diferenca_ms" vale toca - diz)
    }

    // ── a música que vem do PC ──

    private fun duracaoDe(caminho: String): Long = e.colecao?.let { c -> c.porCaminho[caminho]?.let { c.faixas[it].duracaoMs.toLong() } } ?: 0L

    /** O ID da faixa atual no PC, se ela é de lá. */
    val idAtual: String? get() = player.currentMediaItem?.mediaId?.takeIf { it.startsWith(Streaming.PREFIXO) }?.removePrefix(Streaming.PREFIXO)

    /** O som estava saindo: se parar para carregar, é a rede que não deu conta. */
    private var soava = false

    /** Parou porque o PC sumiu: continua sozinha quando ele voltar. */
    var esperandoPc by mutableStateOf(false)
        private set

    /** Toca (ou carrega) uma fila com alguma faixa que só o PC tem. */
    val tocandoDoPc: Boolean
        get() =
            player.playWhenReady &&
                (player.playbackState == Player.STATE_READY || player.playbackState == Player.STATE_BUFFERING) &&
                caminhos.any { it.startsWith(Streaming.PREFIXO) && !tocaSemPc(it) }

    /** Parada à espera do PC, sem a pessoa ter pausado. */
    val paradaPeloPc: Boolean get() = esperandoPc && player.playWhenReady

    private fun tocaSemPc(caminho: String): Boolean {
        val c = e.colecao ?: return false
        val f = c.porCaminho[caminho]?.let { c.faixas[it] } ?: return false
        return e.streaming.noCelular(f) || caminho.removePrefix(Streaming.PREFIXO) in e.streaming.guardadas
    }

    private fun contarAoPc() {
        val k = player.currentMediaItemIndex
        val prox = (k + 1..k + 3).filter { it < player.mediaItemCount }.map { player.getMediaItemAt(it).mediaId }
        e.streaming.tocando(player.currentMediaItem?.mediaId?.takeIf { player.playWhenReady }, prox)
    }

    /**
     * O PC sumiu no meio da fila. Se há uma faixa à frente que toca sem ele, vai para ela; senão espera, sem correr a
     * fila inteira dando erro. `true`: já tratou.
     */
    private fun semOPc(): Boolean {
        if (e.colecao == null) return false
        val alcanca = e.pc.podeOuvir && !e.streaming.semRede()
        if (alcanca) return false // o PC responde: o problema é da faixa
        val prox =
            (player.currentMediaItemIndex + 1 until player.mediaItemCount).firstOrNull { k -> tocaSemPc(player.getMediaItemAt(k).mediaId) }
        if (prox != null) {
            app.audiophile.ui.Ui.avisar(tr("Sem contato com o PC: pulei para uma faixa que está no celular"))
            player.seekTo(prox, 0L)
            player.prepare()
            player.play()
        } else {
            esperandoPc = true
            e.pc.tentarJa()
            erro = tr("Sem contato com o PC. A música continua sozinha quando ele voltar.")
        }
        return true
    }

    /** O PC respondeu: continua de onde parou. */
    fun pcVoltou() {
        if (!esperandoPc) return
        esperandoPc = false
        erro = null
        player.prepare()
    }

    fun alternarRepetir() {
        player.repeatMode =
            when (player.repeatMode) {
                Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
                Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
                else -> Player.REPEAT_MODE_OFF
            }
    }

    /**
     * Liga ou desliga o embaralhado sem cortar a faixa: a atual fica onde está, o resto se reordena em
     * volta dela.
     */
    fun alternarEmbaralhar() {
        val n = player.mediaItemCount
        if (n == 0) {
            embaralhado = !embaralhado
            return
        }
        val atual = caminhos.getOrNull(pos) ?: return
        val resto: List<String>
        val antes: List<String>
        if (embaralhado) {
            val k = original.indexOf(atual).coerceAtLeast(0)
            antes = original.take(k)
            resto = original.drop(k + 1)
        } else {
            original = caminhos
            antes = emptyList()
            resto = (caminhos - atual).shuffled()
        }
        embaralhado = !embaralhado
        if (pos + 1 < n) player.removeMediaItems(pos + 1, n)
        if (pos > 0) player.removeMediaItems(0, pos)
        if (antes.isNotEmpty()) player.addMediaItems(0, antes.map { item(it) })
        if (resto.isNotEmpty()) player.addMediaItems(resto.map { item(it) })
        salvar()
    }

    /** Para tudo (o "sair" do app, ou fechar a tarefa com a opção ligada). */
    fun parar() {
        contarSeTocou()
        player.pause()
        salvar()
    }

    // ── os itens ──

    /** O item do player para um caminho, com os metadados da coleção (notificação, Auto). */
    fun item(caminho: String): MediaItem {
        val c = e.colecao
        val f = c?.porCaminho?.get(caminho)?.let { c.faixas[it] }
        val m = MediaMetadata.Builder().setIsPlayable(true).setIsBrowsable(false).setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
        if (f != null && c != null) {
            val a = c.albuns[f.album.toInt()]
            m.setTitle(f.titulo)
                .setArtist(f.artistas.joinToString(", "))
                .setAlbumTitle(a.titulo)
                .setAlbumArtist(a.artista)
                .setTrackNumber(f.numero.toInt())
                .setDiscNumber(f.disco.toInt())
                .setDurationMs(f.duracaoMs.toLong())
            if (f.ano > 0u) m.setRecordingYear(f.ano.toInt())
            f.generos.firstOrNull()?.let { m.setGenre(it) }
            (f.capa ?: a.capa)?.let { h -> if (f.doPc || e.caminhoCapa(h, true) != null) m.setArtworkUri(app.audiophile.fora.ProvedorCapas.uri(h, true)) }
        } else {
            m.setTitle(File(caminho).nameWithoutExtension)
        }
        // o carro mostra a seta de "baixada" (EXTRA_DOWNLOAD_STATUS = STATUS_DOWNLOADED)
        if (f != null && f.doPc && f.local != null) {
            m.setExtras(android.os.Bundle().apply { putLong("android.media.extra.DOWNLOAD_STATUS", 2L) })
        }
        val uri = if (caminho.startsWith(Streaming.PREFIXO)) uriDoPc(caminho.removePrefix(Streaming.PREFIXO)) else Uri.fromFile(File(caminho))
        return MediaItem.Builder().setMediaId(caminho).setUri(uri).setMediaMetadata(m.build()).build()
    }

    // ── a faixa nova: ganho, saída, letra ──

    private fun preparar(caminho: String?) {
        letra = null
        info = null
        if (caminho == null) return
        val b = e.bib ?: return
        e.escopo.launch {
            val (i, l) = withContext(Dispatchers.IO) { runCatching { b.infoTocar(caminho) }.getOrNull() to runCatching { b.letra(caminho) }.getOrNull() }
            if (caminhos.getOrNull(pos) != caminho) return@launch
            info = i
            letra = l
            val bp = withContext(Dispatchers.IO) { bitPerfeito.ajustar(prefs.bitPerfeito, i?.taxa?.toInt() ?: 0, i?.bits?.toInt() ?: 0) }
            saida = if (bp) bitPerfeito.descricao else null
            val lin = ganhoDe(i, caminho, bp)
            ganhos.por(caminho, lin ?: 1f)
            ganhoDb = lin?.let { 20 * kotlin.math.log10(it) }
            // sem letra no aparelho, ou sem o tempo das palavras: o LRCLIB (questionário da R6, 9b); fica no banco do app
            if (prefs.letrasOnline && l?.porPalavra != true) {
                // a letra já está na tela: não pergunta por música que só passou
                if (l != null) delay(3_000)
                if (caminhos.getOrNull(pos) != caminho) return@launch
                val online = withContext(Dispatchers.IO) { runCatching { b.buscarLetraOnline(caminho) }.getOrNull() }
                if (online != null && caminhos.getOrNull(pos) == caminho) letra = online
            }
        }
    }

    /** Relê o ganho da faixa atual (a configuração mudou). */
    fun reaplicarGanho() {
        preparar(caminhos.getOrNull(pos))
    }

    /** A saída vai começar `faixa`, quase sempre antes de a anterior acabar de soar. Vem da linha do áudio. */
    private fun calcularGanhoDe(faixa: String) {
        Handler(Looper.getMainLooper()).post {
            e.escopo.launch {
                val (i, bp) =
                    withContext(Dispatchers.IO) {
                        val i = e.bib?.let { b -> runCatching { b.infoTocar(faixa) }.getOrNull() }
                        i to bitPerfeito.serve(prefs.bitPerfeito, i?.taxa?.toInt() ?: 0, i?.bits?.toInt() ?: 0)
                    }
                ganhos.por(faixa, ganhoDe(i, faixa, bp) ?: 1f)
            }
        }
    }

    /** As faixas de antes e de depois desta na fila (ela é a atual, ou a próxima). */
    private fun vizinhosDe(caminho: String): List<String> {
        val k = listOf(pos, pos + 1).firstOrNull { caminhos.getOrNull(it) == caminho } ?: caminhos.indexOf(caminho)
        return if (k < 0) emptyList() else listOfNotNull(caminhos.getOrNull(k - 1), caminhos.getOrNull(k + 1))
    }

    /** O ganho linear desta faixa; nulo quando nenhum age. */
    private fun ganhoDe(i: InfoTocar?, caminho: String, bitPerfeitoAtivo: Boolean): Float? {
        // bit-perfect é bit-perfect: nenhum ganho
        if (bitPerfeitoAtivo || prefs.modoGanho == ModoGanho.Desligado || i == null) return null
        val vizinhos = vizinhosDe(caminho)
        val c = e.colecao
        val album = c?.porCaminho?.get(caminho)?.let { c.faixas[it].album }
        val doAlbum =
            when (prefs.modoGanho) {
                ModoGanho.Album -> true
                ModoGanho.Faixa -> false
                // dinâmico: ganho de álbum quando a fila está tocando o álbum (o vizinho é do mesmo disco)
                else -> album != null && vizinhos.any { v -> c.porCaminho[v]?.let { c.faixas[it].album } == album }
            }
        val (g, pico) =
            if (doAlbum && i.rgAlbumGanho != null) i.rgAlbumGanho to i.rgAlbumPico
            else if (i.rgFaixaGanho != null) i.rgFaixaGanho to i.rgFaixaPico
            else i.rgAlbumGanho to i.rgAlbumPico
        val db = if (g != null) g.toFloat() + prefs.preAmpCom else prefs.preAmpSem
        var lin = 10f.pow(db / 20f)
        // nunca passa do pico: ganho positivo não pode clipar
        if (pico != null && pico > 0) lin = min(lin, (1.0 / pico).toFloat())
        return lin
    }

    // ── contar, guardar, restaurar ──

    /** Conta a reprodução a partir da metade da faixa ou de 4 minutos, como o PC. */
    private fun contarSeTocou() {
        if (emPrevia) return // prévia do Descobrir não conta como ouvida
        val caminho = caminhos.getOrNull(pos) ?: return
        val dur = durMs
        val ms = if (posMs >= dur - 1500) dur else posMs
        if (dur <= 0 || ms < minOf(dur / 2, 240_000L)) return
        if (contado == caminho to ms) return
        contado = caminho to ms
        val b = e.bib ?: return
        e.escopo.launch {
            withContext(Dispatchers.IO) { runCatching { b.tocou(caminho, ms.toULong()) } }
            e.recarregar()
            e.streaming.mandar()
        }
    }

    /** Só guarda depois de a fila de antes voltar (ou de tocar algo novo): os eventos do player vazio, na
     * abertura, apagavam a fila guardada antes de ela voltar. */
    private var podeSalvar = false

    private fun salvar() {
        if (podeSalvar) gravador.guardar(FilaGuardada(caminhos, original, embaralhado, player.repeatMode), pos, player.currentPosition)
    }

    /** Num arquivo à parte: gravar a posição não regrava a fila (o SharedPreferences escreve o arquivo inteiro). */
    private val guardadaPos = ctx.getSharedPreferences("fila_posicao", Context.MODE_PRIVATE)
    private val gravador =
        GravadorDaFila(
            guardado.getLong("numero", 0L),
            { f, p ->
                guardado
                    .edit()
                    .putString("caminhos", f.caminhos.joinToString("\n"))
                    .putString("original", f.original.joinToString("\n"))
                    .putBoolean("embaralhado", f.embaralhado)
                    .putInt("repetir", f.repetir)
                    .putLong("numero", p.fila)
                    .putInt("pos", p.indice)
                    .putLong("ms", p.ms)
                    .apply()
            },
            { p -> guardadaPos.edit().putLong("numero", p.fila).putInt("pos", p.indice).putLong("ms", p.ms).apply() },
        )

    private fun posicaoGuardada(): Posicao {
        val ler = { s: android.content.SharedPreferences -> Posicao(s.getLong("numero", 0L), s.getInt("pos", 0), s.getLong("ms", 0L)) }
        return posicaoParaRetomar(ler(guardado), if (guardadaPos.contains("numero")) ler(guardadaPos) else null)
    }

    /** Na primeira coleção do processo: a fila de antes volta, pausada onde estava. */
    fun restaurar() {
        if (player.mediaItemCount > 0) return
        podeSalvar = true
        val r = paraRetomar() ?: return
        player.setMediaItems(r.mediaItems, r.startIndex, r.startPositionMs)
        player.prepare()
    }

    /**
     * A fila guardada, para voltar (o "tocar" do widget, do fone Bluetooth ou do cartão "retomar" do sistema
     * com o processo novo: o Media3 pede pelo `onPlaybackResumption`). Volta também o embaralhar e o repetir.
     */
    fun paraRetomar(): MediaSession.MediaItemsWithStartPosition? {
        podeSalvar = true
        // o arquivo que virou o par de uma faixa do PC atende agora pelo caminho dela
        val hoje = { v: List<String> -> e.bib?.let { b -> runCatching { b.canonizar(v) }.getOrNull() } ?: v }
        val lista = guardado.getString("caminhos", null)?.split('\n')?.let(hoje)?.filter { it.startsWith(Streaming.PREFIXO) || it.isNotEmpty() && File(it).exists() } ?: return null
        if (lista.isEmpty()) return null
        original = guardado.getString("original", null)?.split('\n')?.filter { it.isNotEmpty() }?.let(hoje) ?: lista
        embaralhado = guardado.getBoolean("embaralhado", false)
        player.repeatMode = guardado.getInt("repetir", Player.REPEAT_MODE_OFF)
        val p = posicaoGuardada()
        return MediaSession.MediaItemsWithStartPosition(lista.map { item(it) }, p.indice.coerceIn(lista.indices), p.ms)
    }

    /** Uma varredura trouxe metadados novos (capa, título): atualiza os itens sem parar a música. */
    fun atualizarMetadados() {
        for (k in 0 until player.mediaItemCount) {
            val velho = player.getMediaItemAt(k)
            val novo = item(velho.mediaId)
            // o endereço de uma faixa reaberta para pular (`?v=`) fica como está: trocá-lo recomeçaria a faixa
            if (novo.mediaMetadata != velho.mediaMetadata) player.replaceMediaItem(k, velho.buildUpon().setMediaMetadata(novo.mediaMetadata).build())
        }
    }

    // ── fones: "tocar ao conectar" ──

    private fun ouvirFones() {
        val am = ctx.getSystemService(AudioManager::class.java)
        var primeira = true
        am.registerAudioDeviceCallback(
            object : AudioDeviceCallback() {
                override fun onAudioDevicesAdded(novos: Array<out AudioDeviceInfo>) {
                    // o registro entrega os aparelhos que já estavam ligados: esses não contam
                    if (primeira) {
                        primeira = false
                        return
                    }
                    val fone =
                        novos.any {
                            it.isSink &&
                                it.type in
                                setOf(
                                    AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
                                    AudioDeviceInfo.TYPE_WIRED_HEADSET,
                                    AudioDeviceInfo.TYPE_BLUETOOTH_A2DP,
                                    AudioDeviceInfo.TYPE_USB_HEADSET,
                                )
                        }
                    if (fone && prefs.autoplayFone && player.mediaItemCount > 0 && !player.isPlaying) {
                        if (player.playbackState == Player.STATE_IDLE) player.prepare()
                        player.play()
                    }
                }
            },
            Handler(Looper.getMainLooper()),
        )
    }
}

/** O que o player diz quando a rede (o proxy, o PC) falhou, e não a faixa. */
private val ERROS_DE_REDE =
    setOf(
        PlaybackException.ERROR_CODE_IO_UNSPECIFIED,
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED,
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT,
        PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS,
    )

/** A saída de áudio do ExoPlayer com o ReplayGain na cadeia. */
@OptIn(UnstableApi::class)
private class Renderizadores(ctx: Context, private val ganho: ProcessadorGanho, private val ganhos: GanhoDasFaixas, private val aoMedir: (String?, String, String) -> Unit, private val aoCorrigir: (String, FilaConferida.Acao) -> Unit) :
    DefaultRenderersFactory(ctx) {
    override fun getCodecAdapterFactory() = FabricaConferida(super.getCodecAdapterFactory().let { app.audiophile.tocar.ganchosDoSom?.fabrica(it) ?: it }, aoCorrigir)

    override fun buildAudioRenderers(
        context: Context,
        extensionRendererMode: Int,
        mediaCodecSelector: MediaCodecSelector,
        enableDecoderFallback: Boolean,
        audioSink: AudioSink,
        eventHandler: Handler,
        eventListener: AudioRendererEventListener,
        out: ArrayList<Renderer>,
    ) {
        out.add(RenderizadorDeAudio(context, codecAdapterFactory, mediaCodecSelector, enableDecoderFallback, eventHandler, eventListener, audioSink))
        // o Android 8.0 é o único que não traz decodificador de FLAC
        if (Build.VERSION.SDK_INT < 27) out.add(app.audiophile.tocar.RenderizadorFlac(eventHandler, eventListener, audioSink))
    }

    override fun buildAudioSink(context: Context, enableFloatOutput: Boolean, enableAudioTrackPlaybackParams: Boolean): AudioSink =
        SaidaMedida(
            DefaultAudioSink.Builder(context)
                .setAudioProcessors(arrayOf(ganho))
                .setEnableFloatOutput(enableFloatOutput)
                .setEnableAudioTrackPlaybackParams(enableAudioTrackPlaybackParams)
                .build()
                .let { app.audiophile.tocar.ganchosDoSom?.saida(it) ?: it },
            enableFloatOutput,
            ganho,
            ganhos,
            aoMedir = aoMedir,
        )
}

/** O topo do player: "TOCANDO DA PLAYLIST" / "Domingo". */
data class Origem(val tipo: String, val nome: String)
