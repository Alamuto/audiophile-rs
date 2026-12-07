package app.audiophile

import android.content.Context
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import java.util.concurrent.TimeUnit

/**
 * A sincronização com o PC em segundo plano (opt-in): de 6 em 6 horas e quando o PC avisa que algo
 * chegou, só no Wi-Fi e/ou carregando, conforme as configurações. A música vai para a pasta do app
 * ([Estado.pastaSync]), que entra na varredura.
 */
object Sincronizacao {
    private const val PERIODICA = "sync-periodica"
    private const val AGORA = "sync-agora"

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
            wm.enqueueUniqueWork(AGORA, ExistingWorkPolicy.KEEP, OneTimeWorkRequestBuilder<TrabalhoSync>().setConstraints(restricoes(p)).build())
        }
    }

    fun cancelar(ctx: Context) {
        val wm = WorkManager.getInstance(ctx)
        wm.cancelUniqueWork(PERIODICA)
        wm.cancelUniqueWork(AGORA)
    }
}

class TrabalhoSync(ctx: Context, params: WorkerParameters) : CoroutineWorker(ctx, params) {
    override suspend fun doWork(): Result {
        val pc = estado.pc
        if (!pc.pareado || !estado.prefs.sincronizar) return Result.success()
        return if (pc.sincronizarAgora() != null) Result.success() else Result.retry()
    }
}
