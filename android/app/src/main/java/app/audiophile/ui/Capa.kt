package app.audiophile.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.audiophile.estado
import app.audiophile.tema.Icones
import app.audiophile.tema.Tokens
import app.audiophile.tema.cores
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** As cores que uma capa dá ao app: o fundo (escuro, para gradientes) e o acento (vivo, legível). */
data class CoresDaCapa(val fundo: Color, val acento: Color)

object Capas {
    private val imagens = LruCache<String, ImageBitmap>(200)
    private val cores = HashMap<String, CoresDaCapa?>()

    fun naMemoria(hash: String, grande: Boolean): ImageBitmap? = imagens.get("$hash/$grande")

    /** O arquivo da capa; a que só existe no PC vem de lá. */
    private suspend fun daqui(hash: String, grande: Boolean): String? = estado.caminhoCapa(hash, grande) ?: estado.streaming.capa(hash, grande)

    suspend fun imagem(hash: String, grande: Boolean): ImageBitmap? {
        naMemoria(hash, grande)?.let { return it }
        return withContext(Dispatchers.IO) {
            val p = daqui(hash, grande)
            // sem o PC, a miniatura no lugar da grande (e sem guardar: a grande entra quando der)
            if (p == null) return@withContext estado.caminhoCapa(hash, false)?.takeIf { grande }?.let { BitmapFactory.decodeFile(it) }?.asImageBitmap()
            val b = BitmapFactory.decodeFile(p) ?: return@withContext null
            b.asImageBitmap().also { imagens.put("$hash/$grande", it) }
        }
    }

    suspend fun coresDe(hash: String): CoresDaCapa? {
        synchronized(cores) { if (cores.containsKey(hash)) return cores[hash] }
        var faltou = true
        val r =
            withContext(Dispatchers.Default) {
                val p = daqui(hash, false) ?: return@withContext null
                faltou = false
                val o = BitmapFactory.Options().apply { inSampleSize = 8 }
                val b = BitmapFactory.decodeFile(p, o) ?: return@withContext null
                extrair(Bitmap.createScaledBitmap(b, 24, 24, true))
            }
        // a capa que ainda não veio do PC não vira "sem cor" para sempre
        if (!faltou) synchronized(cores) { cores[hash] = r }
        return r
    }

    /**
     * A cor da capa: os pixels vão para 12 faixas de matiz, pesados por saturação × brilho; vence a
     * faixa mais pesada. Capa cinzenta (peso baixo) fica sem cor e o app usa o acento padrão.
     * (A versão em OKLCH com contraste garantido, a mesma do desktop, vem do núcleo na R6.2.)
     */
    private fun extrair(b: Bitmap): CoresDaCapa? {
        val px = IntArray(b.width * b.height)
        b.getPixels(px, 0, b.width, 0, 0, b.width, b.height)
        val peso = FloatArray(12)
        val soma = Array(12) { FloatArray(3) }
        val hsv = FloatArray(3)
        for (c in px) {
            android.graphics.Color.colorToHSV(c, hsv)
            if (hsv[1] < 0.18f || hsv[2] < 0.14f) continue
            val faixa = ((hsv[0] / 30f).toInt()).coerceIn(0, 11)
            val w = hsv[1] * hsv[2]
            peso[faixa] += w
            soma[faixa][0] += w * android.graphics.Color.red(c)
            soma[faixa][1] += w * android.graphics.Color.green(c)
            soma[faixa][2] += w * android.graphics.Color.blue(c)
        }
        val melhor = peso.indices.maxBy { peso[it] }
        // só a capa quase sem cor (cinza, preto e branco) fica sem tom próprio
        if (peso[melhor] < px.size * Tokens.cromaMinima * 0.25f) return null
        val w = peso[melhor]
        val media = android.graphics.Color.rgb((soma[melhor][0] / w).toInt(), (soma[melhor][1] / w).toInt(), (soma[melhor][2] / w).toInt())
        android.graphics.Color.colorToHSV(media, hsv)
        val h = hsv[0]
        val s = hsv[1]
        val fundo = android.graphics.Color.HSVToColor(floatArrayOf(h, s.coerceIn(0.35f, 0.7f), 0.42f))
        val acento = android.graphics.Color.HSVToColor(floatArrayOf(h, s.coerceIn(0.45f, 0.8f), 0.92f))
        return CoresDaCapa(Color(fundo), Color(acento))
    }
}

/** As cores da capa, animadas (`gentle`), com um padrão enquanto carrega ou se a capa for cinzenta. */
@Composable
fun coresDaCapa(hash: String?, padrao: Color = Color(0xFF3A3550)): CoresDaCapa {
    val c by produceState<CoresDaCapa?>(null, hash) { value = hash?.let { Capas.coresDe(it) } }
    val fundo by animateColorAsState(c?.fundo ?: padrao, Tokens.gentle(), label = "fundo")
    val ac by animateColorAsState(c?.acento ?: Tokens.acentoPadrao, Tokens.gentle(), label = "acento")
    return CoresDaCapa(fundo, ac)
}

/** Uma capa quadrada; sem capa, um quadro com o ícone. Entra com um esmaecer curto, sem saltar o layout. */
@Composable
fun Capa(
    hash: String?,
    modifier: Modifier = Modifier,
    raio: Dp = Tokens.raioSmall,
    grande: Boolean = false,
    icone: ImageVector = Icones.disc3,
    redonda: Boolean = false,
) {
    val p = app.audiophile.estado.prefs
    // "cantos arredondados" desligado: capas retas (as redondas de artista continuam redondas)
    val forma = if (redonda) RoundedCornerShape(50) else RoundedCornerShape(if (p.cantosRedondos) raio else 0.dp)
    // modo das capas: sem capas, só miniaturas, ou a grande onde ela cabe
    val h = if (p.modoCapas == app.audiophile.ModoCapas.Desligadas) null else hash
    val g = grande && p.modoCapas == app.audiophile.ModoCapas.Qualidade
    // o estado é por capa: um item reaproveitado (lista, resultado da busca) nunca mostra a capa anterior
    var img by remember(h, g) { mutableStateOf(h?.let { Capas.naMemoria(it, g) }) }
    LaunchedEffect(h, g) { if (img == null && h != null) img = Capas.imagem(h, g) }
    val alfa by animateFloatAsState(if (img != null) 1f else 0f, tween(Tokens.msFade), label = "capa")
    Box(modifier.clip(forma).background(cores.surfaceRaised), contentAlignment = Alignment.Center) {
        if (img == null || alfa < 1f) {
            Icon(icone, null, Modifier.fillMaxWidth(0.36f), tint = cores.textFaint)
        }
        img?.let {
            Image(it, null, Modifier.fillMaxSize().graphicsLayer { alpha = alfa }, contentScale = if (p.capasQuadradas || redonda) ContentScale.Crop else ContentScale.Fit)
        }
    }
}
