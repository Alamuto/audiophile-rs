package app.audiophile

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import android.os.Build
import android.util.Log
import java.io.File
import java.io.PrintWriter
import java.io.StringWriter
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import uniffi.audiophile_nucleo.trilhaGravar
import uniffi.audiophile_nucleo.trilhaLigar
import uniffi.audiophile_nucleo.trilhaLimpar
import uniffi.audiophile_nucleo.trilhaQueda

/**
 * As falhas, sem serviço de terceiros. Uma exceção grava o rastro com a trilha; um travamento ou uma falha
 * nativa, que o app não vê, o Android conta na abertura seguinte (Android 11+).
 */
object Diagnostico {
    /** Chamado antes de tudo no processo: a trilha anterior é lida antes de a nova cobrir o arquivo. */
    fun instalar(ctx: Context) {
        val anterior = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { t, e ->
            runCatching {
                val sw = StringWriter()
                e.printStackTrace(PrintWriter(sw))
                trilhaQueda(t.name, sw.toString())
            }
            anterior?.uncaughtException(t, e)
        }
        // até a 1.0.9 a última falha ficava aqui para sempre
        File(ctx.filesDir, "ultima-falha.txt").delete()
        val s = runCatching { trilhaLigar(File(ctx.filesDir, "logs").absolutePath) }.onFailure { Log.e("audiophile", "trilha", it) }.getOrNull()
        Registro.i("app.abriu", "versao" vale chave(versao(ctx)), "android" vale Build.VERSION.SDK_INT, "caiu_antes" vale (s?.queda != null), "escala" vale ctx.resources.configuration.fontScale, "densidade" vale ctx.resources.displayMetrics.densityDpi)
        // sempre pergunta ao Android, para marcar a saída como vista mesmo quando o rastro já veio
        val android = runCatching { peloAndroid(ctx, s?.trilha.orEmpty()) }.getOrNull()
        (s?.queda ?: android)?.let { Feedback.guardarQueda(ctx, it) }
    }

    fun gravar() {
        runCatching { trilhaGravar() }
    }

    fun versao(ctx: Context): String = runCatching { ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName }.getOrNull() ?: "?"

    /** Sistema e modelo; o nome que a pessoa deu ao aparelho não entra. */
    fun sistema() = "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}) ${Build.MANUFACTURER} ${Build.MODEL} ${Build.SUPPORTED_ABIS.firstOrNull() ?: ""}".trim()

    /** Como o processo anterior acabou, segundo o Android. Só travar e falhar contam como queda. */
    private fun peloAndroid(ctx: Context, trilha: String): String? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return null
        val sp = ctx.getSharedPreferences("diagnostico", Context.MODE_PRIVATE)
        val visto = sp.getLong("saida_vista", 0L)
        val x = ctx.getSystemService(ActivityManager::class.java)?.getHistoricalProcessExitReasons(null, 0, 1)?.firstOrNull()
        val novo = maxOf(visto, x?.timestamp ?: 0L).takeIf { it > 0L } ?: System.currentTimeMillis()
        sp.edit().putLong("saida_vista", novo).apply()
        // na primeira vez só marca: o que veio antes é de outra versão
        if (x == null || visto == 0L || x.timestamp <= visto) return null
        val motivo =
            when (x.reason) {
                ApplicationExitInfo.REASON_ANR -> "o app travou (ANR)"
                ApplicationExitInfo.REASON_CRASH_NATIVE -> "falha nativa"
                ApplicationExitInfo.REASON_CRASH -> "exceção"
                ApplicationExitInfo.REASON_LOW_MEMORY -> "sem memória"
                ApplicationExitInfo.REASON_USER_REQUESTED, ApplicationExitInfo.REASON_USER_STOPPED -> "fechado pela pessoa"
                else -> "motivo ${x.reason}"
            }
        Registro.i("app.fim_anterior", "motivo" vale x.reason, "importancia" vale x.importance, "memoria_mb" vale x.pss / 1024, "ha_s" vale (System.currentTimeMillis() - x.timestamp) / 1000, "detalhe" vale limpo(x.description))
        if (x.reason !in setOf(ApplicationExitInfo.REASON_ANR, ApplicationExitInfo.REASON_CRASH_NATIVE, ApplicationExitInfo.REASON_CRASH)) return null
        val hora = DateTimeFormatter.ofPattern("dd/MM HH:mm:ss.SSS", Locale.ROOT).format(Instant.ofEpochMilli(x.timestamp).atZone(ZoneId.systemDefault()))
        val rastro = if (x.reason == ApplicationExitInfo.REASON_ANR) runCatching { linhaPrincipal(x) }.getOrDefault("") else ""
        return "$trilha$hora QUEDA $motivo: ${trilhaLimpar(x.description.orEmpty())}\n${trilhaLimpar(rastro)}"
    }

    /** Do despejo de um travamento (centenas de KB de todas as linhas), só o que a linha da tela fazia. */
    private fun linhaPrincipal(x: ApplicationExitInfo): String {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return ""
        return x.traceInputStream?.bufferedReader()?.use { r ->
            r.lineSequence().take(20_000).dropWhile { !it.startsWith("\"main\"") }.takeWhile { it.isNotBlank() }.take(80).joinToString("\n")
        }.orEmpty()
    }
}
