package app.audiophile

/**
 * Uma lista que o PC guarda e o celular espelha, lida inteira ou item por item. As leituras correm juntas e voltam em
 * qualquer ordem. Cada uma ganha um número ao começar, e só se decide onde o item entra depois de ela voltar: uma
 * resposta velha não desfaz uma mais nova, e um id nunca aparece duas vezes.
 */
class ListaDoPc<T>(private val idDe: (T) -> String, private val mudou: (List<T>) -> Unit) {
    private var itens: List<T> = emptyList()
    private var ultima = 0L

    /** A leitura de que a lista inteira veio, e a de cada item lido depois dela. */
    private var daLista = 0L
    private val doItem = HashMap<String, Long>()

    @Synchronized private fun comecar(): Long = ++ultima

    /** Lê um item e o põe no lugar dele; um que a lista não tem entra no começo. Devolve o que veio. */
    suspend fun atualizar(id: String, ler: suspend () -> T?): T? {
        val n = comecar()
        val novo = ler() ?: return null
        if (id.isNotEmpty() && idDe(novo) == id) por(n, id, novo)
        return novo
    }

    /** Lê a lista inteira. `null`: não deu, e fica a que estava. */
    suspend fun recarregar(ler: suspend () -> List<T>?) {
        val n = comecar()
        trocar(n, ler() ?: return)
    }

    /** Outro PC, ou nenhum: o que ainda estiver a caminho também não vale. */
    fun esvaziar() = trocar(comecar(), emptyList())

    @Synchronized
    private fun por(n: Long, id: String, novo: T) {
        if (n < daLista || n < (doItem[id] ?: 0L)) return
        doItem[id] = n
        val k = itens.indexOfFirst { idDe(it) == id }
        publicar(if (k >= 0) itens.toMutableList().also { it[k] = novo } else listOf(novo) + itens)
    }

    @Synchronized
    private fun trocar(n: Long, lidos: List<T>) {
        if (n < daLista) return
        daLista = n
        doItem.values.removeAll { it < n }
        // o que se leu sozinho depois de esta leitura começar é mais novo que ela
        val novos = itens.filter { idDe(it) in doItem }.associateBy(idDe)
        val v = lidos.semRepetir(idDe)
        val tem = v.mapTo(HashSet(), idDe)
        publicar(novos.filterKeys { it !in tem }.values + v.map { novos[idDe(it)] ?: it })
    }

    private fun publicar(v: List<T>) {
        itens = v
        mudou(v)
    }
}

/** O que vem do PC para uma lista na tela, sem id vazio nem repetido: dois itens com a mesma chave derrubam o app. */
fun <T> List<T>.semRepetir(id: (T) -> String): List<T> = filter { id(it).isNotEmpty() }.distinctBy(id)
