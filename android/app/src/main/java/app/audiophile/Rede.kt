package app.audiophile

import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network

/**
 * Segue a rede padrão do aparelho (Wi-Fi, 4G) e avisa quando ela muda. O iroh não consegue ver isso
 * sozinho no Android: sem o aviso, ao chegar em casa a conexão com o PC ficava minutos no relay.
 * Avisar a mais não faz mal (o iroh só refaz os endereços).
 */
object Rede {
    fun seguir(ctx: Context, aoMudar: () -> Unit) {
        val cm = ctx.getSystemService(ConnectivityManager::class.java) ?: return
        runCatching {
            cm.registerDefaultNetworkCallback(
                object : ConnectivityManager.NetworkCallback() {
                    // a primeira chamada só diz qual é a rede de agora (o app acabou de abrir)
                    private var primeira = true
                    private val enderecos = HashMap<Network, String>()

                    override fun onAvailable(network: Network) {
                        if (primeira) primeira = false else aoMudar()
                    }

                    override fun onLost(network: Network) {
                        enderecos.remove(network)
                        aoMudar()
                    }

                    // mesma rede, endereço novo (o roteador deu outro IP, entrou o IPv6)
                    override fun onLinkPropertiesChanged(network: Network, lp: LinkProperties) {
                        val agora = lp.linkAddresses.joinToString { it.toString() }
                        val antes = enderecos.put(network, agora)
                        if (antes != null && antes != agora) aoMudar()
                    }
                }
            )
        }
    }
}
