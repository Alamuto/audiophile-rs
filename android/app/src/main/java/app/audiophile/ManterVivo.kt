package app.audiophile

import android.os.Build
import java.lang.ref.Reference

@Volatile private var visto: Any? = null

/**
 * O objeto [x] não pode ser recolhido antes daqui: o Rust ainda usa o que é dele. É o `Reference.reachabilityFence`, que o
 * Android 8 não tem (o código gerado do núcleo chama isto no lugar: tools/android/kotlin-do-nucleo.sh).
 */
fun manterVivo(x: Any) {
    if (Build.VERSION.SDK_INT >= 28) return Reference.reachabilityFence(x)
    visto = x
    visto = null
}
