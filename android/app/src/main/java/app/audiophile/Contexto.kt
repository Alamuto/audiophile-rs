package app.audiophile

import android.content.Context

/** Entrega o contexto do app ao núcleo: sem ele, o iroh não lê o DNS da rede do celular. */
object Contexto {
    init {
        System.loadLibrary("audiophile_nucleo")
    }

    external fun registrar(ctx: Context)
}
