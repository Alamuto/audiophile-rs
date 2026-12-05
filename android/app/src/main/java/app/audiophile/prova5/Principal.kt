package app.audiophile.prova5

import android.content.ClipData
import android.content.ClipboardManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.HapticFeedbackConstants
import android.view.View
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import uniffi.audiophile_nucleo.Comando
import uniffi.audiophile_nucleo.ErroNucleo
import uniffi.audiophile_nucleo.EstadoPedido
import uniffi.audiophile_nucleo.Ouvinte
import uniffi.audiophile_nucleo.Permissao
import uniffi.audiophile_nucleo.Receptor
import uniffi.audiophile_nucleo.Transferencia
import uniffi.audiophile_nucleo.abrirReceptor
import uniffi.audiophile_nucleo.autorizar
import uniffi.audiophile_nucleo.eco
import uniffi.audiophile_nucleo.estados
import uniffi.audiophile_nucleo.simularPedido
import uniffi.audiophile_nucleo.versao

private const val TAG = "prova5"

/** Estado da tela; o núcleo escreve de threads do Rust, então tudo passa pela thread principal. */
class Modelo : Ouvinte {
    private val principal = Handler(Looper.getMainLooper())
    val passos = mutableStateListOf<EstadoPedido>()
    var transferencia by mutableStateOf<Transferencia?>(null)
    var aoMudar: ((EstadoPedido) -> Unit)? = null
    var aoTerminar: ((Transferencia) -> Unit)? = null

    override fun pedidoMudou(id: ULong, estado: EstadoPedido) {
        principal.post {
            passos += estado
            aoMudar?.invoke(estado)
        }
    }

    override fun transferencia(t: Transferencia) {
        principal.post {
            transferencia = t
            if (t.blake3 != null) aoTerminar?.invoke(t)
        }
    }
}

class Principal : ComponentActivity() {
    private val modelo = Modelo()
    private var receptor: Receptor? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        // fundo sempre escuro: ícones claros nas barras do sistema
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        setContent { Tela(modelo) { receptor = it } }
    }

    override fun onDestroy() {
        receptor?.close()
        super.onDestroy()
    }
}

private fun View.vibrar(tipo: Int) {
    performHapticFeedback(tipo)
}

private val confirmar =
    if (Build.VERSION.SDK_INT >= 30) HapticFeedbackConstants.CONFIRM
    else HapticFeedbackConstants.VIRTUAL_KEY
private val rejeitar =
    if (Build.VERSION.SDK_INT >= 30) HapticFeedbackConstants.REJECT
    else HapticFeedbackConstants.LONG_PRESS
private val tique =
    if (Build.VERSION.SDK_INT >= 34) HapticFeedbackConstants.SEGMENT_FREQUENT_TICK
    else HapticFeedbackConstants.CLOCK_TICK

private val mono = FontFamily.Monospace

/** Números no formato brasileiro (2.312 ns, 183,0 µs). */
private val br = java.util.Locale.forLanguageTag("pt-BR")

@Composable
private fun Tela(modelo: Modelo, guardarReceptor: (Receptor) -> Unit) {
    val rolagem = rememberScrollState()
    Column(
        Modifier.fillMaxSize()
            .background(T.bg)
            .windowInsetsPadding(WindowInsets.safeDrawing)
            .verticalScroll(rolagem)
            .padding(horizontal = T.x4, vertical = T.x6),
        verticalArrangement = Arrangement.spacedBy(T.x4),
    ) {
        Entrada(0) { Cabecalho() }
        Entrada(1) { CartaoChamadas() }
        Entrada(2) { CartaoEstados() }
        Entrada(3) { CartaoPermissoes() }
        Entrada(4) { CartaoPedido(modelo) }
        Entrada(5) { CartaoIroh(modelo, guardarReceptor) }
    }
}

