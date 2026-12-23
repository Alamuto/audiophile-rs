//! Preferências do usuário num TOML legível e editável à mão. O banco guarda dados; este arquivo
//! guarda escolhas. Campo que falta no arquivo assume o padrão; campo desconhecido é ignorado.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Versão do formato do arquivo. Sobe quando um campo muda de sentido.
/// 2: a linha do tempo passou a ser lisa por padrão (a onda desliga uma vez).
pub const VERSAO: u32 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub versao: u32,
    pub biblioteca: Biblioteca,
    pub audio: Audio,
    pub interface: Interface,
    pub acessibilidade: Acessibilidade,
    pub avaliacao: Avaliacao,
    pub servicos: Servicos,
    pub lastfm: Lastfm,
    pub listenbrainz: ListenBrainz,
    pub discord: Discord,
    pub sistema: Sistema,
    pub tocando: Tocando,
    pub vista: Vista,
    pub logs: Logs,
    /// rede Soulseek (a senha fica nas credenciais)
    pub soulseek: slsk_client::ConfigSoulseek,
    /// a esteira: verificar, importar e converter o que chega (R4)
    pub esteira: Esteira,
    /// aparelhos (celular, outro PC) pelo canal iroh (R5)
    pub rede: Rede,
    /// o celular ouve a coleção daqui (R11)
    pub streaming: crate::streaming::Streaming,
    /// procurar versões novas do app (R8.8)
    pub atualizacoes: Atualizacoes,
    /// relatos ao desenvolvedor
    pub feedback: Feedback,
    /// as verificações automáticas da biblioteca, só pelos plugins
    pub verificacoes: crate::verificacoes::Config,
    /// a lista de notificações do app (o sino)
    pub notificacoes: Notificacoes,
}

/// A lista de notificações do app. As do Windows e as das mensagens do Soulseek têm as opções delas em `[soulseek]`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Notificacoes {
    /// Os tipos que não entram na lista (`musicas`, `soulseek`, `colecao`...). Vazio: todos.
    pub fora: Vec<String>,
    /// A última versão nova já anunciada: a mesma não volta a cada abertura.
    pub versao_avisada: String,
}

/// Relatos (aba Feedback).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Feedback {
    /// A chave única dos dados anônimos: os passos e o estado do app nos relatos e o relatório sozinho quando o
    /// app cai. Desligada até a pessoa ligar; ligada, fica assim até ela desligar.
    #[serde(alias = "automatico")]
    pub dados_anonimos: bool,
    /// O receptor. Vazio = o do projeto (`relato::RECEPTOR`).
    pub endereco: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Atualizacoes {
    /// Procurar uma versão nova ao abrir (Dopamine: `checkForUpdates`). Nunca baixa sozinho.
    pub verificar: bool,
    /// Contar também os pré-lançamentos (`checkForUpdatesIncludesPreReleases`).
    pub pre_lancamentos: bool,
    /// De onde ler os lançamentos: a API de releases do GitHub ou um JSON simples. Vazio = o repositório oficial
    /// (`atualizacoes::OFICIAL`).
    pub endereco: String,
}

