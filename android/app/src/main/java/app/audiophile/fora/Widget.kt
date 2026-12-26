package app.audiophile.fora

import app.audiophile.Registro
import app.audiophile.runCatching
import app.audiophile.tr
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.BitmapFactory
import android.widget.RemoteViews
import app.audiophile.Principal
import app.audiophile.R
import app.audiophile.estado

/**
 * O widget "Tocando agora": capa, título, artista e anterior/tocar/próxima. Atualizado pelo tocador a
 * cada troca de faixa ou de estado; os botões falam com a sessão pelo [Controle].
 */
class Widget : AppWidgetProvider() {
    override fun onUpdate(ctx: Context, gerente: AppWidgetManager, ids: IntArray) = atualizar(ctx)

    override fun onReceive(ctx: Context, intent: Intent) {
        when (intent.action) {
            TOCAR -> Registro.acao("widget.tocar") { Controle.executar(ctx) { if (it.isPlaying) it.pause() else { it.prepare(); it.play() } } }
            PROXIMA -> Registro.acao("widget.proxima") { Controle.executar(ctx) { it.seekToNext() } }
            ANTERIOR -> Registro.acao("widget.anterior") { Controle.executar(ctx) { it.seekToPrevious() } }
            else -> super.onReceive(ctx, intent)
        }
    }

    companion object {
        const val TOCAR = "app.audiophile.widget.TOCAR"
        const val PROXIMA = "app.audiophile.widget.PROXIMA"
        const val ANTERIOR = "app.audiophile.widget.ANTERIOR"

        private fun acao(ctx: Context, a: String, n: Int) =
            PendingIntent.getBroadcast(ctx, n, Intent(ctx, Widget::class.java).setAction(a), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

        fun atualizar(ctx: Context) {
            val gerente = AppWidgetManager.getInstance(ctx)
            val ids = gerente.getAppWidgetIds(ComponentName(ctx, Widget::class.java))
            if (ids.isEmpty()) return
            val t = estado.tocador
            val c = estado.colecao
            val f = t.atual?.let { c?.faixas?.getOrNull(it) }
            val v = RemoteViews(ctx.packageName, R.layout.widget)
            v.setTextViewText(R.id.w_titulo, f?.titulo ?: tr("Nada tocando"))
            v.setTextViewText(R.id.w_artista, f?.artistas?.joinToString(", ") ?: tr("Toque para abrir o Audiophile"))
            val hash = f?.let { it.capa ?: c?.albuns?.getOrNull(it.album.toInt())?.capa }
            val bmp = hash?.let { estado.caminhoCapa(it, false) }?.let { runCatching { BitmapFactory.decodeFile(it) }.getOrNull() }
            if (bmp != null) v.setImageViewBitmap(R.id.w_capa, bmp) else v.setImageViewResource(R.id.w_capa, R.drawable.w_disco)
            v.setImageViewResource(R.id.w_tocar, if (t.tocando) R.drawable.w_pausar else R.drawable.w_tocar)
            v.setContentDescription(R.id.w_tocar, if (t.tocando) tr("Pausar") else tr("Tocar"))
            v.setOnClickPendingIntent(R.id.w_tocar, acao(ctx, TOCAR, 1))
            v.setOnClickPendingIntent(R.id.w_proxima, acao(ctx, PROXIMA, 2))
            v.setOnClickPendingIntent(R.id.w_anterior, acao(ctx, ANTERIOR, 3))
            val abrir = PendingIntent.getActivity(ctx, 4, Intent(ctx, Principal::class.java).putExtra("abrir_player", f != null), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            v.setOnClickPendingIntent(R.id.w_corpo, abrir)
            gerente.updateAppWidget(ids, v)
        }
    }
}
