package app.audiophile.tocar

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.common.Tracks
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DecoderCounters
import androidx.media3.exoplayer.DecoderReuseEvaluation
import androidx.media3.exoplayer.analytics.AnalyticsListener
import androidx.media3.exoplayer.analytics.AnalyticsListener.EventTime
import androidx.media3.exoplayer.source.LoadEventInfo
import androidx.media3.exoplayer.source.MediaLoadData
import app.audiophile.Dado
import app.audiophile.Registro
import app.audiophile.Sistema
import app.audiophile.fixo
import app.audiophile.chave
import app.audiophile.vale
import java.io.IOException

/** Tudo o que o player diz de si, num lugar só: estados, trocas, foco do som, quadros de som perdidos, erros. */
@OptIn(UnstableApi::class)
class RegistroDoPlayer : AnalyticsListener {
    override fun onPlaybackStateChanged(t: EventTime, s: Int) =
        Registro.i(
            "player.estado",
            "agora" vale
                when (s) {
                    Player.STATE_IDLE -> fixo("parado")
                    Player.STATE_BUFFERING -> fixo("carregando")
                    Player.STATE_READY -> fixo("pronto")
                    else -> fixo("acabou")
                },
            "em_s" vale t.eventPlaybackPositionMs / 1000,
            "carregado_ms" vale t.totalBufferedDurationMs,
        )

    override fun onIsPlayingChanged(t: EventTime, toca: Boolean) {
        Registro.i("player.tocando", "agora" vale toca, "em_s" vale t.eventPlaybackPositionMs / 1000)
        Sistema.momento()
    }

    override fun onPlayWhenReadyChanged(t: EventTime, toca: Boolean, porque: Int) =
        Registro.i(
            "player.deve_tocar",
            "agora" vale toca,
            "porque" vale
                when (porque) {
                    Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST -> fixo("pedido")
                    Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_FOCUS_LOSS -> fixo("outro_app_tomou_o_som")
                    Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_BECOMING_NOISY -> fixo("tirou_o_fone")
                    Player.PLAY_WHEN_READY_CHANGE_REASON_REMOTE -> fixo("remoto")
                    Player.PLAY_WHEN_READY_CHANGE_REASON_END_OF_MEDIA_ITEM -> fixo("fim_da_faixa")
                    Player.PLAY_WHEN_READY_CHANGE_REASON_SUPPRESSED_TOO_LONG -> fixo("calado_por_muito_tempo")
                    else -> fixo("outro")
                },
        )

    override fun onPlaybackSuppressionReasonChanged(t: EventTime, r: Int) =
        Registro.i(
            "player.calado",
            "porque" vale
                when (r) {
                    Player.PLAYBACK_SUPPRESSION_REASON_NONE -> fixo("nao")
                    Player.PLAYBACK_SUPPRESSION_REASON_TRANSIENT_AUDIO_FOCUS_LOSS -> fixo("outro_app_por_um_instante")
                    Player.PLAYBACK_SUPPRESSION_REASON_UNSUITABLE_AUDIO_OUTPUT -> fixo("saida_ruim")
                    else -> fixo("outro")
                },
        )

    override fun onPositionDiscontinuity(t: EventTime, de: Player.PositionInfo, para: Player.PositionInfo, porque: Int) =
        Registro.i(
            "player.pulou",
            "de_s" vale de.positionMs / 1000,
            "para_s" vale para.positionMs / 1000,
            "outra_faixa" vale (de.mediaItemIndex != para.mediaItemIndex),
            "porque" vale
                when (porque) {
                    Player.DISCONTINUITY_REASON_AUTO_TRANSITION -> fixo("seguiu_a_fila")
                    Player.DISCONTINUITY_REASON_SEEK -> fixo("pedido")
                    Player.DISCONTINUITY_REASON_SEEK_ADJUSTMENT -> fixo("ajuste")
                    Player.DISCONTINUITY_REASON_SKIP -> fixo("saltou")
                    Player.DISCONTINUITY_REASON_REMOVE -> fixo("saiu_da_fila")
                    Player.DISCONTINUITY_REASON_INTERNAL -> fixo("interno")
                    else -> fixo("silencio")
                },
        )

    override fun onPlaybackParametersChanged(t: EventTime, p: PlaybackParameters) = Registro.i("player.ritmo", "velocidade" vale p.speed, "tom" vale p.pitch)

    override fun onRepeatModeChanged(t: EventTime, m: Int) =
        Registro.i("player.repetir", "modo" vale if (m == Player.REPEAT_MODE_ONE) fixo("uma") else if (m == Player.REPEAT_MODE_ALL) fixo("todas") else fixo("nao"))

    override fun onTimelineChanged(t: EventTime, porque: Int) {
        if (porque == Player.TIMELINE_CHANGE_REASON_PLAYLIST_CHANGED) Registro.i("fila.mudou", "faixas" vale t.timeline.windowCount)
    }

