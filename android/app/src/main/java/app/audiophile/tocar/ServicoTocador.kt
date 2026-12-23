package app.audiophile.tocar

import app.audiophile.tr
import android.app.PendingIntent
import android.content.Intent
import androidx.annotation.OptIn
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.LibraryResult
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaSession
import app.audiophile.Principal
import app.audiophile.Colecao
import app.audiophile.QualAlbum
import app.audiophile.Streaming
import app.audiophile.estado
import com.google.common.collect.ImmutableList
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import java.io.File

/**
 * A sessão de mídia: notificação, tela de bloqueio, fones com botão, relógio e Android Auto. O player é
 * o mesmo do app ([app.audiophile.Tocador.sessao]); o serviço só o expõe.
 *
 * A árvore do Auto: Início → Tocadas recentemente · Amadas · Álbuns · Artistas → faixas. Tocar uma
 * faixa de um álbum toca o álbum a partir dela (como no app).
 */
@OptIn(UnstableApi::class)
class ServicoTocador : MediaLibraryService() {
    private var sessao: MediaLibrarySession? = null

    override fun onCreate() {
        super.onCreate()
        val abrir =
            PendingIntent.getActivity(
                this,
                0,
                Intent(this, Principal::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP).putExtra("abrir_player", true),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
        sessao = MediaLibrarySession.Builder(this, estado.tocador.sessao, Arvore()).setSessionActivity(abrir).build()
    }

    override fun onGetSession(info: MediaSession.ControllerInfo): MediaLibrarySession? = sessao

    override fun onTaskRemoved(rootIntent: Intent?) {
        // "parar ao fechar": tirar o app dos recentes para a música; sem a opção, só para se já estava pausado
        val p = estado.tocador.player
        if (estado.prefs.pararAoFechar || !p.playWhenReady || p.mediaItemCount == 0) {
            estado.tocador.parar()
            stopSelf()
        }
    }

    override fun onDestroy() {
        // a sessão vai embora; o player é do processo e continua (pausado) para o app
        sessao?.release()
        sessao = null
        super.onDestroy()
    }

    private inner class Arvore : MediaLibrarySession.Callback {
        // "tocar" com o player vazio (widget, fone Bluetooth, cartão "retomar" do sistema): a fila de antes
        override fun onPlaybackResumption(s: MediaSession, c: MediaSession.ControllerInfo): ListenableFuture<MediaSession.MediaItemsWithStartPosition> =
            estado.tocador.paraRetomar()?.let { Futures.immediateFuture(it) }
                ?: Futures.immediateFailedFuture(UnsupportedOperationException("nada para retomar"))

        override fun onGetLibraryRoot(
            s: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<MediaItem>> = Futures.immediateFuture(LibraryResult.ofItem(pasta(RAIZ, "Audiophile"), params))

        override fun onGetChildren(
            s: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            id: String,
            pagina: Int,
            tamanho: Int,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> {
            val todos = filhos(id) ?: return Futures.immediateFuture(LibraryResult.ofError(LibraryResult.RESULT_ERROR_BAD_VALUE))
            val de = (pagina * tamanho).coerceAtMost(todos.size)
            val ate = (de + tamanho).coerceAtMost(todos.size)
            return Futures.immediateFuture(LibraryResult.ofItemList(ImmutableList.copyOf(todos.subList(de, ate)), params))
        }

        override fun onGetItem(s: MediaLibrarySession, browser: MediaSession.ControllerInfo, id: String): ListenableFuture<LibraryResult<MediaItem>> {
            val item = if (id.startsWith(FAIXA)) estado.tocador.item(id.removePrefix(FAIXA)) else filhos(RAIZ)?.firstOrNull { it.mediaId == id }
            return Futures.immediateFuture(if (item != null) LibraryResult.ofItem(item, null) else LibraryResult.ofError(LibraryResult.RESULT_ERROR_BAD_VALUE))
        }

        override fun onAddMediaItems(s: MediaSession, c: MediaSession.ControllerInfo, itens: MutableList<MediaItem>): ListenableFuture<MutableList<MediaItem>> =
            Futures.immediateFuture(itens.mapNotNull { resolver(it) }.toMutableList())

        override fun onSetMediaItems(
            s: MediaSession,
            c: MediaSession.ControllerInfo,
            itens: MutableList<MediaItem>,
            inicio: Int,
            posicao: Long,
        ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> {
            // uma faixa só (o Auto, o Assistente): toca o álbum dela a partir dela
            val col = estado.colecao
            if (itens.size == 1 && col != null) {
                val caminho = itens[0].mediaId.removePrefix(FAIXA)
                val i = col.porCaminho[caminho]
                if (i != null) {
                    val album = col.faixasDoAlbum(col.faixas[i].album.toInt())
                    val lista = album.map { estado.tocador.item(col.faixas[it].caminho) }
                    return Futures.immediateFuture(MediaSession.MediaItemsWithStartPosition(lista, album.indexOf(i).coerceAtLeast(0), posicao))
                }
            }
            val lista = itens.mapNotNull { resolver(it) }
            return Futures.immediateFuture(MediaSession.MediaItemsWithStartPosition(lista, inicio.coerceIn(0, (lista.size - 1).coerceAtLeast(0)), posicao))
        }
    }

    /** Um item pedido por um controle de fora vira um item tocável (com URI). */
    private fun resolver(m: MediaItem): MediaItem? {
        val caminho = m.mediaId.removePrefix(FAIXA)
        return if (caminho.startsWith(Streaming.PREFIXO) || File(caminho).exists()) estado.tocador.item(caminho) else null
    }

    private fun filhos(id: String): List<MediaItem>? {
        val c = estado.colecao ?: return emptyList()
        return when {
            id == RAIZ ->
                listOf(pasta(RECENTES, tr("Tocadas recentemente")), pasta(AMADAS, tr("Amadas")), pasta(ALBUNS, tr("Álbuns")), pasta(ARTISTAS, tr("Artistas")))
            id == RECENTES -> c.albunsRecentes.take(30).map { albumItem(c, it) }
            id == AMADAS -> c.amadas.map { faixaItem(c.faixas[it].caminho) }
            id == ALBUNS -> c.albunsNovos.map { albumItem(c, it) }
            id == ARTISTAS ->
                c.artistasPrincipais.map { a ->
                    pasta("$ARTISTA${c.artistas[a].nome}", c.artistas[a].nome, capa = c.capaDoArtista(c.artistas[a]), tipo = MediaMetadata.MEDIA_TYPE_ARTIST)
                }
            id.startsWith(ARTISTA) -> c.artistaPorNome[id.removePrefix(ARTISTA)]?.let { r -> c.artistas[r].albuns.map { albumItem(c, it.toInt()) } }
            id.startsWith(ALBUM) -> c.ondeAlbum(id.removePrefix(ALBUM).split(SEP).let { QualAlbum(it[0], it.getOrElse(1) { "" }, it.getOrElse(2) { "" }) })?.let { a -> c.faixasDoAlbum(a).map { faixaItem(c.faixas[it].caminho) } }
            else -> null
        }
    }

    /** O carro guarda a lista e volta com o ID muito depois: vai a identidade, não a posição. */
    private fun albumItem(c: Colecao, a: Int): MediaItem {
        val al = c.albuns[a]
        return pasta(c.qualAlbum(a).let { "$ALBUM${it.titulo}$SEP${it.artista}$SEP${it.faixa}" }, al.titulo, al.artista, al.capa, MediaMetadata.MEDIA_TYPE_ALBUM)
    }

    private fun faixaItem(caminho: String): MediaItem {
        val m = estado.tocador.item(caminho)
        return m.buildUpon().setMediaId("$FAIXA$caminho").build()
    }

    private fun pasta(id: String, titulo: String, sub: String? = null, capa: String? = null, tipo: Int = MediaMetadata.MEDIA_TYPE_FOLDER_MIXED): MediaItem {
        val m = MediaMetadata.Builder().setTitle(titulo).setSubtitle(sub).setIsBrowsable(true).setIsPlayable(false).setMediaType(tipo)
        capa?.let { h -> estado.caminhoCapa(h, false)?.let { m.setArtworkUri(app.audiophile.fora.ProvedorCapas.uri(h, false)) } }
        return MediaItem.Builder().setMediaId(id).setMediaMetadata(m.build()).build()
    }

    private companion object {
        const val RAIZ = "raiz"
        const val RECENTES = "recentes"
        const val AMADAS = "amadas"
        const val ALBUNS = "albuns"
        const val ARTISTAS = "artistas"
        const val ALBUM = "album:"
        const val ARTISTA = "artista:"
        const val FAIXA = "faixa:"
        const val SEP = '\u001f'
    }
}
