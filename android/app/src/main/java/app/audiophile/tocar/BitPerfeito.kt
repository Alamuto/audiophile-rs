package app.audiophile.tocar

import app.audiophile.runCatching
import app.audiophile.trf
import app.audiophile.Registro
import android.content.Context
import android.media.AudioAttributes
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioMixerAttributes
import android.os.Build
import androidx.annotation.RequiresApi

/**
 * Saída bit-perfect para DAC USB (Android 14+): pede ao sistema o mixer do aparelho USB na taxa e na
 * profundidade da faixa, sem reamostrar nem misturar. Sem DAC USB, sem suporte ou com a opção
 * desligada, não faz nada. (Não dá para testar no emulador, que não tem saída USB: QUESTIONARIO_R6.)
 */
class BitPerfeito(ctx: Context) {
    private val am = ctx.getSystemService(AudioManager::class.java)

    /** O que está em vigor, para a tela do player: "96 kHz · 24 bits em <DAC>"; `null` se não está. */
    var descricao: String? = null
        private set

    private val atributos =
        AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build()

    /** Ajusta para a faixa que vai tocar. Devolve `true` se o caminho ficou bit-perfect. */
    fun ajustar(ligado: Boolean, taxa: Int, bits: Int): Boolean {
        if (Build.VERSION.SDK_INT < 34) return false
        return runCatching { ajustar34(ligado, taxa, bits) }.onFailure { Registro.w("som.bit_perfect", it) }.getOrDefault(false)
    }

    /** Se o caminho vai ficar bit-perfect com esta faixa, sem mexer em nada: a próxima é processada antes de a atual acabar. */
    fun serve(ligado: Boolean, taxa: Int, bits: Int): Boolean {
        if (Build.VERSION.SDK_INT < 34 || !ligado || taxa <= 0) return false
        return runCatching { dac()?.let { escolher(it, taxa, bits) } != null }.getOrDefault(false)
    }

    private fun dac() =
        am.getDevices(AudioManager.GET_DEVICES_OUTPUTS).firstOrNull {
            it.type == AudioDeviceInfo.TYPE_USB_DEVICE || it.type == AudioDeviceInfo.TYPE_USB_HEADSET
        }

    @RequiresApi(34)
    private fun escolher(usb: AudioDeviceInfo, taxa: Int, bits: Int): AudioMixerAttributes? {
        val codificacao =
            when {
                bits <= 16 -> AudioFormat.ENCODING_PCM_16BIT
                bits <= 24 -> AudioFormat.ENCODING_PCM_24BIT_PACKED
                else -> AudioFormat.ENCODING_PCM_32BIT
            }
        val opcoes = am.getSupportedMixerAttributes(usb).filter { it.mixerBehavior == AudioMixerAttributes.MIXER_BEHAVIOR_BIT_PERFECT }
        // a taxa exata da faixa; na falta da profundidade exata, a maior que o DAC aceita nessa taxa
        return opcoes.firstOrNull { it.format.sampleRate == taxa && it.format.encoding == codificacao }
            ?: opcoes.filter { it.format.sampleRate == taxa }.maxByOrNull { bitsDe(it.format.encoding) }
    }

    @RequiresApi(34)
    private fun ajustar34(ligado: Boolean, taxa: Int, bits: Int): Boolean {
        val usb = dac()
        val escolha = if (!ligado || usb == null || taxa <= 0) null else escolher(usb, taxa, bits)
        if (usb == null || escolha == null) {
            if (usb != null) am.clearPreferredMixerAttributes(atributos, usb)
            descricao = null
            return false
        }
        val ok = am.setPreferredMixerAttributes(atributos, usb, escolha)
        descricao = if (ok) trf("{k} kHz · {b} bits em {u}", "k" to taxa / 1000.0, "b" to bitsDe(escolha.format.encoding), "u" to usb.productName).replace(".0 kHz", " kHz") else null
        return ok
    }

    private fun bitsDe(enc: Int) =
        when (enc) {
            AudioFormat.ENCODING_PCM_16BIT -> 16
            AudioFormat.ENCODING_PCM_24BIT_PACKED -> 24
            AudioFormat.ENCODING_PCM_32BIT, AudioFormat.ENCODING_PCM_FLOAT -> 32
            else -> 0
        }
}
