package app.audiophile

import android.content.Context
import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import uniffi.audiophile_nucleo.ConfigAuxio
import uniffi.audiophile_nucleo.ItemImportado

/**
 * R8.5: o que cada configuração do Auxio vira aqui. Regra da migração: o valor do Auxio só entra onde
 * este app ainda está no padrão; o que você já escolheu aqui fica. Valores nunca aparecem no relatório
 * (só as chaves), porque algumas guardam segredos do pareamento antigo.
 */
object MigracaoAuxio {
    // IntegerTable do Auxio
    private const val RG_OFF = 0xA110
    private const val RG_TRACK = 0xA111
    private const val RG_ALBUM = 0xA112
    private const val RG_DYNAMIC = 0xA113
    private const val ACTION_NEXT = 0xA119
    private const val ACTION_REPEAT = 0xA11A
    private const val ACTION_SHUFFLE = 0xA11B
    private const val COVER_OFF = 0xA11C
    private const val COVER_BALANCED = 0xA11D
    private const val COVER_HQ = 0xA11E
    private const val COVER_SAVE = 0xA125
    private val TOCAR_DE =
        mapOf(0xA11F to TocarDe.Tudo, 0xA120 to TocarDe.Album, 0xA121 to TocarDe.Artista, 0xA122 to TocarDe.Genero, 0xA124 to TocarDe.SoEla)

    class Plano(val itens: List<ItemImportado>, val aplicar: List<() -> Unit>)

    private fun it(estado: String, chave: String, detalhe: String) = ItemImportado(estado, "configuracoes", chave, detalhe)

