package app.audiophile

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/**
 * 1.0.1: o atualizador do celular. Olha o último lançamento em Alamuto/audiophile-releases (a mesma fonte do
 * PC), baixa o APK, confere o SHA-256 que o GitHub publica e entrega ao instalador do Android, que pede a
 * confirmação. A chave de assinatura é a mesma, então instala por cima sem perder nada.
 */
object Atualizador {
    private const val API = "https://api.github.com/repos/Alamuto/audiophile-releases/releases/latest"

    /** Sem a API (limite de 60 consultas por hora por IP): a página redireciona para a tag mais nova. */
    private const val PAGINA = "https://github.com/Alamuto/audiophile-releases/releases"

    data class Versao(val nome: String, val url: String, val sha256: String, val tamanho: Long, val notas: String)

    sealed interface Situacao {
        data object Parado : Situacao
        data object Procurando : Situacao
        data object EmDia : Situacao
        data class Disponivel(val v: Versao) : Situacao
        data class Baixando(val v: Versao, val frac: Float) : Situacao
        data class Instalando(val v: Versao) : Situacao
        data class Falhou(val motivo: String) : Situacao
    }

    var situacao by mutableStateOf<Situacao>(Situacao.Parado)
        private set

    fun versaoInstalada(ctx: Context): String = ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName ?: "0"

    /** "1.2.10" > "1.2.9"; o "v" da tag não atrapalha. */
    fun maisNova(a: String, b: String): Boolean {
        fun partes(s: String) = s.trimStart('v', 'V').substringBefore('-').split('.').map { it.toIntOrNull() ?: 0 }
        val x = partes(a)
        val y = partes(b)
        for (i in 0 until maxOf(x.size, y.size)) {
            val d = x.getOrElse(i) { 0 } - y.getOrElse(i) { 0 }
            if (d != 0) return d > 0
        }
        // mesmos números: a final é mais nova que a prévia ("2.0.0" > "2.0.0-previa.1")
        return '-' in b && '-' !in a
    }

    private fun ler(url: String): String {
        val c = URL(url).openConnection() as HttpURLConnection
        c.setRequestProperty("Accept", "application/vnd.github+json")
        c.setRequestProperty("User-Agent", "Audiophile-Android")
        c.connectTimeout = 15_000
        c.readTimeout = 20_000
        try {
            Registro.i("rede.pedido", "servico" vale fixo("versoes"), "status" vale c.responseCode)
            if (c.responseCode != 200) error("HTTP ${c.responseCode}")
            return c.inputStream.bufferedReader().use { it.readText() }
        } finally {
            c.disconnect()
        }
    }

    /** A versão pela API do GitHub (com o "digest" e as notas). */
    private fun pelaApi(): Versao? {
        val j = JSONObject(ler(API))
        val tag = j.optString("tag_name")
        val ativos = j.optJSONArray("assets") ?: return null
        var apk: JSONObject? = null
        var soma: JSONObject? = null
        for (i in 0 until ativos.length()) {
            val a = ativos.getJSONObject(i)
            val n = a.optString("name")
            if (n.endsWith(".apk")) apk = a
            if (n.endsWith(".apk.sha256")) soma = a
        }
        val a = apk ?: return null
        // o GitHub publica o "digest" de cada arquivo; sem ele, o .sha256 ao lado
        var sha = a.optString("digest").removePrefix("sha256:").lowercase()
        if (sha.length != 64 && soma != null) sha = ler(soma.getString("browser_download_url")).trim().take(64).lowercase()
        if (sha.length != 64) error(tr("o lançamento não traz o SHA-256"))
        return Versao(tag.trimStart('v', 'V'), a.getString("browser_download_url"), sha, a.optLong("size"), j.optString("body"))
    }

    /**
     * A versão sem a API: `releases/latest` redireciona para `releases/tag/vX`, e os arquivos têm nome fixo
     * (`Audiophile-X.apk` e o `.sha256` ao lado, que não contam no limite da API).
     */
    private fun pelaPagina(): Versao {
        val c = URL("$PAGINA/latest").openConnection() as HttpURLConnection
        c.instanceFollowRedirects = false
        c.setRequestProperty("User-Agent", "Audiophile-Android")
        c.connectTimeout = 15_000
        c.readTimeout = 20_000
        val destino = try {
            c.responseCode
            c.getHeaderField("Location") ?: error("HTTP ${c.responseCode}")
        } finally {
            c.disconnect()
        }
        val tag = destino.substringAfterLast("/tag/", "").ifEmpty { error(tr("sem conexão")) }
        val nome = tag.trimStart('v', 'V')
        val url = "$PAGINA/download/$tag/Audiophile-$nome.apk"
        val sha = ler("$url.sha256").trim().take(64).lowercase()
        if (sha.length != 64) error(tr("o lançamento não traz o SHA-256"))
        return Versao(nome, url, sha, 0L, "")
    }

    /** Procura. `silencioso` (ao abrir): não mostra "em dia" nem falha de rede. */
    suspend fun procurar(ctx: Context, silencioso: Boolean = false): Versao? {
        if (situacao is Situacao.Baixando || situacao is Situacao.Instalando) return null
        if (!silencioso) situacao = Situacao.Procurando
        val r = withContext(Dispatchers.IO) {
            // a API primeiro (traz as notas); recusada ou fora do ar, a página
            runCatching { Registro.medir("versao.pela_api") { pelaApi() } ?: pelaPagina() }.recoverCatching { Registro.medir("versao.pela_pagina") { pelaPagina() } }
        }
        val v = r.getOrNull()
        situacao =
            when {
                r.isFailure -> if (silencioso) Situacao.Parado else Situacao.Falhou(motivo(r.exceptionOrNull(), tr("sem conexão")))
                v != null && maisNova(v.nome, versaoInstalada(ctx)) -> Situacao.Disponivel(v)
                else -> if (silencioso) Situacao.Parado else Situacao.EmDia
            }
        Registro.i("versao.procurou", "sozinho" vale silencioso, "ha_nova" vale (situacao is Situacao.Disponivel), "falhou" vale r.isFailure)
        return (situacao as? Situacao.Disponivel)?.v
    }

