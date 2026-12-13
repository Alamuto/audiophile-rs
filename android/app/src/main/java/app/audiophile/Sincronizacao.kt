package app.audiophile

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.text.format.Formatter
import androidx.core.app.NotificationCompat
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.audiophile_nucleo.AndamentoSync

/**
 * A sincronização com o PC em segundo plano (opt-in): de 6 em 6 horas e quando o PC avisa que algo
 * chegou, só no Wi-Fi e/ou carregando, conforme as configurações. A música vai para a pasta do app
 * ([Estado.pastaSync]), que entra na varredura. Toda rodada passa por aqui (o botão também), com o
 * andamento na notificação; o [Pc] garante uma rodada por vez.
 */
object Sincronizacao {
    private const val PERIODICA = "sync-periodica"
    private const val AGORA = "sync-agora"
    const val PELA_PESSOA = "pela-pessoa"
    private const val PELO_USUARIO = "sync-usuario"

    private fun restricoes(p: Preferencias) =
        Constraints.Builder()
            .setRequiredNetworkType(if (p.sincronizarSoWifi) NetworkType.UNMETERED else NetworkType.CONNECTED)
            .setRequiresCharging(p.sincronizarCarregando)
            .setRequiresStorageNotLow(true)
            .build()

    /** Liga (ou reajusta) a periódica; com `agora`, também uma rodada já. */
    fun agendar(ctx: Context, p: Preferencias, agora: Boolean) {
        val wm = WorkManager.getInstance(ctx)
        if (!p.sincronizar) return cancelar(ctx)
        wm.enqueueUniquePeriodicWork(
            PERIODICA,
            ExistingPeriodicWorkPolicy.UPDATE,
            PeriodicWorkRequestBuilder<TrabalhoSync>(6, TimeUnit.HOURS).setConstraints(restricoes(p)).build(),
        )
        if (agora) {
            // no meio de uma rodada, o que chegou entra numa rodada a mais no fim dela
            if (estado.pc.sincronizando) estado.pc.pedirOutraRodada()
            else wm.enqueueUniqueWork(AGORA, ExistingWorkPolicy.KEEP, OneTimeWorkRequestBuilder<TrabalhoSync>().setConstraints(restricoes(p)).build())
        }
    }

    /** "Sincronizar agora": quem pediu foi a pessoa, então vale qualquer rede (e não espera a carga). */
    fun agoraPeloUsuario(ctx: Context) {
        if (estado.pc.sincronizando) return estado.pc.pedirOutraRodada()
        val r = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()
        val w = OneTimeWorkRequestBuilder<TrabalhoSync>().setConstraints(r).setInputData(workDataOf(PELA_PESSOA to true)).build()
        WorkManager.getInstance(ctx).enqueueUniqueWork(PELO_USUARIO, ExistingWorkPolicy.KEEP, w)
    }

    fun cancelar(ctx: Context) {
        val wm = WorkManager.getInstance(ctx)
        wm.cancelUniqueWork(PERIODICA)
        wm.cancelUniqueWork(AGORA)
        wm.cancelUniqueWork(PELO_USUARIO)
    }

    /** "12 de 340 arquivos · álbum 3 de 20" */
    fun linhaArquivos(s: AndamentoSync): String {
        val arq = trf("{feitos} de {total} arquivos", "feitos" to s.arquivosFeitos, "total" to s.arquivos)
        return if (s.albuns > 1u) arq + " · " + trf("álbum {n} de {total}", "n" to minOf(s.albunsFeitos + 1u, s.albuns), "total" to s.albuns) else arq
    }

    /** "1,2 GB de 8,4 GB · 3,1 MB/s · faltam ~35 min" (sem velocidade ainda: só o tamanho). */
    fun linhaBytes(ctx: Context, s: AndamentoSync, velocidade: Long): String {
        val t = trf("{feito} de {total}", "feito" to Formatter.formatShortFileSize(ctx, s.bytesFeitos.toLong()), "total" to Formatter.formatShortFileSize(ctx, s.bytes.toLong()))
        if (velocidade <= 0L) return t
        val falta = (s.bytes - minOf(s.bytesFeitos, s.bytes)).toLong() / velocidade
        return t + " · " + Formatter.formatShortFileSize(ctx, velocidade) + "/s · " + faltam(falta)
    }

