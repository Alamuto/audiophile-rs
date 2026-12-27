package app.audiophile.tocar

import android.media.AudioDeviceInfo
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MimeTypes
import androidx.media3.common.Timeline
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.ForwardingAudioSink
import androidx.media3.exoplayer.mediacodec.MediaCodecAdapter
import app.audiophile.runCatching
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Locale
import kotlin.math.abs

/** Onde uma prova põe um decodificador que mente e um medidor na saída. No app é sempre `null`. */
@OptIn(UnstableApi::class)
interface GanchosDoSom {
    /** Fora do Android não há decodificador nenhum: ali não se prova o som, e a falta deles não é erro da faixa. */
    val semLeitores: Boolean get() = false

    fun fabrica(dentro: MediaCodecAdapter.Factory): MediaCodecAdapter.Factory

    fun saida(dentro: AudioSink): AudioSink
}

internal var ganchosDoSom: GanchosDoSom? = null

/**
 * Confere o primeiro segundo de cada faixa como ele sai do decodificador, para o registro. Um formato lido errado (16 bits
 * como se fossem float, uma taxa por outra) toca acelerado e estourado sem dar erro nenhum: aqui aparece como duração que
 * não bate com o tempo da faixa, amostras impossíveis ou chiado no lugar de música. Só mede; não mexe no som.
 */
@OptIn(UnstableApi::class)
class MedidaDoSom {
    private var codificacao = C.ENCODING_INVALID
    private var canais = 0
    private var taxa = 0
    private var primeiroUs = C.TIME_UNSET
    private var quadros = 0L
    private var pico = 0f
    private var noTeto = 0L
    private var invalidas = 0L
    private var trocas = 0L
    private var antes = 0f
    private var pronta = true

    fun comecar(codificacao: Int, canais: Int, taxa: Int) {
        this.codificacao = codificacao
        this.canais = canais
        this.taxa = taxa
        pronta = canais <= 0 || taxa <= 0 || codificacao != C.ENCODING_PCM_16BIT && codificacao != C.ENCODING_PCM_FLOAT
        zerar()
    }

    /** Pulou, ou esvaziou: o tempo recomeça de outro ponto. */
    fun zerar() {
        primeiroUs = C.TIME_UNSET
        quadros = 0
        pico = 0f
        noTeto = 0
        invalidas = 0
        trocas = 0
        antes = 0f
    }

    /** Soma um pedaço que começa em `us` (não consome `b`). Devolve o resultado uma vez, com 1 s medido. */
    fun somar(b: ByteBuffer, us: Long): String? {
        if (pronta) return null
        if (primeiroUs == C.TIME_UNSET) primeiroUs = us
        val passou = us - primeiroUs
        if (quadros >= taxa && passou > 0) {
            pronta = true
            return resultado(passou)
        }
        val v = b.duplicate().order(ByteOrder.nativeOrder())
        var n = 0
        if (codificacao == C.ENCODING_PCM_16BIT) {
            while (v.remaining() >= 2) amostra(v.short / 32768f, n++)
        } else {
            while (v.remaining() >= 4) amostra(v.float, n++)
        }
        quadros += n / canais
        return null
    }

    private fun amostra(x: Float, n: Int) {
        // acima de 24 dB sobre o máximo não é música
        if (!x.isFinite() || abs(x) > 16f) {
            invalidas++
            return
        }
        val a = abs(x)
        if (a > pico) pico = a
        if (a >= 0.9999f) noTeto++
        if (n % canais == 0) {
            if (x > 0f && antes < 0f || x < 0f && antes > 0f) trocas++
            if (x != 0f) antes = x
        }
    }

    private fun resultado(passouUs: Long): String {
        val seg = quadros.toDouble() / taxa
        return String.format(
            Locale.ROOT, "pico %.3f, no teto %d, inválidas %d, duração %.0f%%, %.0f Hz",
            pico, noTeto, invalidas, 100 * seg * 1e6 / passouUs, trocas / seg / 2,
        )
    }
}

/**
 * A saída de áudio, com a medida no meio e o ganho de cada faixa: o [processador] o aplica em 16 bits, e aqui se aplica nas
 * que saem em float. [emFloat]: a saída aceita float (sem isso, ela passa tudo a 16 bits). [aoMedir]: a faixa (`mediaId`), o
 * formato que sai do decodificador e o resultado.
 */
