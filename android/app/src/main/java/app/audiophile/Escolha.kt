package app.audiophile

import android.graphics.BitmapFactory
import android.util.Base64
import android.util.LruCache
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import java.io.File
import java.text.Normalizer
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import uniffi.audiophile_nucleo.ErroAparelho

/**
 * O que este aparelho recebe do PC (a `Selecao` do núcleo, `crates/sync/src/selecao.rs`). Guardada no PC e
 * editada pelos dois lados. [cru] leva junto o que este app não conhece: um PC mais novo não perde campos.
 */
data class Selecao(
    val tudo: Boolean = true,
    val artistas: List<String> = emptyList(),
    val albuns: List<String> = emptyList(),
    val playlists: List<String> = emptyList(),
    val maisTocadas: Int = 0,
    val limiteMb: Long = 0,
    val limpezaMeses: Int = 0,
    val musicas: List<String> = emptyList(),
    val playlistsMusicas: List<String> = emptyList(),
    val maisMusicas: Int = 0,
    val curtidas: Boolean = false,
    val pedidos: Boolean = false,
    val cru: String = "{}",
) {
    fun json(): JSONObject =
        JSONObject(cru)
            .put("tudo", tudo)
            .put("artistas", JSONArray(artistas))
            .put("albuns", JSONArray(albuns))
            .put("playlists", JSONArray(playlists))
            .put("mais_tocadas", maisTocadas)
            .put("limite_mb", limiteMb)
            .put("limpeza_meses", limpezaMeses)
            .put("musicas", JSONArray(musicas))
            .put("playlists_musicas", JSONArray(playlistsMusicas))
            .put("mais_musicas", maisMusicas)
            .put("curtidas", curtidas)
            .put("pedidos", pedidos)

    fun igual(o: Selecao) = copy(cru = "") == o.copy(cru = "")

    val vazia: Boolean
        get() = igual(Selecao(tudo = false, limiteMb = limiteMb, limpezaMeses = limpezaMeses))

    companion object {
        fun de(j: JSONObject?): Selecao {
            if (j == null) return Selecao()
            return Selecao(
                tudo = j.optBoolean("tudo", true),
                artistas = textos(j, "artistas"),
                albuns = textos(j, "albuns"),
                playlists = textos(j, "playlists"),
                maisTocadas = j.optInt("mais_tocadas"),
                limiteMb = j.optLong("limite_mb"),
                limpezaMeses = j.optInt("limpeza_meses"),
                musicas = textos(j, "musicas"),
                playlistsMusicas = textos(j, "playlists_musicas"),
                maisMusicas = j.optInt("mais_musicas"),
                curtidas = j.optBoolean("curtidas"),
                pedidos = j.optBoolean("pedidos"),
                cru = j.toString(),
            )
        }

        fun de(texto: String): Selecao? = if (texto.isBlank()) null else runCatching { de(JSONObject(texto)) }.getOrNull()
    }
}

private fun textos(j: JSONObject, k: String): List<String> = j.optJSONArray(k)?.let { a -> List(a.length()) { a.optString(it) } } ?: emptyList()

private fun numeros(j: JSONObject, k: String): IntArray = j.optJSONArray(k)?.let { a -> IntArray(a.length()) { a.optInt(it) } } ?: IntArray(0)

/** O caminho sem a extensão e em minúsculas, como o PC compara as músicas escolhidas (`chave_musica`). */
fun chaveMusica(rel: String): String = rel.substringBeforeLast('/', "").lowercase() + "/" + rel.substringAfterLast('/').substringBeforeLast('.').lowercase()

private val ACENTOS = Regex("\\p{M}+")

fun semAcento(s: String): String = Normalizer.normalize(s, Normalizer.Form.NFD).replace(ACENTOS, "").lowercase()

/** Um álbum da pasta de prontos do PC. [de]..[ate]: as músicas dele em [CatalogoPc.musicas]. */
class AlbumPc(val pasta: String, val titulo: String, val artista: String, val capa: String?, val de: Int, val ate: Int, val bytes: Long, val propria: String?) {
    /** O artista da escolha: a pasta de primeiro nível. */
    val pastaArtista: String = pasta.substringBefore('/')
    val musicas: Int get() = ate - de
    val busca = semAcento("$titulo $artista")
}

class MusicaPc(val rel: String, val titulo: String, val artista: String, val bytes: Long, val album: Int) {
    val chave = chaveMusica(rel)
    val busca = semAcento("$titulo $artista")
}

class ArtistaPc(val nome: String, val albuns: Int, val musicas: Int, val capa: AlbumPc) {
    val busca = semAcento(nome)
}

class PlaylistPc(val nome: String, val musicas: Int) {
    val busca = semAcento(nome)
}

