package app.audiophile

/** A fila como vai para o disco: o que muda só quando a pessoa mexe nela. */
data class FilaGuardada(val caminhos: List<String>, val original: List<String>, val embaralhado: Boolean, val repetir: Int)

/** Onde a música está. `fila` diz de qual gravação da fila é esta posição. */
data class Posicao(val fila: Long, val indice: Int, val ms: Long)

/**
 * Separa o que é grande e raro (a fila, centenas de KB numa playlist grande) do que é pequeno e frequente (a posição,
 * a cada 4 s tocando). `numero`: o da última fila gravada, de antes de o app abrir.
 */
class GravadorDaFila(private var numero: Long, private val gravarFila: (FilaGuardada, Posicao) -> Unit, private val gravarPosicao: (Posicao) -> Unit) {
    private var fila: FilaGuardada? = null
    private var posicao: Posicao? = null

    /** A fila vai com a posição dela, na mesma gravação: um app morto entre as duas não fica com uma sem a outra. */
    fun guardar(f: FilaGuardada, indice: Int, ms: Long) {
        if (f != fila) {
            fila = f
            val p = Posicao(++numero, indice, ms)
            posicao = p
            gravarFila(f, p)
            return
        }
        val p = Posicao(numero, indice, ms)
        if (p == posicao) return
        posicao = p
        gravarPosicao(p)
    }
}

/** A posição solta só vale para a fila em que ela foi medida; senão, a que foi gravada junto com a fila. */
fun posicaoParaRetomar(daFila: Posicao, solta: Posicao?): Posicao = solta?.takeIf { it.fila == daFila.fila } ?: daFila
