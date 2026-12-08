package app.audiophile.tema

import android.os.Build
import android.view.HapticFeedbackConstants
import android.view.View
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.em
import app.audiophile.R

/** Figtree (geométrica, OFL) em quatro pesos estáticos: R7.1, o dicionário de design. */
val Figtree =
    FontFamily(
        Font(R.font.figtree_regular, FontWeight.Normal),
        Font(R.font.figtree_medium, FontWeight.Medium),
        Font(R.font.figtree_semibold, FontWeight.SemiBold),
        Font(R.font.figtree_bold, FontWeight.Bold),
    )

/** O tema em uso: os papéis de cor e o acento (que nasce da capa que toca). */
data class Paleta(val c: Cores, val acento: Color) {
    /** Texto e ícones sobre o acento: branco ou quase preto, o que contrastar mais. */
    val sobreAcento: Color
        get() = if (acento.luminance() > 0.42f) Color(0xFF0E0F12) else Color.White
}

val LocalPaleta = staticCompositionLocalOf { Paleta(Tokens.temaDark, Tokens.acentoPadrao) }

val cores: Cores
    @Composable get() = LocalPaleta.current.c

val acento: Color
    @Composable get() = LocalPaleta.current.acento

@Composable
fun Tema(acentoAlvo: Color, papeis: Cores = Tokens.temaDark, conteudo: @Composable () -> Unit) {
    // a troca do acento é uma mola `gentle`: o app inteiro muda de cor junto com a capa
    val a by animateColorAsState(acentoAlvo, androidx.compose.animation.core.tween(700, easing = Tokens.curvaEmphasized), label = "acento")
    CompositionLocalProvider(LocalPaleta provides Paleta(papeis, a), content = conteudo)
}

fun estilo(d: Degrau, cor: Color, peso: Int = d.peso, numeros: Boolean = false): TextStyle =
    TextStyle(
        color = cor,
        fontFamily = Figtree,
        fontSize = d.tamanho,
        lineHeight = d.altura,
        // o peso dos tokens no peso embutido mais perto (400, 500, 600, 700)
        fontWeight =
            when {
                peso < 450 -> FontWeight.Normal
                peso < 550 -> FontWeight.Medium
                peso < 650 -> FontWeight.SemiBold
                else -> FontWeight.Bold
            },
        letterSpacing = d.tracking.em,
        fontFeatureSettings = if (numeros) "tnum" else null,
    )

/** Texto de uma linha (ou `linhas`) com reticências: o padrão de toda lista do app. */
@Composable
fun Texto(
    texto: String,
    d: Degrau,
    cor: Color = cores.text,
    modifier: Modifier = Modifier,
    linhas: Int = 1,
    peso: Int = d.peso,
    numeros: Boolean = false,
    centro: Boolean = false,
) {
    BasicText(
        texto,
        modifier,
        style = estilo(d, cor, peso, numeros).let { if (centro) it.copy(textAlign = TextAlign.Center) else it },
        maxLines = linhas,
        overflow = TextOverflow.Ellipsis,
    )
}

/** Tato do design system (`[haptic]` dos tokens). */
enum class Tato { Confirmar, Recusar, Contexto, Tique, Arrastar, Soltar }

fun View.tato(t: Tato) {
    val p = app.audiophile.estado.prefs
    if (p.sons && app.audiophile.estado.tocador.saida == null) Sons.para(t)
    if (!p.tato) return
    val c =
        when (t) {
            Tato.Confirmar -> if (Build.VERSION.SDK_INT >= 30) HapticFeedbackConstants.CONFIRM else HapticFeedbackConstants.VIRTUAL_KEY
            Tato.Recusar -> if (Build.VERSION.SDK_INT >= 30) HapticFeedbackConstants.REJECT else HapticFeedbackConstants.LONG_PRESS
            Tato.Contexto -> HapticFeedbackConstants.CONTEXT_CLICK
            Tato.Tique -> if (Build.VERSION.SDK_INT >= 34) HapticFeedbackConstants.SEGMENT_FREQUENT_TICK else HapticFeedbackConstants.CLOCK_TICK
            Tato.Arrastar -> if (Build.VERSION.SDK_INT >= 30) HapticFeedbackConstants.GESTURE_START else HapticFeedbackConstants.LONG_PRESS
            Tato.Soltar -> if (Build.VERSION.SDK_INT >= 30) HapticFeedbackConstants.GESTURE_END else HapticFeedbackConstants.VIRTUAL_KEY
        }
    performHapticFeedback(c)
}