/** Tudo o que dá para escolher, na ordem do PC (artista, álbum, faixa). Montado fora da linha da interface. */
class CatalogoPc(val versao: String, val albuns: List<AlbumPc>, val musicas: List<MusicaPc>, val playlists: List<PlaylistPc>, val fora: Int, val mais: IntArray, val curtidas: IntArray, val tocadas: Int) {
    val artistas: List<ArtistaPc> =
        albuns.groupBy { it.pastaArtista.lowercase() }.values
            .map { v -> ArtistaPc(v.first().pastaArtista, v.size, v.sumOf { it.musicas }, v.first()) }
            .sortedBy { semAcento(it.nome) }
    val porPasta: Map<String, Int> = albuns.indices.associateBy { albuns[it].pasta.lowercase() }
}

/** Em que pé está a conversa com o PC sobre a escolha. */
enum class EstadoPrevia { Nada, Conferindo, Pronta, Erro }

/**
 * A escolha do que o aparelho recebe: a que vale no PC, o rascunho que a pessoa está editando, o catálogo
 * do que há lá e a prévia. O rascunho fica guardado: sem o PC dá para montar a escolha, e ela é conferida e
 * aplicada quando ele volta.
 */
class Escolha(private val pc: Pc, private val e: Estado, ctx: android.content.Context, pasta: String) {
    private val arquivo = File(pasta, "catalogo.json")
    private val dirCapas = File(ctx.cacheDir, "capas-pc")

    /** A que vale (a última que o PC disse). Nula: ainda não se sabe. */
    var atual by mutableStateOf(Selecao.de(e.prefs.escolhaDoPc))
        private set

    /** De onde o rascunho partiu: se o PC mudar a escolha no meio, ele junta as duas em vez de uma apagar a outra. */
    private var base: Selecao = Selecao.de(e.prefs.escolhaBase) ?: atual ?: Selecao()
    var rascunho by mutableStateOf(Selecao.de(e.prefs.escolhaRascunho) ?: base)
        private set

    /** O PC sabe receber a escolha do celular (`recursos` no "eu"). Um PC antigo não diz nada. */
    val suportada: Boolean get() = e.prefs.escolhaNoPc

    val mudou: Boolean by derivedStateOf { atual.let { it != null && !it.igual(rascunho) } }

    var catalogo by mutableStateOf<CatalogoPc?>(null)
        private set
    var carregando by mutableStateOf(false)
        private set

    /** Músicas já recebidas da lista, enquanto ela chega. */
    var recebidas by mutableStateOf(0)
        private set
    var erroCatalogo by mutableStateOf<String?>(null)
        private set

    var previa by mutableStateOf<JSONObject?>(null)
        private set
    var estadoPrevia by mutableStateOf(EstadoPrevia.Nada)
        private set
    var erroPrevia by mutableStateOf<String?>(null)
        private set

    /** Quando o PC juntou a edição daqui com a de lá: a tela diz, e a pessoa confere. */
    var juntou by mutableStateOf(false)

    private val travaCatalogo = Mutex()
    private val travaPrevia = Mutex()

    fun editar(f: (Selecao) -> Selecao) {
        rascunho = f(rascunho)
        juntou = false
        estadoPrevia = EstadoPrevia.Nada
        e.prefs.escolhaBase = base.json().toString()
        e.prefs.escolhaRascunho = rascunho.json().toString()
    }

    fun descartar() {
        val a = atual ?: return
        base = a
        rascunho = a
        juntou = false
        estadoPrevia = EstadoPrevia.Nada
        e.prefs.escolhaBase = ""
        e.prefs.escolhaRascunho = ""
    }

    /**
     * O que o PC respondeu ao "eu". `true`: a escolha mudou desde a última vez (no PC, ou aqui mesmo), e a
     * rodada em andamento tem a lista velha.
     */
    fun aoLerEu(j: JSONObject): Boolean {
        e.prefs.escolhaNoPc = textos(j, "recursos").contains("escolha")
        val nova = Selecao.de(j.optJSONObject("selecao") ?: return false)
        return valeAgora(nova)
    }

    private fun valeAgora(nova: Selecao): Boolean {
        val antes = atual
        val editando = mudou
        atual = nova
        if (antes?.igual(nova) != true) e.prefs.escolhaDoPc = nova.json().toString()
        if (!editando || nova.igual(rascunho)) descartar()
        return antes != null && !antes.igual(nova)
    }

    fun esquecer() {
        arquivo.delete()
        catalogo = null
        previa = null
        atual = null
        base = Selecao()
        rascunho = Selecao()
        e.prefs.escolhaDoPc = ""
        e.prefs.escolhaBase = ""
        e.prefs.escolhaRascunho = ""
        e.prefs.escolhaNoPc = false
        e.prefs.saidaConfirmada = ""
    }

