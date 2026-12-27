package app.audiophile.tocar

import java.security.MessageDigest
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

/** Cada FLAC traz o MD5 do som que guarda: se bate, saiu bit a bit igual. */
class FlacNoAndroid8Test {
    private fun ler(n: String) = javaClass.getResourceAsStream("/flac/$n.flac")!!.readBytes()

    /** Onde o som começa, depois dos blocos de informação. */
    private fun somEm(b: ByteArray): Int {
        var i = 4
        while (true) {
            val ultimo = b[i].toInt() and 0x80 != 0
            i += 4 + ((b[i + 1].toInt() and 0xff) shl 16 or ((b[i + 2].toInt() and 0xff) shl 8) or (b[i + 3].toInt() and 0xff))
            if (ultimo) return i
        }
    }

    @Test
    fun `sai bit a bit igual ao que foi guardado`() {
        for (n in listOf("16_estereo", "24_estereo", "16_mono", "silencio", "seis_canais", "chiado")) {
            val b = ler(n)
            val info = infoDoFlac(b)!!
            val d = DecodificadorFlac(info)
            val md5 = MessageDigest.getInstance("MD5")
            var i = somEm(b)
            var total = 0
            while (i < b.size) {
                i = d.quadro(b, i, b.size)
                total += d.amostras
                for (k in 0 until d.amostras) for (c in 0 until info.canais) for (o in 0 until (info.bits + 7) / 8) md5.update((d.canal(c)[k] shr (8 * o)).toByte())
            }
            assertArrayEquals("$n ($total amostras)", b.copyOfRange(26, 42), md5.digest())
        }
    }

    @Test
    fun `quadro cortado avisa em vez de inventar som`() {
        val b = ler("16_estereo")
        val de = somEm(b)
        assertThrows(FlacEstragado::class.java) { DecodificadorFlac(infoDoFlac(b)!!).quadro(b, de, de + 200) }
        assertThrows(FlacEstragado::class.java) { DecodificadorFlac(infoDoFlac(b)!!).quadro(b, 0, b.size) }
        assertEquals(null, infoDoFlac("RIFF".toByteArray() + ByteArray(60)))
    }
}
