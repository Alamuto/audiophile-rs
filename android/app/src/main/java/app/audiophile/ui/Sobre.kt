package app.audiophile.ui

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
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.unit.dp
import app.audiophile.tema.Texto
import app.audiophile.tema.Tokens
import app.audiophile.tema.cores
import kotlinx.coroutines.delay

/** Sobre o que uma folha de ações age. Faixas pelo caminho: sobrevivem a uma recarga da coleção. */
sealed interface Alvo {
    data class Faixa(val caminho: String) : Alvo

    data class Album(val i: Int) : Alvo

    data class Artista(val i: Int) : Alvo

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
    private var avisoN by mutableIntStateOf(0)
    var nav: Navegacao? = null

    /** Uma navegação pedida antes da interface existir (atalho, link): roda quando ela sobe. */
    var pendente by mutableStateOf<(() -> Unit)?>(null)

    fun avisar(t: String) {
        aviso = t
        avisoN++
    }

    @Composable
    fun Aviso(modifier: Modifier) {
        val n = avisoN
        LaunchedEffect(n) {
            delay(2600)
            if (avisoN == n) aviso = null
        }
        AnimatedVisibility(aviso != null, modifier, enter = slideInVertically(Tokens.bouncy()) { it } + fadeIn(), exit = slideOutVertically(Tokens.smooth()) { it } + fadeOut()) {
            Box(
                Modifier.padding(horizontal = Tokens.x3, vertical = Tokens.x2)
                    .fillMaxWidth()
                    .shadow(12.dp, RoundedCornerShape(Tokens.raioMedium))
                    .clip(RoundedCornerShape(Tokens.raioMedium))
                    .background(cores.text)
                    .padding(horizontal = Tokens.x4, vertical = Tokens.x3)
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Texto(aviso ?: "", Tokens.tipoCallout, cores.bg, peso = 600, linhas = 2, modifier = Modifier.weight(1f))
                    Spacer(Modifier.width(Tokens.x2))
                }
            }
        }
    }
}