/** Cada cartão entra com a mola "smooth", em cascata de 45 ms. */
@Composable
private fun Entrada(ordem: Int, conteudo: @Composable () -> Unit) {
    val p = remember { Animatable(0f) }
    LaunchedEffect(Unit) {
        delay(45L * ordem)
        p.animateTo(1f, T.smooth())
    }
    Box(
        Modifier.graphicsLayer {
            alpha = p.value
            translationY = (1f - p.value) * 24.dp.toPx()
        }
    ) {
        conteudo()
    }
}

@Composable
private fun Cabecalho() {
    Column(verticalArrangement = Arrangement.spacedBy(T.x1)) {
        Text("Núcleo Rust no Android", color = T.text, fontSize = 26.sp, fontWeight = FontWeight.SemiBold)
        Text(
            "${versao()} · ${Build.SUPPORTED_ABIS.first()} · Android ${Build.VERSION.RELEASE}",
            color = T.muted,
            fontSize = 14.sp,
        )
    }
}

@Composable
private fun Cartao(titulo: String, faixa: Color = T.outline, conteudo: @Composable () -> Unit) {
    val corFaixa by animateColorAsState(faixa, T.gentle(), label = "faixa")
    Row(
        Modifier.fillMaxWidth()
            .height(IntrinsicSize.Min)
            .clip(RoundedCornerShape(T.radiusCard))
            .background(T.surface)
            .border(1.dp, T.outline, RoundedCornerShape(T.radiusCard))
    ) {
        // faixa de estado à esquerda, afastada dos cantos
        Box(
            Modifier.padding(start = T.x2, top = T.x4, bottom = T.x4)
                .width(T.stateBand)
                .fillMaxHeight()
                .clip(RoundedCornerShape(2.dp))
                .background(corFaixa)
        )
        Column(Modifier.padding(start = T.x3, top = T.x4, end = T.x4, bottom = T.x4), verticalArrangement = Arrangement.spacedBy(T.x3)) {
            Text(titulo, color = T.text, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
            conteudo()
        }
    }
}

@Composable
private fun Rotulo(texto: String) = Text(texto, color = T.muted, fontSize = 14.sp)

@Composable
private fun CartaoChamadas() {
    var resultado by remember { mutableStateOf<Pair<Double, Double>?>(null) }
    LaunchedEffect(Unit) {
        resultado =
            withContext(Dispatchers.Default) {
                repeat(20_000) { eco(it.toULong()) } // aquecimento do JIT
                val n = 200_000
                var t = SystemClock.elapsedRealtimeNanos()
                var soma = 0UL
                for (i in 0 until n) soma += eco(i.toULong())
                val porEco = (SystemClock.elapsedRealtimeNanos() - t).toDouble() / n
                val m = 5_000
                t = SystemClock.elapsedRealtimeNanos()
                repeat(m) { estados() }
                val porLista = (SystemClock.elapsedRealtimeNanos() - t).toDouble() / m
                Log.i(TAG, "eco=%.0f ns lista17=%.1f us soma=%d".format(br, porEco, porLista / 1000, soma.toLong()))
                porEco to porLista
            }
    }
    Cartao("Custo de chamar o núcleo", faixa = if (resultado == null) T.accent else T.ok) {
        AnimatedContent(
            resultado,
            transitionSpec = { fadeIn(T.smooth()) togetherWith fadeOut(T.snappy()) },
            label = "medicao",
        ) { r ->
            if (r == null) {
                Rotulo("Medindo 200 000 chamadas…")
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(T.x3)) {
                    Medida("%.1f µs".format(br, r.first / 1000), "por chamada vazia (Kotlin → Rust → Kotlin)")
                    Medida("%.1f µs".format(br, r.second / 1000), "para trazer os 17 estados com nome e tom")
                }
            }
        }
    }
}

@Composable
private fun Medida(valor: String, legenda: String) {
    Column {
        Text(valor, color = T.text, fontSize = 24.sp, fontWeight = FontWeight.SemiBold, style = TextStyle(fontFeatureSettings = "tnum"))
        Text(legenda, color = T.muted, fontSize = 13.sp)
    }
}

