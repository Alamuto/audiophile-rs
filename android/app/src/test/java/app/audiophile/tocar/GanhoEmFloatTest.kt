package app.audiophile.tocar

import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.Timeline
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.source.MediaSource
import java.lang.reflect.Proxy
import java.nio.ByteBuffer
import java.nio.ByteOrder
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** O ReplayGain nas faixas que saem em float, em que o Media3 não passa pelo processador de ganho. */
class GanhoEmFloatTest {
    /** Uma saída de mentira: guarda o que recebe e, se `emDuas`, só aceita cada pedaço na segunda vez, como a de verdade. */
    private class Destino(val emDuas: Boolean = false) {
        val processador = ProcessadorGanho()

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

    /** Uma fila de faixas chamadas "0", "1", "2"… */
    private class Fila(val n: Int) : Timeline() {
        override fun getWindowCount() = n
        override fun getPeriodCount() = n
        override fun getWindow(i: Int, w: Window, us: Long): Window = w.apply { mediaItem = MediaItem.Builder().setMediaId("$i").build() }
        override fun getPeriod(i: Int, p: Period, ids: Boolean): Period = p.apply { windowIndex = i }
        override fun getIndexOfPeriod(uid: Any) = uid as Int
        override fun getUidOfPeriod(i: Int): Any = i
    }

    private fun SaidaMedida.faixa(n: Int, codificacao: Int) {
        val f = Format.Builder().setSampleMimeType(MimeTypes.AUDIO_RAW).setPcmEncoding(codificacao).setChannelCount(2).setSampleRate(96_000).build()
        configure(AudioSink.AudioSinkConfig.Builder(f).setTimeline(Fila(9)).setMediaPeriodId(MediaSource.MediaPeriodId(n)).build())
    }

    private fun saida(d: Destino, codificacao: Int, emFloat: Boolean = true, ganho: () -> Float): SaidaMedida {
        val g = object { lateinit var v: GanhoDasFaixas }
        g.v = GanhoDasFaixas { g.v.por(it, ganho()) }
        return SaidaMedida(d.sink, emFloat, d.processador, g.v, { 0L }) { _, _, _ -> }.apply { faixa(0, codificacao) }
    }

    private fun floats(vararg x: Float): ByteBuffer = ByteBuffer.allocateDirect(x.size * 4).order(ByteOrder.LITTLE_ENDIAN).apply { x.forEach { putFloat(it) }; flip() }

