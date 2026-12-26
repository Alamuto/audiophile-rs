package app.audiophile.tocar

import android.content.Context
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.media.MediaCodec
import android.media.MediaFormat
import android.os.Build
import android.os.Handler
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.audio.AudioRendererEventListener
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.MediaCodecAudioRenderer
import androidx.media3.exoplayer.mediacodec.ForwardingMediaCodecAdapter
import androidx.media3.exoplayer.mediacodec.MediaCodecAdapter
import androidx.media3.exoplayer.mediacodec.MediaCodecInfo
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector
import java.nio.ByteBuffer
import java.nio.ByteOrder

// Relatos 19 e 21: há decodificador (o FLAC da Samsung) que, quando se pede float, diz que entrega float e entrega 16
// bits. A saída lê duas amostras como uma: o dobro da velocidade e estouro no volume máximo. O que ele diz não basta:
// aqui cada pedaço é conferido pelos bytes ANTES de a saída o receber.

/** Um pedaço de som que o decodificador entregou (ou um aviso, com `indice` negativo). */
class Pedaco(@JvmField val indice: Int, @JvmField val inicio: Int = 0, @JvmField val bytes: Int = 0, @JvmField val us: Long = 0, @JvmField val sinais: Int = 0, @JvmField val fim: Boolean = false)

/**
 * A fila entre o decodificador e a saída, quando o formato dito é float. Só segura um pedaço que não pode ser float, até o
 * seguinte dizer quanto tempo ele dura; aí troca o aviso de formato e o solta. Som bom passa direto.
 *
 * Não depende do Android, para ser testada com um decodificador de mentira.
 */
