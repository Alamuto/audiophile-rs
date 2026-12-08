package app.audiophile

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.mutableStateOf
import kotlin.properties.ReadWriteProperty
import kotlin.reflect.KProperty

/** Tema: os três de `tokens.toml` mais o do sistema. Auxio: `theme` + `black_theme`. */
enum class TemaEscolhido(val rotulo: String) { Sistema("Do sistema"), Escuro("Escuro"), Preto("Preto puro (OLED)"), Claro("Claro") }

/** De onde vem o acento. Auxio: `accent` (lá, uma paleta fixa; aqui a capa é o padrão). */
enum class AcentoEscolhido(val rotulo: String, val cor: Long) {
    DaCapa("Da capa que toca", 0xFF7C6CF2),
    Violeta("Violeta", 0xFF7C6CF2),
    Azul("Azul", 0xFF3D8BF2),
    Verde("Verde", 0xFF2E9E5B),
    Laranja("Laranja", 0xFFE0822B),
    Rosa("Rosa", 0xFFE0558C),
    Vermelho("Vermelho", 0xFFD9534F),
}

/** Auxio: `replay_gain`. */
enum class ModoGanho(val rotulo: String) {
    Desligado("Desligado"),
    Faixa("Por faixa"),
    Album("Por álbum"),
    Dinamico("Dinâmico (álbum quando toca o álbum em ordem)"),
}

/** Auxio: `play_in_list_with` e `play_in_parent_with`: o que entra na fila ao tocar uma faixa. */
enum class TocarDe(val rotulo: String) {
    Mostrado("O que está na tela"),
    Tudo("Todas as faixas"),
    Album("O álbum da faixa"),
    Artista("O artista da faixa"),
    Genero("O gênero da faixa"),
    SoEla("Só a faixa"),
}

/** Auxio: `bar_action`: o botão extra do mini-player. */
enum class AcaoDaBarra(val rotulo: String) { Amar("Amar"), Proxima("Próxima"), Repetir("Repetir"), Embaralhar("Embaralhar") }

/** Auxio: `cover_mode`. */
enum class ModoCapas(val rotulo: String) { Desligadas("Sem capas"), Rapidas("Rápidas (miniaturas)"), Qualidade("Alta qualidade") }

/**
 * Todas as configurações do app, guardadas no aparelho e observáveis pela interface. Os nomes entre
 * parênteses nos comentários são as chaves do Auxio (matriz de paridade, linhas `AUX-*`).
 */
class Preferencias(ctx: Context) {
    private val p: SharedPreferences = ctx.getSharedPreferences("configuracoes", Context.MODE_PRIVATE)

    private inner class Pref<T>(private val chave: String, private val padrao: T, private val ler: (String, T) -> T, private val gravar: SharedPreferences.Editor.(String, T) -> Unit) :
        ReadWriteProperty<Any?, T> {
        private val estado: MutableState<T> = mutableStateOf(ler(chave, padrao))

        override fun getValue(thisRef: Any?, property: KProperty<*>): T = estado.value

        override fun setValue(thisRef: Any?, property: KProperty<*>, value: T) {
            estado.value = value
            p.edit().apply { gravar(chave, value) }.apply()
            aoMudar(chave)
        }
    }

    private fun bool(chave: String, padrao: Boolean) = Pref(chave, padrao, { k, d -> p.getBoolean(k, d) }, { k, v -> putBoolean(k, v) })

    private fun float(chave: String, padrao: Float) = Pref(chave, padrao, { k, d -> p.getFloat(k, d) }, { k, v -> putFloat(k, v) })

    private fun texto(chave: String, padrao: String) = Pref(chave, padrao, { k, d -> p.getString(k, d) ?: d }, { k, v -> putString(k, v) })

    private fun lista(chave: String, padrao: List<String>) =
        Pref(chave, padrao, { k, d -> p.getString(k, null)?.split('\n')?.filter { it.isNotEmpty() } ?: d }, { k, v -> putString(k, v.joinToString("\n")) })

    private inline fun <reified E : Enum<E>> enum(chave: String, padrao: E) =
        Pref(chave, padrao, { k, d -> runCatching { enumValueOf<E>(p.getString(k, d.name)!!) }.getOrDefault(d) }, { k, v -> putString(k, v.name) })

    /** Quem quer saber de mudanças (o tocador relê o ganho, a biblioteca refiltra). */
    var aoMudar: (String) -> Unit = {}

