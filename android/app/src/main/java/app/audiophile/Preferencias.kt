package app.audiophile

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.mutableStateOf
import kotlin.properties.ReadWriteProperty
import kotlin.reflect.KProperty

/** Tema: os três de `tokens.toml` mais o do sistema. Auxio: `theme` + `black_theme`. */
enum class TemaEscolhido(val rotuloPt: String) { Sistema(trChave("Do sistema")), Escuro(trChave("Escuro")), Preto(trChave("Preto puro (OLED)")), Claro(trChave("Claro"));

    /** R7.12: traduzido ao desenhar (o enum nasce antes do idioma). */
    val rotulo: String get() = app.audiophile.tr(rotuloPt)
}

/** De onde vem o acento. Auxio: `accent` (lá, uma paleta fixa; aqui a capa é o padrão). */
enum class AcentoEscolhido(val rotuloPt: String, val cor: Long) {
    DaCapa(trChave("Da capa que toca"), 0xFFF2A33A),
    Ambar("Âmbar", 0xFFF2A33A),
    Violeta(trChave("Violeta"), 0xFF7C6CF2),
    Azul(trChave("Azul"), 0xFF3D8BF2),
    Verde(trChave("Verde"), 0xFF2E9E5B),
    Laranja(trChave("Laranja"), 0xFFE0822B),
    Rosa(trChave("Rosa"), 0xFFE0558C),
    Vermelho(trChave("Vermelho"), 0xFFD9534F),;

    /** R7.12: traduzido ao desenhar (o enum nasce antes do idioma). */
    val rotulo: String get() = app.audiophile.tr(rotuloPt)
}

/** Auxio: `replay_gain`. */
enum class ModoGanho(val rotuloPt: String) {
    Desligado(trChave("Desligado")),
    Faixa(trChave("Por faixa")),
    Album(trChave("Por álbum")),
    Dinamico(trChave("Dinâmico (álbum quando toca o álbum em ordem)")),;

    /** R7.12: traduzido ao desenhar (o enum nasce antes do idioma). */
    val rotulo: String get() = app.audiophile.tr(rotuloPt)
}

/** Auxio: `play_in_list_with` e `play_in_parent_with`: o que entra na fila ao tocar uma faixa. */
enum class TocarDe(val rotuloPt: String) {
    Mostrado(trChave("O que está na tela")),
    Tudo(trChave("Todas as faixas")),
    Album(trChave("O álbum da faixa")),
    Artista(trChave("O artista da faixa")),
    Genero(trChave("O gênero da faixa")),
    SoEla(trChave("Só a faixa")),;

    /** R7.12: traduzido ao desenhar (o enum nasce antes do idioma). */
    val rotulo: String get() = app.audiophile.tr(rotuloPt)
}

/** Auxio: `bar_action`: o botão extra do mini-player. */
enum class AcaoDaBarra(val rotuloPt: String) { Amar(trChave("Amar")), Proxima(trChave("Próxima")), Repetir(trChave("Repetir")), Embaralhar(trChave("Embaralhar"));

    /** R7.12: traduzido ao desenhar (o enum nasce antes do idioma). */
    val rotulo: String get() = app.audiophile.tr(rotuloPt)
}

/** Auxio: `cover_mode`. */
enum class ModoCapas(val rotuloPt: String) { Desligadas(trChave("Sem capas")), Rapidas(trChave("Rápidas (miniaturas)")), Qualidade(trChave("Alta qualidade"));

    /** R7.12: traduzido ao desenhar (o enum nasce antes do idioma). */
    val rotulo: String get() = app.audiophile.tr(rotuloPt)
}

/**
 * Todas as configurações do app, guardadas no aparelho e observáveis pela interface. Os nomes entre
 * parênteses nos comentários são as chaves do Auxio (matriz de paridade, linhas `AUX-*`).
 */
class Preferencias(ctx: Context) {
    private val p: SharedPreferences = ctx.getSharedPreferences("configuracoes", Context.MODE_PRIVATE)

    private val todas = mutableListOf<Pref<*>>()

    /** O que a pessoa mudou do padrão, para o relato: a opção e o valor, sem nada que ela tenha escrito. */
    fun mudadas(): List<Pair<String, String>> = todas.mapNotNull { it.diferente }

