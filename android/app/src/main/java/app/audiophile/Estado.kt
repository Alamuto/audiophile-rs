package app.audiophile

import android.content.Context
import android.database.ContentObserver
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import android.os.Environment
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

/**
 * Um álbum dito de um jeito que vale na coleção de antes e na de depois de uma recarga. A posição na lista não serve: chega
 * música nova e ali passa a morar outro. A primeira faixa separa dois álbuns de mesmo nome.
 */
data class QualAlbum(val titulo: String, val artista: String, val faixa: String)

/** A coleção do núcleo (um lote) mais os índices que as telas usam. */
class Colecao(val info: ColecaoInfo, private val recentesCaminhos: List<String>) {
    /** Esta coleção com o coração destas faixas já trocado: a tela muda na hora, antes de o núcleo reler tudo. */
    fun comAmor(caminhos: Collection<String>, amada: Boolean): Colecao {
        val quais = caminhos.toHashSet()
        return Colecao(info.copy(faixas = info.faixas.map { if (it.amada != amada && it.caminho in quais) it.copy(amada = amada) else it }), recentesCaminhos)
    }

    val faixas: List<FaixaInfo> get() = info.faixas
    val albuns: List<AlbumInfo> get() = info.albuns
    val artistas: List<ArtistaInfo> get() = info.artistas
    val vazia: Boolean get() = info.faixas.isEmpty()

    val porCaminho: Map<String, Int> by lazy { info.faixas.withIndex().associate { it.value.caminho to it.index } }

    /** Artista de álbum → índice em `artistas`. */
    val artistaPorNome: Map<String, Int> by lazy { info.artistas.withIndex().associate { it.value.nome to it.index } }

    // As posições só valem dentro desta coleção: o que uma tela, uma folha ou o carro guardam é a identidade.

    fun qualAlbum(i: Int): QualAlbum = info.albuns[i].let { QualAlbum(it.titulo, it.artista, it.faixas.firstOrNull()?.let { f -> info.faixas[f.toInt()].caminho }.orEmpty()) }

    /** Onde está este álbum nesta coleção: o de mesmo nome com aquela faixa; sem ele, o de mesmo nome; senão, o que ficou com a faixa. */
    fun ondeAlbum(q: QualAlbum): Int? {
        fun mesmo(i: Int) = info.albuns[i].titulo == q.titulo && info.albuns[i].artista == q.artista
        val daFaixa = albumDaFaixa(q.faixa)
        return daFaixa?.takeIf(::mesmo) ?: info.albuns.indices.firstOrNull(::mesmo) ?: daFaixa
    }

    fun albumDaFaixa(caminho: String): Int? = porCaminho[caminho]?.let { info.faixas[it].album.toInt() }

    fun ondeGenero(nome: String): Int? = info.generos.indexOfFirst { it.nome == nome }.takeIf { it >= 0 }

    /** O que o núcleo devolve por caminho (busca, artista, parecidas), nas posições desta coleção; o que não está nela fica de fora. */
    fun posicoes(caminhos: List<String>): List<Int> = caminhos.mapNotNull { porCaminho[it] }

    /** O mesmo para álbuns, que vêm pelo caminho de uma faixa deles. */
    fun albunsPor(caminhos: List<String>): List<Int> = caminhos.mapNotNull { albumDaFaixa(it) }.distinct()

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
    /** Ficha "Baixadas" (R11): só o que tem o arquivo no aparelho. */
    val baixadas: Set<Int> by lazy { info.faixas.indices.filter { info.faixas[it].let { f -> !f.doPc || f.local != null } }.toSet() }
    val temDoPc: Boolean by lazy { info.faixas.any { it.doPc } }
    val albunsBaixados: Set<Int> by lazy { baixadas.mapTo(HashSet()) { info.faixas[it].album.toInt() } }
    val amadas: List<Int> by lazy { info.faixas.indices.filter { info.faixas[it].amada } }
    val duracaoTotalMs: Long by lazy { info.faixas.sumOf { it.duracaoMs.toLong() } }