    // ── Aparência (ui, personalize) ──
    var tema by enum("tema", TemaEscolhido.Escuro) // theme, black_theme
    var acento by enum("acento", AcentoEscolhido.DaCapa) // accent
    var cantosRedondos by bool("cantos_redondos", true) // round_mode
    var capasQuadradas by bool("capas_quadradas", true) // square_covers
    var modoCapas by enum("modo_capas", ModoCapas.Qualidade) // cover_mode
    /** Fichas da biblioteca, na ordem; as que não estão ficam escondidas (home_tabs). */
    var abas by lista("abas", listOf("Albuns", "Artistas", "Faixas", "Generos", "Playlists"))
    /** R7.10: o nome deste aparelho (perfil da aba Você; vazio: o modelo do celular). */
    var nomeAparelho by texto("nome_aparelho", "")
    /** R7.9: o que fica fixado no topo da biblioteca, na ordem (chaves de `Fixar`). */
    var fixados by lista("fixados", emptyList())
    var esconderColaboradores by bool("esconder_colaboradores", true) // hide_collaborators
    var acaoDaBarra by enum("acao_barra", AcaoDaBarra.Amar) // bar_action
    var filtrosDaBusca by bool("filtros_busca", true) // search_filters
    var pararAoFechar by bool("parar_ao_fechar", false) // task_exit

    // ── Ordenações lembradas (songs_sort, albums_sort, ..., genre_songs_sort) ──
    var ordemFaixas by texto("ordem_faixas", "Recentes")
    var ordemAlbuns by texto("ordem_albuns", "Recentes")
    var ordemArtistas by texto("ordem_artistas", "MaisTocados")
    var ordemGeneros by texto("ordem_generos", "MaisTocados")
    var ordemPlaylists by texto("ordem_playlists", "Recentes")
    var ordemFaixasDoAlbum by texto("ordem_faixas_album", "Disco")
    var ordemFaixasDoArtista by texto("ordem_faixas_artista", "MaisTocados")
    var ordemFaixasDoGenero by texto("ordem_faixas_genero", "Alfabetica")
    var gradeAlbuns by bool("grade_albuns", false)

    // ── Biblioteca (music) ──
    var pastas by lista("pastas", emptyList()) // music_dirs, music_locations
    var excluidas by lista("excluidas", emptyList()) // excluded_dirs, excluded_locations, filter_mode
    var observar by bool("observar", true) // observing
    var ocultos by bool("ocultos", false) // with_hidden
    var soMusica by bool("so_musica", true) // exclude_non_music
    var separadores by lista("separadores", emptyList()) // separators
    var ordenarSemArtigos by bool("sem_artigos", true) // auto_sort_names

    // ── Reprodução (audio) ──
    var autoplayFone by bool("autoplay_fone", false) // headset_autoplay
    var modoGanho by enum("modo_ganho", ModoGanho.Dinamico) // replay_gain
    var preAmpCom by float("pre_amp_com", 0f) // pre_amp_with
    var preAmpSem by float("pre_amp_sem", -6f) // pre_amp_without
    var tocarNaLista by enum("tocar_na_lista", TocarDe.Mostrado) // play_in_list_with
    var tocarNoPai by enum("tocar_no_pai", TocarDe.Mostrado) // play_in_parent_with
    var manterEmbaralhado by bool("manter_embaralhado", true) // keep_shuffle
    var anteriorVolta by bool("anterior_volta", true) // rewind_prev
    var pausarAoRepetir by bool("pausar_ao_repetir", false) // repeat_pause
    var lembrarPausa by bool("lembrar_pausa", true) // remember_pause
    /** Novo: saída bit-perfect para DAC USB (Android 14+). */
    var bitPerfeito by bool("bit_perfeito", true)
    var letrasOnline by bool("letras_online", true) // questionário da R6, 9b (o Auxio não tem)

    // ── PC (o que era o Audiófilo do Auxio Plus) ──
    var sincronizar by bool("sincronizar", false)
    var sincronizarSoWifi by bool("sync_so_wifi", true)
    var sincronizarCarregando by bool("sync_carregando", false)
    var enviarEstatisticas by bool("enviar_estatisticas", true)
    var enviarPlaylists by bool("enviar_playlists", true)

    // ── Início (R7.4): ordem das seções e as escondidas ──
    var inicioOrdem by lista("inicio_ordem", emptyList())
    var inicioOcultas by lista("inicio_ocultas", emptyList())

    /** R7.7: faixas escondidas (caminhos): somem do Descobrir e a fila pula. */
    var faixasOcultas by lista("faixas_ocultas", emptyList())

    // ── Interface (novas) ──
    var tato by bool("tato", true)
    var sons by bool("sons", false)
    var movimentoReduzido by bool("movimento_reduzido", false)
}
