package app.audiophile.fora

import android.content.ComponentName
import android.content.Context
import android.os.Handler
import android.os.Looper
import androidx.core.content.ContextCompat
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import app.audiophile.runCatching
import app.audiophile.tocar.ServicoTocador
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * Comandos de fora do app (widget, Tasker): passam por um MediaController, que liga o serviço da sessão;
 * assim a música começa em primeiro plano, com notificação, mesmo com o app fechado.
 */
object Controle {
    private val principal = Handler(Looper.getMainLooper())

    fun executar(contexto: Context, comando: (MediaController) -> Unit) {
        // o contexto do widget (um BroadcastReceiver) não pode ligar serviços: vai o do app
        val ctx = contexto.applicationContext
        principal.post {
            val f = MediaController.Builder(ctx, SessionToken(ctx, ComponentName(ctx, ServicoTocador::class.java))).buildAsync()
            f.addListener(
                {
                    runCatching {
                        // fila vazia (processo novo): o "tocar" cai no onPlaybackResumption da sessão, que
                        // devolve a fila de antes
                        comando(f.get())
                    }
                    // solta o controle depois: o serviço já está em primeiro plano tocando
                    principal.postDelayed({ MediaController.releaseFuture(f) }, 5_000)
                },
                ContextCompat.getMainExecutor(ctx),
            )
        }
    }

    /** Para o Tasker: espera o comando ser entregue (até 10 s). */
    fun executarEsperando(ctx: Context, comando: (MediaController) -> Unit): Boolean {
        val pronto = CountDownLatch(1)
        executar(ctx) {
            comando(it)
            pronto.countDown()
        }
        return pronto.await(10, TimeUnit.SECONDS)
    }
}
