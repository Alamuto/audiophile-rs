package app.audiophile

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap

/**
 * R7.12: idiomas. O português fica no código (`tr("Completar o álbum")`); a tradução vem dos mesmos
 * catálogos Fluent do computador, pelo núcleo. Variáveis: `trf("Pedido ao PC: {consulta}", "consulta" to c)`.
 * `trChave` só marca uma frase para o catálogo (valor que também é comparado): traduza ao mostrar.
 */
object Idioma {
    private val cache = ConcurrentHashMap<String, String>()

    /** Estado do Compose: quem chama `tr` ao desenhar se redesenha quando o idioma muda. */
    var atual by mutableStateOf("pt-BR")
        private set

    /** "sistema" segue o aparelho. */
    fun definir(codigo: String) {
        val alvo = if (codigo.isBlank() || codigo == "sistema") Locale.getDefault().toLanguageTag() else codigo
        val novo = runCatching { uniffi.audiophile_nucleo.definirIdioma(alvo) }.getOrDefault("pt-BR")
        cache.clear()
        atual = novo
    }

    /** Código e nome no próprio idioma. */
    fun oferecidos(): List<Pair<String, String>> =
        runCatching { uniffi.audiophile_nucleo.idiomas() }.getOrDefault(emptyList()).map { it.substringBefore('\t') to it.substringAfter('\t') }

    fun traduzir(pt: String): String =
        if (atual == "pt-BR") pt else cache.getOrPut(pt) { runCatching { uniffi.audiophile_nucleo.traduzir(pt) }.getOrDefault(pt) }
}

/** O nome de um idioma para a escolha: no próprio idioma; "sistema" diz qual o aparelho deu. */
fun nomeIdioma(codigo: String): String {
    val nomes = Idioma.oferecidos().toMap()
    if (codigo.isBlank() || codigo == "sistema") {
        val doAparelho = nomes.entries.firstOrNull { Locale.getDefault().language == it.key.substringBefore('-') }?.value ?: nomes["pt-BR"] ?: "Português"
        return trf("Do sistema ({a0})", "a0" to doAparelho)
    }
    return nomes[codigo] ?: codigo
}

fun tr(pt: String): String = Idioma.traduzir(pt)

fun trf(pt: String, vararg args: Pair<String, Any?>): String {
    var s = Idioma.traduzir(pt)
    for ((k, v) in args) s = s.replace("{$k}", v.toString())
    return s
}

fun trChave(pt: String): String = pt
