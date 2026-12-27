package app.audiophile.ui

import app.audiophile.vale
import app.audiophile.Registro
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import app.audiophile.tr
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.cores
import kotlinx.coroutines.delay

/** Sobre o que uma folha de ações age. Faixas pelo caminho: sobrevivem a uma recarga da coleção. */
sealed interface Alvo {
    data class Faixa(val caminho: String) : Alvo

    /** Pela identidade, como as telas ([Tela.Album]): a folha pode estar aberta quando a coleção recarrega. */
    data class Album(val qual: app.audiophile.QualAlbum) : Alvo {
        constructor(c: app.audiophile.Colecao, i: Int) : this(c.qualAlbum(i))
    }

    data class Artista(val nome: String) : Alvo {
        constructor(c: app.audiophile.Colecao, i: Int) : this(c.artistas[i].nome)
    }

    data class Playlist(val id: Long) : Alvo

    /** Várias faixas de uma vez (amadas, gênero, uma seleção). */
    data class Faixas(val titulo: String, val caminhos: List<String>) : Alvo

    /** R7.11: segurar a capa ou o nome: só a esteira do PC (completar, discografia, versão melhor). */
    data class Esteira(val de: Alvo) : Alvo
}

/** Um pedido de texto (nome de playlist, link do PC). */
data class PedidoTexto(val titulo: String, val inicial: String, val rotulo: String, val aoConfirmar: (String) -> Unit)

/** O que aparece por cima das telas: player cheio, folhas, diálogos, avisos. */
object Ui {
    var player by mutableStateOf(false)
    var fila by mutableStateOf(false)
    var letra by mutableStateOf(false)
    var acoes by mutableStateOf<Alvo?>(null)
    var paraPlaylist by mutableStateOf<List<String>?>(null)

    /** Um termo vindo da Busca para pedir ao PC (a aba PC abre já com ele). */
    var pedirAoPc by mutableStateOf<String?>(null)
    var detalhes by mutableStateOf<String?>(null)
    var texto by mutableStateOf<PedidoTexto?>(null)
    var confirmar by mutableStateOf<Triple<String, String, () -> Unit>?>(null)
    var aviso by mutableStateOf<String?>(null)
        private set

    /** Quanto o aviso ocupa no pé da tela agora: o que flutua acima do player pequeno sobe junto. */
    var alturaAviso by mutableStateOf(0.dp)
        private set
    private var avisoN by mutableIntStateOf(0)
    var nav: Navegacao? = null

    /** Uma navegação pedida antes da interface existir (atalho, link): roda quando ela sobe. */
    var pendente by mutableStateOf<(() -> Unit)?>(null)

    /** O aviso é de um erro: traz o "Relatar isso" e fica mais tempo. */
    private var avisoErro by mutableStateOf(false)

    fun avisar(t: String) {
        Registro.i("aviso.mostrou", "texto" vale Registro.aviso(t))
        aviso = t
        avisoErro = false
        avisoN++
    }

    fun avisarErro(t: String) {
        Registro.marcar(Registro.aviso(t))
        Registro.w("aviso.erro", null, "texto" vale Registro.aviso(t))
        avisar(t)
        avisoErro = true
    }

    fun abrirFeedback() {
        player = false
        fila = false
        acoes = null
        nav?.let { if (it.topo != Tela.Feedback) it.abrir(Tela.Feedback) }
    }

    @Composable
    fun Aviso(modifier: Modifier) {
        val n = avisoN
        LaunchedEffect(n) {
            delay(if (avisoErro) 6000 else 2600)
            if (avisoN == n) aviso = null
        }
        val densidade = LocalDensity.current
        // sem o corte, o aviso atravessava as abas ao entrar e ao sair
        Box(modifier.onSizeChanged { alturaAviso = with(densidade) { it.height.toDp() } }.clipToBounds()) {
            AnimatedVisibility(aviso != null, enter = slideInVertically(Tokens.bouncy()) { it } + fadeIn(), exit = slideOutVertically(Tokens.smooth()) { it } + fadeOut()) {
                Box(
                    Modifier.padding(horizontal = Tokens.x3, vertical = Tokens.x2)
                        .fillMaxWidth()
                        .shadow(12.dp, RoundedCornerShape(Tokens.raioMedium))
                        .clip(RoundedCornerShape(Tokens.raioMedium))
                        .background(cores.text)
                        .padding(horizontal = Tokens.x4, vertical = Tokens.x3)
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Texto(aviso ?: "", Tokens.tipoCallout, cores.bg, peso = 600, linhas = 4, modifier = Modifier.weight(1f))
                        Spacer(Modifier.width(Tokens.x2))
                        if (avisoErro) {
                            val r = tr("Relatar isso")
                            Texto(
                                r,
                                Tokens.tipoCallout,
                                cores.bg,
                                peso = 700,
                                modifier =
                                    Modifier.clip(RoundedCornerShape(Tokens.raioPill)).background(cores.bg.copy(alpha = 0.14f)).toque(0.95f, r) {
                                        val t = aviso
                                        aviso = null
                                        if (t != null) app.audiophile.Feedback.relatar(t)
                                    }.padding(horizontal = Tokens.x3, vertical = Tokens.x2),
                            )
                        }
                    }
                }
            }
        }
    }
}