    fun faltam(segundos: Long): String = when {
        segundos < 60 -> tr("falta menos de 1 min")
        segundos < 3600 -> trf("faltam ~{n} min", "n" to (segundos + 59) / 60)
        else -> trf("faltam ~{h} h {m} min", "h" to segundos / 3600, "m" to (segundos % 3600) / 60)
    }

    const val CANAL = "sincronia"
    const val NOTA = 7301

    fun criarCanal(ctx: Context) {
        val nm = ctx.getSystemService(NotificationManager::class.java)
        if (nm.getNotificationChannel(CANAL) == null) {
            nm.createNotificationChannel(NotificationChannel(CANAL, tr("Receber do PC"), NotificationManager.IMPORTANCE_LOW).apply { setShowBadge(false) })
        }
    }

    fun nota(ctx: Context, s: AndamentoSync?, velocidade: Long): android.app.Notification {
        criarCanal(ctx)
        val abrir = ctx.packageManager.getLaunchIntentForPackage(ctx.packageName)?.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
        val b =
            NotificationCompat.Builder(ctx, CANAL)
                .setSmallIcon(R.drawable.media3_notification_small_icon)
                .setContentTitle(tr("Recebendo música do PC"))
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setSilent(true)
                .setCategory(NotificationCompat.CATEGORY_PROGRESS)
        abrir?.let { b.setContentIntent(android.app.PendingIntent.getActivity(ctx, 0, it, android.app.PendingIntent.FLAG_IMMUTABLE)) }
        if (s == null || s.arquivos == 0uL) {
            b.setContentText(tr("O PC está montando a lista…")).setProgress(0, 0, true)
        } else {
            val pct = if (s.bytes > 0uL) (s.bytesFeitos.toDouble() * 1000 / s.bytes.toDouble()).toInt() else 0
            b.setContentText(linhaArquivos(s))
                .setSubText(linhaBytes(ctx, s, velocidade))
                .setStyle(NotificationCompat.BigTextStyle().bigText(linhaArquivos(s) + "\n" + linhaBytes(ctx, s, velocidade) + (if (s.atual.isNotBlank()) "\n" + s.atual.substringAfterLast('/') else "")))
                .setProgress(1000, pct, false)
        }
        return b.build()
    }
}

class TrabalhoSync(ctx: Context, params: WorkerParameters) : CoroutineWorker(ctx, params) {
    private fun info(s: AndamentoSync?, v: Long): ForegroundInfo {
        val n = Sincronizacao.nota(applicationContext, s, v)
        return if (Build.VERSION.SDK_INT >= 29) ForegroundInfo(Sincronizacao.NOTA, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        else ForegroundInfo(Sincronizacao.NOTA, n)
    }

    override suspend fun getForegroundInfo(): ForegroundInfo = info(null, 0L)

    override suspend fun doWork(): Result {
        val pc = estado.pc
        if (!pc.pareado || !estado.prefs.sincronizar) return Result.success()
        // já há uma rodada: ela faz mais uma no fim (não abre outra junto)
        if (pc.sincronizando) {
            pc.pedirOutraRodada()
            return Result.success()
        }
        // em primeiro plano: o andamento na notificação e sem o corte de 10 min do WorkManager (sincronia
        // grande); o Android pode recusar vindo do segundo plano, e aí segue sem a notificação
        val emFrente = runCatching { setForeground(info(null, 0L)) }.isSuccess
        val fim = coroutineScope {
            val nota =
                if (!emFrente) null
                else launch {
                    while (true) {
                        delay(1500)
                        runCatching { setForeground(info(pc.sync, pc.velocidadeSync)) }
                    }
                }
            val f = pc.sincronizarAgora(inputData.getBoolean(Sincronizacao.PELA_PESSOA, false))
            nota?.cancel()
            f
        }
        // adiada pelo relay: volta sozinha quando o caminho ficar direto (Pc.redeMudou / acompanharCaminho)
        return if (fim != null || pc.adiadaPeloRelay) Result.success() else Result.retry()
    }
}