    /**
     * Começa a baixar no escopo do app: o download não pode depender da tela que o pediu (o cartão do Início saía
     * da tela ao começar e levava o download junto, parado em 0%).
     */
    fun iniciar(ctx: Context, v: Versao) {
        estado.escopo.launch { instalar(ctx.applicationContext, v) }
    }

    /** Procura no escopo do app (o botão "Procurar agora"). */
    fun iniciarProcura(ctx: Context) {
        estado.escopo.launch { procurar(ctx.applicationContext) }
    }

    /** Baixa, confere e pede ao Android para instalar. */
    suspend fun instalar(ctx: Context, v: Versao) {
        if (situacao is Situacao.Baixando || situacao is Situacao.Instalando) return
        situacao = Situacao.Baixando(v, 0f)
        Registro.i("versao.baixa", "mb" vale v.tamanho / 1_000_000)
        val arquivo = withContext(Dispatchers.IO) {
            runCatching {
                val dir = File(ctx.cacheDir, "atualizacao").apply { deleteRecursively(); mkdirs() }
                val f = File(dir, "Audiophile-${v.nome}.apk")
                val c = URL(v.url).openConnection() as HttpURLConnection
                c.setRequestProperty("User-Agent", "Audiophile-Android")
                c.connectTimeout = 15_000
                c.readTimeout = 30_000
                val md = MessageDigest.getInstance("SHA-256")
                try {
                    if (c.responseCode != 200) error("HTTP ${c.responseCode}")
                    val total = if (v.tamanho > 0) v.tamanho else c.contentLengthLong
                    var feito = 0L
                    var ultimo = 0f
                    c.inputStream.use { ent ->
                        f.outputStream().use { sai ->
                            val buf = ByteArray(64 * 1024)
                            while (true) {
                                val n = ent.read(buf)
                                if (n < 0) break
                                sai.write(buf, 0, n)
                                md.update(buf, 0, n)
                                feito += n
                                val frac = if (total > 0) feito.toFloat() / total else 0f
                                if (frac - ultimo >= 0.01f) {
                                    ultimo = frac
                                    withContext(Dispatchers.Main) { situacao = Situacao.Baixando(v, frac) }
                                }
                            }
                        }
                    }
                } finally {
                    c.disconnect()
                }
                val sha = md.digest().joinToString("") { "%02x".format(it) }
                if (sha != v.sha256) {
                    f.delete()
                    error(tr("o arquivo baixado não confere (SHA-256)"))
                }
                f
            }
        }
        val f = arquivo.getOrElse {
            Registro.w("versao.download", it)
            Registro.falhou(it)
            situacao = if (it is CancellationException) Situacao.Disponivel(v) else Situacao.Falhou(motivo(it, tr("falhou o download")))
            return
        }
        situacao = Situacao.Instalando(v)
        val ok = withContext(Dispatchers.IO) {
            runCatching {
                val pi = ctx.packageManager.packageInstaller
                val p = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
                p.setAppPackageName(ctx.packageName)
                if (Build.VERSION.SDK_INT >= 31) p.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
                val id = pi.createSession(p)
                pi.openSession(id).use { s ->
                    s.openWrite("base.apk", 0, f.length()).use { sai -> f.inputStream().use { it.copyTo(sai) }; s.fsync(sai) }
                    val intent = Intent(ctx, RecebeInstalacao::class.java)
                    val flags = PendingIntent.FLAG_UPDATE_CURRENT or (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0)
                    s.commit(PendingIntent.getBroadcast(ctx, id, intent, flags).intentSender)
                }
            }
        }
        ok.onFailure { Registro.w("versao.instalar", it); situacao = Situacao.Falhou(it.message ?: tr("o Android recusou a instalação")) }
    }

    /** Sem rede, a mensagem do sistema vem em inglês e fala do servidor: a pessoa só precisa saber que está sem conexão. */
    private fun motivo(x: Throwable?, senao: String): String =
        when (x) {
            is java.net.UnknownHostException, is java.net.SocketException, is java.net.SocketTimeoutException -> tr("sem conexão")
            else -> x?.message ?: senao
        }

    internal fun terminou(ok: Boolean, msg: String?) {
        situacao = if (ok) Situacao.Parado else Situacao.Falhou(msg ?: tr("a instalação não terminou"))
    }
}

/** O instalador do Android responde aqui: pede a confirmação do usuário ou diz como acabou. */
class RecebeInstalacao : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent) {
        Registro.i("versao.instalador", "status" vale intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE), "motivo" vale limpo(intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)))
        when (val st = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val confirmar = (if (Build.VERSION.SDK_INT >= 33) intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java) else intent.getParcelableExtra(Intent.EXTRA_INTENT))
                confirmar?.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)?.let { ctx.startActivity(it) }
            }
            PackageInstaller.STATUS_SUCCESS -> Atualizador.terminou(true, null)
            PackageInstaller.STATUS_FAILURE_ABORTED -> Atualizador.terminou(false, tr("instalação cancelada"))
            else -> Atualizador.terminou(false, intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE) ?: "status $st")
        }
    }
}