@OptIn(UnstableApi::class)
class SaidaMedida(
    sink: AudioSink,
    private val emFloat: Boolean,
    private val processador: ProcessadorGanho,
    private val ganhos: GanhoDasFaixas,
    private val agoraMs: () -> Long = SystemClock::elapsedRealtime,
    private val aoMedir: (String?, String, String) -> Unit,
) : ForwardingAudioSink(sink) {
    private val medida = MedidaDoSom()
    private var faixa: String? = null
    private var formato = ""

    /** O pedaço que a saída ainda não aceitou inteiro: ela o recebe de novo, e ele já foi contado. */
    private var pendente: ByteBuffer? = null

    /** O que a saída recebe no lugar do `pendente`: tem de ser o mesmo objeto até ela o aceitar inteiro. */
    private var comGanho: ByteBuffer? = null
    private val ganhoEmFloat = GanhoEmFloat()
    private var codificacao = C.ENCODING_INVALID
    private var faixaDoGanho: String? = null
    private var esperaDesde = 0L

    override fun configure(c: AudioSink.AudioSinkConfig) {
        super.configure(c)
        val f = c.format
        faixa = c.mediaPeriodId?.let { p -> runCatching { c.timeline.getPeriodByUid(p.periodUid, Timeline.Period()).windowIndex.let { c.timeline.getWindow(it, Timeline.Window()).mediaItem.mediaId } }.getOrNull() }
        formato = if (f.sampleMimeType == MimeTypes.AUDIO_RAW) nomeDoFormato(f.pcmEncoding, f.sampleRate, f.channelCount) else "${f.sampleMimeType} direto"
        codificacao = if (f.sampleMimeType == MimeTypes.AUDIO_RAW) f.pcmEncoding else C.ENCODING_INVALID
        medida.comecar(codificacao, f.channelCount, f.sampleRate)
        faixa?.let {
            if (it == faixaDoGanho) return@let
            faixaDoGanho = it
            esperaDesde = agoraMs()
            ganhos.pedir(it)
        }
    }

    /** Põe em vigor o ganho da faixa que chega. `false`: ainda não se sabe, espera (a anterior segue soando do buffer). */
    private fun acertarGanho(): Boolean {
        val f = faixa ?: return true
        val g = ganhos.de(f)
        if (g == null && agoraMs() - esperaDesde < 1_000) return false
        // não veio: não para a música por isso, e nunca toca mais alto que o arquivo
        processador.ganho = g ?: minOf(processador.ganho, 1f)
        return true
    }

    override fun handleBuffer(b: ByteBuffer, us: Long, n: Int): Boolean {
        if (b !== pendente) {
            if (!acertarGanho()) return false
            medida.somar(b, us)?.let { aoMedir(faixa, formato, it) }
            comGanho = if (emFloat) ganhoEmFloat.aplicar(b, codificacao, processador.ganho) else b
        }
        val foi = super.handleBuffer(comGanho ?: b, us, n)
        pendente = if (foi) null else b
        return foi
    }

    override fun flush() {
        pendente = null
        medida.zerar()
        super.flush()
    }
}

fun nomeDoFormato(codificacao: Int, taxa: Int, canais: Int): String {
    val c =
        when (codificacao) {
            C.ENCODING_PCM_16BIT -> "16 bits"
            C.ENCODING_PCM_24BIT -> "24 bits"
            C.ENCODING_PCM_32BIT -> "32 bits"
            C.ENCODING_PCM_FLOAT -> "float"
            else -> "codificação $codificacao"
        }
    return "$c/$taxa Hz/$canais canais"
}

/** O tipo da saída, nunca o nome que a pessoa deu ao fone. */
fun nomeDaSaida(tipo: Int): String =
    when (tipo) {
        AudioDeviceInfo.TYPE_BUILTIN_SPEAKER, AudioDeviceInfo.TYPE_BUILTIN_SPEAKER_SAFE -> "alto-falante"
        AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_WIRED_HEADSET -> "fone com fio"
        AudioDeviceInfo.TYPE_BLUETOOTH_A2DP -> "Bluetooth"
        AudioDeviceInfo.TYPE_BLE_HEADSET, AudioDeviceInfo.TYPE_BLE_SPEAKER -> "Bluetooth LE"
        AudioDeviceInfo.TYPE_USB_DEVICE, AudioDeviceInfo.TYPE_USB_HEADSET -> "USB"
        else -> "tipo $tipo"
    }
