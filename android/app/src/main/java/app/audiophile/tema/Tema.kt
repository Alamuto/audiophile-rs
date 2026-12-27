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
import androidx.compose.ui.graphics.lerp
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
        // num tom médio de capa nem o branco nem o quase-preto chegam a 4,5; entre o branco e o preto, um sempre chega
        get() = Color(0xFF0E0F12).let { t -> if (contraste(t, acento) >= 4.5f) t else listOf(Color.White, Color.Black).maxBy { contraste(it, acento) } }

    /** O acento como texto: o mesmo tom, legível sobre qualquer superfície do tema (o laranja sumia no branco). */
    val acentoTexto: Color by lazy(LazyThreadSafetyMode.NONE) { sobreOTema(acento) }

    /** Uma cor escrita direto no tema (não por cima de capa ou do player), com o contraste mínimo. */
    fun sobreOTema(cor: Color): Color =
        listOf(c.bg, c.surface, c.surfaceRaised, c.surfaceOverlay).fold(cor) { x, f -> legivel(x, f, 5.4f) }
}

/** O contraste entre duas cores opacas (WCAG 2.2). */
fun contraste(a: Color, b: Color): Float {
    val (x, y) = a.luminance() to b.luminance()
    return (maxOf(x, y) + 0.05f) / (minOf(x, y) + 0.05f)
}

/** Aproxima `cor` do branco ou do preto só até se ler sobre `outra` (serve para o texto e para o fundo). */
fun legivel(cor: Color, outra: Color, minimo: Float = 4.6f): Color {
    if (contraste(cor, outra) >= minimo) return cor
    val alvo = if (outra.luminance() < 0.18f) Color.White else Color.Black
    for (i in 1..20) lerp(cor, alvo, i / 20f).let { if (contraste(it, outra) >= minimo) return it }
    return alvo
}

val LocalPaleta = staticCompositionLocalOf { Paleta(Tokens.temaDark, Tokens.acentoPadrao) }

val cores: Cores
    @Composable get() = LocalPaleta.current.c

val acento: Color
    @Composable get() = LocalPaleta.current.acento

val acentoTexto: Color
    @Composable get() = LocalPaleta.current.acentoTexto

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
    // as cores de aviso são as mesmas nos três temas: como texto, o tom se ajusta ao fundo
    val tinta = if (cor == Tokens.tomOk || cor == Tokens.tomWarn || cor == Tokens.tomError) LocalPaleta.current.sobreOTema(cor) else cor
    BasicText(
        texto,
        modifier,
        style = estilo(d, tinta, peso, numeros).let { if (centro) it.copy(textAlign = TextAlign.Center) else it },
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
