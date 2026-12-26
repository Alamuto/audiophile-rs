package app.audiophile

import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities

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

                    private var vista = ""

                    // o tipo, nunca o nome nem o endereço
                    override fun onCapabilitiesChanged(network: Network, c: NetworkCapabilities) {
                        val t = listOf(NetworkCapabilities.TRANSPORT_WIFI to "wifi", NetworkCapabilities.TRANSPORT_CELLULAR to "dados", NetworkCapabilities.TRANSPORT_ETHERNET to "cabo", NetworkCapabilities.TRANSPORT_VPN to "vpn").filter { c.hasTransport(it.first) }.joinToString("+") { it.second }
                        val (net, livre) = c.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) to c.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
                        val agora = "$t$net$livre"
                        if (agora == vista) return
                        vista = agora
                        Registro.i("rede.tipo", "tipo" vale Dado("f", t), "internet" vale net, "sem_cota" vale livre, "desce_kbps" vale c.linkDownstreamBandwidthKbps, "sobe_kbps" vale c.linkUpstreamBandwidthKbps)
                    }

                    override fun onAvailable(network: Network) {
                        Registro.i("rede.chegou", "primeira" vale primeira)
                        if (primeira) primeira = false else aoMudar()
                    }

                    override fun onLost(network: Network) {
                        enderecos.remove(network)
                        Registro.i("rede.caiu")
                        aoMudar()
                    }

                    // mesma rede, endereço novo (o roteador deu outro IP, entrou o IPv6)
                    override fun onLinkPropertiesChanged(network: Network, lp: LinkProperties) {
                        val agora = lp.linkAddresses.joinToString { it.toString() }
                        val antes = enderecos.put(network, agora)
                        if (antes != null && antes != agora) {
                            Registro.i("rede.endereco_novo", "enderecos" vale lp.linkAddresses.size)
                            aoMudar()
                        }
                    }
                }
            )
        }
    }
}
