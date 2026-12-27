package app.audiophile.bancada

import android.media.MediaCodec
import android.media.MediaFormat
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.ForwardingAudioSink
import androidx.media3.exoplayer.mediacodec.ForwardingMediaCodecAdapter
import androidx.media3.exoplayer.mediacodec.MediaCodecAdapter
import app.audiophile.tocar.GanchosDoSom
import org.json.JSONArray
import org.json.JSONObject
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.CopyOnWriteArrayList
import kotlin.math.abs

/** O som em prova: por dentro, um decodificador que pode mentir; na saída, um medidor que vê o que o Android recebe. */
@OptIn(UnstableApi::class)
object Som : GanchosDoSom {
    /** A mentira que o próximo decodificador conta (vazio: nenhuma). */
    @Volatile var mentira = ""
    val trechos = CopyOnWriteArrayList<Trecho>()

    override fun fabrica(dentro: MediaCodecAdapter.Factory) =
        MediaCodecAdapter.Factory { c ->
            val m = mentira
            if (m.isEmpty() || !MimeTypes.isAudio(c.format.sampleMimeType)) return@Factory dentro.createAdapter(c)
            val pedido = if (c.mediaFormat.containsKey(MediaFormat.KEY_PCM_ENCODING)) c.mediaFormat.getInteger(MediaFormat.KEY_PCM_ENCODING) else C.ENCODING_PCM_16BIT
            // o da Samsung: pede-se float, ele diz float e entrega 16 bits. E o contrário
            val mente = m == "diz_float_da_16" && pedido == C.ENCODING_PCM_FLOAT || m == "diz_16_da_float" && pedido == C.ENCODING_PCM_16BIT
            if (mente) c.mediaFormat.setInteger(MediaFormat.KEY_PCM_ENCODING, if (m == "diz_float_da_16") C.ENCODING_PCM_16BIT else C.ENCODING_PCM_FLOAT)
            Mentiroso(dentro.createAdapter(c), m, if (mente) pedido else null)
        }

    override fun saida(dentro: AudioSink): AudioSink = Medidor(dentro)

    fun relatorio() = JSONArray(trechos.map { it.dizer() })

    /** O que a saída recebeu desde um aviso de formato. */
    class Trecho(val codificacao: Int, val taxa: Int, val canais: Int) {
        private var quadros = 0L
        private var primeiro = C.TIME_UNSET
        private var ultimo = 0L
        private var antesDoUltimo = 0L
        private val pico = FloatArray(maxOf(1, canais))
        private val trocas = LongArray(maxOf(1, canais))
        private val antes = FloatArray(maxOf(1, canais))
        private var invalidas = 0L

        @Synchronized
        fun somar(b: ByteBuffer, us: Long) {
            val bytes = when (codificacao) {
                C.ENCODING_PCM_16BIT -> 2
                C.ENCODING_PCM_24BIT -> 3
                C.ENCODING_PCM_32BIT, C.ENCODING_PCM_FLOAT -> 4
                else -> return
            }
            if (primeiro == C.TIME_UNSET) primeiro = us
            ultimo = us
            antesDoUltimo = quadros
            val v = b.duplicate().order(ByteOrder.nativeOrder())
            var n = 0
            while (v.remaining() >= bytes) {
                val x = when (codificacao) {
                    C.ENCODING_PCM_16BIT -> v.short / 32768f
                    C.ENCODING_PCM_24BIT -> ((v.get().toInt() and 0xff) or (v.get().toInt() and 0xff shl 8) or (v.get().toInt() shl 16)) / 8_388_608f
                    C.ENCODING_PCM_32BIT -> v.int / 2_147_483_648f
                    else -> v.float
                }
                val k = n++ % canais
                if (!x.isFinite() || abs(x) > 4f) {
                    invalidas++
                    continue
                }
                if (abs(x) > pico[k]) pico[k] = abs(x)
                // o chiado do codificador no silêncio do começo não é a nota
                if (abs(x) < 0.02f) continue
                if (x > 0f && antes[k] < 0f || x < 0f && antes[k] > 0f) trocas[k]++
                antes[k] = x
            }
            quadros += n / canais
        }

        @Synchronized
        fun dizer(): JSONObject {
            val s = quadros.toDouble() / taxa
            return JSONObject().put("codificacao", if (codificacao == C.ENCODING_PCM_FLOAT) "float" else if (codificacao == C.ENCODING_PCM_16BIT) "16" else "$codificacao").put("taxa", taxa).put("canais", canais)
                .put("quadros", quadros).put("segundos", s).put("invalidas", invalidas)
                // o tempo que os avisos dizem ter passado contra as amostras que chegaram
                .put("ritmo", if (ultimo > primeiro) antesDoUltimo * 1e6 / taxa / (ultimo - primeiro) else 0.0)
                .put("hz", JSONArray(trocas.map { if (s > 0) it / s / 2 else 0.0 })).put("pico", JSONArray(pico.map { it.toDouble() }))
        }
    }

    private class Medidor(dentro: AudioSink) : ForwardingAudioSink(dentro) {
        private var pendente: ByteBuffer? = null

        override fun configure(c: AudioSink.AudioSinkConfig) {
            super.configure(c)
            val f = c.format
            trechos += Trecho(if (f.sampleMimeType == MimeTypes.AUDIO_RAW) f.pcmEncoding else -1, f.sampleRate, f.channelCount)
        }

        override fun handleBuffer(b: ByteBuffer, us: Long, n: Int): Boolean {
            if (b !== pendente) trechos.lastOrNull()?.somar(b, us)
            val foi = super.handleBuffer(b, us, n)
            pendente = if (foi) null else b
            return foi
        }

        override fun flush() {
            pendente = null
            super.flush()
        }
    }

    private class Mentiroso(private val dentro: MediaCodecAdapter, private val m: String, private val diz: Int?) : ForwardingMediaCodecAdapter(dentro) {
        private var n = 0
        private var us = 0L

        override fun getOutputFormat(): MediaFormat {
            val f = MediaFormat(dentro.outputFormat)
            diz?.let { f.setInteger(MediaFormat.KEY_PCM_ENCODING, it) }
            when (m) {
                "taxa_dobrada" -> f.setInteger(MediaFormat.KEY_SAMPLE_RATE, f.getInteger(MediaFormat.KEY_SAMPLE_RATE) * 2)
                "taxa_metade" -> f.setInteger(MediaFormat.KEY_SAMPLE_RATE, f.getInteger(MediaFormat.KEY_SAMPLE_RATE) / 2)
                "mono_dito_estereo" -> f.setInteger(MediaFormat.KEY_CHANNEL_COUNT, 2)
            }
            return f
        }

        override fun dequeueOutputBufferIndex(b: MediaCodec.BufferInfo): Int {
            if (m == "nunca_entrega") return MediaCodec.INFO_TRY_AGAIN_LATER
            val i = dentro.dequeueOutputBufferIndex(b)
            if (i < 0) return i
            n++
            when (m) {
                "lento" -> Thread.sleep(40)
                "erro_no_meio" -> if (n > 25) throw IllegalStateException("a bancada mandou falhar")
                "tempo_parado" -> { if (n == 1) us = b.presentationTimeUs; b.presentationTimeUs = us }
                "tempo_dobrado" -> b.presentationTimeUs *= 2
                "tempo_para_tras" -> if (n % 8 == 0) b.presentationTimeUs = maxOf(0L, b.presentationTimeUs - 500_000)
            }
            return i
        }
    }
}
