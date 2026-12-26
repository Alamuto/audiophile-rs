package app.audiophile.tocar

import android.media.MediaCodec.INFO_OUTPUT_FORMAT_CHANGED
import android.media.MediaCodec.INFO_TRY_AGAIN_LATER
import androidx.media3.common.C
import app.audiophile.tocar.FilaConferida.Acao
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.sin
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Relatos 19 e 21: o decodificador que diz float e entrega 16 bits, de mentira, com tons sintéticos. */
class FormatoDeVerdadeTest {
    private val quadros = 4096

    /** O que um decodificador entrega: `entrega16` é a verdade, `dizFloat` é o que ele conta. */
    private inner class Faixa(
        val taxa: Int = 44_100,
        val canais: Int = 2,
        val seg: Double = 3.0,
        val entrega16: Boolean = true,
        val dizFloat: Boolean = true,
        val inicioUs: Long = 1_000_000_000_000,
        val avisaOFim: Boolean = true,
        /** (canal, segundo) → amostra */
        val som: (Int, Double) -> Double = { _, t -> .5 * sin(2 * PI * 440 * t) },
    ) {
        val total = (taxa * seg).toInt()
        val b: ByteBuffer = ByteBuffer.allocateDirect(total * canais * if (entrega16) 2 else 4).order(ByteOrder.nativeOrder())

        init {
            for (i in 0 until total) for (c in 0 until canais) {
                val x = som(c, i.toDouble() / taxa)
                if (entrega16) b.putShort((x * 32767).toInt().toShort()) else b.putFloat(x.toFloat())
            }
            b.flip()
        }

        val quadro = canais * if (entrega16) 2 else 4

        fun pedacos(): List<Pedaco> =
            (0 until total step quadros).map { q ->
                val n = minOf(quadros, total - q)
                Pedaco(q / quadros, q * quadro, n * quadro, inicioUs + q * 1_000_000L / taxa, 0, avisaOFim && q + n >= total)
            }
    }

    private class Saida(val medida: String?, val soou: ByteArray, val formatos: List<Int>, val acoes: List<Acao>, val estouros: Int, val presosNoMeio: Int)

    /** Toca `f` como o player faz: aviso de formato, pedaço, pedaço. Sem a proteção, o que o decodificador diz vale. */
    private fun tocar(f: Faixa, protegido: Boolean = true, pedacos: List<Pedaco> = f.pedacos(), pularNo: Int = -1): Saida {
        val fila0 = ArrayDeque<Pedaco>().apply { add(Pedaco(INFO_OUTPUT_FORMAT_CHANGED)); addAll(pedacos) }
        val acoes = mutableListOf<Acao>()
        var ms = 0L
        val fila = FilaConferida({ fila0.removeFirstOrNull() ?: Pedaco(INFO_TRY_AGAIN_LATER) }, { f.b.duplicate() }, { ms }, { acoes.add(it) })
        val m = MedidaDoSom()
        var medida: String? = null
        val formatos = mutableListOf<Int>()
        val soou = java.io.ByteArrayOutputStream()
        var estouros = 0
        var voltas = 0
        var vazias = 0
        while (vazias < 100) {
            if (voltas++ == pularNo) {
                fila.esvaziar()
                m.zerar()
            }
            val p = if (protegido) fila.proximo { fila.formato("dito", f.dizFloat, f.taxa, f.canais) } else fila0.removeFirstOrNull() ?: Pedaco(INFO_TRY_AGAIN_LATER)
            if (p.indice == INFO_TRY_AGAIN_LATER) {
                vazias++
                ms += 10
                continue
            }
            if (p.indice == INFO_OUTPUT_FORMAT_CHANGED) {
                val cod = if (f.dizFloat && !fila.aviso.le16) C.ENCODING_PCM_FLOAT else C.ENCODING_PCM_16BIT
                formatos.add(cod)
                m.comecar(cod, f.canais, f.taxa)
                continue
            }
            val d = f.b.duplicate().order(ByteOrder.nativeOrder()).apply { limit(p.inicio + p.bytes); position(p.inicio) }.slice().order(ByteOrder.nativeOrder())
            m.somar(d, p.us)?.let { medida = it }
            if (formatos.last() == C.ENCODING_PCM_FLOAT) d.duplicate().order(ByteOrder.nativeOrder()).asFloatBuffer().let { while (it.hasRemaining()) if (!(abs(it.get()) <= 1f)) estouros++ }
            ByteArray(d.remaining()).also { d.get(it); soou.write(it) }
        }
        return Saida(medida, soou.toByteArray(), formatos, acoes, estouros, fila0.size)
    }

