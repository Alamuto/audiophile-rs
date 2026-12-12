package app.audiophile

import android.content.Context
import android.database.ContentObserver
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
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
import uniffi.audiophile_nucleo.ConfigBiblioteca
import uniffi.audiophile_nucleo.FaixaInfo
import uniffi.audiophile_nucleo.FaseVarredura
import uniffi.audiophile_nucleo.OuvinteVarredura
import uniffi.audiophile_nucleo.PlaylistInfo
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
    /** Gêneros pelo total de reproduções das faixas deles. */
    val generosMaisOuvidos: List<Int> by lazy {
        info.generos.indices.map { g -> g to info.generos[g].faixas.sumOf { info.faixas[it.toInt()].tocadas.toLong() } }
            .filter { it.second > 0 }.sortedByDescending { it.second }.map { it.first }
    }
    val amadas: List<Int> by lazy { info.faixas.indices.filter { info.faixas[it].amada } }
    val duracaoTotalMs: Long by lazy { info.faixas.sumOf { it.duracaoMs.toLong() } }

    fun capaDoArtista(a: ArtistaInfo): String? = a.albuns.firstNotNullOfOrNull { info.albuns[it.toInt()].capa }

    /**
     * Ordena faixas por uma das ordens das configurações (album_songs_sort, artist_songs_sort,
     * genre_songs_sort): "Disco" (álbum, disco, número), "Alfabetica", "MaisTocados", "Recentes".
     */
    fun ordenar(lista: List<Int>, ordem: String): List<Int> =
        when (ordem) {
            "Alfabetica" -> lista.sortedWith { a, b -> app.audiophile.ui.porNome.compare(info.faixas[a].titulo, info.faixas[b].titulo) }
            "MaisTocados" -> lista.sortedByDescending { info.faixas[it].tocadas }
            "Recentes" -> lista.sortedByDescending { info.faixas[it].tocadaEm }
            "Ano" -> lista.sortedWith(compareBy({ info.faixas[it].ano }, { info.faixas[it].album }, { info.faixas[it].disco }, { info.faixas[it].numero }))
            else -> lista.sortedWith(compareBy({ info.faixas[it].album }, { info.faixas[it].disco }, { info.faixas[it].numero }))
        }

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

    /** Sobe a cada coleção nova (as telas que leem do núcleo, como playlists e estatísticas, releem). */
    var versao by mutableStateOf(0)
        private set
    var permissao by mutableStateOf(false)

    /** A Activity liga isto ao pedido de permissão do sistema. */
    var pedirPermissao: () -> Unit = {}
    val prefs = Preferencias(ctx)
    val tocador = Tocador(ctx, this)
    val pc = Pc(ctx, this)

    /** As playlists do aparelho (as regulares; as inteligentes são do PC). */
    var playlists by mutableStateOf<List<PlaylistInfo>>(emptyList())
        private set

    /** A pasta que a sincronização com o PC enche (do app; some se o app for desinstalado). */
    val pastaSync: String = (ctx.getExternalFilesDir(Environment.DIRECTORY_MUSIC) ?: ctx.filesDir).absolutePath

    /** As pastas varridas: as escolhidas (ou a Música do aparelho) mais a da sincronização. */
    fun pastas(): List<String> =
        (prefs.pastas.ifEmpty { listOf(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_MUSIC).absolutePath) } + pastaSync).distinct()

    init {
        configurar()
        recarregar()
    }

    private var observador: ContentObserver? = null
    private var adiada: Job? = null

    /** "Observar mudanças": o MediaStore avisa quando entra ou sai música; varre 3 s depois do último aviso. */
    fun observar() {
        val cr = ctx.contentResolver
        observador?.let { cr.unregisterContentObserver(it) }
        observador = null
        if (!prefs.observar) return
        val o =
            object : ContentObserver(Handler(Looper.getMainLooper())) {
                override fun onChange(selfChange: Boolean) {
                    adiada?.cancel()
                    adiada =
                        escopo.launch {
                            delay(3000)
                            if (permissao) varrer()
                        }
                }
            }
        runCatching { cr.registerContentObserver(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, true, o) }.onSuccess { observador = o }
    }

    /** Leva as opções da biblioteca ao núcleo (o filtro vale já na próxima leitura da coleção). */
    fun configurar() {
        bib?.configurar(ConfigBiblioteca(prefs.separadores, prefs.excluidas, prefs.ocultos, prefs.soMusica, !prefs.esconderColaboradores))
    }

    private var restaurada = false
    private val aoCarregarFila = mutableListOf<(Colecao) -> Unit>()

    /** Roda `f` com a coleção: já, se ela existe; senão, quando chegar (atalhos na abertura fria). */
    fun aoCarregar(f: (Colecao) -> Unit) {
        val c = colecao
        if (c != null) f(c) else aoCarregarFila += f
    }

    fun recarregar() {
        val b = bib ?: return
        escopo.launch {
            val t0 = System.nanoTime()
            val c =
                withContext(Dispatchers.IO) {
                    runCatching {
                        val ti = System.nanoTime()
                        val info = b.colecao()
                        val t1 = System.nanoTime()
                        val rec = b.recentes(40u)
                        val t2 = System.nanoTime()
                        Colecao(info, rec).also {
                            Log.i("audiophile", "coleção: ${info.faixas.size} faixas, fila ${(ti - t0) / 1_000_000} ms, núcleo ${(t1 - ti) / 1_000_000} ms, recentes ${(t2 - t1) / 1_000_000} ms")
                        }
                    }.onFailure { Log.e("audiophile", "coleção", it) }.getOrNull()
                }
            if (c != null) {
                colecao = c
                if (!restaurada) {
                    restaurada = true
                    tocador.restaurar()
                } else {
                    tocador.atualizarMetadados()
                }
                versao++
                recarregarPlaylists()
                if (aoCarregarFila.isNotEmpty()) {
                    val fs = aoCarregarFila.toList()
                    aoCarregarFila.clear()
                    fs.forEach { it(c) }
                }
            }
        }
    }

    fun varrer(tudo: Boolean = false) {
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
            val r = withContext(Dispatchers.IO) { runCatching { b.varrer(pastas(), tudo, ouvinte) } }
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

    fun recarregarPlaylists() {
        val b = bib ?: return
        escopo.launch { playlists = withContext(Dispatchers.IO) { runCatching { b.playlists() }.getOrDefault(emptyList()) } }
    }

    /** Uma mudança em playlist: roda no núcleo, relê e mostra o aviso que ela devolver. */
    fun playlist(f: (Biblioteca) -> String?) {
        val b = bib ?: return
        escopo.launch {
            val r = withContext(Dispatchers.IO) { runCatching { f(b) } }
            r.onFailure {
                Log.w("audiophile", "playlist", it)
                app.audiophile.ui.Ui.avisar(trf("Não deu: {message}", "message" to it.message))
            }
            r.getOrNull()?.let { app.audiophile.ui.Ui.avisar(it) }
            recarregarPlaylists()
        }
    }
}
