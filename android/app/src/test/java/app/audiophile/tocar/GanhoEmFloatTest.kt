package app.audiophile.tocar

import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.Timeline
import androidx.media3.exoplayer.audio.AudioSink
import java.lang.reflect.Proxy
import java.nio.ByteBuffer
import java.nio.ByteOrder
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** O ReplayGain nas faixas que saem em float, em que o Media3 não passa pelo processador de ganho. */
class GanhoEmFloatTest {
    /** Uma saída de mentira: guarda o que recebe e, se `emDuas`, só aceita cada pedaço na segunda vez, como a de verdade. */
    private class Destino(val emDuas: Boolean = false) {
        val recebidos = mutableListOf<ByteBuffer>()
        val som = mutableListOf<Byte>()
        private var preso: ByteBuffer? = null
        val sink =
            Proxy.newProxyInstance(AudioSink::class.java.classLoader, arrayOf(AudioSink::class.java)) { _, m, a ->
                when (m.name) {
                    "handleBuffer" -> {
                        val b = a[0] as ByteBuffer
                        assertTrue("o mesmo objeto até ser aceito", preso == null || preso === b)
                        assertEquals(ByteOrder.LITTLE_ENDIAN, b.order())
                        recebidos.add(b)
                        // aceita metade agora e o resto depois
                        val n = if (emDuas && preso == null) b.remaining() / 8 * 4 else b.remaining()
                        repeat(n) { som.add(b.get()) }
                        preso = if (b.hasRemaining()) b else null
                        preso == null
                    }
                    else -> null
                }
            } as AudioSink
        fun floats(): List<Float> = ByteBuffer.wrap(som.toByteArray()).order(ByteOrder.LITTLE_ENDIAN).asFloatBuffer().let { f -> List(f.remaining()) { f.get() } }
    }

    private fun saida(d: Destino, codificacao: Int, emFloat: Boolean = true, ganho: () -> Float): SaidaMedida =
        SaidaMedida(d.sink, emFloat, ganho) { _, _, _ -> }.apply {
            val f = Format.Builder().setSampleMimeType(MimeTypes.AUDIO_RAW).setPcmEncoding(codificacao).setChannelCount(2).setSampleRate(96_000).build()
            configure(AudioSink.AudioSinkConfig.Builder(f).setTimeline(Timeline.EMPTY).build())
        }

    private fun floats(vararg x: Float): ByteBuffer = ByteBuffer.allocateDirect(x.size * 4).order(ByteOrder.LITTLE_ENDIAN).apply { x.forEach { putFloat(it) }; flip() }

    @Test
    fun oGanhoAgeEmFloat() {
        for (emDuas in listOf(false, true)) {
            val d = Destino(emDuas)
            var g = .5f
            val s = saida(d, C.ENCODING_PCM_FLOAT) { g }
            // o pedaço do decodificador é só para ler
            val b = floats(.8f, -.4f, .2f, 0f).asReadOnlyBuffer().order(ByteOrder.LITTLE_ENDIAN)
            var voltas = 0
            while (!s.handleBuffer(b, 0, 1)) {
                voltas++
                // o ganho novo vale do próximo pedaço em diante: este já está na saída
                g = .25f
            }
            assertEquals(if (emDuas) 1 else 0, voltas)
            g = .25f
            val c = floats(.8f, .8f)
            while (!s.handleBuffer(c, 1, 1)) Unit
            assertEquals(listOf(.4f, -.2f, .1f, 0f, .2f, .2f), d.floats())
        }
    }

    @Test
    fun bitPerfectNaoMudaNada() {
        val d = Destino()
        val b = floats(.8f, -.4f)
        saida(d, C.ENCODING_PCM_FLOAT) { 1f }.handleBuffer(b, 0, 1)
        assertSame(b, d.recebidos.single())
    }

    /** Em 16 bits, ou com o float desligado, o ganho é do ProcessadorGanho: aqui seria aplicado duas vezes. */
    @Test
    fun oGanhoNaoSeAplicaDuasVezes() {
        for ((cod, emFloat) in listOf(C.ENCODING_PCM_16BIT to true, C.ENCODING_PCM_24BIT to false, C.ENCODING_PCM_FLOAT to false)) {
            val d = Destino()
            val b = floats(.8f, -.4f, .1f)
            saida(d, cod, emFloat) { .5f }.handleBuffer(b, 0, 1)
            assertSame(b, d.recebidos.single())
        }
    }

    @Test
    fun wavDe24E32Bits() {
        val g = GanhoEmFloat()
        val b24 = ByteBuffer.wrap(byteArrayOf(0, 0, 0x40, 0, 0, 0xC0.toByte(), 0xFF.toByte(), 0xFF.toByte(), 0x7F))
        val lido = { b: ByteBuffer -> List(b.remaining() / 3) { (b.get().toInt() and 0xff) or (b.get().toInt() and 0xff shl 8) or (b.get().toInt() shl 16) } }
        assertEquals(listOf(0x200000, -0x200000, 0x3FFFFF), lido(g.aplicar(b24, C.ENCODING_PCM_24BIT, .5f)))
        assertEquals("não passa do teto", listOf(0x7FFFFF, -0x800000, 0x7FFFFF), lido(g.aplicar(b24, C.ENCODING_PCM_24BIT, 4f)))
        val b32 = ByteBuffer.allocate(8).order(ByteOrder.LITTLE_ENDIAN).putInt(1 shl 30).putInt(-(1 shl 30)).apply { flip() }
        val s = g.aplicar(b32, C.ENCODING_PCM_32BIT, .5f)
        assertEquals(listOf(1 shl 29, -(1 shl 29)), listOf(s.int, s.int))
        assertEquals(listOf(Int.MAX_VALUE, Int.MIN_VALUE), g.aplicar(b32, C.ENCODING_PCM_32BIT, 4f).let { listOf(it.int, it.int) })
    }
}
