package app.audiophile.tocar

import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.sin
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Relato 19 ("estourado e acelerado"): o que o registro passa a dizer do som, com tons sintéticos. */
class MedidaDoSomTest {
    private fun tom(hz: Double, taxa: Int, seg: Double, vol: Double, float: Boolean): ByteBuffer {
        val n = (taxa * seg).toInt()
        val b = ByteBuffer.allocateDirect(n * 2 * if (float) 4 else 2).order(ByteOrder.nativeOrder())
        for (i in 0 until n) {
            val x = sin(2 * PI * hz * i / taxa) * vol
            repeat(2) { if (float) b.putFloat(x.toFloat()) else b.putShort((x * 32767).toInt().toShort()) }
        }
        b.flip()
        return b
    }

    /** Entrega em pedaços de 20 ms, com a hora que cada um tem na faixa. */
    private fun medir(b: ByteBuffer, codificacao: Int, taxa: Int, taxaDita: Int = taxa, bytesReais: Int): String? {
        val m = MedidaDoSom()
        m.comecar(codificacao, 2, taxaDita)
        val p = taxa / 50 * bytesReais
        var us = 0L
        var r: String? = null
        while (b.remaining() >= p) {
            val x = b.slice().apply { limit(p) }
            m.somar(x, us)?.let { r = it }
            assertEquals("só mede, não consome", p, x.remaining())
            b.position(b.position() + p)
            us += 20_000
        }
        return r
    }

    @Test
    fun osFormatosCertos() {
        assertEquals("pico 0.500, no teto 0, inválidas 0, duração 100%, 440 Hz", medir(tom(440.0, 44_100, 1.5, .5, false), C.ENCODING_PCM_16BIT, 44_100, bytesReais = 4))
        assertEquals("pico 0.500, no teto 0, inválidas 0, duração 100%, 440 Hz", medir(tom(440.0, 96_000, 1.5, .5, true), C.ENCODING_PCM_FLOAT, 96_000, bytesReais = 8))
    }

    @Test
    fun dezesseisBitsLidosComoFloatAparecem() {
        // o decodificador diz float e entrega 16 bits: metade dos quadros (o dobro da velocidade) e amostras impossíveis
        val r = medir(tom(440.0, 44_100, 3.0, .5, false), C.ENCODING_PCM_FLOAT, 44_100, bytesReais = 4)!!
        assertTrue(r, "duração 50%" in r)
        assertTrue(r, Regex("inválidas (\\d+)").find(r)!!.groupValues[1].toInt() > 1_000)
    }

    @Test
    fun taxaErradaAparece() {
        val r = medir(tom(440.0, 44_100, 3.0, .5, false), C.ENCODING_PCM_16BIT, 44_100, taxaDita = 88_200, bytesReais = 4)!!
        assertTrue(r, "duração 50%" in r && "880 Hz" in r)
    }

    @Test
    fun formatoQueNaoSeMedeFicaCalado() {
        val m = MedidaDoSom()
        m.comecar(C.ENCODING_PCM_24BIT, 2, 48_000)
        repeat(100) { assertNull(m.somar(ByteBuffer.allocate(9_600), it * 20_000L)) }
    }

    /** O ganho troca de formato entre faixas, no tamanho e no volume certos, sem passar do teto em 16 bits. */
    @Test
    fun oGanhoNaTrocaDeFormato() {
        val g = ProcessadorGanho()
        g.ganho = 0.4f
        for ((float, cod) in listOf(false to C.ENCODING_PCM_16BIT, true to C.ENCODING_PCM_FLOAT, false to C.ENCODING_PCM_16BIT)) {
            g.configure(AudioFormat(44_100, 2, cod))
            g.flush()
            val e = tom(440.0, 44_100, .1, .5, float)
            val n = e.remaining()
            g.queueInput(e)
            val s = g.output
            assertEquals(n, s.remaining())
            var pico = 0f
            while (s.hasRemaining()) pico = maxOf(pico, abs(if (float) s.float else s.short / 32768f))
            assertEquals(0.2f, pico, 0.001f)
        }
        g.ganho = 4f
        g.queueInput(tom(440.0, 44_100, .1, .5, false))
        val s = g.output
        var menor = 0
        var maior = 0
        while (s.hasRemaining()) s.short.toInt().let { menor = minOf(menor, it); maior = maxOf(maior, it) }
        assertEquals(-32768 to 32767, menor to maior)
    }
}
