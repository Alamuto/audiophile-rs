package app.audiophile

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/**
 * Os passos do tutorial no celular: a mesma história do PC (a música chega, e toca). O que fica baixado e o uso fora de
 * casa viraram dicas da primeira visita à tela do PC.
 */
enum class PassoGuia {
    Parear,
    Receber,
}

/** O que o app viu, com o PC de agora. A regra não olha mais nada. */
data class FatosGuia(
    val pareado: Boolean = false,
    val permitido: Boolean = false,
    val recebeu: Boolean = false,
    /** A pessoa deixou para quando o PC tiver música (um PC novo, sem nada, não pode travar o passo). */
    val adiou: Boolean = false,
    /** A pessoa disse que não tem o Audiophile no PC: o app só toca a música do aparelho, e não há o que ensinar. */
    val semPc: Boolean = false,
    val conviteEm: Long = 0,
    val lembreteVisto: Boolean = false,
) {
    fun feito(p: PassoGuia): Boolean =
        when (p) {
            PassoGuia.Parear -> semPc || pareado && permitido
            PassoGuia.Receber -> semPc || pareado && (recebeu || adiou)
        }

    val completo: Boolean get() = PassoGuia.entries.all { feito(it) }

    /** O primeiro por fazer. */
    val proximo: PassoGuia? get() = PassoGuia.entries.firstOrNull { !feito(it) }

    /** Um lembrete só, alguns dias depois do convite. */
    fun lembrar(agoraS: Long): Boolean = !lembreteVisto && !completo && conviteEm > 0 && agoraS - conviteEm >= DIAS_LEMBRETE * 86_400

    companion object {
        const val DIAS_LEMBRETE = 3L
    }
}

/**
 * O tutorial (AFAZERES §4), na versão curta do celular. Cada prova fica guardada com a chave do PC que a deu:
 * trocando de PC, o passo volta a esperar.
 */
object Guia {
    /** O lembrete apareceu nesta sessão: fica até a pessoa responder. */
    var lembrete by mutableStateOf(false)

    private val chave: String get() = estado.pc.info?.chave.orEmpty()

    fun fatos(): FatosGuia {
        val p = estado.prefs
        val k = chave
        val prova = { v: String -> k.isNotEmpty() && v == k }
        val sync = estado.pastaSync + "/"
        // quem já sincronizava antes do tutorial tem a música na pasta
        val recebeu = prova(p.guiaRecebeu) || estado.colecao?.faixas?.any { it.caminho.startsWith(sync) } == true
        return FatosGuia(
            pareado = estado.pc.pareado,
            // só recebe quem foi permitido; se o PC tirou o acesso, as provas antigas não valem
            permitido = when (estado.pc.ligacao) {
                Ligacao.Ok -> true
                Ligacao.Revogado, Ligacao.Pendente -> false
                else -> prova(p.guiaPermitiu) || recebeu
            },
            recebeu = recebeu,
            adiou = prova(p.guiaReceberDepois),
            semPc = p.guiaSemPc && !estado.pc.pareado,
            conviteEm = p.guiaConviteEm,
            lembreteVisto = p.guiaLembreteVisto,
        )
    }

    private fun agora() = System.currentTimeMillis() / 1000

    /** O convite foi mostrado (ou o app é de antes do tutorial): o lembrete conta a partir daqui. */
    fun convidado() {
        if (estado.prefs.guiaConviteEm == 0L) estado.prefs.guiaConviteEm = agora()
    }

    fun aberto() {
        lembrete = false
        estado.prefs.guiaLembreteVisto = true
    }

    /** Chamado quando o Início aparece: marca como visto já, para não voltar na próxima abertura. */
    fun talvezLembrar() {
        if (!lembrete && fatos().lembrar(agora())) {
            estado.prefs.guiaLembreteVisto = true
            lembrete = true
        }
    }

    /** O PC respondeu e este aparelho está permitido. */
    @Suppress("UNUSED_PARAMETER")
    fun falou(ctx: Context) {
        val k = chave
        if (k.isEmpty()) return
        if (estado.prefs.guiaPermitiu != k) estado.prefs.guiaPermitiu = k
    }

    /** "Não tenho o Audiophile no PC": o tutorial termina (pareando depois, ele volta a valer). */
    fun semPc() {
        estado.prefs.guiaSemPc = true
    }

    /** A dica da primeira visita a uma tela já apareceu? Marca na primeira vez que se pergunta. */
    fun dicaNova(chave: String): Boolean {
        val vistas = estado.prefs.guiaDicas.split(',').filter { it.isNotEmpty() }
        if (chave in vistas) return false
        estado.prefs.guiaDicas = (vistas + chave).joinToString(",")
        return true
    }

    private val extensoes = setOf("opus", "mp3", "m4a", "flac", "ogg", "wav", "aac", "aif", "aiff")

    /** Há uma música na pasta que o PC preenche? Para na primeira. */
    fun temMusica(pasta: String): Boolean = java.io.File(pasta).walkTopDown().any { it.isFile && it.extension.lowercase() in extensoes }

    /** Uma sincronização foi até o fim e há música do PC neste aparelho. */
    fun recebeu() {
        if (chave.isNotEmpty()) estado.prefs.guiaRecebeu = chave
    }

    /** O PC ainda não tem música: o passo fica para depois, sem travar o tutorial. */
    fun adiarReceber() {
        if (chave.isNotEmpty()) estado.prefs.guiaReceberDepois = chave
    }

    /** Pelos dados móveis, sem Wi-Fi nem cabo. */
    fun redeMovel(ctx: Context): Boolean {
        val cm = ctx.getSystemService(ConnectivityManager::class.java)
        val n = cm?.getNetworkCapabilities(cm.activeNetwork) ?: return false
        return n.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) &&
            !n.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) &&
            !n.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)
    }
}
