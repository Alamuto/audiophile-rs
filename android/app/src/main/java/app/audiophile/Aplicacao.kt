package app.audiophile

import android.app.Application

/** O estado vive no processo, não na Activity: girar a tela ou sair e voltar não para a música. */
lateinit var estado: Estado
    private set

class Aplicacao : Application() {
    override fun onCreate() {
        super.onCreate()
        // primeiro: o que falhar ao montar o resto também é anotado
        Diagnostico.instalar(this)
        runCatching { Contexto.registrar(applicationContext) }.onFailure { Registro.e("contexto do núcleo", it) }
        estado = Estado(this)
        Idioma.definir(estado.prefs.idioma)
        estado.observar()
        estado.pc.conectar()
        Rede.seguir(this) { estado.pc.redeMudou() }
        Feedback.iniciar(this)
        Sincronizacao.agendar(this, estado.prefs, agora = false)
    }
}
