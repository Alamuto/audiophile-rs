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

    /** Liga a Activity à sessão: é o que põe o serviço (e a notificação) de pé. */
    private var controle: ListenableFuture<MediaController>? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        estado.pedirPermissao = { pedir.launch(permissao) }
        val tinha = estado.permissao
        estado.permissao = checkSelfPermission(permissao) == PackageManager.PERMISSION_GRANTED
        // a cada abertura fria, uma varredura incremental (só lê o que mudou)
        if (estado.permissao && !tinha) estado.varrer()
        tratar(intent)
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
        Registro.passo("veio para a frente")
        controle = MediaController.Builder(this, SessionToken(this, ComponentName(this, ServicoTocador::class.java))).buildAsync()
        estado.pc.voltouAFrente()
    }

    override fun onStop() {
        controle?.let { MediaController.releaseFuture(it) }
        controle = null
        Registro.passo("saiu da frente")
        // girar a tela também passa por aqui, mas volta logo
        estado.pc.saiuDaFrente()
        Diagnostico.gravar()
        super.onStop()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        tratar(intent)
    }

    /** O que pode chegar de fora: o link do QR, os atalhos do ícone, a notificação, o widget. */
    private fun tratar(i: Intent?) {
        i ?: return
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
