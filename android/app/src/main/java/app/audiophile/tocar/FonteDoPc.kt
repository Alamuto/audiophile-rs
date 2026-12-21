package app.audiophile.tocar

import android.content.Context
import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.database.StandaloneDatabaseProvider
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.TransferListener
import androidx.media3.datasource.cache.Cache
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.datasource.cache.CacheEvictor
import androidx.media3.datasource.cache.CacheSpan
import androidx.media3.datasource.cache.ContentMetadata
import androidx.media3.datasource.cache.SimpleCache
import app.audiophile.Registro
import java.io.File
import java.io.IOException
import java.util.TreeSet

/** O endereço de uma faixa do PC no player. De onde o som sai (arquivo, cache ou rede) só se decide ao abrir. */
const val ESQUEMA_PC = "audiophile"

fun uriDoPc(id: String): Uri = Uri.Builder().scheme(ESQUEMA_PC).authority("pc").appendPath(id).build()

/** De onde sai o som de uma faixa do PC, decidido na hora de abrir. */
sealed interface DeOnde {
    data class Arquivo(val caminho: String) : DeOnde

    /** `chave`: `id@qualidade@rev`, a mesma faixa na mesma qualidade e do mesmo arquivo do PC. */
    data class Rede(val url: String, val chave: String) : DeOnde

    /** Está inteira no cache: não precisa do PC. */
    data class Guardada(val chave: String) : DeOnde
}

/**
 * A fonte de dados do player. Arquivo do celular abre como sempre; `audiophile://pc/<id>` pergunta a [resolver] de
 * onde tirar: do arquivo que o celular tem, do cache do que já foi ouvido, ou do proxy local.
 */
@OptIn(UnstableApi::class)
class FonteDoPc private constructor(private val ctx: Context, private val cache: () -> Cache?, private val resolver: (String) -> DeOnde) : DataSource {
    private var dentro: DataSource? = null
    private val ouvintes = mutableListOf<TransferListener>()

    class Fabrica(private val ctx: Context, private val cache: () -> Cache?, private val resolver: (String) -> DeOnde) : DataSource.Factory {
        override fun createDataSource(): DataSource = FonteDoPc(ctx, cache, resolver)
    }

    override fun addTransferListener(t: TransferListener) {
        ouvintes += t
    }

    override fun open(spec: DataSpec): Long {
        val comum = DefaultDataSource.Factory(ctx)
        val (fonte, alvo) =
            if (spec.uri.scheme != ESQUEMA_PC) comum.createDataSource() to spec
            else {
                when (val o = resolver(spec.uri.lastPathSegment ?: throw IOException("faixa sem ID"))) {
                    is DeOnde.Arquivo -> comum.createDataSource() to spec.withUri(Uri.fromFile(File(o.caminho)))
                    is DeOnde.Guardada -> cacheada(null, Uri.EMPTY, o.chave, spec)
                    is DeOnde.Rede -> cacheada(http(), Uri.parse(o.url), o.chave, spec)
                }
            }
        ouvintes.forEach { fonte.addTransferListener(it) }
        dentro = fonte
        return fonte.open(alvo)
    }

    // o proxy insiste sozinho por 45 s quando a rede some: o player tem de esperar mais que isso
    private fun http() = DefaultHttpDataSource.Factory().setConnectTimeoutMs(5_000).setReadTimeoutMs(60_000)

    private fun cacheada(rede: DataSource.Factory?, uri: Uri, chave: String, spec: DataSpec): Pair<DataSource, DataSpec> {
        val alvo = spec.buildUpon().setUri(uri).setKey(chave).build()
        val c = cache() ?: return (rede ?: throw IOException("sem cache")).createDataSource() to alvo
        val f =
            CacheDataSource.Factory()
                .setCache(c)
                .setUpstreamDataSourceFactory(rede)
                // disco cheio ou cache estragado: toca direto da rede
                .setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR)
        if (rede == null) f.setCacheWriteDataSinkFactory(null)
        return f.createDataSource() to alvo
    }

    override fun read(b: ByteArray, de: Int, n: Int): Int = dentro?.read(b, de, n) ?: C.RESULT_END_OF_INPUT

    override fun getUri(): Uri? = dentro?.uri

    override fun getResponseHeaders(): Map<String, List<String>> = dentro?.responseHeaders ?: emptyMap()

    override fun close() {
        dentro?.close()
        dentro = null
    }
}

/** O cache do que foi ouvido, com um teto que muda sem reabrir: sai primeiro o que não toca há mais tempo. */
@OptIn(UnstableApi::class)
private class Teto(@Volatile var maximo: Long) : CacheEvictor {
    private val spans = TreeSet<CacheSpan>(compareBy<CacheSpan> { it.lastTouchTimestamp }.thenBy { it })
    private var total = 0L

    override fun requiresCacheSpanTouches() = true

    override fun onCacheInitialized() = Unit

    override fun onStartFile(cache: Cache, chave: String, pos: Long, tam: Long) {
        if (tam != C.LENGTH_UNSET.toLong()) apertar(cache, tam)
    }

    override fun onSpanAdded(cache: Cache, s: CacheSpan) {
        spans.add(s)
        total += s.length
        apertar(cache, 0)
    }

    override fun onSpanRemoved(cache: Cache, s: CacheSpan) {
        if (spans.remove(s)) total -= s.length
    }

    override fun onSpanTouched(cache: Cache, antigo: CacheSpan, novo: CacheSpan) {
        onSpanRemoved(cache, antigo)
        onSpanAdded(cache, novo)
    }

    @Synchronized
    fun apertar(cache: Cache, mais: Long) {
        while (total + mais > maximo && spans.isNotEmpty()) cache.removeSpan(spans.first())
    }
}

/** O cache do streaming no disco. */
@OptIn(UnstableApi::class)
class CacheDeSom(ctx: Context, maximo: Long) {
    private val teto = Teto(maximo)
    private val dir = File(ctx.cacheDir, "ouvir")
    val cache: SimpleCache? =
        runCatching { SimpleCache(dir, teto, StandaloneDatabaseProvider(ctx)) }.onFailure { Registro.e("cache do som", it) }.getOrNull()

    fun mudarTeto(b: Long) {
        teto.maximo = b
        cache?.let { c -> synchronized(c) { teto.apertar(c, 0) } }
    }

    val bytes: Long get() = cache?.cacheSpace ?: 0L

    fun inteira(chave: String): Boolean {
        val c = cache ?: return false
        val tam = ContentMetadata.getContentLength(c.getContentMetadata(chave))
        return tam > 0 && c.isCached(chave, 0, tam)
    }

    /** As chaves inteiras no cache, por ID da faixa. */
    fun inteiras(): Map<String, List<String>> = (cache?.keys ?: emptySet()).toList().filter { inteira(it) }.groupBy { it.substringBefore('@') }

    fun esvaziar() {
        val c = cache ?: return
        for (k in c.keys.toList()) runCatching { c.removeResource(k) }
    }
}
