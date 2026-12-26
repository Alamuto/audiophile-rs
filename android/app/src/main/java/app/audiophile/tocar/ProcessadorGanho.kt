package app.audiophile.tocar

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.ConcurrentHashMap

/**
 * O ReplayGain no caminho do áudio: multiplica as amostras PCM pelo ganho da faixa (ou do álbum). Com
 * ganho 1 os bytes passam intactos, então a saída bit-perfect continua bit-perfect quando o ganho está
 * desligado.
 */
@OptIn(UnstableApi::class)
class ProcessadorGanho : BaseAudioProcessor() {
    /** Ganho linear (1 = nada). Quem o troca é a [SaidaMedida], no primeiro pedaço de cada faixa. */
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
 * O ganho de cada faixa. Um só para o player inteiro trocava quando a faixa virava na tela, e o começo da próxima, que a saída
 * já tinha processado, saía com o ganho da anterior. Escrito pela linha principal, lido pela do áudio.
 */
class GanhoDasFaixas(private val calcular: (String) -> Unit) {
    private val ganhos = ConcurrentHashMap<String, Float>()

    fun de(faixa: String): Float? = ganhos[faixa]

    fun por(faixa: String, g: Float) {
        ganhos[faixa] = g
    }

    /** A saída vai começar esta faixa: o ganho é calculado de novo (a fila ou as configurações podem ter mudado). */
    fun pedir(faixa: String) {
        if (ganhos.size > 50) ganhos.clear()
        ganhos.remove(faixa)
        calcular(faixa)
    }
}

/**
 * O mesmo ganho para as faixas que saem em float: o Media3 deixa os processadores de som de fora desse caminho, e o
 * ReplayGain não agia. Roda antes da saída, numa cópia (o pedaço é do decodificador, só para ler).
 */
@OptIn(UnstableApi::class)
class GanhoEmFloat {
    private var copia: ByteBuffer = ByteBuffer.allocateDirect(0)

    /** Com ganho 1, ou num formato que não se conhece, devolve o próprio `b`: nem um bit muda. O teto é o mesmo dos 16 bits. */
    fun aplicar(b: ByteBuffer, codificacao: Int, g: Float): ByteBuffer {
        if (g == 1f || codificacao != C.ENCODING_PCM_FLOAT && codificacao != C.ENCODING_PCM_24BIT && codificacao != C.ENCODING_PCM_32BIT) return b
        val v = b.duplicate().order(ByteOrder.LITTLE_ENDIAN)
        if (copia.capacity() < v.remaining()) copia = ByteBuffer.allocateDirect(v.remaining()).order(ByteOrder.LITTLE_ENDIAN)
        copia.clear()
        when (codificacao) {
            C.ENCODING_PCM_FLOAT -> while (v.remaining() >= 4) copia.putFloat((v.float * g).coerceIn(-1f, 1f))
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
