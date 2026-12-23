package app.audiophile

/** O que decide se a conexão com o PC precisa ficar aberta. */
data class UsoDaConexao(
    val naFrente: Boolean,
    /** Uma rodada da sincronia em andamento. */
    val sincronizando: Boolean = false,
    /** O player está tocando (ou carregando) uma fila com música que só existe no PC. */
    val tocandoDoPc: Boolean = false,
    /** A música parou porque o PC sumiu, e continua sozinha quando ele voltar. */
    val esperandoPc: Boolean = false,
    /** Pareado há pouco: a pessoa foi ao PC apertar "Permitir". */
    val esperandoPermissao: Boolean = false,
)

const val SONO_MS = 60_000L
const val SONO_ESPERANDO_MS = 10 * 60_000L

/**
 * Daqui a quanto tempo fechar a conexão com o PC; `null`: fica aberta. Aberta, ela acorda o rádio a cada poucos
 * segundos (pulsos, relay), e sem rede o laço tenta de novo o dia todo. A sincronia de fundo é do WorkManager, que
 * abre a conexão dele quando chega a hora.
 */
fun quantoAteDormir(u: UsoDaConexao): Long? =
    when {
        u.naFrente || u.sincronizando || u.tocandoDoPc -> null
        u.esperandoPc || u.esperandoPermissao -> SONO_ESPERANDO_MS
        else -> SONO_MS
    }

/** Os estados de um pedido em que o PC ainda trabalha nele e o resultado chega logo. */
private val A_CAMINHO = setOf("novo", "buscando", "na_fila", "baixando", "verificando", "importando", "convertendo", "sincronizando")

/** Com a conexão fechada ninguém avisa que um pedido ficou pronto: há algum que vale ir ver daqui a pouco? */
fun haPedidoACaminho(estados: List<String>): Boolean = estados.any { it in A_CAMINHO }