    private fun Faixa.bytes() = ByteArray(b.limit()).also { b.duplicate().get(it) }

    private fun conferirCorrigida(f: Faixa, nome: String = "") {
        val s = tocar(f)
        assertEquals("$nome: nada estoura, nem no primeiro instante", 0, s.estouros)
        assertEquals(nome, C.ENCODING_PCM_16BIT, s.formatos.last())
        assertEquals(nome, listOf(Acao.LIDO_COMO_16), s.acoes)
        assertTrue("$nome: todo o som, na ordem", f.bytes().contentEquals(s.soou))
    }

    private fun conferirIntacta(f: Faixa, nome: String = "") {
        val s = tocar(f)
        assertEquals("$nome: ninguém mexe no que está certo", emptyList<Acao>(), s.acoes)
        assertEquals(nome, 1, s.formatos.size)
        assertTrue("$nome: todo o som, na ordem", f.bytes().contentEquals(s.soou))
    }

    @Test
    fun semAProtecaoSaoOsNumerosDoRelato() {
        val s = tocar(Faixa(), protegido = false)
        assertTrue(s.medida, "duração 50%" in s.medida!!)
        assertTrue(s.medida, Regex("inválidas (\\d+)").find(s.medida)!!.groupValues[1].toInt() > 20_000)
        assertTrue(s.estouros > 20_000)
    }

    @Test
    fun comAProtecaoSaiCerto() {
        assertEquals("pico 0.500, no teto 0, inválidas 0, duração 100%, 440 Hz", tocar(Faixa()).medida)
        conferirCorrigida(Faixa())
    }

    @Test
    fun taxasECanais() {
        for (taxa in listOf(8_000, 22_050, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000)) for (canais in listOf(1, 2, 6, 8)) {
            conferirCorrigida(Faixa(taxa, canais, 1.6), "mente $taxa/$canais")
            conferirIntacta(Faixa(taxa, canais, 1.6, entrega16 = false), "float $taxa/$canais")
            conferirIntacta(Faixa(taxa, canais, 1.6, dizFloat = false), "16 bits $taxa/$canais")
        }
    }

    @Test
    fun faixasCurtas() {
        for (seg in listOf(.005, .02, .09, .1, .2)) for (fim in listOf(true, false)) {
            conferirCorrigida(Faixa(seg = seg, avisaOFim = fim), "$seg s, avisa o fim: $fim")
            conferirIntacta(Faixa(seg = seg, avisaOFim = fim, entrega16 = false), "float, $seg s, avisa o fim: $fim")
        }
    }

    @Test
    fun ruidoBaixinhoEVolumeAlto() {
        // o chiado de 1 bit antes da música, e a música no teto
        val r = java.util.Random(1)
        conferirCorrigida(Faixa(som = { _, _ -> (r.nextInt(3) - 1) / 32767.0 }), "chiado")
        conferirCorrigida(Faixa(som = { _, t -> (3 * sin(2 * PI * 60 * t)).coerceIn(-1.0, 1.0) }), "no teto")
        conferirIntacta(Faixa(entrega16 = false, som = { _, _ -> r.nextGaussian() / 8_388_608 }), "chiado em 24 bits")
        conferirIntacta(Faixa(entrega16 = false, som = { _, t -> 4 * sin(2 * PI * 60 * t) }), "float acima do máximo")
    }

    @Test
    fun umCanalMudo() {
        conferirCorrigida(Faixa(som = { c, t -> if (c == 0) .5 * sin(2 * PI * 440 * t) else 0.0 }), "só o esquerdo")
        conferirCorrigida(Faixa(som = { c, t -> if (c == 1) .5 * sin(2 * PI * 440 * t) else 0.0 }), "só o direito")
        conferirIntacta(Faixa(entrega16 = false, som = { c, t -> if (c == 0) .5 * sin(2 * PI * 440 * t) else 0.0 }), "float, só o esquerdo")
    }