    // ── o catálogo ──

    private suspend fun ler(j: JSONObject): CatalogoPc =
        withContext(Dispatchers.Default) {
            // as capas que o aparelho já tem não são pedidas ao PC
            val minhas = HashMap<String, String>()
            e.colecao?.albuns?.forEach { a -> a.capa?.let { minhas[uniffi.audiophile_nucleo.chaveAlbum(a.artista, a.titulo)] = it } }
            val arr = j.getJSONArray("albuns")
            val albuns = ArrayList<AlbumPc>(arr.length())
            val musicas = ArrayList<MusicaPc>(j.optInt("total_musicas"))
            for (i in 0 until arr.length()) {
                val a = arr.getJSONObject(i)
                val pasta = a.getString("p")
                val artista = a.optString("a")
                val ms = a.getJSONArray("m")
                val de = musicas.size
                var bytes = 0L
                for (k in 0 until ms.length()) {
                    val m = ms.getJSONObject(k)
                    val b = m.optLong("b")
                    bytes += b
                    musicas += MusicaPc("$pasta/${m.getString("f")}", m.optString("t"), m.optString("a").ifEmpty { artista }, b, i)
                }
                val titulo = a.optString("t")
                albuns += AlbumPc(pasta, titulo, artista, a.optString("c").ifEmpty { null }, de, musicas.size, bytes, minhas[uniffi.audiophile_nucleo.chaveAlbum(artista, titulo)])
            }
            val pls = j.optJSONArray("playlists") ?: JSONArray()
            CatalogoPc(
                j.optString("versao"),
                albuns,
                musicas,
                List(pls.length()) { pls.getJSONObject(it).let { p -> PlaylistPc(p.optString("nome"), p.optInt("musicas")) } },
                j.optInt("fora"),
                numeros(j, "mais").filter { it < musicas.size }.toIntArray(),
                numeros(j, "curtidas").filter { it < musicas.size }.toIntArray(),
                j.optInt("tocadas"),
            )
        }

    /**
     * Mostra já o que está guardado e confere com o PC: se a coleção é a mesma, só as mais tocadas e as
     * curtidas vêm de novo; se mudou, a lista vem em páginas.
     */
    suspend fun carregarCatalogo() {
        if (!travaCatalogo.tryLock()) return
        try {
            val guardado = withContext(Dispatchers.IO) { runCatching { JSONObject(arquivo.readText()) }.getOrNull() }
            if (catalogo == null && guardado != null) catalogo = runCatching { ler(guardado) }.getOrNull()
            if (!suportada || pc.ligacao != Ligacao.Ok) return
            carregando = true
            erroCatalogo = null
            runCatching { trazer(guardado.takeIf { catalogo != null }) }.onFailure {
                if (it is kotlinx.coroutines.CancellationException) throw it
                Registro.w("catálogo", it)
                erroCatalogo = mensagemRemota(it) ?: tr("O PC não respondeu")
            }
        } finally {
            carregando = false
            travaCatalogo.unlock()
        }
    }

    private suspend fun trazer(guardado: JSONObject?) {
        // a coleção pode mudar entre uma página e outra: o PC avisa, e a lista recomeça
        repeat(3) { vez ->
            recebidas = 0
            val j = pc.chamar(JSONObject().put("op", "catalogo").put("versao", if (vez == 0) guardado?.optString("versao") ?: "" else "").put("desde", 0))
            if (j.optBoolean("igual") && guardado != null) {
                for (k in listOf("mais", "tocadas", "curtidas")) guardado.put(k, j.get(k))
                return guardar(guardado)
            }
            val albuns = j.getJSONArray("albuns")
            var pagina = j
            val inteiro =
                runCatching {
                    while (true) {
                        recebidas += pagina.getJSONArray("albuns").let { a -> (0 until a.length()).sumOf { a.getJSONObject(it).getJSONArray("m").length() } }
                        if (pagina.isNull("proximo")) break
                        pagina = pc.chamar(JSONObject().put("op", "catalogo").put("versao", j.getString("versao")).put("desde", pagina.getInt("proximo")))
                        val a = pagina.getJSONArray("albuns")
                        for (i in 0 until a.length()) albuns.put(a.get(i))
                    }
                }
            inteiro.onSuccess { return guardar(j) }
            val x = inteiro.exceptionOrNull()!!
            if ((x as? ErroAparelho.Remoto)?.codigo != "conflict") throw x
        }
        throw IllegalStateException(tr("A coleção do PC está mudando agora. Tente de novo daqui a pouco."))
    }

    private suspend fun guardar(j: JSONObject) {
        catalogo = ler(j)
        withContext(Dispatchers.IO) {
            runCatching {
                val t = File(arquivo.path + ".novo")
                t.writeText(j.toString())
                t.renameTo(arquivo)
            }
        }
    }

