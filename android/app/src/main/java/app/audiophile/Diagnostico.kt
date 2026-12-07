package app.audiophile

import android.content.Context
import android.content.Intent
import android.os.Build
import java.io.File
import java.io.PrintWriter
import java.io.StringWriter
import java.time.Instant

/**
 * Relatório de falhas, sem serviço de terceiros: uma falha grava o rastro num arquivo do app; a tela de
 * configurações oferece mandar (pelo compartilhar do Android, para onde o usuário quiser).
 */
object Diagnostico {
    private fun arquivo(ctx: Context) = File(ctx.filesDir, "ultima-falha.txt")

    fun instalar(ctx: Context) {
        val anterior = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { t, e ->
            runCatching {
                val sw = StringWriter()
                e.printStackTrace(PrintWriter(sw))
                arquivo(ctx).writeText("${Instant.now()} na thread ${t.name}\n$sw")
            }
            anterior?.uncaughtException(t, e)
        }
    }

    fun temFalha(ctx: Context) = arquivo(ctx).exists()

    /** O texto do relatório: aparelho, versões, configurações (sem caminhos pessoais) e a última falha. */
    fun relatorio(ctx: Context): Intent {
        val p = estado.prefs
        val versao = runCatching { ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName }.getOrNull()
        val c = estado.colecao
        val texto = buildString {
            appendLine("Audiophile $versao · núcleo ${runCatching { uniffi.audiophile_nucleo.versao() }.getOrDefault("?")}")
            appendLine("Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}) · ${Build.MANUFACTURER} ${Build.MODEL}")
            appendLine("Coleção: ${c?.faixas?.size ?: 0} faixas, ${c?.albuns?.size ?: 0} álbuns")
            appendLine("ReplayGain ${p.modoGanho} · bit-perfect ${p.bitPerfeito} (${estado.tocador.saida ?: "inativo"})")
            appendLine("PC: ${estado.pc.ligacao} · ${estado.pc.caminho}")
            appendLine()
            appendLine(if (temFalha(ctx)) arquivo(ctx).readText().take(12_000) else "Nenhuma falha registrada.")
        }
        return Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_SUBJECT, "Diagnóstico do Audiophile").putExtra(Intent.EXTRA_TEXT, texto)
    }
}
