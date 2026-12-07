package app.audiophile

import android.media.AudioAttributes
import android.media.MediaPlayer
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * A fila e o que toca. Na R6.1 é um MediaPlayer simples, para o mini-player ter vida; a R6.2 troca o
 * motor por Media3 (sessão, notificação, ReplayGain, saída USB bit-perfect) sem mudar esta interface.
 */
class Tocador(private val e: Estado) {
    var fila by mutableStateOf<List<Int>>(emptyList())
        private set
    var pos by mutableIntStateOf(0)
        private set
    var tocando by mutableStateOf(false)
        private set
    var posMs by mutableLongStateOf(0L)
        private set
    var durMs by mutableLongStateOf(0L)
        private set

    val atual: Int? get() = fila.getOrNull(pos)

    private var mp: MediaPlayer? = null
    private var relogio: Job? = null

    fun tocar(lista: List<Int>, inicio: Int = 0, embaralhar: Boolean = false) {
        if (lista.isEmpty()) return
        contarSeTocou()
        if (embaralhar) {
            val primeira = lista[inicio.coerceIn(lista.indices)]
            fila = listOf(primeira) + (lista - primeira).shuffled()
            pos = 0
        } else {
            fila = lista
            pos = inicio.coerceIn(lista.indices)
        }
        abrir(true)
    }

    fun alternar() {
        val m = mp ?: return abrir(true)
        if (m.isPlaying) {
            m.pause()
            tocando = false
        } else {
            m.start()
            tocando = true
            seguir()
        }
    }

    fun proxima() {
        if (fila.isEmpty()) return
        contarSeTocou()
        if (pos + 1 < fila.size) {
            pos += 1
            abrir(true)
        } else {
            parar()
        }
    }

    fun anterior() {
        if (fila.isEmpty()) return
        // como em todo player: depois de 3 s, "anterior" volta ao começo da mesma faixa
        if (posMs > 3000 || pos == 0) {
            mp?.seekTo(0)
            posMs = 0
            return
        }
        contarSeTocou()
        pos -= 1
        abrir(tocando)
    }

    fun irPara(ms: Long) {
        mp?.seekTo(ms.toInt())
        posMs = ms
    }

    private fun parar() {
        relogio?.cancel()
        mp?.release()
        mp = null
        tocando = false
        posMs = 0
    }

    private fun abrir(tocar: Boolean) {
        val c = e.colecao ?: return
        val i = atual ?: return
        val f = c.faixas.getOrNull(i) ?: return
        relogio?.cancel()
        mp?.release()
        posMs = 0
        durMs = f.duracaoMs.toLong()
        val m = MediaPlayer()
        mp = m
        m.setAudioAttributes(
            AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build()
        )
        m.setOnCompletionListener {
            posMs = durMs
            proxima()
        }
        m.setOnErrorListener { _, what, extra ->
            Log.w("audiophile", "MediaPlayer erro $what/$extra em ${f.caminho}")
            tocando = false
            true
        }
        runCatching {
            m.setDataSource(f.caminho)
            m.setOnPreparedListener {
                if (it.duration > 0) durMs = it.duration.toLong()
                if (tocar) {
                    it.start()
                    tocando = true
                    seguir()
                }
            }
            m.prepareAsync()
        }.onFailure {
            Log.w("audiophile", "não abriu ${f.caminho}", it)
            tocando = false
        }
    }

    private fun seguir() {
        relogio?.cancel()
        relogio =
            e.escopo.launch {
                while (true) {
                    val m = mp ?: break
                    if (!m.isPlaying) break
                    posMs = m.currentPosition.toLong()
                    delay(250)
                }
            }
    }

    /** Conta a reprodução a partir da metade da faixa ou de 4 minutos, como o PC. */
    private fun contarSeTocou() {
        val c = e.colecao ?: return
        val f = atual?.let { c.faixas.getOrNull(it) } ?: return
        val ms = if (posMs >= durMs - 500) durMs else posMs
        if (durMs <= 0 || ms < minOf(durMs / 2, 240_000L)) return
        val b = e.bib ?: return
        e.escopo.launch {
            withContext(Dispatchers.IO) { runCatching { b.tocou(f.caminho, ms.toULong()) } }
            e.recarregar()
        }
    }
}
