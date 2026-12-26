package app.audiophile.tema

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import app.audiophile.runCatching
import kotlin.math.PI
import kotlin.math.exp
import kotlin.math.pow
import kotlin.math.sin

/**
 * Os sons da interface, sintetizados (nenhum arquivo): um tique curto e um "confirmar" de duas notas, a
 * −26 dBFS, pelo canal de sons do sistema (não o da música). Mudos com o bit-perfect ativo.
 */
object Sons {
    private const val TAXA = 48_000
    private val ganho = 10.0.pow(-26.0 / 20.0)

    private fun tom(notas: List<Pair<Double, Int>>): ShortArray {
        val amostras = ArrayList<Short>()
        for ((hz, ms) in notas) {
            val n = TAXA * ms / 1000
            for (i in 0 until n) {
                val t = i.toDouble() / TAXA
                // ataque de 1 ms e queda exponencial: um clique limpo, sem estalo
                val env = (i / (TAXA * 0.001)).coerceAtMost(1.0) * exp(-t * 1000.0 / (ms * 0.35))
                amostras.add((sin(2 * PI * hz * t) * env * ganho * Short.MAX_VALUE).toInt().toShort())
            }
        }
        return amostras.toShortArray()
    }

    private val tique by lazy { faixa(tom(listOf(2200.0 to 12))) }
    private val confirmar by lazy { faixa(tom(listOf(1320.0 to 28, 1760.0 to 40))) }
    private val recusar by lazy { faixa(tom(listOf(440.0 to 40, 330.0 to 60))) }

    private fun faixa(pcm: ShortArray): AudioTrack? =
        runCatching {
            AudioTrack.Builder()
                .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ASSISTANCE_SONIFICATION).setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build())
                .setAudioFormat(AudioFormat.Builder().setSampleRate(TAXA).setEncoding(AudioFormat.ENCODING_PCM_16BIT).setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build())
                .setTransferMode(AudioTrack.MODE_STATIC)
                .setBufferSizeInBytes(pcm.size * 2)
                .build()
                .also { it.write(pcm, 0, pcm.size) }
        }.getOrNull()

    private fun tocar(t: AudioTrack?) {
        t ?: return
        runCatching {
            t.stop()
            t.reloadStaticData()
            t.play()
        }
    }

    fun para(t: Tato) {
        when (t) {
            Tato.Confirmar -> tocar(confirmar)
            Tato.Recusar -> tocar(recusar)
            Tato.Tique, Tato.Soltar -> tocar(tique)
            else -> {}
        }
    }
}
