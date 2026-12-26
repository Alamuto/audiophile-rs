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

/**
 * O mesmo ganho para as faixas que saem em float: o Media3 deixa os processadores de som de fora desse caminho, e o
 * ReplayGain não agia. Roda antes da saída, numa cópia (o pedaço é do decodificador, só para ler).
 */
@OptIn(UnstableApi::class)
class GanhoEmFloat {
    private var copia: ByteBuffer = ByteBuffer.allocateDirect(0)

    /** Com ganho 1, ou num formato que não se conhece, devolve o próprio `b`: nem um bit muda. */
    fun aplicar(b: ByteBuffer, codificacao: Int, g: Float): ByteBuffer {
        if (g == 1f || codificacao != C.ENCODING_PCM_FLOAT && codificacao != C.ENCODING_PCM_24BIT && codificacao != C.ENCODING_PCM_32BIT) return b
        val v = b.duplicate().order(ByteOrder.LITTLE_ENDIAN)
        if (copia.capacity() < v.remaining()) copia = ByteBuffer.allocateDirect(v.remaining()).order(ByteOrder.LITTLE_ENDIAN)
        copia.clear()
        when (codificacao) {
            C.ENCODING_PCM_FLOAT -> while (v.remaining() >= 4) copia.putFloat(v.float * g)
            C.ENCODING_PCM_32BIT -> while (v.remaining() >= 4) copia.putInt((v.int * g.toDouble()).toInt())
            else ->
                while (v.remaining() >= 3) {
                    val x = (v.get().toInt() and 0xff) or (v.get().toInt() and 0xff shl 8) or (v.get().toInt() shl 16)
                    val y = (x * g.toDouble()).toInt().coerceIn(-8_388_608, 8_388_607)
                    copia.put(y.toByte()).put((y shr 8).toByte()).put((y shr 16).toByte())
                }
        }
        copia.flip()
        return copia
    }
}
