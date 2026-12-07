package app.audiophile.tocar

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * O ReplayGain no caminho do áudio: multiplica as amostras PCM pelo ganho da faixa (ou do álbum). Com
 * ganho 1 os bytes passam intactos, então a saída bit-perfect continua bit-perfect quando o ganho está
 * desligado.
 */
@OptIn(UnstableApi::class)
class ProcessadorGanho : BaseAudioProcessor() {
    /** Ganho linear (1 = nada). Trocado pelo tocador a cada faixa; lido na thread do áudio. */
    @Volatile var ganho: Float = 1f

    override fun onConfigure(entrada: AudioProcessor.AudioFormat): AudioProcessor.AudioFormat =
        when (entrada.encoding) {
            C.ENCODING_PCM_16BIT, C.ENCODING_PCM_FLOAT -> entrada
            // outros formatos (24/32 bits inteiros na saída de alta resolução) passam sem ganho
            else -> AudioProcessor.AudioFormat.NOT_SET
        }

    override fun queueInput(entrada: ByteBuffer) {
        val n = entrada.remaining()
        if (n == 0) return
        val saida = replaceOutputBuffer(n)
        val g = ganho
        if (g == 1f) {
            saida.put(entrada)
        } else {
            entrada.order(ByteOrder.nativeOrder())
            when (inputAudioFormat.encoding) {
                C.ENCODING_PCM_16BIT ->
                    while (entrada.remaining() >= 2) {
                        val s = entrada.short * g
                        saida.putShort(s.coerceIn(-32768f, 32767f).toInt().toShort())
                    }
                else -> while (entrada.remaining() >= 4) saida.putFloat(entrada.float * g)
            }
            entrada.position(entrada.limit())
        }
        saida.flip()
    }
}