    @Test
    fun oGanhoAgeEmFloat() {
        for (emDuas in listOf(false, true)) {
            val d = Destino(emDuas)
            val ganhos = GanhoDasFaixas {}
            val s = SaidaMedida(d.sink, true, d.processador, ganhos, { 0L }) { _, _, _ -> }.apply { faixa(0, C.ENCODING_PCM_FLOAT) }
            ganhos.por("0", .5f)
            // o pedaço do decodificador é só para ler
            val b = floats(.8f, -.4f, .2f, 0f).asReadOnlyBuffer().order(ByteOrder.LITTLE_ENDIAN)
            var voltas = 0
            while (!s.handleBuffer(b, 0, 1)) {
                voltas++
                // o ganho novo vale do próximo pedaço em diante: este já está na saída
                ganhos.por("0", .25f)
            }
            assertEquals(if (emDuas) 1 else 0, voltas)
            ganhos.por("0", .25f)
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

    private fun dezesseis(vararg x: Float): ByteBuffer = ByteBuffer.allocateDirect(x.size * 2).order(ByteOrder.LITTLE_ENDIAN).apply { x.forEach { putShort((it * 32768).toInt().coerceAtMost(32767).toShort()) }; flip() }

    /** Como a saída de verdade faz com 16 bits: passa o pedaço pelo processador, com o ganho que vale naquela hora. */
    private fun Destino.em16(): List<Float> {
        processador.configure(AudioFormat(96_000, 2, C.ENCODING_PCM_16BIT))
        processador.flush()
        processador.queueInput(recebidos.last().duplicate().order(ByteOrder.LITTLE_ENDIAN).apply { position(0) })
        return processador.output.let { o -> List(o.remaining() / 2) { o.short / 32768f } }
    }

    private fun Destino.emFloat(): List<Float> = recebidos.last().duplicate().order(ByteOrder.LITTLE_ENDIAN).apply { position(0) }.let { o -> List(o.remaining() / 4) { o.float } }

    /** A mesma faixa, no mesmo volume e com o mesmo teto, em 16 bits e em float. */
    @Test
    fun oMesmoVolumeEOMesmoTeto() {
        val x = floatArrayOf(.9f, -.9f, .3f, -.05f)
        for (g in listOf(.1f, .5f, .97f, 1f, 1.5f, 4f)) {
            val a = Destino().also { saida(it, C.ENCODING_PCM_16BIT) { g }.handleBuffer(dezesseis(*x), 0, 1) }.em16()
            val b = Destino().also { saida(it, C.ENCODING_PCM_FLOAT) { g }.handleBuffer(floats(*x), 0, 1) }.emFloat()
            for (i in x.indices) assertEquals("ganho $g", a[i], b[i], .0002f)
            assertTrue("ganho $g não estoura", b.all { it in -1f..1f })
        }
    }

    /** Sem pausa, a próxima chega à saída com a anterior ainda soando: cada uma sai com o seu ganho, do primeiro pedaço ao último. */
    @Test
    fun cadaFaixaComOSeuGanho() {
        val d = Destino()
        val pedidas = mutableListOf<String>()
        val ganhos = GanhoDasFaixas { pedidas.add(it) }
        val s = SaidaMedida(d.sink, true, d.processador, ganhos, { 0L }) { _, _, _ -> }
        val valem = listOf(.5f, .25f, 1f, .8f)
        for (n in valem.indices) {
            val em16 = n % 2 == 0
            s.faixa(n, if (em16) C.ENCODING_PCM_16BIT else C.ENCODING_PCM_FLOAT)
            assertEquals("$n", pedidas.last())
            val b = if (em16) dezesseis(.5f, -.5f) else floats(.5f, -.5f)
            // ainda não se sabe o ganho: nada sai com o da anterior
            val antes = d.recebidos.size
            repeat(3) { assertFalse(s.handleBuffer(b, 0, 1)) }
            assertEquals(antes, d.recebidos.size)
            ganhos.por("$n", valem[n])
            repeat(2) {
                assertTrue(s.handleBuffer(if (em16) dezesseis(.5f, -.5f) else floats(.5f, -.5f), 0, 1))
                val saiu = if (em16) d.em16() else d.emFloat()
                assertEquals("faixa $n", .5f * valem[n], saiu[0], .0002f)
                assertEquals("faixa $n", -.5f * valem[n], saiu[1], .0002f)
            }
        }
        // pulo ou formato corrigido na mesma faixa: não pergunta de novo, nem espera
        s.faixa(3, C.ENCODING_PCM_16BIT)
        assertEquals(4, pedidas.size)
        assertTrue(s.handleBuffer(dezesseis(.5f, -.5f), 0, 1))
    }

    /** Se o ganho não vier, a música não para por isso, e não sai mais alta que o arquivo. */
    @Test
    fun semRespostaAMusicaSegue() {
        val d = Destino()
        var agora = 0L
        d.processador.ganho = 2f
        val s = SaidaMedida(d.sink, true, d.processador, GanhoDasFaixas {}, { agora }) { _, _, _ -> }
        s.faixa(0, C.ENCODING_PCM_FLOAT)
        val b = floats(.5f, -.5f)
        assertFalse(s.handleBuffer(b, 0, 1))
        agora = 1_000
        assertTrue(s.handleBuffer(b, 0, 1))
        assertEquals(listOf(.5f, -.5f), d.emFloat())
    }
}
