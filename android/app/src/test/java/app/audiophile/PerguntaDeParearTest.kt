package app.audiophile

import org.junit.Assert.assertEquals
import org.junit.Test

class PerguntaDeParearTest {
    private val meu = "chave-do-meu-pc"
    private val outro = "chave-de-outro-pc"

    @Test
    fun `link de fora nunca pareia sem perguntar`() {
        for (atual in listOf(null, meu, outro)) {
            assert(perguntaDeParear(OrigemDoConvite.Link, meu, atual) != PerguntaDeParear.Nenhuma) { "atual=$atual" }
        }
    }

    @Test
    fun `sem PC pareado, so o QR lido no app segue direto`() {
        val diretos = OrigemDoConvite.entries.filter { perguntaDeParear(it, meu, null) == PerguntaDeParear.Nenhuma }
        assertEquals(listOf(OrigemDoConvite.Qr), diretos)
    }

    @Test
    fun `trocar de PC pede os dois sins, venha de onde vier`() {
        for (o in OrigemDoConvite.entries) assertEquals(PerguntaDeParear.TrocarDePc, perguntaDeParear(o, outro, meu))
    }

    @Test
    fun `parear de novo com o mesmo PC nao fala em trocar`() {
        for (o in OrigemDoConvite.entries) assertEquals(PerguntaDeParear.Parear, perguntaDeParear(o, meu, meu))
    }
}