    override fun onTracksChanged(t: EventTime, f: Tracks) {
        if (!f.isEmpty && !f.isTypeSelected(C.TRACK_TYPE_AUDIO)) Registro.w("player.sem_som_na_faixa", null, "aceita" vale f.isTypeSupported(C.TRACK_TYPE_AUDIO))
    }

    override fun onAudioInputFormatChanged(t: EventTime, f: Format, r: DecoderReuseEvaluation?) =
        Registro.i("som.formato", "tipo" vale chave(f.sampleMimeType), "hz" vale f.sampleRate, "canais" vale f.channelCount, "bitrate" vale f.bitrate, "pcm" vale f.pcmEncoding, "aproveita" vale (r?.result ?: -1))

    override fun onAudioUnderrun(t: EventTime, tamanho: Int, dura: Long, parado: Long) {
        // já lendo a seguinte: esta acabou e a outra não chegou (o PC sumiu). Diferente de faltar som no meio da música
        if (t.windowIndex != t.currentWindowIndex) Registro.w("som.acabou_sem_a_proxima", null, "buffer" vale tamanho, "dura_ms" vale dura, "parado_ms" vale parado, "em_s" vale t.eventPlaybackPositionMs / 1000)
        else Registro.w("som.faltou_na_saida", null, "buffer" vale tamanho, "dura_ms" vale dura, "parado_ms" vale parado, "em_s" vale t.eventPlaybackPositionMs / 1000)
    }

    override fun onAudioSinkError(t: EventTime, x: Exception) = Registro.w("som.saida", x)

    override fun onAudioCodecError(t: EventTime, x: Exception) = Registro.w("som.decodificador", x)

    override fun onAudioDisabled(t: EventTime, c: DecoderCounters) = Registro.i("som.desligou", "pedacos" vale c.renderedOutputBufferCount, "perdidos" vale c.droppedBufferCount)

    override fun onAudioSessionIdChanged(t: EventTime, id: Int) = Registro.i("som.sessao", "numero" vale id)

    override fun onVolumeChanged(t: EventTime, v: Float) = Registro.i("som.volume_do_app", "agora" vale v)

    override fun onDeviceVolumeChanged(t: EventTime, v: Int, mudo: Boolean) = Registro.i("som.volume", "agora" vale v, "mudo" vale mudo)

    override fun onLoadCompleted(t: EventTime, l: LoadEventInfo, m: MediaLoadData) =
        Registro.i("leitura.fim", "bytes" vale l.bytesLoaded, "ms" vale l.loadDurationMs, "de" vale fonte(l))

    override fun onLoadError(t: EventTime, l: LoadEventInfo, m: MediaLoadData, x: IOException, cancelada: Boolean) =
        Registro.w("leitura.erro", x, "bytes" vale l.bytesLoaded, "ms" vale l.loadDurationMs, "de" vale fonte(l), "cancelada" vale cancelada)

    private fun fonte(l: LoadEventInfo): Dado =
        when (l.uri.scheme) {
            "file", null -> fixo("arquivo")
            "content" -> fixo("sistema")
            "http", "https" -> fixo("pc")
            else -> fixo("pc_ou_cache")
        }
}

fun porQueTrocou(m: Int): Dado =
    when (m) {
        Player.MEDIA_ITEM_TRANSITION_REASON_AUTO -> fixo("seguiu_a_fila")
        Player.MEDIA_ITEM_TRANSITION_REASON_SEEK -> fixo("pedido")
        Player.MEDIA_ITEM_TRANSITION_REASON_REPEAT -> fixo("repetiu")
        else -> fixo("fila_nova")
    }

/** O comando de um controle de fora (notificação, fone, carro). */
fun nomeDoComando(c: Int): Dado =
    when (c) {
        Player.COMMAND_PLAY_PAUSE -> fixo("tocar_ou_pausar")
        Player.COMMAND_PREPARE -> fixo("preparar")
        Player.COMMAND_STOP -> fixo("parar")
        Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM -> fixo("proxima")
        Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM -> fixo("anterior")
        Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM -> fixo("pular_para")
        Player.COMMAND_SEEK_FORWARD -> fixo("avancar")
        Player.COMMAND_SEEK_BACK -> fixo("recuar")
        Player.COMMAND_SEEK_TO_MEDIA_ITEM -> fixo("ir_para_a_faixa")
        Player.COMMAND_SET_SHUFFLE_MODE -> fixo("embaralhar")
        Player.COMMAND_SET_REPEAT_MODE -> fixo("repetir")
        Player.COMMAND_SET_MEDIA_ITEM, Player.COMMAND_CHANGE_MEDIA_ITEMS -> fixo("mudar_a_fila")
        else -> Dado("n", c.toString())
    }