@Composable
private fun Chip(texto: String, cor: Color, ativo: Boolean = true) {
    val fundo by animateColorAsState(if (ativo) cor.copy(alpha = 0.16f) else T.raised, T.smooth(), label = "chip")
    val frente by animateColorAsState(if (ativo) cor else T.faint, T.smooth(), label = "chipTexto")
    Row(
        Modifier.clip(CircleShape).background(fundo).padding(horizontal = T.x3, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(Modifier.size(6.dp).clip(CircleShape).background(frente))
        Text(texto, color = frente, fontSize = 13.sp)
    }
}

@Composable
private fun CartaoEstados() {
    val lista = remember { estados() }
    Cartao("Estados de pedido vindos do núcleo") {
        Rotulo("Nome e tom calculados em Rust (core-model), os mesmos do computador.")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            lista.forEach { Chip(it.nome.replace('_', ' '), T.tom(it.tom)) }
        }
    }
}

private val nomesPermissao =
    mapOf(
        Permissao.PEDIR to "Pedir álbuns",
        Permissao.CONTROLE_REMOTO to "Controle remoto",
        Permissao.RECEBER to "Receber músicas",
        Permissao.ADMIN to "Administrar",
    )

@Composable
private fun Botao(texto: String, cor: Color = T.accent, descricao: String = texto, aoTocar: () -> Unit) {
    val interacao = remember { MutableInteractionSource() }
    val apertado by interacao.collectIsPressedAsState()
    val escala by animateFloatAsState(if (apertado) 0.96f else 1f, T.snappy(), label = "aperto")
    Box(
        Modifier.heightIn(min = T.alvoMin)
            .graphicsLayer {
                scaleX = escala
                scaleY = escala
            }
            .clip(RoundedCornerShape(T.radiusMedium))
            .background(cor.copy(alpha = 0.18f))
            .clickable(interactionSource = interacao, indication = null, role = Role.Button, onClick = aoTocar)
            .semantics { contentDescription = descricao }
            .padding(horizontal = T.x4),
        contentAlignment = Alignment.Center,
    ) {
        Text(texto, color = cor, fontSize = 15.sp, fontWeight = FontWeight.Medium)
    }
}

@Composable
private fun Alternar(texto: String, ligado: Boolean, aoTocar: () -> Unit) {
    val fundo by animateColorAsState(if (ligado) T.accent.copy(alpha = 0.22f) else T.raised, T.smooth(), label = "alt")
    val borda by animateColorAsState(if (ligado) T.accent else T.outline, T.smooth(), label = "altBorda")
    val frente by animateColorAsState(if (ligado) T.text else T.muted, T.smooth(), label = "altTexto")
    Box(
        Modifier.heightIn(min = T.alvoMin)
            .clip(RoundedCornerShape(T.radiusMedium))
            .background(fundo)
            .border(1.dp, borda, RoundedCornerShape(T.radiusMedium))
            .clickable(role = Role.Switch, onClick = aoTocar)
            .semantics { contentDescription = "$texto, ${if (ligado) "ligada" else "desligada"}" }
            .padding(horizontal = T.x3),
        contentAlignment = Alignment.Center,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(T.x2)) {
            val marca by animateFloatAsState(if (ligado) 1f else 0f, T.bouncy(), label = "marca")
            Box(
                Modifier.size(16.dp).clip(CircleShape).border(1.5.dp, borda, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    "✓",
                    color = T.text,
                    fontSize = 11.sp,
                    modifier = Modifier.graphicsLayer {
                        alpha = marca.coerceIn(0f, 1f)
                        scaleX = marca
                        scaleY = marca
                    },
                )
            }
            Text(texto, color = frente, fontSize = 14.sp)
        }
    }
}