    /** Monta o plano sem mudar nada; `aplicar` roda as mudanças. */
    fun planejar(cfgs: List<ConfigAuxio>, p: Preferencias): Plano {
        val itens = mutableListOf<ItemImportado>()
        val acoes = mutableListOf<() -> Unit>()
        val v = cfgs.associate { it.chave to it.valor }

        fun bool(k: String) = v[k]?.toBooleanStrictOrNull()
        fun int(k: String) = v[k]?.toIntOrNull()
        fun float(k: String) = v[k]?.toFloatOrNull()

        /** Entra só se o daqui ainda está no padrão. */
        fun <T> por(k: String, novo: T?, atual: T, padrao: T, rotulo: String, mudar: (T) -> Unit) {
            when {
                novo == null -> itens += it("descartado", k, tr("valor que este app não reconhece"))
                novo == atual -> itens += it("ja_tinha", k, rotulo)
                atual != padrao -> itens += it("ja_tinha", k, trf("{r}: fica a escolha feita aqui", "r" to rotulo))
                else -> {
                    itens += it("importado", k, rotulo)
                    acoes += { mudar(novo) }
                }
            }
        }

        val feitas = mutableSetOf<String>()
        fun marcar(vararg k: String) = feitas.addAll(k)

        // Aparência
        if ("KEY_THEME2" in v || "KEY_BLACK_THEME" in v) {
            val preto = bool("KEY_BLACK_THEME") == true
            val novo =
                when (int("KEY_THEME2")) {
                    1 -> TemaEscolhido.Claro
                    2 -> if (preto) TemaEscolhido.Preto else TemaEscolhido.Escuro
                    -1, null -> if (preto) TemaEscolhido.Preto else TemaEscolhido.Sistema
                    else -> null
                }
            por("KEY_THEME2", novo, p.tema, TemaEscolhido.Escuro, tr("Tema")) { p.tema = it }
            marcar("KEY_THEME2", "KEY_BLACK_THEME")
        }
        if ("auxio_accent2" in v) {
            itens += it("descartado", "auxio_accent2", tr("a paleta do Auxio não existe aqui; o destaque vem da capa ou das cores daqui"))
            marcar("auxio_accent2")
        }
        fun b(k: String, rotulo: String, atual: Boolean, padrao: Boolean, mudar: (Boolean) -> Unit) {
            if (k in v) {
                por(k, bool(k), atual, padrao, rotulo, mudar)
                marcar(k)
            }
        }
        b("auxio_round_covers", tr("Cantos arredondados"), p.cantosRedondos, true) { p.cantosRedondos = it }
        b("auxio_square_covers", tr("Capas quadradas"), p.capasQuadradas, true) { p.capasQuadradas = it }
        if ("auxio_cover_mode2" in v) {
            val novo =
                when (int("auxio_cover_mode2")) {
                    COVER_OFF -> ModoCapas.Desligadas
                    COVER_BALANCED, COVER_SAVE -> ModoCapas.Rapidas
                    COVER_HQ -> ModoCapas.Qualidade
                    else -> null
                }
            por("auxio_cover_mode2", novo, p.modoCapas, ModoCapas.Qualidade, tr("Capas")) { p.modoCapas = it }
            marcar("auxio_cover_mode2")
        }
        b("auxio_hide_collaborators", tr("Esconder colaboradores"), p.esconderColaboradores, true) { p.esconderColaboradores = it }
        if ("auxio_bar_action" in v) {
            val novo =
                when (int("auxio_bar_action")) {
                    ACTION_NEXT -> AcaoDaBarra.Proxima
                    ACTION_REPEAT -> AcaoDaBarra.Repetir
                    ACTION_SHUFFLE -> AcaoDaBarra.Embaralhar
                    else -> null
                }
            por("auxio_bar_action", novo, p.acaoDaBarra, AcaoDaBarra.Amar, tr("Botão do mini-player")) { p.acaoDaBarra = it }
            marcar("auxio_bar_action")
        }
        b("auxio_search_filters", tr("Filtros na busca"), p.filtrosDaBusca, true) { p.filtrosDaBusca = it }
        b("auxio_task_exit", tr("Parar ao fechar o app"), p.pararAoFechar, false) { p.pararAoFechar = it }

        // Biblioteca
        b("auxio_observing", tr("Observar mudanças"), p.observar, true) { p.observar = it }
        b("auxio_with_hidden", tr("Incluir ocultos"), p.ocultos, false) { p.ocultos = it }
        b("auxio_exclude_non_music", tr("Só música"), p.soMusica, true) { p.soMusica = it }
        b("auxio_auto_sort_names", tr("Ordenar sem artigos"), p.ordenarSemArtigos, true) { p.ordenarSemArtigos = it }
        if ("auxio_separators" in v) {
            val s = runCatching { JSONObject("{\"s\":${v["auxio_separators"]}}").getString("s") }.getOrNull()
            por("auxio_separators", s?.map { it.toString() }, p.separadores, emptyList(), tr("Separadores de artistas")) { p.separadores = it }
            marcar("auxio_separators")
        }

        // Reprodução
        b("auxio_headset_autoplay", tr("Tocar ao conectar o fone"), p.autoplayFone, false) { p.autoplayFone = it }
        if ("auxio_replay_gain" in v) {
            val novo =
                when (int("auxio_replay_gain")) {
                    RG_OFF -> ModoGanho.Desligado
                    RG_TRACK -> ModoGanho.Faixa
                    RG_ALBUM -> ModoGanho.Album
                    RG_DYNAMIC -> ModoGanho.Dinamico
                    else -> null
                }
            por("auxio_replay_gain", novo, p.modoGanho, ModoGanho.Dinamico, tr("ReplayGain")) { p.modoGanho = it }
            marcar("auxio_replay_gain")
        }
        if ("auxio_pre_amp_with" in v) {
            por("auxio_pre_amp_with", float("auxio_pre_amp_with"), p.preAmpCom, 0f, tr("Pré-amplificação com ReplayGain")) { p.preAmpCom = it }
            marcar("auxio_pre_amp_with")
        }
        if ("auxio_pre_amp_without" in v) {
            por("auxio_pre_amp_without", float("auxio_pre_amp_without"), p.preAmpSem, -6f, tr("Pré-amplificação sem ReplayGain")) { p.preAmpSem = it }
            marcar("auxio_pre_amp_without")
        }
        if ("auxio_play_in_list_with" in v) {
            por("auxio_play_in_list_with", TOCAR_DE[int("auxio_play_in_list_with")], p.tocarNaLista, TocarDe.Mostrado, tr("Ao tocar uma faixa de uma lista")) { p.tocarNaLista = it }
            marcar("auxio_play_in_list_with")
        }
        if ("auxio_play_in_parent_with" in v) {
            val n = int("auxio_play_in_parent_with")
            val novo = TOCAR_DE[n] ?: if (n == Int.MIN_VALUE) TocarDe.Mostrado else null
            por("auxio_play_in_parent_with", novo, p.tocarNoPai, TocarDe.Mostrado, tr("Ao tocar de um álbum ou artista")) { p.tocarNoPai = it }
            marcar("auxio_play_in_parent_with")
        }
        b("KEY_KEEP_SHUFFLE", tr("Manter o embaralhado"), p.manterEmbaralhado, true) { p.manterEmbaralhado = it }
        b("KEY_PREV_REWIND", tr("Anterior volta ao começo"), p.anteriorVolta, true) { p.anteriorVolta = it }
        b("KEY_LOOP_PAUSE", tr("Pausar ao repetir"), p.pausarAoRepetir, false) { p.pausarAoRepetir = it }
        b("auxio_remember_pause", tr("Lembrar a pausa"), p.lembrarPausa, true) { p.lembrarPausa = it }
        b("auxio_plus_lyrics_online", tr("Buscar letras na internet"), p.letrasOnline, true) { p.letrasOnline = it }

        // O resto: por que não vem
        for (c in cfgs) {
            if (c.chave in feitas) continue
            val k = c.chave
            val motivo =
                when {
                    k.endsWith("_sort") -> tr("as ordenações daqui são outras e ficam lembradas por tela")
                    k == "auxio_home_tabs" -> tr("as fichas da biblioteca daqui são outras")
                    k.startsWith("auxio_plus_eq") -> tr("o celular não tem equalizador; ele fica no PC")
                    k.startsWith("auxio_plus_audiofilo") || k.startsWith("auxio_plus_pc") -> tr("o pareamento com o PC é refeito pelo QR")
                    k.startsWith("auxio_plus_playback_") || k == "auxio_plus_skip_silence" -> tr("velocidade, tom e pular silêncio não existem aqui")
                    k in setOf("auxio_saf_multithread", "auxio_locations_mode", "auxio_plus_hw_decoding", "auxio_fs_cache", "auxio_filter_mode") ->
                        tr("este app lê a música de outro jeito")
                    k in setOf("auxio_plus_count_plays", "auxio_plus_lyrics_sidecar", "auxio_plus_online_defaults_v1") -> tr("aqui é sempre ligado")
                    k == "auxio_plus_pause_on_mute" || k == "auxio_plus_notif_close" -> tr("o tocador daqui decide sozinho")
                    else -> tr("sem equivalente aqui")
                }
            itens += it("descartado", k, motivo)
        }
        return Plano(itens, acoes)
    }