class FilaConferida(
    private val proximoDoDecodificador: () -> Pedaco,
    private val dados: (Pedaco) -> ByteBuffer?,
    private val agoraMs: () -> Long,
    private val aoAgir: (Acao) -> Unit,
) {
    enum class Acao { LIDO_COMO_16, VOLTOU_A_FLOAT, NAO_MEXEU }

    /** O que se conta de um pedaço lido como float. */
    private class Conta(val nao: Int, val impossivel: Int, val musica: Int) {
        /** Um float de verdade nunca passa de 24 dB acima do máximo nem é NaN; em 16 bits, quase toda amostra negativa cai nisso. */
        val naoEFloat get() = impossivel > 0 && impossivel * 20L >= nao

        /** Não parece música em float, mas podia ser (a cauda que some de um codec com perda): só o tempo diz. */
        val duvida get() = musica * 10L < nao * 9L
        val eFloat get() = nao >= 64 && impossivel == 0 && !duvida
    }

    private var ditoFloat = false
    private var porQuadro = 0L
    private var travado = false
    private var firmes = 0L
    private var avisou = false

    /** Amostras impossíveis, mas no tempo certo: o arquivo é que está estragado. */
    private var estragado = false

    /** Como os pedaços estão sendo lidos, e o que a saída já ouviu dizer. */
    private var le16 = false
    private var formato: Any? = null

    /** O último aviso de formato que saiu daqui: o que o decodificador disse, e se é para ler como 16 bits. */
    class Aviso(@JvmField val formato: Any?, @JvmField val le16: Boolean)

    var aviso = Aviso(null, false)
        private set

    private val prontos = ArrayDeque<Any>()
    private val presos = ArrayDeque<Pedaco>()
    private var presoDesde = 0L
    private var presoCerto = false

    // para o silêncio, que só o tempo denuncia: quantos pedaços seguidos tinham metade dos bytes
    private var antesUs = 0L
    private var antesBytes = 0L
    private var metades = 0

    /** O que o decodificador disse agora. Chamada por quem lê o formato, dentro de [proximo]. */
    fun formato(dito: Any?, float: Boolean, taxa: Int, canais: Int) {
        formato = dito
        ditoFloat = float && taxa > 0 && canais > 0
        porQuadro = taxa.toLong() * canais
        le16 = le16 && ditoFloat
        recomecar()
    }

    private fun recomecar() {
        travado = !ditoFloat
        firmes = 0
        estragado = false
        antesBytes = 0
        metades = 0
    }

    fun esvaziar() {
        prontos.clear()
        presos.clear()
        recomecar()
        // um aviso que a saída ainda não tinha ouvido não se perde com o pulo
        if (le16 != aviso.le16 || formato !== aviso.formato) prontos.add(Aviso(formato, le16))
    }

    fun proximo(lerFormato: () -> Unit): Pedaco {
        while (true) {
            when (val x = prontos.removeFirstOrNull()) {
                is Pedaco -> return x
                is Aviso -> {
                    aviso = x
                    return Pedaco(MediaCodec.INFO_OUTPUT_FORMAT_CHANGED)
                }
            }
            val p = proximoDoDecodificador()
            when {
                p.indice == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                    decidirSemTempo()
                    lerFormato()
                    prontos.add(Aviso(formato, le16))
                }
                p.indice < 0 -> {
                    // um decodificador que não avisa o fim: o último pedaço não fica preso para sempre
                    if (presos.isEmpty() || agoraMs() - presoDesde < 250) return p
                    decidirSemTempo()
                }
                travado -> return p
                else -> conferir(p)
            }
        }
    }

    private fun conferir(p: Pedaco) {
        if (presos.isNotEmpty()) {
            val durou = p.us - presos.first().us
            if (p.bytes == 0 || durou <= 0 && presos.size >= 3) decidirSemTempo()
            else if (durou > 0) (presos.sumOf { it.bytes.toLong() } * 1e6 / durou / porQuadro).let { decidir(if (presoCerto) it < 2.6 else it in METADE) }
            else {
                presos.add(p)
                if (p.fim) decidirSemTempo()
                return
            }
        }
        if (p.bytes == 0) {
            prontos.add(p)
            return
        }
        val c = contar(p)
        contarTempo(p)
        if (!le16) {
            // silêncio puro com metade dos bytes que o tempo pede, várias vezes seguidas
            if (c.nao == 0 && metades >= 4) ler16(true)
            else if (c.naoEFloat || c.duvida) {
                presos.add(p)
                presoDesde = agoraMs()
                presoCerto = c.naoEFloat
                if (p.fim) decidirSemTempo()
                return
            } else if (c.eFloat) firmar(c.nao)
        } else if (c.eFloat) {
            ler16(false)
        } else if (c.naoEFloat || c.duvida) {
            firmar(c.nao)
        }
        prontos.add(p)
    }

    private fun contarTempo(p: Pedaco) {
        val passou = p.us - antesUs
        if (antesBytes > 0 && passou == 0L) {
            antesBytes += p.bytes
            return
        }
        metades = if (antesBytes > 0 && passou > 0 && antesBytes * 1e6 / passou / porQuadro in METADE) metades + 1 else 0
        antesUs = p.us
        antesBytes = p.bytes.toLong()
    }

    /** Um segundo de música, sempre do mesmo jeito: não há mais o que conferir até o próximo pulo ou formato. */
    private fun firmar(n: Int) {
        firmes += n
        if (firmes >= porQuadro) travado = true
    }

    private fun decidirSemTempo() {
        if (presos.isNotEmpty()) decidir(presoCerto && !estragado)
    }

    private fun decidir(sao16: Boolean) {
        if (sao16) ler16(true)
        else if (presoCerto) {
            estragado = true
            if (!avisou) aoAgir(Acao.NAO_MEXEU)
            avisou = true
        }
        prontos.addAll(presos)
        presos.clear()
    }

    private fun ler16(sim: Boolean) {
        le16 = sim
        firmes = 0
        prontos.add(Aviso(formato, sim))
        aoAgir(if (sim) Acao.LIDO_COMO_16 else Acao.VOLTOU_A_FLOAT)
    }

    private fun contar(p: Pedaco): Conta {
        val b = dados(p) ?: return Conta(0, 0, 0)
        val v = b.duplicate().order(ByteOrder.nativeOrder())
        v.limit(p.inicio + p.bytes)
        v.position(p.inicio)
        val i = v.slice().order(ByteOrder.nativeOrder()).asIntBuffer()
        var nao = 0
        var impossivel = 0
        var musica = 0
        while (i.hasRemaining()) {
            // sem o sinal, os bits de um float crescem com ele
            val a = i.get() and 0x7fffffff
            if (a == 0) continue
            nao++
            if (a > DEZESSEIS) impossivel++
            else if (a >= MINIMO) musica++
        }
        return Conta(nao, impossivel, musica)
    }

    private companion object {
        val DEZESSEIS = 16f.toRawBits()
        val MINIMO = 1e-9f.toRawBits()

        /** Bytes por amostra: 2, com folga para o arredondamento do tempo. */
        val METADE = 1.9..2.1
    }
}

/** O decodificador com a [FilaConferida] no meio. */
@OptIn(UnstableApi::class)
class DecodificadorConferido(private val dentro: MediaCodecAdapter, aoAgir: (FilaConferida.Acao) -> Unit) : ForwardingMediaCodecAdapter(dentro) {
    private val info = MediaCodec.BufferInfo()
    private val fila =
        FilaConferida(
            {
                val i = dentro.dequeueOutputBufferIndex(info)
                if (i < 0) Pedaco(i) else Pedaco(i, info.offset, info.size, info.presentationTimeUs, info.flags, info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0)
            },
            { dentro.getOutputBuffer(it.indice) },
            SystemClock::elapsedRealtime,
            aoAgir,
        )