@Composable
private fun CartaoPermissoes() {
    val view = LocalView.current
    val ligadas = remember { mutableStateListOf(Permissao.CONTROLE_REMOTO, Permissao.RECEBER) }
    var resposta by remember { mutableStateOf<Pair<Boolean, String>?>(null) }
    fun tentar(rotulo: String, c: Comando) {
        resposta =
            try {
                val p = autorizar(c, ligadas.toList())
                view.vibrar(confirmar)
                true to "$rotulo: permitido (exige “${nomesPermissao[p]}”)"
            } catch (e: ErroNucleo.SemPermissao) {
                view.vibrar(rejeitar)
                false to "$rotulo: recusado pelo núcleo, falta “${nomesPermissao[e.precisa]}”"
            }
    }
    Cartao(
        "Permissões checadas no núcleo",
        faixa = when (resposta?.first) { true -> T.ok; false -> T.error; null -> T.outline },
    ) {
        Rotulo("Permissões deste aparelho:")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(T.x2), verticalArrangement = Arrangement.spacedBy(T.x2)) {
            Permissao.entries.forEach { p ->
                Alternar(nomesPermissao.getValue(p), p in ligadas) {
                    view.vibrar(tique)
                    if (p in ligadas) ligadas.remove(p) else ligadas.add(p)
                }
            }
        }
        Rotulo("Comandos:")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(T.x2), verticalArrangement = Arrangement.spacedBy(T.x2)) {
            Botao("Pausar") { tentar("Pausar", Comando.Pausar) }
            Botao("Volume 70%") { tentar("Volume", Comando.Volume(0.7f)) }
            Botao("Buscar álbum") { tentar("Buscar álbum", Comando.BuscarAlbum("Kind of Blue")) }
        }
        AnimatedContent(
            resposta,
            transitionSpec = {
                (fadeIn(T.smooth()) + slideInVertically(T.bouncy()) { it / 2 }) togetherWith
                    (fadeOut(T.snappy()) + slideOutVertically(T.snappy()) { -it / 2 })
            },
            label = "resposta",
        ) { r ->
            if (r == null) Rotulo("Toque num comando.")
            else Text(r.second, color = if (r.first) T.ok else T.error, fontSize = 14.sp)
        }
    }
}

private val caminhoFeliz =
    listOf("novo", "buscando", "escolhendo", "na_fila", "baixando", "verificando", "importando", "sincronizando", "no_celular")

