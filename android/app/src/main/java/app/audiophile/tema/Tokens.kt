// GERADO por tools/android/gerar.py a partir de design/tokens.toml. Não edite à mão.
package app.audiophile.tema

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.SpringSpec
import androidx.compose.animation.core.spring
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.PI

/** Os papéis de cor de um tema. */
data class Cores(
    val bg: Color,
    val surface: Color,
    val surfaceRaised: Color,
    val surfaceOverlay: Color,
    val outline: Color,
    val text: Color,
    val textMuted: Color,
    val textFaint: Color,
    val scrim: Color,
) {
    /**
     * O fundo do que se toca dentro de um cartão (pílula, interruptor desligado, trilho de progresso). No tema claro
     * o `surfaceOverlay` é branco como o cartão, e essas peças sumiam.
     */
    val peca: Color get() = if (surfaceOverlay == surfaceRaised) androidx.compose.ui.graphics.lerp(surfaceRaised, outline, 0.75f) else surfaceOverlay
}

object Tokens {
    val temaDark = Cores(bg = Color(0xFF0E0F12), surface = Color(0xFF16181D), surfaceRaised = Color(0xFF1D2027), surfaceOverlay = Color(0xFF252932), outline = Color(0xFF2E333D), text = Color(0xFFECEDEF), textMuted = Color(0xFFA6ABB6), textFaint = Color(0xFF989FAD), scrim = Color(0xB3000000))
    val temaLight = Cores(bg = Color(0xFFF6F6F8), surface = Color(0xFFFFFFFF), surfaceRaised = Color(0xFFFFFFFF), surfaceOverlay = Color(0xFFFFFFFF), outline = Color(0xFFE2E4E9), text = Color(0xFF15171C), textMuted = Color(0xFF555B66), textFaint = Color(0xFF5E646E), scrim = Color(0x4D000000))
    val temaBlack = Cores(bg = Color(0xFF000000), surface = Color(0xFF0A0A0B), surfaceRaised = Color(0xFF121214), surfaceOverlay = Color(0xFF1A1A1D), outline = Color(0xFF232327), text = Color(0xFFF2F2F3), textMuted = Color(0xFF9EA2AA), textFaint = Color(0xFF8E929A), scrim = Color(0xCC000000))

    val tomOk = Color(0xFF2E9E5B)
    val tomWarn = Color(0xFFD08A1C)
    val tomError = Color(0xFFD9534F)
    val acentoPadrao = Color(0xFFF2A33A)
    const val acentoDaCapa = true
    const val contrasteTexto = 4.5f
    const val contrasteUi = 3.0f
    const val cromaMinima = 0.06f

    val x1 = 4.dp
    val x2 = 8.dp
    val x3 = 12.dp
    val x4 = 16.dp
    val x5 = 20.dp
    val x6 = 24.dp
    val x8 = 32.dp
    val x10 = 40.dp
    val x12 = 48.dp
    val x16 = 64.dp
    val raioSmall = 8.dp
    val raioMedium = 12.dp
    val raioCard = 16.dp
    val raioLarge = 20.dp
    val raioSheet = 28.dp
    val raioPill = 1000.dp
    val tracoHairline = 1.dp
    val tracoStateBand = 3.dp
    val tracoFocusRing = 2.dp
    val tracoFocusGap = 2.dp
    val alvoMin = 48.dp

    // tipografia: tamanho sp do celular, altura de linha proporcional, peso, tracking em em
    val tipoDisplay = Degrau(34.sp, 40.0.sp, 700, -0.02f)
    val tipoTitle1 = Degrau(28.sp, 34.5.sp, 700, -0.015f)
    val tipoTitle2 = Degrau(22.sp, 28.6.sp, 600, -0.01f)
    val tipoHeadline = Degrau(18.sp, 24.8.sp, 600, -0.005f)
    val tipoBody = Degrau(16.sp, 22.9.sp, 400, 0.0f)
    val tipoCallout = Degrau(15.sp, 20.8.sp, 400, 0.0f)
    val tipoCaption = Degrau(13.sp, 17.3.sp, 500, 0.005f)
    val tipoMicro = Degrau(12.sp, 15.3.sp, 600, 0.02f)

    const val msFadeShort = 120
    const val msFade = 200
    const val msShimmer = 1400
    const val msPulse = 1600
    const val msStagger = 30
    const val msEnterOffset = 10
    const val msToast = 8000
    val curvaEmphasized = CubicBezierEasing(0.2f, 0.0f, 0.0f, 1.0f)
    val curvaDecelerate = CubicBezierEasing(0.05f, 0.7f, 0.1f, 1.0f)
    val curvaAccelerate = CubicBezierEasing(0.3f, 0.0f, 0.8f, 0.15f)
    val curvaLinear = CubicBezierEasing(0.0f, 0.0f, 1.0f, 1.0f)

    /** Mola do design system: (resposta s, fração) → rigidez (2π/resp)², massa 1. */
    /**
     * R7.11: "Menos movimento" (Configurações) ou animações desligadas no sistema: as molas de espaço
     * chegam quase na hora e sem quicar (a cor do acento continua suave, como no PC).
     */
    @Volatile var reduzido = false

    private fun <V> mola(resposta: Float, fracao: Float): SpringSpec<V> {
        if (reduzido) return spring(dampingRatio = 1f, stiffness = 20_000f)
        val w = 2f * PI.toFloat() / resposta
        return spring(dampingRatio = fracao, stiffness = w * w)
    }
    fun <V> snappy(): SpringSpec<V> = mola(0.25f, 0.9f)
    fun <V> smooth(): SpringSpec<V> = mola(0.4f, 1.0f)
    fun <V> bouncy(): SpringSpec<V> = mola(0.5f, 0.72f)
    fun <V> flight(): SpringSpec<V> = mola(0.55f, 0.86f)
    fun <V> gentle(): SpringSpec<V> = mola(0.8f, 1.0f)
    fun <V> drag(): SpringSpec<V> = mola(0.18f, 0.95f)

    const val tatoConfirm = "CONFIRM"
    const val tatoReject = "REJECT"
    const val tatoContext = "CONTEXT_CLICK"
    const val tatoTick = "SEGMENT_FREQUENT_TICK"
    const val tatoDrag = "GESTURE_START"
    const val tatoDrop = "GESTURE_END"
    const val capaFundoDesfoque = 80
    const val capaFundoEscurecer = 0.55f
}

/** Um degrau da escala tipográfica. */
data class Degrau(
    val tamanho: androidx.compose.ui.unit.TextUnit,
    val altura: androidx.compose.ui.unit.TextUnit,
    val peso: Int,
    val tracking: Float,
)
