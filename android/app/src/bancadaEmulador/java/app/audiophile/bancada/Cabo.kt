package app.audiophile.bancada

import org.json.JSONObject
import java.io.File
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.SocketAddress
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.DelayQueue
import java.util.concurrent.Delayed
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong
import kotlin.random.Random

/**
 * O "cabo" entre o app e o PC da bancada: o app fala com 127.0.0.1:porta (o endereço que o PC preso ao loopback diz
 * ter) e daqui segue para o computador (10.0.2.2, a mesma porta lá). Corta, atrasa, embaralha e perde pacotes, com
 * semente. Mora no app para nada precisar de root nem de porta aberta para fora do computador.
 */
class Cabo(private val config: File) {
    @Volatile private var cortado = false
    @Volatile private var perda = 0
    @Volatile private var atraso = 0L
    @Volatile private var tremor = 0L
    @Volatile private var sorte = Random(1)
    private val idas = AtomicLong()
    private val voltas = AtomicLong()
    private var entrada: DatagramSocket? = null

    private class Pacote(val dados: ByteArray, val de: DatagramSocket, val para: SocketAddress, val quando: Long) : Delayed {
        override fun getDelay(u: TimeUnit) = u.convert(quando - System.nanoTime(), TimeUnit.NANOSECONDS)

        override fun compareTo(other: Delayed) = quando.compareTo((other as Pacote).quando)
    }

    private val fila = DelayQueue<Pacote>()

    init {
        fio("cabo-carteiro") {
            while (true) fila.take().let { p -> runCatching { p.de.send(DatagramPacket(p.dados, p.dados.size, p.para)) } }
        }
        if (config.exists()) mudar(JSONObject(config.readText()))
    }

    private fun fio(nome: String, f: () -> Unit) = Thread(f, nome).apply { isDaemon = true }.start()

    @Synchronized
    fun mudar(j: JSONObject): JSONObject {
        cortado = j.optBoolean("cortado", cortado)
        perda = j.optInt("perda", perda)
        atraso = j.optLong("atraso", atraso)
        tremor = j.optLong("tremor", tremor)
        if (j.has("semente")) sorte = Random(j.getInt("semente"))
        val porta = j.optInt("porta", 0)
        if (porta != 0 && entrada == null) ligar(porta)
        return JSONObject().put("idas", idas.get()).put("voltas", voltas.get()).put("porta", entrada?.localPort ?: 0)
    }

    private fun ligar(porta: Int) {
        val e = DatagramSocket(InetSocketAddress(InetAddress.getByName("127.0.0.1"), porta))
        entrada = e
        val pc = InetSocketAddress(InetAddress.getByName("10.0.2.2"), porta)
        val saidas = ConcurrentHashMap<SocketAddress, DatagramSocket>()
        fio("cabo-ida") {
            val b = ByteArray(65_536)
            while (true) {
                val p = DatagramPacket(b, b.size)
                if (runCatching { e.receive(p) }.isFailure) continue
                val quem = p.socketAddress
                val s = saidas.getOrPut(quem) {
                    DatagramSocket().also { s ->
                        fio("cabo-volta") {
                            val c = ByteArray(65_536)
                            while (true) {
                                val r = DatagramPacket(c, c.size)
                                if (runCatching { s.receive(r) }.isFailure) continue
                                voltas.incrementAndGet()
                                mandar(c.copyOf(r.length), e, quem)
                            }
                        }
                    }
                }
                idas.incrementAndGet()
                mandar(b.copyOf(p.length), s, pc)
            }
        }
    }

    private fun mandar(dados: ByteArray, de: DatagramSocket, para: SocketAddress) {
        if (cortado || perda > 0 && sorte.nextInt(1000) < perda) return
        val espera = atraso + if (tremor > 0) sorte.nextLong(tremor) else 0
        fila.put(Pacote(dados, de, para, System.nanoTime() + espera * 1_000_000))
    }
}