@Composable
private fun CartaoPedido(modelo: Modelo) {
    val view = LocalView.current
    var rodada by remember { mutableIntStateOf(0) }
    LaunchedEffect(Unit) {
        modelo.aoMudar = { e -> view.vibrar(if (e.nome == "no_celular") confirmar else tique) }
    }
    val atual = modelo.passos.lastOrNull()
    Cartao("Notícias do núcleo (thread do Rust → Kotlin)", faixa = atual?.let { T.tom(it.tom) } ?: T.outline) {
        Rotulo("O núcleo percorre um pedido e avisa a tela a cada passo.")
        Column(verticalArrangement = Arrangement.spacedBy(0.dp)) {
            caminhoFeliz.forEachIndexed { i, nome ->
                val feito = i < modelo.passos.size
                val eAtual = i == modelo.passos.size - 1
                val estado = modelo.passos.getOrNull(i)
                val cor = estado?.let { T.tom(it.tom) } ?: T.outline
                val escala by animateFloatAsState(if (eAtual) 1.35f else 1f, T.bouncy(), label = "ponto")
                val corPonto by animateColorAsState(if (feito) cor else T.outline, T.smooth(), label = "corPonto")
                Row(Modifier.height(28.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(
                        Modifier.size(10.dp)
                            .graphicsLayer {
                                scaleX = escala
                                scaleY = escala
                            }
                            .clip(CircleShape)
                            .background(corPonto)
                    )
                    Spacer(Modifier.width(T.x3))
                    val corTexto by animateColorAsState(
                        if (eAtual) T.text else if (feito) T.muted else T.faint,
                        T.smooth(),
                        label = "corTexto",
                    )
                    Text(nome.replace('_', ' '), color = corTexto, fontSize = 14.sp, fontWeight = if (eAtual) FontWeight.Medium else FontWeight.Normal)
                }
            }
        }
        Botao(if (rodada == 0) "Simular pedido" else "Simular de novo") {
            modelo.passos.clear()
            rodada++
            simularPedido(rodada.toULong(), 420UL, modelo)
        }
    }
}

@Composable
private fun CartaoIroh(modelo: Modelo, guardarReceptor: (Receptor) -> Unit) {
    val view = LocalView.current
    var chave by remember { mutableStateOf<String?>(null) }
    var erro by remember { mutableStateOf<String?>(null) }
    var copiada by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        modelo.aoTerminar = { view.vibrar(confirmar) }
        try {
            val r = abrirReceptor(modelo)
            guardarReceptor(r)
            chave = r.chave()
            Log.i(TAG, "chave=${r.chave()}")
        } catch (e: Exception) {
            erro = e.message
            Log.e(TAG, "iroh", e)
        }
    }
    LaunchedEffect(copiada) {
        if (copiada) {
            delay(1600)
            copiada = false
        }
    }
    val t = modelo.transferencia
    val faixa =
        when {
            erro != null -> T.error
            t?.blake3 != null -> T.ok
            t != null || chave == null -> T.accent
            else -> T.outline
        }
    Cartao("Receber do computador (iroh)", faixa = faixa) {
        when {
            erro != null -> Text("Não abriu: $erro", color = T.error, fontSize = 14.sp)
            chave == null -> Rotulo("Abrindo o ponto iroh…")
            else -> {
                Rotulo("Chave deste aparelho, tudo que o computador precisa:")
                val k = chave!!
                Text(
                    k,
                    color = T.text,
                    fontFamily = mono,
                    style = TextStyle(fontSize = 13.sp, lineHeight = 18.sp),
                    modifier =
                        Modifier.fillMaxWidth()
                            .clip(RoundedCornerShape(T.radiusMedium))
                            .background(T.raised)
                            .padding(T.x3),
                )
                val ctx = view.context
                Botao(if (copiada) "Copiada" else "Copiar chave", cor = if (copiada) T.ok else T.accent) {
                    val cm = ctx.getSystemService(ClipboardManager::class.java)
                    cm.setPrimaryClip(ClipData.newPlainText("chave iroh", k))
                    view.vibrar(confirmar)
                    copiada = true
                }
            }
        }
        AnimatedContent(t != null, transitionSpec = { fadeIn(T.smooth()) togetherWith fadeOut(T.snappy()) }, label = "transf") { tem ->
            if (tem && t != null) Andamento(t) else if (chave != null) Rotulo("Aguardando o computador.")
        }
    }
}

@Composable
private fun Andamento(t: Transferencia) {
    val fracao = if (t.total == 0UL) 0f else (t.bytes.toDouble() / t.total.toDouble()).toFloat()
    val p by animateFloatAsState(fracao, T.smooth(), label = "barra")
    val mb = t.bytes.toDouble() / 1e6
    val vazao = if (t.segundos > 0) mb / t.segundos else 0.0
    val fim = t.blake3 != null
    val corBarra by animateColorAsState(if (fim) T.ok else T.accent, T.gentle(), label = "corBarra")
    Column(verticalArrangement = Arrangement.spacedBy(T.x2)) {
        Box(Modifier.fillMaxWidth().height(6.dp).clip(CircleShape).background(T.overlay)) {
            Box(Modifier.fillMaxWidth(p).height(6.dp).clip(CircleShape).background(corBarra))
        }
        Medida("%.0f / %.0f MB".format(br, mb, t.total.toDouble() / 1e6), "%.1f MB/s".format(br, vazao))
        Rotulo("de ${t.de} · ${t.caminho}")
        if (fim) {
            Text(
                "Recebido em %.1f s. BLAKE3 %s…".format(br, t.segundos, t.blake3!!.take(16)),
                color = T.ok,
                fontSize = 14.sp,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