    // ── a prévia e a gravação ──

    /** Pergunta ao PC o que muda com o rascunho. Nada é gravado. */
    suspend fun conferir(): Boolean =
        travaPrevia.withLock {
            if (pc.ligacao != Ligacao.Ok || !suportada) return false
            val s = rascunho
            estadoPrevia = EstadoPrevia.Conferindo
            erroPrevia = null
            val r = runCatching { pc.chamar(JSONObject().put("op", "previa_selecao").put("selecao", s.json()).put("base", base.json())) }
            // mexeram no meio: esta resposta já não é do que está na tela
            if (rascunho !== s) return false
            r.onSuccess { p ->
                if (p.optBoolean("juntou")) {
                    base = Selecao.de(p.getJSONObject("base"))
                    atual = base
                    e.prefs.escolhaDoPc = base.json().toString()
                    editar { Selecao.de(p.getJSONObject("selecao")) }
                    juntou = true
                }
                previa = p
                estadoPrevia = EstadoPrevia.Pronta
            }
            r.onFailure {
                if (it is kotlinx.coroutines.CancellationException) throw it
                estadoPrevia = EstadoPrevia.Erro
                erroPrevia = mensagemRemota(it) ?: tr("O PC não respondeu")
            }
            r.isSuccess
        }

    /** Grava no PC a escolha da prévia que a pessoa confirmou. Nulo: foi; senão, o motivo. */
    suspend fun aplicar(): String? {
        val p = previa ?: return tr("O PC não respondeu")
        val sair = p.optInt("sair_arquivos")
        val r = runCatching { pc.chamar(JSONObject().put("op", "selecao").put("selecao", p.getJSONObject("selecao")).put("base", p.getJSONObject("base")).put("sair", sair)) }
        val x = r.exceptionOrNull()
        if (x is kotlinx.coroutines.CancellationException) throw x
        if (x != null) {
            // o PC mudou a escolha (ou o que sai) depois da prévia: confere de novo, com as duas juntas
            if ((x as? ErroAparelho.Remoto)?.codigo == "conflict") conferir()
            return mensagemRemota(x) ?: tr("O PC não respondeu")
        }
        val j = r.getOrThrow()
        e.prefs.saidaConfirmada = "${j.optString("escolha")} $sair"
        val nova = Selecao.de(j.optJSONObject("selecao") ?: p.getJSONObject("selecao"))
        rascunho = nova
        valeAgora(nova)
        previa = null
        estadoPrevia = EstadoPrevia.Nada
        pc.escolhaMudou()
        return null
    }

    // ── as capas do PC ──

    private val capas = LruCache<String, ImageBitmap>(300)
    private val semCapa = java.util.Collections.synchronizedSet(HashSet<String>())
    private val fila = Channel<Pair<String, CompletableDeferred<Unit>>>(Channel.UNLIMITED)

    init {
        // quem pede capa é cada linha que aparece; aqui elas se juntam em lotes
        e.escopo.launch {
            while (true) {
                val lote = arrayListOf(fila.receive())
                delay(60)
                while (lote.size < 48) lote += fila.tryReceive().getOrNull() ?: break
                runCatching { buscarCapas(lote.map { it.first }.distinct()) }
                lote.forEach { it.second.complete(Unit) }
            }
        }
    }

    private suspend fun buscarCapas(hashes: List<String>) {
        val r = pc.chamar(JSONObject().put("op", "capas").put("hashes", JSONArray(hashes)))
        withContext(Dispatchers.IO) {
            dirCapas.mkdirs()
            for (h in hashes) {
                val b = r.optString(h)
                if (b.isEmpty()) semCapa += h else runCatching { File(dirCapas, h).writeBytes(Base64.decode(b, Base64.DEFAULT)) }
            }
        }
    }

    fun capaNaMemoria(h: String): ImageBitmap? = capas.get(h)

    /** A miniatura de uma capa do PC. Pelo relay, só as que já estão guardadas: a rede de lá é para a música. */
    suspend fun capa(h: String): ImageBitmap? {
        capas.get(h)?.let { return it }
        if (h in semCapa || !h.all { it.isLetterOrDigit() }) return null
        val f = File(dirCapas, h)
        suspend fun doDisco() = withContext(Dispatchers.IO) { if (f.isFile) BitmapFactory.decodeFile(f.path)?.asImageBitmap() else null }
        val i =
            doDisco() ?: run {
                if (pc.ligacao != Ligacao.Ok || pc.caminho == "relay") return null
                val pronto = CompletableDeferred<Unit>()
                fila.send(h to pronto)
                pronto.await()
                doDisco()
            }
        return i?.also { capas.put(h, it) }
    }
}