    private inner class Pref<T>(private val chave: String, private val padrao: T, private val ler: (String, T) -> T, private val gravar: SharedPreferences.Editor.(String, T) -> Unit, private val aberto: Boolean = false) :
        ReadWriteProperty<Any?, T> {
        private val estado: MutableState<T> = mutableStateOf(ler(chave, padrao))

        init {
            todas += this
        }

        /** Um texto só aparece se é uma das opções do app ([aberto]); do resto (pastas, nomes), o tamanho. */
        private fun dado(v: T): Dado =
            when (v) {
                is Boolean -> Dado("f", if (v) "sim" else "nao")
                is Float -> Dado("d", v.toString())
                is Number -> Dado("n", v.toString())
                is Enum<*> -> Dado("f", v.name)
                is Collection<*> -> Dado("n", v.size.toString())
                is String -> if (aberto && v.length <= 24) Dado("f", v.ifEmpty { "-" }) else tamanho(v)
                else -> Dado("f", "?")
            }

        /** `opção=valor (padrão x)`, se não é o padrão. */
        val diferente: Pair<String, String>?
            get() = if (estado.value == padrao) null else chave to "${mostrar(estado.value)} (padrão ${mostrar(padrao)})"

        private fun mostrar(v: T) = dado(v).let { if (it.tipo == "t") "${it.valor.length} letras" else it.valor }

        override fun getValue(thisRef: Any?, property: KProperty<*>): T = estado.value

        override fun setValue(thisRef: Any?, property: KProperty<*>, value: T) {
            val antes = estado.value
            estado.value = value
            if (antes != value && chave != "dados_do_mes") Registro.i("ajuste.mudou", "opcao" vale Dado("f", chave), "antes" vale dado(antes), "depois" vale dado(value))
            p.edit().apply { gravar(chave, value) }.apply()
            aoMudar(chave)
        }
    }

    private fun bool(chave: String, padrao: Boolean) = Pref(chave, padrao, { k, d -> p.getBoolean(k, d) }, { k, v -> putBoolean(k, v) })

    private fun inteiro(chave: String, padrao: Int) = Pref(chave, padrao, { k, d -> p.getInt(k, d) }, { k, v -> putInt(k, v) })

    private fun longo(chave: String, padrao: Long) = Pref(chave, padrao, { k, d -> p.getLong(k, d) }, { k, v -> putLong(k, v) })

    private fun float(chave: String, padrao: Float) = Pref(chave, padrao, { k, d -> p.getFloat(k, d) }, { k, v -> putFloat(k, v) })

    private fun texto(chave: String, padrao: String) = Pref(chave, padrao, { k, d -> p.getString(k, d) ?: d }, { k, v -> putString(k, v) })

    /** Um texto que é uma das opções do app, não algo que a pessoa escreveu. */
    private fun opcao(chave: String, padrao: String) = Pref(chave, padrao, { k, d -> p.getString(k, d) ?: d }, { k, v -> putString(k, v) }, aberto = true)

    private fun lista(chave: String, padrao: List<String>) =
        Pref(chave, padrao, { k, d -> p.getString(k, null)?.split('\n')?.filter { it.isNotEmpty() } ?: d }, { k, v -> putString(k, v.joinToString("\n")) })

    private inline fun <reified E : Enum<E>> enum(chave: String, padrao: E) =
        Pref(chave, padrao, { k, d -> runCatching { enumValueOf<E>(p.getString(k, d.name)!!) }.getOrDefault(d) }, { k, v -> putString(k, v.name) })

    /** Quem quer saber de mudanças (o tocador relê o ganho, a biblioteca refiltra). */
    var aoMudar: (String) -> Unit = {}

    // ── Aparência (ui, personalize) ──
    var tema by enum("tema", TemaEscolhido.Escuro) // theme, black_theme
    var cores by enum("cores", app.audiophile.tema.Combinacao.Padrao)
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
    var ordemFaixas by opcao("ordem_faixas", "Recentes")
    var ordemAlbuns by opcao("ordem_albuns", "Recentes")
    var ordemArtistas by opcao("ordem_artistas", "MaisTocados")
    var ordemGeneros by opcao("ordem_generos", "MaisTocados")
    var ordemPlaylists by opcao("ordem_playlists", "Recentes")
    var ordemFaixasDoAlbum by opcao("ordem_faixas_album", "Disco")
    var ordemFaixasDoArtista by opcao("ordem_faixas_artista", "MaisTocados")
    var ordemFaixasDoGenero by opcao("ordem_faixas_genero", "Alfabetica")
    var gradeAlbuns by bool("grade_albuns", false)

    // ── Biblioteca (music) ──
    var pastas by lista("pastas", emptyList()) // music_dirs, music_locations
    /** Onde a sincronização pôs a música da última vez (para levar tudo junto quando o lugar muda). */
    var pastaSyncUsada by texto("pasta_sync_usada", "")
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
    /** Quando a última rodada inteira terminou (fica entre aberturas: o relato e o aviso da bateria leem). */
    var ultimaSyncCompleta by longo("ultima_sync_completa", 0L)
    var enviarPlaylists by bool("enviar_playlists", true)