    /** A foto que o PC mandou; sem ela, a capa do primeiro álbum. */
    fun capaDoArtista(a: ArtistaInfo): String? = a.foto ?: a.albuns.firstNotNullOfOrNull { info.albuns[it.toInt()].capa }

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
    /** A letra do Android está bem maior que o normal: cabe menos lado a lado. */
    val letraGrande: Boolean get() = ctx.resources.configuration.fontScale > 1.4f

    val escopo = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate + AcaoNaTarefa())
    val bib: Biblioteca? =
        runCatching { abrirBiblioteca(ctx.filesDir.absolutePath) }.onFailure { Registro.e("biblioteca.abrir", it) }.getOrNull()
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

    /** Android 17: `false` enquanto a pessoa não deixa o app falar com a rede de casa. Antes dele, sempre `true`. */
    var redeLocal by mutableStateOf(true)

    /** Pede a rede de casa e chama de volta com ou sem ela; `true`: a pessoa tocou no botão, e quem já negou vai às configurações. */
    var pedirRedeLocal: (Boolean, () -> Unit) -> Unit = { _, depois -> depois() }
    val prefs = Preferencias(ctx)
    val tocador = Tocador(ctx, this)
    val pc = Pc(ctx, this)
    val streaming = Streaming(ctx, this)

    /** As playlists do aparelho (as regulares; as inteligentes são do PC). */
    var playlists by mutableStateOf<List<PlaylistInfo>>(emptyList())
        private set

    /** A pasta privada do app (o Android a esconde dos outros apps e do gerenciador de arquivos). */
    val pastaPrivada: String = (ctx.getExternalFilesDir(Environment.DIRECTORY_MUSIC) ?: ctx.filesDir).absolutePath

    /** Se o app pode gravar nas pastas públicas (Android 11+: "acesso a todos os arquivos"). */
    fun podeUsarPastaPublica(): Boolean =
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R) {
            Environment.isExternalStorageManager()
        } else {
            ctx.checkSelfPermission(android.Manifest.permission.WRITE_EXTERNAL_STORAGE) == android.content.pm.PackageManager.PERMISSION_GRANTED
        }

    /**
     * A pasta que a sincronização com o PC enche: "Audiophile" dentro da primeira pasta escolhida (ou da
     * Música do aparelho), à vista no gerenciador de arquivos e nos outros apps. Sem a permissão, a pasta
     * privada do app (até a 1.0.8 era sempre ela; [levarPastaSync] traz o que estava lá).
     */
    val pastaSync: String
        get() =
            if (podeUsarPastaPublica()) {
                val base = prefs.pastas.firstOrNull() ?: Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_MUSIC).absolutePath
                java.io.File(base, "Audiophile").absolutePath
            } else {
                pastaPrivada
            }

    /**
     * Se a pasta da sincronização mudou de lugar (permissão nova, outra pasta escolhida), leva o que já
     * chegou, junto com o índice da sincronização, e o banco passa a apontar para lá: notas, contagens,
     * histórico e playlists continuam. Arquivo que não dá para levar fica onde está (e entra na varredura).
     */
    suspend fun levarPastaSync(): String =
        withContext(Dispatchers.IO) {
            val nova = pastaSync
            val antiga = prefs.pastaSyncUsada.ifEmpty { pastaPrivada }
            if (antiga != nova) {
                val de = java.io.File(antiga)
                val para = java.io.File(nova)
                var movidos = 0
                var falhas = 0
                if (de.isDirectory && runCatching { para.mkdirs(); para.isDirectory }.getOrDefault(false)) {
                    de.walkTopDown().filter { it.isFile }.forEach { f ->
                        val alvo = java.io.File(para, f.relativeTo(de).path)
                        val ok =
                            runCatching {
                                alvo.parentFile?.mkdirs()
                                if (alvo.exists()) {
                                    f.delete()
                                } else if (!f.renameTo(alvo)) {
                                    f.copyTo(alvo, overwrite = false)
                                    f.delete()
                                }
                                true
                            }.getOrDefault(false)
                        if (ok) movidos++ else falhas++
                    }
                    // as pastas que ficaram vazias
                    de.walkBottomUp().filter { it.isDirectory && it != de }.forEach { it.delete() }
                    runCatching { bib?.moverPasta(antiga, nova) }
                    Registro.i("sincronia.pasta_levada", "arquivos" vale movidos, "falhas" vale falhas)
                }
                if (falhas == 0 && para.isDirectory) prefs.pastaSyncUsada = nova
            }
            nova
        }

    /**
     * As pastas varridas: as escolhidas (ou a Música do aparelho) mais a da sincronização, quando ela não
     * está dentro de uma delas, e a privada antiga se ainda sobrou algo lá.
     */
    fun pastas(): List<String> {
        val escolhidas = prefs.pastas.ifEmpty { listOf(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_MUSIC).absolutePath) }
        val dentro = { p: String -> escolhidas.any { p == it || p.startsWith(it.trimEnd('/') + "/") } }
        val privadaComAlgo = pastaPrivada != pastaSync && java.io.File(pastaPrivada).walkTopDown().any { it.isFile }
        return (escolhidas + listOf(pastaSync).filterNot(dentro) + listOfNotNull(pastaPrivada.takeIf { privadaComAlgo })).distinct()
    }

    init {
        configurar()
        runCatching { bib?.definirPastaSync(pastaSync) }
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

    // duas leituras juntas podem acabar fora de ordem: a que começou antes não cobre a mais nova
    private var leituras = 0
    private var leituraNaTela = 0

    fun recarregar() {
        val b = bib ?: return
        val leitura = ++leituras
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
                            Registro.i("colecao.leu", "faixas" vale info.faixas.size, "albuns" vale info.albuns.size, "fila_ms" vale (ti - t0) / 1_000_000, "nucleo_ms" vale (t1 - ti) / 1_000_000, "recentes_ms" vale (t2 - t1) / 1_000_000)
                        }
                    }.onFailure { Registro.e("colecao.ler", it) }.getOrNull()
                }
            if (c != null && leitura > leituraNaTela) {
                leituraNaTela = leitura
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
            val r =
                withContext(Dispatchers.IO) {
                    runCatching {
                        b.definirPastaSync(pastaSync)
                        b.varrer(pastas(), tudo, ouvinte)
                    }
                }
            r.onFailure { Registro.e("varredura.falhou", it) }
            r.onSuccess { Registro.i("varredura.fim", "faixas" vale it.encontrados.toLong(), "novas" vale it.novos.toLong(), "ms" vale it.ms.toLong()) }
            // as playlists que o PC mandou (Playlists/*.m3u8 na pasta da sincronia)
            // (com a coleção do PC aqui, as listas vêm no catálogo dela, com as faixas que não estão no celular)
            val pasta = pastaSync
            withContext(Dispatchers.IO) { runCatching { if (!b.situacaoDoPc().lida) b.importarPlaylistsDoPc(pasta) } }
                .onFailure { Registro.w("playlists.do_pc", it) }
            streaming.lerSituacao()
            varredura = null
            recarregar()
        }
    }

    fun amar(caminhos: List<String>, amada: Boolean) {
        val b = bib ?: return
        // numa coleção grande a releitura leva segundos, e o coração parecia não ter ouvido o toque
        colecao = colecao?.comAmor(caminhos, amada)
        escopo.launch {
            withContext(Dispatchers.IO) { runCatching { b.amar(caminhos, amada) } }
                // a releitura abaixo devolve o coração ao que está guardado: sem dizer por quê, ele mudava e voltava sozinho
                .onFailure {
                    Registro.w("amei.falhou", it)
                    app.audiophile.ui.Ui.avisarErro(trf("Não deu para guardar: {e}", "e" to it.message))
                }
            recarregar()
            streaming.mandar()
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
                Registro.w("playlist.falhou", it)
                app.audiophile.ui.Ui.avisarErro(trf("Não deu: {message}", "message" to it.message))
            }
            r.getOrNull()?.let { app.audiophile.ui.Ui.avisar(it) }
            recarregarPlaylists()
        }
    }
}