    /** O silêncio só se denuncia pelo tempo; a música que vem depois não pode estourar. */
    @Test
    fun silencioAntesDaMusica() {
        val f = Faixa(som = { _, t -> if (t < 1.501) 0.0 else .5 * sin(2 * PI * 440 * t) })
        val s = tocar(f)
        assertEquals(0, s.estouros)
        assertEquals(listOf(Acao.LIDO_COMO_16), s.acoes)
        assertTrue(f.bytes().contentEquals(s.soou))
        conferirIntacta(Faixa(entrega16 = false, som = { _, t -> if (t < 1.501) 0.0 else .5 * sin(2 * PI * 440 * t) }))
        conferirIntacta(Faixa(entrega16 = false, som = { _, _ -> 0.0 }))
        // a cauda de um codec com perda, que some aos poucos até números minúsculos
        conferirIntacta(Faixa(entrega16 = false, som = { _, t -> .5 * sin(2 * PI * 440 * t) * Math.pow(10.0, -20 * t) }))
    }

    /** O MP3 joga fora o começo do primeiro quadro: meio pedaço, no tempo de um inteiro, não é 16 bits. */
    @Test
    fun comecoCortadoEFuroNoTempo() {
        for (mudo in listOf(false, true)) {
            val f = Faixa(entrega16 = false, som = { _, t -> if (mudo) 0.0 else .5 * sin(2 * PI * 440 * t) })
            val p = f.pedacos().toMutableList()
            p[0] = p[0].let { Pedaco(it.indice, it.bytes / 2, it.bytes / 2, it.us) }
            assertEquals(emptyList<Acao>(), tocar(f, pedacos = p).acoes)
            val furo = f.pedacos().map { if (it.indice < 5) it else Pedaco(it.indice, it.inicio, it.bytes, it.us + 500_000) }
            assertEquals(emptyList<Acao>(), tocar(f, pedacos = furo).acoes)
        }
    }

    /** Um arquivo estragado, em float de verdade: o tempo confere, então não vira 16 bits. */
    @Test
    fun floatEstragadoNaoVira16() {
        val s = tocar(Faixa(entrega16 = false, som = { _, _ -> Double.NaN }))
        assertEquals(listOf(Acao.NAO_MEXEU), s.acoes)
        assertEquals(1, s.formatos.size)
    }

    @Test
    fun puloNoMeio() {
        // antes do primeiro som, com o aviso ainda por dar, e mais tarde
        for (n in 0..12) {
            val f = Faixa()
            val s = tocar(f, pularNo = n)
            assertEquals("pulo na volta $n", 0, s.estouros)
            assertEquals("pulo na volta $n", C.ENCODING_PCM_16BIT, s.formatos.last())
        }
    }

    /** O mesmo decodificador segue de uma faixa para outra e passa a entregar float de verdade (ou o contrário). */
    @Test
    fun aVerdadeMudaNoMeioSemNovoAviso() {
        for (primeiro16 in listOf(true, false)) {
            val a = Faixa(entrega16 = primeiro16, seg = .5)
            val b = Faixa(entrega16 = !primeiro16, seg = 2.0)
            val dados = mutableListOf<Pair<Pedaco, Faixa>>()
            for (f in listOf(a, b)) for (p in f.pedacos()) dados.add(Pedaco(dados.size, p.inicio, p.bytes, 1_000_000L + (if (f === b) 500_000 else 0) + p.us - f.inicioUs) to f)
            val fonte = ArrayDeque<Pedaco>().apply { add(Pedaco(INFO_OUTPUT_FORMAT_CHANGED)); addAll(dados.map { it.first }) }
            val fila = FilaConferida({ fonte.removeFirstOrNull() ?: Pedaco(INFO_TRY_AGAIN_LATER) }, { dados[it.indice].second.b.duplicate() }, { 0L }, {})
            while (true) {
                val p = fila.proximo { fila.formato(null, true, 44_100, 2) }
                if (p.indice == INFO_TRY_AGAIN_LATER) break
                if (p.indice >= 0) assertEquals("pedaço ${p.indice}", dados[p.indice].second.entrega16, fila.aviso.le16)
            }
        }
    }

    @Test
    fun soSePedeFloatQuandoHaGanho() {
        assertFalse(querFloat(C.ENCODING_PCM_16BIT) { false })
        assertTrue(querFloat(C.ENCODING_PCM_24BIT) { false })
        assertTrue(querFloat(C.ENCODING_PCM_32BIT) { false })
        assertTrue("um formato com perda não diz quantos bits tem", querFloat(androidx.media3.common.Format.NO_VALUE) { false })
        assertTrue("com o DAC, como sempre foi", querFloat(C.ENCODING_PCM_16BIT) { true })
    }
}
