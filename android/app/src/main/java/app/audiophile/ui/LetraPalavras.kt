package app.audiophile.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import app.audiophile.estado
import app.audiophile.tema.Degrau
import app.audiophile.tema.Tokens
import app.audiophile.tema.estilo
import app.audiophile.trf
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import uniffi.audiophile_nucleo.LetraInfo
import uniffi.audiophile_nucleo.LinhaLetra

/** Quanto da cor cheia têm as palavras que ainda não foram cantadas. */
private const val APAGADA = 0.45f

/** O tempo de uma palavra acender (o mesmo do PC). */
private const val ACENDER_MS = 140

/** A linha atual da letra: a última que já começou. */
internal fun linhaAtual(l: LetraInfo, ms: Long): Int {
    if (!l.sincronizada) return -1
    var k = -1
    for ((n, x) in l.linhas.withIndex()) if (x.inicioMs.toLong() <= ms) k = n else break
    return k
}

/** Quantas palavras da linha já começaram em [ms]. */
internal fun palavrasCantadas(l: LinhaLetra, ms: Long): Int {
    val n = l.palavras.indexOfFirst { it.inicioMs.toLong() > ms }
    return if (n < 0) l.palavras.size else n
}

/** Quanto falta para a próxima palavra da linha. `null`: a última já começou. */
internal fun ateProximaPalavra(l: LinhaLetra, ms: Long): Long? =
    l.palavras.getOrNull(palavrasCantadas(l, ms))?.let { it.inicioMs.toLong() - ms }

/** De onde a letra veio e o tempo que ela tem. */
internal fun origemDaLetra(l: LetraInfo): String =
    when {
        l.porPalavra -> trf("palavra por palavra · {origem}", "origem" to l.origem)
        l.sincronizada -> trf("sincronizada · {origem}", "origem" to l.origem)
        else -> l.origem
    }

/** Onde acabam, no texto da linha, as [n] primeiras palavras. */
internal fun fimDaPalavra(l: LinhaLetra, n: Int): Int =
    if (n <= 0) 0 else l.palavras.getOrNull(n - 1)?.fim?.toInt()?.coerceIn(0, l.texto.length) ?: l.texto.length

/**
 * Uma linha da letra. A cantada acende palavra por palavra quando se sabe o tempo de cada uma; [aVista] falso para o
 * relógio dela (ninguém está vendo).
 */
@Composable
internal fun LinhaDaLetra(l: LetraInfo, n: Int, atual: Int, d: Degrau, linhas: Int, aVista: Boolean, modifier: Modifier) {
    val x = l.linhas[n]
    val lugar = modifier.fillMaxWidth()
    if (n == atual && x.palavras.isNotEmpty()) return LinhaCantada(x, d, linhas, aVista, lugar)
    val acesa = !l.sincronizada || n <= atual
    TextoDaLinha(AnnotatedString(x.texto.ifBlank { "♪" }), d, if (acesa) Color.White else Color.White.copy(alpha = APAGADA), linhas, lugar)
}

@Composable
private fun LinhaCantada(x: LinhaLetra, d: Degrau, linhas: Int, aVista: Boolean, modifier: Modifier) {
    val t = estado.tocador
    var cantadas by remember(x) { mutableIntStateOf(palavrasCantadas(x, t.posicao)) }
    // só a palavra que acabou de chegar acende aos poucos: ao pular, a linha já aparece como tem de estar
    val antes = remember(x) { intArrayOf(-1) }
    val brilho =
        remember(x, cantadas) {
            val nova = antes[0] >= 0 && cantadas == antes[0] + 1
            antes[0] = cantadas
            Animatable(if (nova && aVista && !Tokens.reduzido) APAGADA else 1f)
        }
    if (aVista) {
        // a hora vem do player; o relógio só acorda quando ela muda (tocando, pulando) e na vez da próxima palavra
        LaunchedEffect(x) {
            snapshotFlow { t.posMs to t.tocando }.collectLatest { (_, tocando) ->
                while (true) {
                    val ms = t.posicao
                    cantadas = palavrasCantadas(x, ms)
                    if (!tocando) break
                    delay((ateProximaPalavra(x, ms) ?: break).coerceAtLeast(1))
                }
            }
        }
        LaunchedEffect(brilho) { if (brilho.value < 1f) brilho.animateTo(1f, tween(ACENDER_MS)) }
    }
    val fim = fimDaPalavra(x, cantadas)
    val texto =
        AnnotatedString(
            x.texto,
            listOf(
                AnnotatedString.Range(SpanStyle(Color.White), 0, fimDaPalavra(x, cantadas - 1)),
                AnnotatedString.Range(SpanStyle(Color.White.copy(alpha = brilho.value)), fimDaPalavra(x, cantadas - 1), fim),
            ).filter { it.start < it.end },
        )
    TextoDaLinha(texto, d, Color.White.copy(alpha = APAGADA), linhas, modifier)
}

/** A direção é a da linha, e não a do app: numa letra em árabe a linha começa na direita, com a pontuação no lugar. */
@Composable
private fun TextoDaLinha(texto: AnnotatedString, d: Degrau, cor: Color, linhas: Int, modifier: Modifier) {
    BasicText(
        texto,
        modifier,
        style = estilo(d, cor).copy(textDirection = TextDirection.Content),
        maxLines = linhas,
        overflow = TextOverflow.Ellipsis,
    )
}
