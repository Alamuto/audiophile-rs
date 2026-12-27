package app.audiophile

import android.Manifest
import android.content.ComponentName
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.ui.graphics.Color
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import app.audiophile.tema.Tema
import app.audiophile.tema.Tokens
import app.audiophile.tocar.ServicoTocador
import app.audiophile.ui.App
import app.audiophile.ui.Tela
import app.audiophile.ui.Ui
import app.audiophile.ui.coresDaCapa
import com.google.common.util.concurrent.ListenableFuture
import kotlinx.coroutines.launch

/** `Manifest.permission.ACCESS_LOCAL_NETWORK`, do Android 17. */
private const val REDE_LOCAL = "android.permission.ACCESS_LOCAL_NETWORK"

// fora da Activity: girar a tela com a pergunta aberta cria outra, e é ela que recebe a resposta
private var depoisDaRede: (() -> Unit)? = null
private var insistiu = false

class Principal : ComponentActivity() {
    private val permissao =
        if (Build.VERSION.SDK_INT >= 33) Manifest.permission.READ_MEDIA_AUDIO else Manifest.permission.READ_EXTERNAL_STORAGE

    private val pedir =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
            estado.permissao = ok
            if (ok) estado.varrer()
            // a notificação do player (Android 13+) é pedida logo depois, uma vez
            if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                pedirNotificacao.launch(Manifest.permission.POST_NOTIFICATIONS)
            }
        }
    private val pedirNotificacao = registerForActivityResult(ActivityResultContracts.RequestPermission()) {}

    private val pedirRede =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
            verRedeLocal()
            // negou de vez antes: o sistema responde sem perguntar nada
            if (!ok && insistiu && !shouldShowRequestPermissionRationale(REDE_LOCAL)) {
                runCatching { startActivity(Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, android.net.Uri.fromParts("package", packageName, null))) }
            }
            depoisDaRede?.invoke()
            depoisDaRede = null
        }

    private fun verRedeLocal() {
        val pode = Build.VERSION.SDK_INT < 37 || checkSelfPermission(REDE_LOCAL) == PackageManager.PERMISSION_GRANTED
        val ganhou = pode && !estado.redeLocal
        estado.redeLocal = pode
        if (ganhou) estado.pc.redeMudou()
    }

    /** Liga a Activity à sessão: é o que põe o serviço (e a notificação) de pé. */
    private var controle: ListenableFuture<MediaController>? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        estado.pedirPermissao = { pedir.launch(permissao) }
        estado.pedirRedeLocal = { insistir, depois ->
            insistiu = insistir
            depoisDaRede = depois
            pedirRede.launch(REDE_LOCAL)
        }
        val tinha = estado.permissao
        estado.permissao = checkSelfPermission(permissao) == PackageManager.PERMISSION_GRANTED
        // a cada abertura fria, uma varredura incremental (só lê o que mudou)
        if (estado.permissao && !tinha) estado.varrer()
        // a Activity que renasce (girou, voltou da memória) traz o mesmo pedido de antes: já foi atendido
        if (savedInstanceState == null) tratar(intent)
        // 1.0.1: procura atualização ao abrir, no máximo uma vez por dia (silencioso: só aparece se houver)
        val p0 = estado.prefs
        if (p0.atualizarAoAbrir && System.currentTimeMillis() - p0.atualizacaoUltimaProcura > 24 * 3_600_000L) {
            p0.atualizacaoUltimaProcura = System.currentTimeMillis()
            estado.escopo.launch { Atualizador.procurar(applicationContext, silencioso = true) }
        }
        setContent {
            val p = estado.prefs
            val escuroSistema = isSystemInDarkTheme()
            val papeis =
                when (p.tema) {
                    TemaEscolhido.Escuro -> p.cores.escuro
                    TemaEscolhido.Preto -> p.cores.preto
                    TemaEscolhido.Claro -> p.cores.claro
                    TemaEscolhido.Sistema -> if (escuroSistema) p.cores.escuro else p.cores.claro
                }
            val claro = papeis == p.cores.claro
            androidx.compose.runtime.LaunchedEffect(claro) {
                val barra = if (claro) SystemBarStyle.light(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT) else SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
                enableEdgeToEdge(statusBarStyle = barra, navigationBarStyle = barra)
            }
            // o acento nasce da capa que está tocando (ou é a cor fixa escolhida)
            val c = estado.colecao
            val hash = estado.tocador.atual?.let { i -> c?.faixas?.getOrNull(i)?.let { it.capa ?: c.albuns[it.album.toInt()].capa } }
            val cor = coresDaCapa(hash)
            val alvo =
                when {
                    p.acento != AcentoEscolhido.DaCapa -> Color(p.acento.cor)
                    hash != null -> cor.acento
                    else -> p.cores.destaque
                }
            Tema(alvo, papeis) { App() }
        }
    }

    override fun onStart() {
        super.onStart()
        controle = MediaController.Builder(this, SessionToken(this, ComponentName(this, ServicoTocador::class.java))).buildAsync()
        verRedeLocal()
        estado.pc.voltouAFrente()
        // quem já tinha o PC antes do Android 17: pergunta uma vez; depois, fica o aviso na tela do PC
        if (!estado.redeLocal && estado.pc.pareado && estado.permissao && !estado.prefs.redeLocalPedida) {
            estado.prefs.redeLocalPedida = true
            estado.pedirRedeLocal(false) {}
        }
    }

    override fun onStop() {
        controle?.let { MediaController.releaseFuture(it) }
        controle = null
        // girar a tela também passa por aqui, mas volta logo
        estado.pc.saiuDaFrente()
        Diagnostico.gravar()
        super.onStop()
    }

    override fun dispatchTouchEvent(e: android.view.MotionEvent): Boolean {
        Sistema.viuToque(window, e)
        return super.dispatchTouchEvent(e)
    }

    override fun dispatchKeyEvent(e: android.view.KeyEvent): Boolean {
        Sistema.viuTecla(e)
        return super.dispatchKeyEvent(e)
    }

    @Deprecated("por aqui passam todas as respostas de telas do sistema, também as do contrato novo")
    override fun onActivityResult(pedido: Int, resultado: Int, i: Intent?) {
        Registro.i("sistema.tela_respondeu", "aceitou" vale (resultado == RESULT_OK), "com_dado" vale (i?.data != null))
        @Suppress("DEPRECATION") super.onActivityResult(pedido, resultado, i)
    }

    @Deprecated("idem, para as permissões")
    override fun onRequestPermissionsResult(pedido: Int, nomes: Array<String>, r: IntArray) {
        for ((k, n) in nomes.withIndex()) Registro.passo("permissao.respondeu", "qual" vale Dado("f", n.substringAfterLast('.')), "deu" vale (r.getOrNull(k) == PackageManager.PERMISSION_GRANTED))
        @Suppress("DEPRECATION") super.onRequestPermissionsResult(pedido, nomes, r)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        tratar(intent)
    }

    /** O que pode chegar de fora: o link do QR, os atalhos do ícone, a notificação, o widget. */
    private fun tratar(i: Intent?) {
        i ?: return
        val porOnde =
            when {
                i.data?.scheme == "audiophile" -> fixo("link_de_parear")
                i.action == Intent.ACTION_SEND -> fixo("compartilhar")
                i.action == Intent.ACTION_MAIN -> fixo("icone")
                i.action?.startsWith("app.audiophile.") == true -> fixo("atalho")
                i.getBooleanExtra("abrir_player", false) -> fixo("notificacao_ou_widget")
                else -> fixo("outro")
            }
        Registro.acao("app.aberto_por", "por" vale porOnde, "acao" vale atalho(i.action)) { fazer(i) }
    }

    private fun atalho(a: String?): Dado =
        when (a) {
            "app.audiophile.EMBARALHAR" -> fixo("embaralhar")
            "app.audiophile.AMADAS" -> fixo("amadas")
            "app.audiophile.PEDIR" -> fixo("pedir")
            app.audiophile.fora.PERMITIR_TASKER -> fixo("permitir_tasker")
            else -> fixo("-")
        }

    private fun fazer(i: Intent) {
        val dados = i.data
        when {
            dados?.scheme == "audiophile" -> {
                Ui.pendente = { Ui.nav?.irPc() }
                estado.pc.pedirParaParear(dados.toString(), OrigemDoConvite.Link) { erro -> Ui.avisar(erro ?: tr("Pareado. Agora permita este celular no PC.")) }
            }
            i.action == "app.audiophile.EMBARALHAR" ->
                estado.aoCarregar { c -> estado.tocador.tocar(c, c.faixas.indices.toList(), c.faixas.indices.random(), embaralhar = true, de = Origem(tr("Embaralhando"), tr("Todas as faixas"))); Ui.player = true }
            i.action == "app.audiophile.AMADAS" ->
                estado.aoCarregar { c -> if (c.amadas.isNotEmpty()) estado.tocador.tocar(c, c.amadas, 0, de = Origem(tr("Tocando"), tr("Faixas amadas"))); Ui.pendente = { Ui.nav?.abrir(Tela.Amadas) } }
            i.action == Intent.ACTION_SEND -> {
                // os apps mandam o link sozinho ou no meio de uma frase
                val texto = i.getStringExtra(Intent.EXTRA_TEXT).orEmpty().trim()
                val pedido = linkEm(texto) ?: texto.lineSequence().firstOrNull().orEmpty().take(200)
                if (pedido.isNotBlank()) {
                    Ui.player = false
                    Ui.fila = false
                    Ui.acoes = null
                    Ui.pedirAoPc = pedido
                    Ui.pendente = { Ui.nav?.irPc() }
                    if (!estado.pc.pareado) Ui.avisar(tr("Pareie com o PC para pedir músicas"))
                }
            }
            i.action == "app.audiophile.PEDIR" -> {
                // o player e as folhas fecham para o pedido ficar à vista
                Ui.player = false
                Ui.fila = false
                Ui.acoes = null
                Ui.pendente = { Ui.nav?.irPc() }
            }
            i.action == app.audiophile.fora.PERMITIR_TASKER ->
                Ui.confirmar =
                    Triple(
                        tr("Deixar o Tasker pedir música ao PC?"),
                        tr("Qualquer app deste celular passa a poder mandar o PC buscar e baixar, sem perguntar. Dá para desligar em Configurações › PC e sincronização."),
                    ) { estado.prefs.pedidosDoTasker = true }
            i.getBooleanExtra("abrir_player", false) -> Ui.player = true
        }
    }
}

/** O primeiro endereço de um texto, sem a pontuação que vier grudada no fim. */
internal fun linkEm(texto: String): String? = Regex("https?://\\S+").find(texto)?.value?.trimEnd('.', ',', ')', '"', '\'', '!', ';')