impl Default for Atualizacoes {
    fn default() -> Self {
        Self {
            verificar: true,
            pre_lancamentos: false,
            endereco: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rede {
    /// Aceitar aparelhos pelo canal iroh. Desligado até o usuário parear o primeiro.
    pub ligada: bool,
    /// Nome do PC mostrado no aparelho; vazio = o nome do computador.
    pub nome: String,
    /// Aparelhos novos podem parear pelo QR (os já pareados continuam funcionando).
    pub aceitar_pareamento: bool,
    /// Pastas dos prontos que nunca vão para os aparelhos (nome da pasta ou caminho relativo).
    pub ignorar: Vec<String>,
    /// Segundos sem mexer num álbum dos prontos antes de ele ir para o aparelho (um álbum ainda sendo
    /// gravado espera a próxima rodada). Avançado; o ensaio da R9 usa 0.
    pub sossego_s: i64,
    /// Relay próprio (`iroh-relay`, R11.8), `https://...`; vazio = os públicos.
    pub relay: String,
}

impl Default for Rede {
    fn default() -> Self {
        Self {
            ligada: false,
            nome: String::new(),
            aceitar_pareamento: true,
            ignorar: Vec::new(),
            sossego_s: crate::sincronia::QUIETO_S,
            relay: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Esteira {
    /// Desligada até a coleção ser escolhida.
    pub ligada: bool,
    /// A coleção mestre (FLAC), para onde os álbuns vão.
    pub colecao: PathBuf,
    /// Onde os downloads chegam; vazio = a pasta de downloads do Soulseek.
    pub recebidos: PathBuf,
    /// A saída em Opus, que vai para o celular.
    pub prontos: PathBuf,
    /// Decodificar tudo antes de importar (o que estiver danificado vai para a quarentena).
    pub verificar: bool,
    /// Arquivos verificados ao mesmo tempo.
    pub tarefas: usize,
    /// Faixas soltas: segundos sem novidade antes de virarem um pedido.
    pub silencio_soltos_s: u64,
    /// Procurar FLAC falso (feito a partir de MP3, AAC ou Opus) pelo espectro.
    pub flac_falso: bool,
    /// FLAC falso "com perdas" vai para a quarentena; desligado, só avisa.
    pub quarentena_flac_falso: bool,
    /// Ao importar: cue + imagem vira faixas e APE, WavPack, WAV, AIFF, ALAC e DSD viram FLAC (os
    /// originais vão para `_substituidos`).
    pub organizar_arquivos: bool,
    /// Ao importar: gêneros pelo mapa compartilhado com o Dopamine.
    pub organizar_generos: bool,
    /// Pastas e nomes do que chega, por exemplo `{albumartist}/{album}/{track:02d} {title}`; vazio = como veio.
    pub padrao_nomes: String,
    /// Taxa do Opus nos prontos (ex.: `160k`).
    pub taxa_opus: String,
    /// Formato dos prontos: `opus` (de fábrica), `mp3`, `m4a`... (o celular toca todos).
    pub formato_prontos: String,
    /// Qualidade dos prontos quando não são Opus (`V2`, `V0`, `256k`, `320k`...; vazia = a padrão).
    pub qualidade_prontos: String,
    /// Recomprimir o que já vem com perdas (a melhor edição achada era um MP3) no formato das saídas.
    /// Desligado (o de fábrica), o arquivo vai como está.
    pub recomprimir_com_perdas: bool,
    /// Saídas a mais: cada pedido convertido também vai para elas (um arquivo em MP3, por exemplo).
    pub saidas_extras: Vec<SaidaExtraCfg>,
    /// Capa embutida nos prontos reduzida para caber em N×N pixels (0 = como está).
    pub capa_max: u32,
    /// Ao converter: completar no MusicBrainz (e AcoustID, com chave) as tags e a capa que faltam nos
    /// prontos. Só toca nos prontos, nunca na coleção.
    pub completar_metadados: bool,
    /// Correspondências incertas ficam para revisão em vez de gravadas.
    pub revisar_incertas: bool,
    /// Pôr a letra sincronizada (`.lrc`) ao lado de cada pronto.
    pub letras_lrc: bool,
    /// Procurar no LRCLIB a letra que não estiver ao lado nem embutida.
    pub letras_online: bool,
    /// E-mail ou site posto no User-Agent do MusicBrainz (opcional; eles pedem um contato).
    pub contato_musicbrainz: String,
    /// De quantas em quantas horas a wishlist busca de novo o que não achou (R4.6).
    pub wishlist_horas: f64,
    /// Álbum apagado da coleção sai dos prontos e do celular (o Opus vai para a lixeira, 30 dias). R4.7.
    pub remocao_propagada: bool,
    /// `prontos/.audiofilo/biblioteca.json`, para o celular saber o que existe no PC.
    pub biblioteca_json: bool,
    /// Playlists do PC para `prontos/Playlists` e as do celular de volta.
    pub playlists_celular: bool,
    /// `prontos/.audiofilo/estatisticas-pc.json`: mais tocadas e favoritas do PC, para o celular.
    pub estatisticas_pc: bool,
    /// O PC não suspende enquanto há buscas, downloads e conversões.
    pub manter_acordado: bool,
    /// Pasta que vem do celular pelo Syncthing; vazio = `<pai dos prontos>/do-celular`, se existir.
    pub do_celular: PathBuf,
}

/// Uma saída a mais da esteira (`[[esteira.saidas_extras]]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SaidaExtraCfg {
    pub ligada: bool,
    pub pasta: PathBuf,
    /// `mp3`, `opus`, `m4a`, `flac`...
    pub formato: String,
    /// `V0`, `320k`...; vazia = a padrão do formato (MP3: V0).
    #[serde(alias = "taxa")]
    pub qualidade: String,
    /// Lado máximo da capa embutida; 0 = a capa original (bom para arquivar).
    pub capa_max: u32,
    /// O que entrar na coleção por fora da esteira também vai para cá, sozinho, com o PC folgado.
    pub manter_em_dia: bool,
}

impl Default for SaidaExtraCfg {
    fn default() -> Self {
        Self {
            ligada: true,
            pasta: PathBuf::new(),
            formato: "mp3".into(),
            qualidade: String::new(),
            capa_max: 0,
            manter_em_dia: false,
        }
    }
}

impl Default for Esteira {
    fn default() -> Self {
        Self {
            ligada: false,
            colecao: PathBuf::new(),
            recebidos: PathBuf::new(),
            prontos: PathBuf::new(),
            verificar: true,
            tarefas: 4,
            silencio_soltos_s: 120,
            flac_falso: true,
            quarentena_flac_falso: false,
            organizar_arquivos: true,
            organizar_generos: true,
            padrao_nomes: String::new(),
            taxa_opus: "160k".into(),
            formato_prontos: "opus".into(),
            qualidade_prontos: String::new(),
            recomprimir_com_perdas: false,
            saidas_extras: Vec::new(),
            capa_max: 600,
            completar_metadados: false,
            revisar_incertas: true,
            letras_lrc: true,
            letras_online: true,
            contato_musicbrainz: String::new(),
            wishlist_horas: 6.0,
            remocao_propagada: true,
            biblioteca_json: true,
            playlists_celular: true,
            estatisticas_pc: true,
            manter_acordado: true,
            do_celular: PathBuf::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Audio {
    /// Fala direto com a placa (bit-perfect quando possível).
    pub exclusivo: bool,
    /// No exclusivo, reamostra para a taxa aberta em vez de reabrir a saída entre faixas.
    pub manter_taxa: bool,
    /// Identificador da saída; vazio é a padrão do sistema.
    pub dispositivo: String,
    /// 0 a 100.
    pub volume: u8,
    /// `desligado`, `faixa` ou `album`.
    pub replaygain: String,
    pub crossfade_s: f32,
    /// 10 ganhos em dB, de 31 Hz a 16 kHz.
    pub equalizador: Vec<f32>,
    /// Equalizador ligado (desligado, os ganhos ficam guardados e o som passa reto).
    pub eq_ligado: bool,
    /// Nome do predefinido escolhido; vazio quando o usuário mexeu nas bandas.
    pub eq_predefinido: String,
    /// Perfil paramétrico (AutoEQ) tocado exato; vazio = as 10 bandas. Mexer numa banda, escolher um
    /// predefinido ou zerar volta às bandas.
    pub eq_parametrico: Vec<FiltroEqCfg>,
    /// Somado ao ganho do ReplayGain, em dB (-15 a +15).
    pub preamp_db: f32,
    /// O ReplayGain nunca deixa o pico passar de 0 dBFS.
    pub evitar_corte: bool,
    /// Ao abrir, volta a fila e a posição de quando fechou.
    pub lembrar_sessao: bool,
}

/// Um filtro do equalizador paramétrico no `config.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FiltroEqCfg {
    /// `PK` (pico), `LSC` (prateleira de graves) ou `HSC` (prateleira de agudos), como no AutoEQ.
    pub tipo: String,
    pub fc: f64,
    pub ganho: f64,
    pub q: f64,
}

/// Acessibilidade (Configurações › Acessibilidade). O padrão não muda nada em quem não precisa. O tamanho do texto e
/// o movimento reduzido ficam em `[interface]`, onde sempre estiveram.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Acessibilidade {
    /// Modo toque: `auto` (o primeiro toque liga, o mouse desliga), `sempre` ou `nunca`.
    pub toque: String,
    /// Alto contraste: `sistema` (o do Windows), `sim` ou `nao`.
    pub alto_contraste: String,
    /// O anel de foco aparece também depois de um clique.
    pub foco_sempre: bool,
    /// Alvos de 44 px também com o mouse.
    pub alvos_maiores: bool,
    /// Barra de rolagem mais larga.
    pub barra_larga: bool,
}

impl Default for Acessibilidade {
    fn default() -> Self {
        Self {
            toque: "auto".into(),
            alto_contraste: "sistema".into(),
            foco_sempre: false,
            alvos_maiores: false,
            barra_larga: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Interface {
    /// R7.12: idioma da interface: `sistema` (o do Windows/Android) ou um código (`pt-BR`, `en`).
    pub idioma: String,
    /// `sistema`, `escuro`, `claro` ou `preto`.
    pub tema: String,
    /// O acento nasce da capa que está tocando.
    pub cor_da_capa: bool,
    /// Sons da interface (mudos no modo exclusivo, sempre).
    pub sons: bool,
    /// `sistema`, `sim` ou `nao`.
    pub reduzir_movimento: String,
    /// Pacote de tema em `temas/<nome>` ao lado da configuração; vazio: o padrão.
    pub pacote: String,
    /// Tamanho da interface por cima da escala do Windows: `auto` (cresce em telas grandes) ou a
    /// porcentagem (`90`, `100`, `110`, `125`, `150`).
    pub tamanho: String,
    /// Seções da Biblioteca escondidas da lateral (`fixados`, `playlists`, `amei`, `albuns`,
    /// `artistas`, `generos`). Até a R7.2 eram as telas da coleção escondidas da lateral; as chaves
    /// que sobram de antes (`faixas`, `pastas`) não fazem nada.
    pub telas_ocultas: Vec<String>,
    /// Seções da Biblioteca recolhidas na lateral (R7.2).
    pub secoes_recolhidas: Vec<String>,
    /// O que está fixado no topo da Biblioteca (R7.2): `pl:ID`, `al:CHAVE`, `ar:NOME`, `ge:NOME`.
    pub fixados: Vec<String>,
    /// R7.4: a ordem das seções do Início (vazia = a padrão). Chaves fixas (`continuar`, `recentes`,
    /// `albuns_ouvidos`, `artistas`, `genero`, `playlists`, `chegaram`, `mais_tocados`, `redescobrir`,
    /// `numeros`) e as que o usuário põe da biblioteca (`pl:ID`, `ge:NOME`, `ar:NOME`).
    pub inicio_ordem: Vec<String>,
    /// Seções do Início escondidas.
    pub inicio_ocultas: Vec<String>,
    /// R7.7: faixas escondidas (caminhos): somem das rádios e do Descobrir, e a fila pula.
    pub faixas_ocultas: Vec<String>,
    /// Botão "parar" na barra de reprodução.
    pub botao_parar: bool,
    /// O acento quando a capa não dá cor (ou a cor da capa está desligada): vazio = o do tema,
    /// `sistema` = a cor de destaque do Windows, ou `#RRGGBB`.
    pub acento: String,
    /// Escala do texto da interface (0,9 a 2).
    pub tamanho_texto: f32,
    /// A parte tocada da linha do tempo ondula enquanto toca (Dopamine: `showWaveProgress`).
    pub barra_onda: bool,
    /// Linha do tempo e volume mais grossos, mais fáceis de pegar (`useThickSliders`).
    pub barras_grossas: bool,
    /// Visualizador do som na barra de reprodução (`showAudioVisualizer`).
    pub visualizador: bool,
    /// `chamas`, `linhas` ou `barras` (`audioVisualizerStyle`).
    pub visualizador_estilo: String,
    /// Quadros por segundo do visualizador: 10, 30 ou 60 (`audioVisualizerFrameRate`).
    pub visualizador_fps: u32,
    /// As boas-vindas já foram vistas (ou puladas); sem isso e sem pastas, elas abrem.
    pub boas_vindas: bool,
    /// A pessoa disse que não usa o Spotify: o tutorial pula esse passo.
    pub spotify_dispensado: bool,
    /// Usa a barra de título do Windows em vez da desenhada pelo app (Dopamine: `useSystemTitleBar`).
    /// Vale ao reabrir.
    pub barra_do_sistema: bool,
}

/// Como as listas da coleção aparecem (Dopamine: `albumCoverSize`, `useCompactTrackListView`,
/// `tracksPageVisibleColumns`, `jumpToPlayingSong`, `rememberScrollPosition`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Vista {
    /// Tamanho das capas nas grades: `pequena`, `media` ou `grande`.
    pub capa: String,
    /// Tamanho da capa (mosaico) no detalhe da playlist: `pequena`, `media` ou `grande`
    /// (Dopamine: `playlistCoverSize`).
    pub capa_playlist: String,
    /// Linhas baixas e sem miniatura na lista de faixas.
    pub faixas_compactas: bool,
    /// Colunas visíveis na lista de faixas, na ordem (`artista`, `album`, `ano`, `qualidade`,
    /// `nota`, `tocadas`, `adicionada`, `duracao`).
    pub colunas_faixas: Vec<String>,
    /// Ao abrir uma lista, ela rola até a faixa que está tocando.
    pub pular_para_tocando: bool,
    /// Cada tela volta onde estava (também depois de reabrir o app).
    pub lembrar_rolagem: bool,
}

impl Default for Vista {
    fn default() -> Self {
        Self {
            capa: "media".into(),
            capa_playlist: "media".into(),
            faixas_compactas: false,
            colunas_faixas: ["artista", "album", "qualidade", "nota", "duracao"]
                .map(String::from)
                .to_vec(),
            pular_para_tocando: true,
            lembrar_rolagem: true,
        }
    }
}

/// O que o "Tocando agora" mostra (Dopamine: `showAlbumOnNowPlayingPage`, `showRichLyrics`…).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tocando {
    pub mostrar_album: bool,
    pub mostrar_ano: bool,
    /// Na capa cheia, os controles não somem quando o mouse para.
    pub controles_sempre: bool,
    /// A letra sincronizada acende palavra por palavra (desligado: a linha inteira de uma vez).
    pub letra_palavra: bool,
    /// Escala da letra, de 0,8 a 1,4.
    pub letra_tamanho: f32,
    /// O miniplayer fica por cima das outras janelas (Dopamine: `miniPlayerAlwaysOnTop`).
    pub mini_no_topo: bool,
    /// O miniplayer não se arrasta (`miniPlayerLockPosition`).
    pub mini_travado: bool,
    /// Formato do miniplayer: "barra" (capa pequena e controles ao lado) ou "capa" (a capa grande,
    /// com os controles por cima; o "coverplayer" do Dopamine).
    pub mini_estilo: String,
    /// No mini "capa", o nome da música fica sempre à vista, não só com o mouse em cima
    /// (`miniPlayerAlwaysShowSong`).
    pub mini_sempre_musica: bool,
    /// Opacidade do miniplayer parado (0,3 a 1); com o mouse em cima ele fica inteiro.
    pub mini_opacidade: f32,
}

impl Default for Tocando {
    fn default() -> Self {
        Self {
            mostrar_album: true,
            mostrar_ano: true,
            controles_sempre: false,
            letra_palavra: true,
            letra_tamanho: 1.0,
            mini_no_topo: true,
            mini_travado: false,
            mini_estilo: "barra".into(),
            mini_sempre_musica: false,
            mini_opacidade: 1.0,
        }
    }
}

impl Default for Audio {
    fn default() -> Self {
        Self {
            exclusivo: false,
            manter_taxa: false,
            dispositivo: String::new(),
            volume: 100,
            replaygain: "faixa".into(),
            crossfade_s: 0.0,
            equalizador: vec![0.0; 10],
            eq_ligado: false,
            eq_predefinido: "Plano".into(),
            eq_parametrico: Vec::new(),
            preamp_db: 0.0,
            evitar_corte: true,
            lembrar_sessao: true,
        }
    }
}

impl Default for Interface {
    fn default() -> Self {
        Self {
            idioma: "sistema".into(),
            tema: "sistema".into(),
            cor_da_capa: true,
            sons: true,
            reduzir_movimento: "sistema".into(),
            pacote: String::new(),
            tamanho: "auto".into(),
            telas_ocultas: Vec::new(),
            secoes_recolhidas: vec!["albuns".into(), "artistas".into(), "generos".into()],
            fixados: Vec::new(),
            inicio_ordem: Vec::new(),
            inicio_ocultas: Vec::new(),
            faixas_ocultas: Vec::new(),
            botao_parar: false,
            acento: String::new(),
            tamanho_texto: 1.0,
            barra_onda: false,
            barras_grossas: false,
            visualizador: true,
            visualizador_estilo: "chamas".into(),
            visualizador_fps: 30,
            boas_vindas: false,
            spotify_dispensado: false,
            barra_do_sistema: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Biblioteca {
    /// A pasta da coleção (1.1.1): uma só para tudo. A biblioteca lê dela, a esteira guarda nela e o Soulseek
    /// a compartilha (ver [`crate::colecao`]). Vazia: pastas separadas, como até a 1.1.0.
    pub colecao: PathBuf,
    /// As pastas como estavam antes de juntar, para desfazer.
    pub antes_de_juntar: Option<crate::colecao::PastasAntes>,
    /// A pessoa viu a prévia de juntar e disse "agora não": a tela não oferece de novo sozinha.
    pub juntar_recusado: bool,
    /// Pastas da coleção.
    pub pastas: Vec<PathBuf>,
    /// Separadores de artista (Dopamine: `[feat.][ft.]`).
    pub separadores_artista: Vec<String>,
    /// Nomes que nunca se separam, mesmo contendo um separador.
    pub nao_separar: Vec<String>,
    /// Rever a coleção sozinho quando arquivos mudam nas pastas.
    pub observar_pastas: bool,
    /// Espera depois da última mudança antes de rever, em milissegundos.
    pub calma_ms: u64,
    /// Palavras ignoradas no começo do nome ao ordenar ("The Beatles" entra no B).
    pub prefixos_ordem: Vec<String>,
    /// A busca tolera erro de digitação.
    pub busca_aproximada: bool,
    /// Faixas repetidas aparecem uma vez só na lista de faixas.
    pub esconder_duplicadas: bool,
    /// O que define um álbum: "titulo_artista", "titulo" ou "pasta" (Dopamine: `albumsDefinedBy*`).
    pub albuns_por: String,
    /// O Verificador confere sozinho as músicas novas, quando o PC está folgado.
    pub conferir_novas: bool,
}

/// Estrelas e "amei" (Dopamine: `showRating`, `showLove`, `saveRatingToAudioFiles`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Avaliacao {
    /// Mostra as estrelas nas listas e no tocando agora.
    pub mostrar_estrelas: bool,
    /// Mostra o coração ("amei").
    pub mostrar_amei: bool,
    /// Grava as estrelas também nos arquivos (RATING nos FLAC/Ogg, POPM nos MP3/WAV). Desligado por
    /// padrão, como no Dopamine: mexer nos arquivos é escolha do usuário.
    pub gravar_nos_arquivos: bool,
}

impl Default for Avaliacao {
    fn default() -> Self {
        Self {
            mostrar_estrelas: true,
            mostrar_amei: true,
            gravar_nos_arquivos: false,
        }
    }
}

/// Downloads em segundo plano (só no computador, R-D14). Nada vai para os arquivos: fica no banco.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Servicos {
    /// Letras sincronizadas que faltam, do LRCLIB (Dopamine: `downloadLyricsOnline`).
    pub baixar_letras: bool,
    /// Dados do lançamento pelo ID do MusicBrainz das tags (data, gravadora, tipo, gêneros).
    pub metadados_musicbrainz: bool,
    /// Capas que faltam, do Cover Art Archive (Dopamine: `downloadMissingAlbumCovers`).
    pub baixar_capas: bool,
    /// Foto e resumo do artista (MusicBrainz → Wikidata → Commons e Wikipédia).
    /// Dopamine: `showArtistImages`, `downloadArtistInformationFromLastFm`.
    pub imagens_de_artistas: bool,
    /// "Mais tocadas" na página do artista: as gravações mais ouvidas dele no ListenBrainz (vai só o nome ou o ID
    /// do artista no MusicBrainz, nada de quem usa o app).
    pub mais_tocadas: bool,
}

impl Default for Servicos {
    fn default() -> Self {
        Self {
            baixar_letras: false,
            metadados_musicbrainz: true,
            baixar_capas: true,
            imagens_de_artistas: true,
            mais_tocadas: true,
        }
    }
}

/// Scrobbling no Last.fm. A chave e o segredo da API e a sessão ficam em `credenciais.toml`, na pasta
/// de dados, nunca aqui.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Lastfm {
    pub ligado: bool,
    /// Nome de quem entrou (só para mostrar).
    pub usuario: String,
}

/// Scrobbling no ListenBrainz. O token fica em `credenciais.toml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ListenBrainz {
    pub ligado: bool,
    pub usuario: String,
}

/// Discord Rich Presence ("Ouvindo" no perfil).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Discord {
    pub ligado: bool,
    /// ID do aplicativo criado em discord.com/developers (o nome dele aparece no perfil).
    pub id_aplicativo: String,
}

/// Integração com o sistema.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sistema {
    /// Controles de mídia do Windows (teclas de mídia, painel de volume, tela de bloqueio).
    pub midia_do_sistema: bool,
    /// Ícone na área de notificação (Dopamine: `showIconInNotificationArea`).
    pub icone_na_bandeja: bool,
    /// Minimizar esconde a janela na bandeja (`minimizeToNotificationArea`).
    pub minimizar_para_bandeja: bool,
    /// Fechar esconde a janela na bandeja em vez de sair (`closeToNotificationArea`).
    pub fechar_para_bandeja: bool,
    /// Ícone claro, para barras de tarefas claras (`invertNotificationAreaIconColor`).
    pub inverter_icone: bool,
    /// A capa da música vira o ícone da janela na barra de tarefas (Dopamine:
    /// `showAlbumArtOnDockIcon`, que lá é do Dock do macOS).
    pub capa_no_icone: bool,
    /// Selo no canto da capa do ícone, para achar o app na barra: `nenhum` (só a capa), `ambar` (uma
    /// bolinha âmbar) ou `app` (o símbolo do app).
    pub selo_no_icone: String,
    /// Atalhos que funcionam com o programa em segundo plano.
    pub atalhos_globais: bool,
    pub atalhos: Atalhos,
}

impl Default for Sistema {
    fn default() -> Self {
        Self {
            midia_do_sistema: true,
            icone_na_bandeja: true,
            minimizar_para_bandeja: true,
            fechar_para_bandeja: true,
            inverter_icone: false,
            capa_no_icone: true,
            selo_no_icone: "app".into(),
            atalhos_globais: true,
            atalhos: Atalhos::default(),
        }
    }
}

/// Atalhos globais, no formato `Ctrl+Alt+Espaço`. Vazio desliga aquele.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Atalhos {
    pub tocar_pausar: String,
    pub proxima: String,
    pub anterior: String,
    pub volume_mais: String,
    pub volume_menos: String,
    pub amei: String,
    pub mostrar: String,
}

impl Default for Atalhos {
    fn default() -> Self {
        Self {
            tocar_pausar: "Ctrl+Alt+Espaço".into(),
            proxima: "Ctrl+Alt+Direita".into(),
            anterior: "Ctrl+Alt+Esquerda".into(),
            volume_mais: "Ctrl+Alt+Cima".into(),
            volume_menos: "Ctrl+Alt+Baixo".into(),
            amei: "Ctrl+Alt+L".into(),
            mostrar: "Ctrl+Alt+A".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Logs {
    /// `erro`, `aviso`, `info`, `depuracao` ou `tudo`.
    pub nivel: String,
    /// Dias de log guardados.
    pub dias: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            versao: VERSAO,
            biblioteca: Biblioteca::default(),
            audio: Audio::default(),
            interface: Interface::default(),
            acessibilidade: Acessibilidade::default(),
            avaliacao: Avaliacao::default(),
            servicos: Servicos::default(),
            lastfm: Lastfm::default(),
            listenbrainz: ListenBrainz::default(),
            discord: Discord::default(),
            sistema: Sistema::default(),
            tocando: Tocando::default(),
            vista: Vista::default(),
            logs: Logs::default(),
            soulseek: slsk_client::ConfigSoulseek::default(),
            esteira: Esteira::default(),
            rede: Rede::default(),
            streaming: Default::default(),
            atualizacoes: Atualizacoes::default(),
            feedback: Feedback::default(),
            verificacoes: Default::default(),
            notificacoes: Notificacoes::default(),
        }
    }
}

impl Default for Biblioteca {
    fn default() -> Self {
        Self {
            colecao: PathBuf::new(),
            antes_de_juntar: None,
            juntar_recusado: false,
            pastas: Vec::new(),
            separadores_artista: core_library::agrupar::SEPARADORES_PADRAO
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            nao_separar: Vec::new(),
            observar_pastas: true,
            calma_ms: 2000,
            prefixos_ordem: vec!["The".into()],
            busca_aproximada: true,
            esconder_duplicadas: true,
            albuns_por: "titulo_artista".into(),
            conferir_novas: false,
        }
    }
}

impl Default for Logs {
    fn default() -> Self {
        Self {
            nivel: "info".into(),
            dias: 14,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ErroConfig {
    #[error("não consegui ler {0}: {1}")]
    Ler(PathBuf, std::io::Error),
    #[error("{0} tem um erro: {1}")]
    Formato(PathBuf, toml::de::Error),
    #[error("não consegui gravar {0}: {1}")]
    Gravar(PathBuf, std::io::Error),
}

const CABECALHO: &str = "\
# Configurações do Audiophile. Pode editar à mão com o programa fechado.
# Apagar uma linha volta aquele valor ao padrão.

";

impl Config {
    /// Lê o arquivo; se ele não existe, devolve o padrão (sem criar nada).
    pub fn ler(caminho: &Path) -> Result<Self, ErroConfig> {
        match std::fs::read_to_string(caminho) {
            Ok(s) => toml::from_str::<Self>(&s)
                .map(Self::migrar)
                .map_err(|e| ErroConfig::Formato(caminho.into(), e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(ErroConfig::Ler(caminho.into(), e)),
        }
    }

    /// Ajustes de uma vez nas configurações gravadas por versões antigas.
    fn migrar(mut self) -> Self {
        if self.versao < 2 {
            self.interface.barra_onda = false;
        }
        self.versao = VERSAO;
        self
    }

    /// Grava por arquivo temporário + troca, para nunca deixar o arquivo pela metade.
    pub fn gravar(&self, caminho: &Path) -> Result<(), ErroConfig> {
        let erro = |e| ErroConfig::Gravar(caminho.into(), e);
        if let Some(pai) = caminho.parent() {
            std::fs::create_dir_all(pai).map_err(erro)?;
        }
        let corpo = toml::to_string_pretty(self).expect("config sempre serializa");
        let tmp = caminho.with_extension("toml.tmp");
        std::fs::write(&tmp, format!("{CABECALHO}{corpo}")).map_err(erro)?;
        std::fs::rename(&tmp, caminho).map_err(erro)
    }

    /// Filtro do `tracing` para o nível escolhido (nome em português ou em inglês).
    pub fn filtro_de_log(&self) -> &'static str {
        match self.logs.nivel.to_lowercase().as_str() {
            "erro" | "error" => "error",
            "aviso" | "warn" => "warn",
            "depuracao" | "depuração" | "debug" => "debug",
            "tudo" | "trace" => "trace",
            _ => "info",
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta_e_campos_faltando() {
        let dir = std::env::temp_dir().join(format!("audiophile-config-{}", std::process::id()));
        let p = dir.join("config.toml");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Config::ler(&p).unwrap(), Config::default());
        let mut c = Config::default();
        c.biblioteca.pastas.push(PathBuf::from(r"D:\música"));
        c.logs.nivel = "aviso".into();
        c.gravar(&p).unwrap();
        let texto = std::fs::read_to_string(&p).unwrap();
        assert!(texto.starts_with("# Configurações"));
        assert_eq!(Config::ler(&p).unwrap(), c);
        assert_eq!(c.filtro_de_log(), "warn");

        // arquivo editado à mão, só com um campo: o resto assume o padrão
        std::fs::write(&p, "[biblioteca]\nobservar_pastas = false\n").unwrap();
        let c = Config::ler(&p).unwrap();
        assert!(!c.biblioteca.observar_pastas);
        assert_eq!(c.biblioteca.calma_ms, 2000);
        assert_eq!(c.versao, VERSAO);

        std::fs::write(&p, "[biblioteca\n").unwrap();
        assert!(matches!(Config::ler(&p), Err(ErroConfig::Formato(..))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn versao_antiga_desliga_a_onda_uma_vez() {
        let d = std::env::temp_dir().join(format!("cfg_onda_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("config.toml");
        let mut c = Config {
            versao: 1,
            ..Config::default()
        };
        c.interface.barra_onda = true;
        c.gravar(&p).unwrap();
        let lido = Config::ler(&p).unwrap();
        assert!(!lido.interface.barra_onda);
        assert_eq!(lido.versao, VERSAO);
        // já migrada: quem religar a onda continua com ela
        let mut c = lido;
        c.interface.barra_onda = true;
        c.gravar(&p).unwrap();
        assert!(Config::ler(&p).unwrap().interface.barra_onda);
        let _ = std::fs::remove_dir_all(d);
    }
}
