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
import app.audiophile.ui.Tela
import app.audiophile.ui.Ui
import app.audiophile.ui.plural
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
    /** Pela chave de artista + álbum, como o PC compara. */
    val porChave: Map<String, List<AlbumPc>> = albuns.groupBy { uniffi.audiophile_nucleo.chaveAlbum(it.artista, it.titulo) }
    val porPasta: Map<String, Int> = albuns.indices.associateBy { albuns[it].pasta.lowercase() }
}

/** Em que pé está a conversa com o PC sobre a escolha. */
enum class EstadoPrevia { Nada, Conferindo, Pronta, Erro }

/**
 * A escolha do que o aparelho recebe: a que vale no PC, o rascunho que a pessoa está editando, o catálogo
 * do que há lá e a prévia. O rascunho fica guardado: sem o PC dá para montar a escolha, e ela é conferida e
 * aplicada quando ele volta.
 */
class Escolha(private val pc: Pc, private val e: Estado, private val ctx: android.content.Context, pasta: String) {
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
        e.prefs.pcOuve = textos(j, "recursos").contains("ouvir")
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
        e.prefs.pcOuve = false
        e.prefs.escolha20 = ""
        oferta = false
    }

    // ── da 1.1 para a 2.0 ──

    /** Mostrar "ouça tudo sem baixar": a escolha é de antes da 2.0 e já há música do PC aqui. */
    var oferta by mutableStateOf(false)
        private set

    private suspend fun temDoPc() = pc.baixado().first > 0

    /** Vê, depois de falar com o PC, se há o que oferecer. */
    suspend fun verOferta() {
        val a = atual
        oferta = suportada && e.prefs.pcOuve && e.prefs.escolha20.isEmpty() && a != null && !a.igual(da20(a)) && temDoPc()
    }

    /** A escolha com as mais ouvidas e as "Amei" somadas ao que já foi escolhido, sem o "tudo". */
    private fun da20(s: Selecao) = s.copy(tudo = false, maisMusicas = s.maisMusicas.takeIf { it > 0 } ?: 200, curtidas = true)

    /** Leva a proposta para o rascunho: nada muda até a pessoa conferir o que sai e confirmar. */
    fun proporDa20() = editar { da20(it) }

    fun respondeuOferta(aceitou: Boolean) {
        e.prefs.escolha20 = if (aceitou) "feita" else "recusada"
        oferta = false
    }

    /**
     * Antes da rodada. Num aparelho que ainda não recebeu nada, a escolha começa pelas mais ouvidas e as "Amei": sem isto
     * o PC mandaria a coleção inteira. `false`: não deu para combinar com o PC, e a rodada fica para depois.
     */
    suspend fun prontaParaReceber(): Boolean {
        if (e.prefs.escolha20.isNotEmpty()) return true
        // ainda não se sabe com quem se fala (a rodada pode vir antes da tela)
        if (atual == null || !e.prefs.pcOuve) runCatching { withContext(Dispatchers.Main) { aoLerEu(pc.chamar(JSONObject().put("op", "eu"))) } }.onFailure { return false }
        val a = atual ?: return true
        if (!suportada || !e.prefs.pcOuve || !a.igual(Selecao(cru = a.cru)) || temDoPc()) return true
        val r = runCatching { pc.chamar(JSONObject().put("op", "selecao").put("selecao", da20(a).json()).put("base", a.json()).put("sair", 0)) }
        val nova = r.getOrNull() ?: return false
        withContext(Dispatchers.Main) {
            valeAgora(Selecao.de(nova.optJSONObject("selecao") ?: da20(a).json()))
            e.prefs.escolha20 = "feita"
        }
        return true
    }

    // ── "Baixar no celular", das telas da coleção ──

    /** O que se manda baixar ou tirar, com o nome que a pessoa vê. */
    sealed interface OQue {
        val nome: String

        data class Album(override val nome: String, val artista: String) : OQue

        data class Artista(override val nome: String) : OQue

        data class Playlist(override val nome: String, val faixas: List<Musica>) : OQue

        data class Musica(override val nome: String, val album: String, val artista: String) : OQue
    }

    private fun pastasDo(c: CatalogoPc, titulo: String, artista: String): List<AlbumPc> {
        val k = uniffi.audiophile_nucleo.chaveAlbum(artista, titulo)
        return if (k.isEmpty()) emptyList() else c.porChave[k] ?: emptyList()
    }

    private fun musicasDe(c: CatalogoPc, m: OQue.Musica): List<String> {
        val t = semAcento(m.nome)
        return pastasDo(c, m.album, m.artista).flatMap { a -> c.musicas.subList(a.de, a.ate).filter { semAcento(it.titulo) == t }.map { it.rel } }
    }

    /** A escolha com isto a mais ([por]) ou a menos. Nula: não está entre os prontos do PC. */
    private fun com(s: Selecao, c: CatalogoPc, q: OQue, por: Boolean): Selecao? {
        fun muda(l: List<String>, v: List<String>, chave: (String) -> String = { it.lowercase() }): List<String> {
            val ks = v.map(chave).toSet()
            return l.filterNot { chave(it) in ks } + if (por) v.distinct() else emptyList()
        }
        return when (q) {
            is OQue.Album -> pastasDo(c, q.nome, q.artista).map { it.pasta }.ifEmpty { null }?.let { s.copy(albuns = muda(s.albuns, it)) }
            is OQue.Artista -> {
                val n = semAcento(q.nome)
                c.albuns.filter { semAcento(it.artista) == n || semAcento(it.pastaArtista) == n }.map { it.pastaArtista }.distinct().ifEmpty { null }?.let { s.copy(artistas = muda(s.artistas, it)) }
            }
            is OQue.Playlist -> {
                val doPc = c.playlists.firstOrNull { it.nome.equals(q.nome, ignoreCase = true) }
                if (doPc != null) s.copy(playlistsMusicas = muda(s.playlistsMusicas, listOf(doPc.nome)), playlists = if (por) s.playlists else muda(s.playlists, listOf(doPc.nome)))
                else q.faixas.flatMap { musicasDe(c, it) }.ifEmpty { null }?.let { s.copy(musicas = muda(s.musicas, it, ::chaveMusica)) }
            }
            is OQue.Musica -> musicasDe(c, q).ifEmpty { null }?.let { s.copy(musicas = muda(s.musicas, it, ::chaveMusica)) }
        }
    }

    /** Já está escolhido por nome (não conta o que vem pelas mais ouvidas ou pelas "Amei"). Sem o catálogo, não se sabe. */
    fun escolhido(q: OQue): Boolean {
        val c = catalogo ?: return false
        val s = atual ?: return false
        val sem = com(s, c, q, false) ?: return false
        return sem.albuns.size < s.albuns.size || sem.artistas.size < s.artistas.size || sem.playlistsMusicas.size < s.playlistsMusicas.size || sem.playlists.size < s.playlists.size || sem.musicas.size < s.musicas.size
    }

    /** "Baixar no celular" ([por]) ou "Não baixar mais": muda a escolha no PC já, e só pergunta se algo sai do celular. */
    fun baixar(q: OQue, por: Boolean = true) {
        e.escopo.launch {
            if (pc.ligacao != Ligacao.Ok) return@launch Ui.avisar(tr("Sem o PC agora. Tente quando ele voltar."))
            if (catalogo == null) carregarCatalogo()
            val c = catalogo ?: return@launch Ui.avisarErro(tr("O PC não respondeu"))
            val a = atual ?: return@launch
            if (por && a.tudo) {
                if (e.prefs.sincronizar) Ui.avisar(tr("Tudo do PC já está na lista de baixar")) else Ui.nav?.abrir(Tela.Escolha)
                return@launch
            }
            // com outra edição em aberto, as duas vão juntas para a tela de conferir
            val pendente = mudou
            val nova = com(rascunho, c, q, por) ?: return@launch Ui.avisar(trf("{x} ainda não está pronto no PC para baixar", "x" to q.nome))
            editar { nova }
            if (pendente) {
                Ui.nav?.abrir(Tela.Escolha)
                return@launch
            }
            if (!conferir()) {
                descartar()
                return@launch Ui.avisarErro(erroPrevia ?: tr("O PC não respondeu"))
            }
            val p = previa ?: return@launch
            suspend fun gravar() {
                aplicar()?.let { m ->
                    descartar()
                    return Ui.avisarErro(m)
                }
                if (!por) return Ui.avisar(trf("{x} não baixa mais; continua para ouvir pelo PC", "x" to q.nome))
                if (q is OQue.Album) uniffi.audiophile_nucleo.chaveAlbum(q.artista, q.nome).takeIf { it.isNotEmpty() }?.let { e.prefs.albunsInteiros = (e.prefs.albunsInteiros + it).distinct() }
                if (!e.prefs.sincronizar) {
                    e.prefs.sincronizar = true
                    Sincronizacao.agendar(ctx, e.prefs, agora = true)
                }
                Ui.avisar(if (e.prefs.sincronizarSoWifi && e.streaming.redeMedida()) trf("{x} baixa quando houver Wi-Fi", "x" to q.nome) else trf("Baixando {x}", "x" to q.nome))
            }
            val sai = p.optInt("sair_musicas")
            when {
                sai == 0 -> gravar()
                else -> {
                    // fechar a pergunta é desistir: o que se grava é a prévia, só com o "sim"
                    descartar()
                    Ui.confirmar =
                        Triple(
                            trf("Tirar {n} do celular?", "n" to plural(sai, tr("música"), tr("músicas"))),
                            tr("No PC elas continuam, e dá para ouvir por lá. O que não veio do PC fica como está."),
                        ) { e.escopo.launch { gravar() } }
                }
            }
        }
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
                List(pls.length()) { pls.getJSONObject(it).let { p -> PlaylistPc(p.optString("nome"), p.optInt("musicas")) } }.semRepetir { it.nome },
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
                Registro.w("escolha.catalogo", it)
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
            val r = runCatching { pc.chamar(JSONObject().put("op", "previa_selecao").put("selecao", s.json()).put("base", base.json()).apply { pc.espacoLivre()?.let { put("livre", it.toLong()) } }) }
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
        if (e.prefs.pcOuve && e.prefs.escolha20.isEmpty()) respondeuOferta(true)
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