    // ── Volta atrás das configurações: uma cópia das preferências antes de importar ──

    private fun arquivo(ctx: Context) = File(ctx.filesDir, "migracao/configuracoes-antes.json")

    fun guardarAntes(ctx: Context) {
        val f = arquivo(ctx)
        if (f.exists()) return
        f.parentFile?.mkdirs()
        val o = JSONObject()
        for ((k, valor) in ctx.getSharedPreferences("configuracoes", Context.MODE_PRIVATE).all) {
            val e = JSONObject()
            when (valor) {
                is Boolean -> e.put("t", "b").put("v", valor)
                is Float -> e.put("t", "f").put("v", valor.toDouble())
                is Int -> e.put("t", "i").put("v", valor)
                is Long -> e.put("t", "l").put("v", valor)
                is String -> e.put("t", "s").put("v", valor)
                is Set<*> -> e.put("t", "S").put("v", JSONArray(valor.toList()))
                else -> continue
            }
            o.put(k, e)
        }
        f.writeText(o.toString())
    }

    fun podeDesfazer(ctx: Context) = arquivo(ctx).exists()

    /** Devolve as preferências como eram. O app precisa recomeçar para reler tudo. */
    fun desfazer(ctx: Context) {
        val f = arquivo(ctx)
        if (!f.exists()) return
        val o = JSONObject(f.readText())
        val ed = ctx.getSharedPreferences("configuracoes", Context.MODE_PRIVATE).edit().clear()
        for (k in o.keys()) {
            val e = o.getJSONObject(k)
            when (e.getString("t")) {
                "b" -> ed.putBoolean(k, e.getBoolean("v"))
                "f" -> ed.putFloat(k, e.getDouble("v").toFloat())
                "i" -> ed.putInt(k, e.getInt("v"))
                "l" -> ed.putLong(k, e.getLong("v"))
                "s" -> ed.putString(k, e.getString("v"))
                "S" -> ed.putStringSet(k, e.getJSONArray("v").let { a -> (0 until a.length()).map { a.getString(it) }.toSet() })
            }
        }
        ed.commit()
        f.delete()
    }
}
