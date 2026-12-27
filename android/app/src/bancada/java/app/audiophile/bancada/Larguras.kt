package app.audiophile.bancada

import android.content.Context
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.font.createFontFamilyResolver
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import app.audiophile.tema.Tokens
import app.audiophile.tema.estilo
import org.json.JSONArray
import org.json.JSONObject

/** A largura de cada texto com a letra do app: a JVM e o aparelho têm de dar o mesmo. */
fun larguras(textos: JSONArray, ctx: Context): JSONObject {
    val m = TextMeasurer(createFontFamilyResolver(ctx), Density(2.625f, 1f), LayoutDirection.Ltr)
    return JSONObject().put("larguras", JSONArray((0 until textos.length()).map { m.measure(textos.getString(it), estilo(Tokens.tipoBody, Color.White)).size.width }))
}