    /** 1.0.1: discos pedidos inteiros ao PC (chave_album): vêm mesmo que o aparelho já tenha parte deles. */
    var albunsInteiros by lista("albuns_inteiros", emptyList())

    // ── ouvir a coleção do PC (R11; os nomes das qualidades são os do fio) ──
    var somEmCasa by opcao("som_em_casa", "original")
    var somFora by opcao("som_fora", "opus160")
    var economizarDados by bool("economizar_dados", false)
    var cacheGb by inteiro("cache_gb", 5)
    /** "2026-12 <bytes nos dados móveis> <bytes pelo relay>". */
    var dadosDoMes by opcao("dados_do_mes", "")
    var pcAntigo by bool("pc_antigo", false)
    /** Só o que toca sem o PC (a ficha "Baixadas"). */
    var soBaixadas by bool("so_baixadas", false)

    // ── a escolha do que vem do PC (Escolha.kt): a última que o PC disse, e o rascunho ainda não aplicado ──
    var escolhaNoPc by bool("escolha_no_pc", false)
    /** O PC é 2.0: manda a coleção para ouvir sem baixar. */
    var pcOuve by bool("pc_ouve", false)

    /** "feita" ou "recusada": a passagem de "receber tudo" para "as mais ouvidas e as Amei" já foi respondida. */
    var escolha20 by opcao("escolha_20", "")
    var escolhaDoPc by texto("escolha_do_pc", "")
    var escolhaBase by texto("escolha_base", "")
    var escolhaRascunho by texto("escolha_rascunho", "")

    /** "ESCOLHA N": a pessoa viu que saem até N arquivos com esta escolha e confirmou. */
    var saidaConfirmada by texto("saida_confirmada", "")

    /**
     * As ações do Tasker podem pedir música ao PC. O Android deixa qualquer app instalado disparar essas ações, então
     * só com o sim da pessoa.
     */
    var pedidosDoTasker by bool("pedidos_do_tasker", false)

    // ── 1.0.1: atualizador ──
    /** O pedido da rede de casa (Android 17) já apareceu sozinho para quem tinha o PC pareado. */
    var redeLocalPedida by bool("rede_local_pedida", false)
    var atualizarAoAbrir by bool("atualizar_ao_abrir", true)
    var atualizacaoUltimaProcura by longo("atualizacao_ultima", 0L)

    // ── Início (R7.4): ordem das seções e as escondidas ──
    var inicioOrdem by lista("inicio_ordem", emptyList())
    var inicioOcultas by lista("inicio_ocultas", emptyList())

    /** R7.7: faixas escondidas (caminhos): somem do Descobrir e a fila pula. */
    var faixasOcultas by lista("faixas_ocultas", emptyList())

    // ── Interface (novas) ──
    var tato by bool("tato", true)
    var sons by bool("sons", false)
    var movimentoReduzido by bool("movimento_reduzido", false)

    /** R7.12: "sistema" ou um código dos catálogos ("pt-BR", "en"). */
    var idioma by opcao("idioma", "sistema")

    /**
     * A chave única dos dados anônimos: os passos e o estado do app nos relatos e o relatório sozinho quando ele
     * cai. Desligada até a pessoa ligar; ligada, fica assim até ela desligar.
     */
    var dadosAnonimos by bool("dados_anonimos", false)

    /** R7.12: a primeira execução guiada já foi vista (ou pulada). */
    var boasVindasVistas by bool("boas_vindas_vistas", false)

    // ── o tutorial (Guia.kt): quando foi oferecido, e a chave do PC que provou cada passo ──
    var guiaConviteEm by longo("guia_convite_em", 0L)
    var guiaLembreteVisto by bool("guia_lembrete_visto", false)
    var guiaPermitiu by texto("guia_permitiu", "")
    var guiaRecebeu by texto("guia_recebeu", "")
    /** "Fica para depois": o PC ainda não tinha música para mandar. */
    var guiaReceberDepois by texto("guia_receber_depois", "")
    var guiaFora by texto("guia_fora", "")
    /** "Não tenho o Audiophile no PC", nas boas-vindas ou no tutorial. */
    var guiaSemPc by bool("guia_sem_pc", false)
    /** As telas cuja dica da primeira visita já apareceu, separadas por vírgula. */
    var guiaDicas by texto("guia_dicas", "")
}
