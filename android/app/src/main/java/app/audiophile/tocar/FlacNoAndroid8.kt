package app.audiophile.tocar

import android.os.Handler
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.decoder.CryptoConfig
import androidx.media3.decoder.DecoderException
import androidx.media3.decoder.DecoderInputBuffer
import androidx.media3.decoder.SimpleDecoder
import androidx.media3.decoder.SimpleDecoderOutputBuffer
import androidx.media3.exoplayer.audio.AudioRendererEventListener
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DecoderAudioRenderer
import app.audiophile.Registro
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** O que o começo do arquivo (STREAMINFO) diz do som. */
class InfoDoFlac(val taxa: Int, val canais: Int, val bits: Int, val maiorBloco: Int)

/** Lê o "fLaC" + STREAMINFO. `null`: não é isso, ou é um FLAC que não sei ler (32 bits). */
fun infoDoFlac(b: ByteArray): InfoDoFlac? {
    if (b.size < 42 || b[0] != 'f'.code.toByte() || b[1] != 'L'.code.toByte() || b[2] != 'a'.code.toByte() || b[3] != 'C'.code.toByte()) return null
    fun u(i: Int) = b[i].toInt() and 0xff
    val bits = ((u(20) and 1) shl 4 or (u(21) shr 4)) + 1
    val i = InfoDoFlac(taxa = u(18) shl 12 or (u(19) shl 4) or (u(20) shr 4), canais = (u(20) shr 1 and 7) + 1, bits = bits, maiorBloco = u(10) shl 8 or u(11))
    return i.takeIf { it.taxa > 0 && it.bits in 8..24 && it.maiorBloco >= 16 }
}

class FlacEstragado(m: String) : DecoderException(m)

/**
 * O FLAC em Kotlin, quadro a quadro. Só para o Android 8.0 (API 26), que não traz decodificador de FLAC: sem isto a faixa
 * "toca" muda, com o relógio andando.
 */
class DecodificadorFlac(private val info: InfoDoFlac) {
    private var b = ByteArray(0)
    private var fim = 0
    private var em = 0
    private var cache = 0L // os bits lidos e ainda não usados, encostados à esquerda
    private var tem = 0
    private val som = Array(info.canais) { IntArray(info.maiorBloco) }
    private val coef = IntArray(32)

    /** Quantas amostras por canal o último [quadro] deu; estão em [canal]. */
    var amostras = 0
        private set

    fun canal(c: Int): IntArray = som[c]

    private fun encher() {
        while (tem <= 56 && em < fim) {
            cache = cache or ((b[em++].toLong() and 0xff) shl (56 - tem))
            tem += 8
        }
    }

    private fun gastar(n: Int) {
        if (n > tem) throw FlacEstragado("quadro cortado")
        cache = if (n == 64) 0 else cache shl n
        tem -= n
    }

    private fun bits(n: Int): Int {
        if (n == 0) return 0
        if (tem < n) encher()
        val v = (cache ushr (64 - n)).toInt()
        gastar(n)
        return v
    }

    private fun comSinal(n: Int): Int {
        if (n == 0) return 0
        if (tem < n) encher()
        val v = (cache shr (64 - n)).toInt()
        gastar(n)
        return v
    }

    private fun zeros(): Int {
        var n = 0
        while (true) {
            if (tem == 0) encher()
            if (tem == 0) throw FlacEstragado("quadro cortado")
            val z = java.lang.Long.numberOfLeadingZeros(cache)
            if (z < tem) {
                gastar(z + 1)
                return n + z
            }
            n += tem
            cache = 0
            tem = 0
        }
    }