    override fun dequeueOutputBufferIndex(b: MediaCodec.BufferInfo): Int {
        val p = fila.proximo {
            val f = dentro.outputFormat
            val float = f.containsKey(MediaFormat.KEY_PCM_ENCODING) && f.getInteger(MediaFormat.KEY_PCM_ENCODING) == C.ENCODING_PCM_FLOAT
            fila.formato(f, float, f.getInteger(MediaFormat.KEY_SAMPLE_RATE), f.getInteger(MediaFormat.KEY_CHANNEL_COUNT))
        }
        if (p.indice >= 0) b.set(p.inicio, p.bytes, p.us, p.sinais)
        return p.indice
    }

    override fun getOutputFormat(): MediaFormat {
        val f = fila.aviso.formato as MediaFormat? ?: return dentro.outputFormat
        if (!fila.aviso.le16 || Build.VERSION.SDK_INT < 29) return f
        return MediaFormat(f).apply { setInteger(MediaFormat.KEY_PCM_ENCODING, C.ENCODING_PCM_16BIT) }
    }

    override fun flush() {
        dentro.flush()
        fila.esvaziar()
    }
}

/** Embrulha os decodificadores de áudio. [aoAgir]: o nome do decodificador e o que se fez. */
@OptIn(UnstableApi::class)
class FabricaConferida(private val dentro: MediaCodecAdapter.Factory, private val aoAgir: (String, FilaConferida.Acao) -> Unit) : MediaCodecAdapter.Factory {
    override fun createAdapter(c: MediaCodecAdapter.Configuration): MediaCodecAdapter {
        val a = dentro.createAdapter(c)
        // antes do Android 14 nunca se pede float
        if (Build.VERSION.SDK_INT < 34 || !MimeTypes.isAudio(c.format.sampleMimeType)) return a
        return DecodificadorConferido(a) { aoAgir(c.codecInfo.name, it) }
    }
}

/**
 * O que se pede ao decodificador: float só quando a faixa pode ter mais de 16 bits (com um DAC USB, sempre, como antes), e
 * o FLAC em float vai de preferência ao decodificador do próprio Android, que entrega os 24 bits.
 */
@OptIn(UnstableApi::class)
class RenderizadorDeAudio(
    private val ctx: Context,
    fabrica: MediaCodecAdapter.Factory,
    seletor: MediaCodecSelector,
    reserva: Boolean,
    linha: Handler,
    ouvinte: AudioRendererEventListener,
    private val sink: AudioSink,
) : MediaCodecAudioRenderer(ctx, fabrica, seletor, reserva, linha, ouvinte, sink) {
    private fun querFloat(f: Format) =
        querFloat(f.pcmEncoding, { temDac(ctx) }) &&
            sink.getFormatSupport(
                Format.Builder().setSampleMimeType(MimeTypes.AUDIO_RAW).setPcmEncoding(C.ENCODING_PCM_FLOAT).setChannelCount(f.channelCount).setSampleRate(f.sampleRate).build(),
            ) == AudioSink.SINK_FORMAT_SUPPORTED_DIRECTLY

    override fun getMediaFormat(f: Format, mime: String, entrada: Int, taxa: Float): MediaFormat {
        val m = super.getMediaFormat(f, mime, entrada, taxa)
        if (m.containsKey(MediaFormat.KEY_PCM_ENCODING) && !querFloat(f)) m.setInteger(MediaFormat.KEY_PCM_ENCODING, C.ENCODING_PCM_16BIT)
        return m
    }

    override fun getDecoderInfos(s: MediaCodecSelector, f: Format, seguro: Boolean): List<MediaCodecInfo> {
        val l = super.getDecoderInfos(s, f, seguro)
        if (f.sampleMimeType != MimeTypes.AUDIO_FLAC || l.size < 2 || !querFloat(f)) return l
        // só troca a ordem entre os que aceitam a faixa
        return l.sortedBy { !(it.name == FLAC_DO_ANDROID && it.isFormatSupported(ctx, f)) }
    }
}

const val FLAC_DO_ANDROID = "c2.android.flac.decoder"

/** `codificacao`: a da faixa, que só os formatos sem perda dizem. */
@OptIn(UnstableApi::class)
fun querFloat(codificacao: Int, temDac: () -> Boolean) = codificacao != C.ENCODING_PCM_16BIT && codificacao != C.ENCODING_PCM_8BIT || temDac()

private fun temDac(ctx: Context) =
    ctx.getSystemService(AudioManager::class.java).getDevices(AudioManager.GET_DEVICES_OUTPUTS).any { it.type == AudioDeviceInfo.TYPE_USB_DEVICE || it.type == AudioDeviceInfo.TYPE_USB_HEADSET }
