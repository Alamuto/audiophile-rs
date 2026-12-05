package app.audiophile.prova5

import androidx.compose.animation.core.SpringSpec
import androidx.compose.animation.core.spring
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import uniffi.audiophile_nucleo.Tom

/** Recorte de design/tokens.toml (tema escuro). Na R6 isto passa a ser gerado do arquivo. */
object T {
    val bg = Color(0xFF0E0F12)
    val surface = Color(0xFF16181D)
    val raised = Color(0xFF1D2027)
    val overlay = Color(0xFF252932)
    val outline = Color(0xFF2E333D)
    val text = Color(0xFFECEDEF)
    val muted = Color(0xFFA3A8B3)
    val faint = Color(0xFF6C7280)
    val accent = Color(0xFF7C6CF2)
    val ok = Color(0xFF2E9E5B)
    val warn = Color(0xFFD08A1C)
    val error = Color(0xFFD9534F)

    val x1 = 4.dp
    val x2 = 8.dp
    val x3 = 12.dp
    val x4 = 16.dp
    val x6 = 24.dp
    val radiusCard = 12.dp
    val radiusMedium = 10.dp
    val stateBand = 3.dp
    val alvoMin = 48.dp

    fun tom(t: Tom): Color =
        when (t) {
            Tom.OK -> ok
            Tom.ATENCAO -> warn
            Tom.ERRO -> error
            Tom.ANDAMENTO -> accent
            Tom.CANCELADO -> muted.copy(alpha = 0.6f)
        }

    /** Mola do design system: (resposta s, fração de amortecimento) → rigidez (2π/resp)². */
    private fun <V> mola(resposta: Float, fracao: Float): SpringSpec<V> {
        val w = 2f * PI.toFloat() / resposta
        return spring(dampingRatio = fracao, stiffness = w * w)
    }

    fun <V> snappy() = mola<V>(0.25f, 0.90f)

    fun <V> smooth() = mola<V>(0.40f, 1.00f)

    fun <V> bouncy() = mola<V>(0.50f, 0.72f)

    fun <V> gentle() = mola<V>(0.80f, 1.00f)
}