    /** Lê o quadro que começa em [de] e devolve onde ele acaba. */
    fun quadro(dados: ByteArray, de: Int, ate: Int): Int {
        b = dados
        em = de
        fim = ate
        cache = 0
        tem = 0
        if (bits(15) != 0x7ffc) throw FlacEstragado("sem a marca do quadro")
        bits(1)
        val (qualBloco, qualTaxa, qualCanais, qualBits) = listOf(bits(4), bits(4), bits(4), bits(3))
        bits(1)
        // o número do quadro, como em UTF-8
        var v = bits(8)
        while (v and 0xc0 == 0xc0) {
            bits(8)
            v = v shl 1 and 0xff
        }
        amostras =
            when (qualBloco) {
                0 -> throw FlacEstragado("bloco sem tamanho")
                1 -> 192
                in 2..5 -> 576 shl (qualBloco - 2)
                6 -> bits(8) + 1
                7 -> bits(16) + 1
                else -> 256 shl (qualBloco - 8)
            }
        if (qualTaxa == 12) bits(8) else if (qualTaxa == 13 || qualTaxa == 14) bits(16)
        bits(8) // CRC-8
        val canais = if (qualCanais < 8) qualCanais + 1 else 2
        val fundo = intArrayOf(info.bits, 8, 12, -1, 16, 20, 24, 32)[qualBits]
        if (canais != info.canais || qualCanais > 10 || fundo != info.bits) throw FlacEstragado("formato mudou no meio")
        if (amostras > info.maiorBloco) throw FlacEstragado("bloco maior que o dito")
        for (c in 0 until canais) {
            val lado = qualCanais == 8 && c == 1 || qualCanais == 9 && c == 0 || qualCanais == 10 && c == 1
            umCanal(som[c], if (lado) fundo + 1 else fundo)
        }
        juntar(qualCanais)
        gastar(tem and 7)
        bits(16) // CRC-16
        return em - tem / 8
    }

    private fun juntar(como: Int) {
        if (como < 8) return
        val (x, y) = som[0] to som[1]
        for (i in 0 until amostras) {
            when (como) {
                8 -> y[i] = x[i] - y[i]
                9 -> x[i] += y[i]
                else -> {
                    val m = x[i] shl 1 or (y[i] and 1)
                    val l = y[i]
                    x[i] = (m + l) shr 1
                    y[i] = (m - l) shr 1
                }
            }
        }
    }

    private fun umCanal(s: IntArray, fundoDoCanal: Int) {
        bits(1)
        val tipo = bits(6)
        val sobra = if (bits(1) == 1) zeros() + 1 else 0
        val fundo = fundoDoCanal - sobra
        if (fundo < 1) throw FlacEstragado("bits de menos")
        when (tipo) {
            0 -> s.fill(comSinal(fundo), 0, amostras)
            1 -> for (i in 0 until amostras) s[i] = comSinal(fundo)
            in 8..12 -> {
                val ordem = tipo - 8
                comeco(s, ordem, fundo)
                previsaoFixa(s, ordem)
            }
            in 32..63 -> {
                val ordem = tipo - 31
                comeco(s, ordem, fundo, restos = false)
                val precisao = bits(4) + 1
                val desloca = comSinal(5)
                if (precisao == 16 || desloca < 0) throw FlacEstragado("previsão inválida")
                for (k in 0 until ordem) coef[k] = comSinal(precisao)
                restos(s, ordem)
                for (i in ordem until amostras) {
                    var t = 0L
                    for (k in 0 until ordem) t += coef[k].toLong() * s[i - 1 - k]
                    s[i] += (t shr desloca).toInt()
                }
            }
            else -> throw FlacEstragado("canal de tipo $tipo")
        }
        if (sobra > 0) for (i in 0 until amostras) s[i] = s[i] shl sobra
    }

    private fun comeco(s: IntArray, ordem: Int, fundo: Int, restos: Boolean = true) {
        if (ordem > amostras) throw FlacEstragado("bloco curto")
        for (i in 0 until ordem) s[i] = comSinal(fundo)
        if (restos) restos(s, ordem)
    }

    private fun previsaoFixa(s: IntArray, ordem: Int) {
        for (i in ordem until amostras) {
            s[i] +=
                when (ordem) {
                    0 -> 0
                    1 -> s[i - 1]
                    2 -> 2 * s[i - 1] - s[i - 2]
                    3 -> 3 * s[i - 1] - 3 * s[i - 2] + s[i - 3]
                    else -> 4 * s[i - 1] - 6 * s[i - 2] + 4 * s[i - 3] - s[i - 4]
                }
        }
    }

