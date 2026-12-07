package app.audiophile

import android.content.Context
import android.os.Environment
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.audiophile_nucleo.AlbumInfo
import uniffi.audiophile_nucleo.ArtistaInfo
import uniffi.audiophile_nucleo.Biblioteca
import uniffi.audiophile_nucleo.ColecaoInfo
import uniffi.audiophile_nucleo.FaixaInfo
import uniffi.audiophile_nucleo.FaseVarredura
import uniffi.audiophile_nucleo.OuvinteVarredura
import uniffi.audiophile_nucleo.abrirBiblioteca

/** A coleção do núcleo (um lote) mais os índices que as telas usam. */
class Colecao(val info: ColecaoInfo, recentesCaminhos: List<String>) {
    val faixas: List<FaixaInfo> get() = info.faixas
    val albuns: List<AlbumInfo> get() = info.albuns
    val artistas: List<ArtistaInfo> get() = info.artistas
    val vazia: Boolean get() = info.faixas.isEmpty()

    val porCaminho: Map<String, Int> by lazy { info.faixas.withIndex().associate { it.value.caminho to it.index } }

    /** Artista de álbum → índice em `artistas`. */
    val artistaPorNome: Map<String, Int> by lazy { info.artistas.withIndex().associate { it.value.nome to it.index } }

    /** Álbuns das últimas faixas tocadas, do mais recente, sem repetir. */
    val albunsRecentes: List<Int> by lazy {
        recentesCaminhos.mapNotNull { porCaminho[it] }.map { info.faixas[it].album.toInt() }.distinct()
    }
    val albunsNovos: List<Int> by lazy { info.albuns.indices.sortedByDescending { info.albuns[it].adicionado } }
    val albunsMaisTocados: List<Int> by lazy {
        info.albuns.indices.filter { info.albuns[it].tocadas > 0u }.sortedByDescending { info.albuns[it].tocadas }
    }

    /** Tocados com gosto, mas há mais de 30 dias: "para redescobrir". */
    val albunsEsquecidos: List<Int> by lazy {
        val limite = System.currentTimeMillis() / 1000 - 30L * 86400
        info.albuns.indices
            .filter { info.albuns[it].tocadas >= 2u && info.albuns[it].tocadoEm in 1 until limite }
            .sortedByDescending { info.albuns[it].tocadas }
    }
    val albunsHiRes: List<Int> by lazy { info.albuns.indices.filter { info.albuns[it].hiRes } }
    val artistasPrincipais: List<Int> by lazy { info.artistas.indices.sortedByDescending { info.artistas[it].faixas.size } }
    val amadas: List<Int> by lazy { info.faixas.indices.filter { info.faixas[it].amada } }
    val duracaoTotalMs: Long by lazy { info.faixas.sumOf { it.duracaoMs.toLong() } }

    fun capaDoArtista(a: ArtistaInfo): String? = a.albuns.firstNotNullOfOrNull { info.albuns[it.toInt()].capa }

    /** Faixas de um álbum, na ordem do disco. */
    fun faixasDoAlbum(i: Int): List<Int> = info.albuns[i].faixas.map { it.toInt() }

    /** As faixas mais tocadas de um artista (os "Populares"). */
    fun populares(a: ArtistaInfo, n: Int): List<Int> =
        a.faixas.map { it.toInt() }.sortedWith(compareByDescending<Int> { info.faixas[it].tocadas }.thenBy { it }).take(n)
}

data class Varredura(val fase: FaseVarredura, val feitos: Int, val total: Int)

/** O estado do app: dura o processo inteiro (a Activity vai e volta, a música não para). */
class Estado(private val ctx: Context) {
    val escopo = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    val bib: Biblioteca? =
        runCatching { abrirBiblioteca(ctx.filesDir.absolutePath) }.onFailure { Log.e("audiophile", "biblioteca", it) }.getOrNull()
    var colecao by mutableStateOf<Colecao?>(null)
        private set
    var varredura by mutableStateOf<Varredura?>(null)
        private set
    var permissao by mutableStateOf(false)

    /** A Activity liga isto ao pedido de permissão do sistema. */
    var pedirPermissao: () -> Unit = {}
    val tocador = Tocador(this)

    private val prefs = ctx.getSharedPreferences("audiophile", Context.MODE_PRIVATE)

    /** As pastas varridas. Por enquanto a Música do aparelho; a escolha de pastas vem na R6.3. */
    fun pastas(): List<String> =
        prefs.getStringSet("pastas", null)?.toList()
            ?: listOf(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_MUSIC).absolutePath)

    init {
        recarregar()
    }

    fun recarregar() {
        val b = bib ?: return
        escopo.launch {
            val c = withContext(Dispatchers.IO) { runCatching { Colecao(b.colecao(), b.recentes(40u)) }.getOrNull() }
            if (c != null) colecao = c
        }
    }

    fun varrer() {
        val b = bib ?: return
        if (varredura != null) return
        varredura = Varredura(FaseVarredura.LISTANDO, 0, 0)
        escopo.launch {
            val ouvinte =
                object : OuvinteVarredura {
                    override fun andamento(fase: FaseVarredura, feitos: UInt, total: UInt) {
                        escopo.launch { if (varredura != null) varredura = Varredura(fase, feitos.toInt(), total.toInt()) }
                    }
                }
            val r = withContext(Dispatchers.IO) { runCatching { b.varrer(pastas(), ouvinte) } }
            r.onFailure { Log.e("audiophile", "varredura", it) }
            r.onSuccess { Log.i("audiophile", "varredura: ${it.encontrados} faixas, ${it.novos} novas, ${it.ms} ms") }
            varredura = null
            recarregar()
        }
    }

    fun amar(caminhos: List<String>, amada: Boolean) {
        val b = bib ?: return
        escopo.launch {
            withContext(Dispatchers.IO) { runCatching { b.amar(caminhos, amada) } }
            recarregar()
        }
    }

    fun caminhoCapa(hash: String, grande: Boolean): String? = bib?.caminhoCapa(hash, grande)
}
