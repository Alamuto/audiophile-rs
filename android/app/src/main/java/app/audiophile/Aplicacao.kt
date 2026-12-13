package app.audiophile

import android.app.Application

/** O estado vive no processo, não na Activity: girar a tela ou sair e voltar não para a música. */
lateinit var estado: Estado
    private set

class Aplicacao : Application() {
    override fun onCreate() {
        super.onCreate()
        estado = Estado(this)
        Idioma.definir(estado.prefs.idioma)
        Diagnostico.instalar(this)
        estado.observar()
        estado.pc.conectar()
        Rede.seguir(this) { estado.pc.redeMudou() }
        Sincronizacao.agendar(this, estado.prefs, agora = false)
    }
}