    private fun restos(s: IntArray, ordem: Int) {
        val largo = bits(2)
        if (largo > 1) throw FlacEstragado("restos de tipo $largo")
        val nBits = 4 + largo
        val partes = bits(4)
        val cada = amostras shr partes
        var i = ordem
        for (p in 0 until (1 shl partes)) {
            val ate = cada * (p + 1)
            if (ate < i) throw FlacEstragado("parte curta")
            val r = bits(nBits)
            if (r == (1 shl nBits) - 1) {
                val cru = bits(5)
                while (i < ate) s[i++] = comSinal(cru)
            } else {
                while (i < ate) {
                    val z = (zeros() shl r) or bits(r)
                    s[i++] = (z ushr 1) xor -(z and 1)
                }
            }
        }
    }
}

/** O decodificador, na forma que o Media3 pede. Até 16 bits sai em 16; acima, em float. */
@OptIn(UnstableApi::class)
class FlacDoMedia3(private val info: InfoDoFlac, maiorEntrada: Int) :
    SimpleDecoder<DecoderInputBuffer, SimpleDecoderOutputBuffer, FlacEstragado>(arrayOfNulls(4), arrayOfNulls(4)) {
    private val flac = DecodificadorFlac(info)
    private var entrada = ByteArray(0)
    private var avisou = false
    val codificacao = if (info.bits <= 16) C.ENCODING_PCM_16BIT else C.ENCODING_PCM_FLOAT
    val formato: Format = Format.Builder().setSampleMimeType(MimeTypes.AUDIO_RAW).setPcmEncoding(codificacao).setSampleRate(info.taxa).setChannelCount(info.canais).build()

    init {
        setInitialInputBufferSize(maiorEntrada)
    }

    override fun getName() = "audiophile.flac"

    override fun createInputBuffer() = DecoderInputBuffer(DecoderInputBuffer.BUFFER_REPLACEMENT_MODE_NORMAL)

    override fun createOutputBuffer() = SimpleDecoderOutputBuffer(this::releaseOutputBuffer)

    override fun createUnexpectedDecodeException(x: Throwable) = FlacEstragado(x.toString())

    override fun decode(e: DecoderInputBuffer, s: SimpleDecoderOutputBuffer, recomecou: Boolean): FlacEstragado? {
        val d = e.data ?: return FlacEstragado("sem dados")
        val n = d.remaining()
        if (entrada.size < n) entrada = ByteArray(n)
        d.get(entrada, 0, n)
        try {
            flac.quadro(entrada, 0, n)
        } catch (x: FlacEstragado) {
            // um quadro ruim é um buraco no som, não o fim da faixa
            if (!avisou) Registro.w("som.flac_estragado", x)
            avisou = true
            s.shouldBeSkipped = true
            return null
        }
        val largura = if (codificacao == C.ENCODING_PCM_16BIT) 2 else 4
        por(s.init(e.timeUs, flac.amostras * info.canais * largura).order(ByteOrder.nativeOrder()))
        return null
    }

    private fun por(o: ByteBuffer) {
        val c = info.canais
        val escala = 1f / (1 shl (info.bits - 1))
        val sobe = 16 - info.bits
        for (i in 0 until flac.amostras) {
            for (k in 0 until c) {
                val v = flac.canal(k)[i]
                if (sobe >= 0) o.putShort((v shl sobe).toShort()) else o.putFloat(v * escala)
            }
        }
        o.flip()
    }
}

@OptIn(UnstableApi::class)
class RenderizadorFlac(linha: Handler, ouvinte: AudioRendererEventListener, saida: AudioSink) : DecoderAudioRenderer<FlacDoMedia3>(linha, ouvinte, saida) {
    override fun getName() = "RenderizadorFlac"

    override fun supportsFormatInternal(f: Format): Int =
        when {
            f.sampleMimeType != MimeTypes.AUDIO_FLAC -> C.FORMAT_UNSUPPORTED_TYPE
            f.initializationData.firstOrNull()?.let(::infoDoFlac) == null -> C.FORMAT_UNSUPPORTED_SUBTYPE
            else -> C.FORMAT_HANDLED
        }

    override fun createDecoder(f: Format, c: CryptoConfig?): FlacDoMedia3 {
        val i = infoDoFlac(f.initializationData[0]) ?: throw FlacEstragado("sem o começo do arquivo")
        return FlacDoMedia3(i, if (f.maxInputSize > 0) f.maxInputSize else i.maiorBloco * i.canais * 4 + 64)
    }

    override fun getOutputFormat(d: FlacDoMedia3) = d.formato
}
