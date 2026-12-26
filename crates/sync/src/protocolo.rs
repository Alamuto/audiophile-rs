//! O protocolo entre o PC e os aparelhos (R5.1/R5.2), sobre o canal iroh.
//!
//! Cada chamada abre um fluxo bidirecional do QUIC: o aparelho manda um quadro com a [`Chamada`] e o PC
//! responde um quadro com a [`Resposta`]. Os eventos e os arquivos usam um fluxo longo (o aparelho pede,
//! o PC vai mandando). Um quadro é o tamanho (u32, little-endian) seguido do JSON.
//!
//! As operações são as rotas da API v1 do hub (`app3/contracts/hub-v1.md`) com os mesmos nomes de
//! estado e os mesmos códigos de erro; só o transporte mudou. Quem chama é identificado pela chave do
//! iroh (o QUIC prova a posse da chave privada), então não há HMAC nem nonce: a fila sem rede usa só o
//! `id` da chamada para não processar nada duas vezes.

use core_model::Permission;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// ALPN do canal (muda quando o protocolo deixar de ser compatível).
pub const ALPN: &[u8] = b"audiophile/1";
/// Versão do protocolo dentro do ALPN, para avisos de "atualize o app". Vai no `eu` (`api`); ao trocar o ALPN, o PC
/// novo continua atendendo o antigo o bastante para responder o `eu` com a versão dele.
pub const VERSAO: u32 = 1;

/// Quem tem de atualizar para os dois conversarem, pela `api` que o outro lado mandou no `eu`: `Some("celular")` se o
/// PC fala uma versão mais nova que esta, `Some("pc")` se mais velha. Sem `api` (PC de antes do campo) é a versão 1.
pub fn quem_atualiza(api_do_pc: Option<u64>) -> Option<&'static str> {
    let pc = api_do_pc.unwrap_or(1);
    match pc.cmp(&u64::from(VERSAO)) {
        std::cmp::Ordering::Greater => Some("celular"),
        std::cmp::Ordering::Less => Some("pc"),
        std::cmp::Ordering::Equal => None,
    }
}
/// Quadro maior que isto é recusado (como o `MAX_BODY` da API, com folga para listas grandes).
pub const MAX_QUADRO: usize = 4 << 20;

/// Uma chamada do aparelho.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chamada {
    /// Presente quando a chamada veio da fila sem rede: o PC processa cada `id` uma vez só e devolve
    /// a mesma resposta se ela chegar de novo. 12 a 64 caracteres `[A-Za-z0-9_-]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fila: Option<String>,
    /// Quando a chamada foi feita no aparelho (segundos Unix); a fila sem rede vence em 14 dias.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feita: Option<i64>,
    /// `sessão.ação` do registro de quem chamou: o PC o repete no dele, e os dois relatos se encaixam. Um PC antigo
    /// ignora.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rastro: Option<String>,
    #[serde(flatten)]
    pub op: Operacao,
}

impl Chamada {
    pub fn agora(op: Operacao) -> Self {
        Self {
            fila: None,
            feita: None,
            rastro: feedback::trilha::rastro(),
            op,
        }
    }
}

/// Tipo de busca (o `kind` da API).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TipoBusca {
    #[default]
    Album,
    Faixa,
    Artista,
}

/// O que fazer com um álbum da coleção (`POST /v1/library/actions`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcaoBiblioteca {
    /// Versão melhor.
    Melhorar,
    /// Pedir as faixas que faltam.
    Completar,
    /// Apagar (para a lixeira de 30 dias); exige `confirmar`.
    Apagar,
}

/// As operações. O nome em `op` é o que vai no fio.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Operacao {
    // ---- canal e pareamento (R5.1) ----
    /// Está vivo? Livre, como `GET /v1/health`.
    Saude,
    /// Parear com o código do QR. A única operação aceita de uma chave desconhecida.
    Parear {
        codigo: String,
        nome: String,
        #[serde(default = "tipo_celular")]
        tipo: String,
    },
    /// Quem sou eu para o PC (pendente, permitido, revogado) e o que posso. `GET /v1/me`.
    Eu,
    /// Fluxo de eventos depois do número `desde` (0: só os novos). `GET /v1/events`.
    Eventos {
        #[serde(default)]
        desde: i64,
    },

    // ---- pedidos e buscas (R5.2) ----
    /// `GET /v1/status`.
    Estado,
    /// `POST /v1/searches`.
    Buscar {
        consulta: String,
        #[serde(default)]
        tipo: TipoBusca,
        #[serde(default)]
        permitir_perdas: bool,
    },
    /// `GET /v1/searches/{id}`.
    Busca {
        id: String,
        #[serde(default)]
        limite: Option<usize>,
    },
    /// `GET /v1/candidates/{id}`.
    Candidato {
        id: String,
    },
    /// `POST /v1/requests`: por candidato ou por consulta.
    Pedir {
        #[serde(default)]
        candidato: Option<String>,
        #[serde(default)]
        consulta: Option<String>,
        #[serde(default)]
        tipo: TipoBusca,
        #[serde(default)]
        auto: Option<bool>,
        #[serde(default)]
        wishlist: bool,
        /// Aceita uma versão com perdas (MP3…) quando não houver sem perdas (1.0.3: o "Aceita MP3" do celular).
        #[serde(default)]
        permitir_perdas: bool,
        /// "Baixar no celular também" (2.0): o que chegar deste pedido entra no que o aparelho recebe.
        #[serde(default)]
        no_celular: bool,
        /// Evita pedir duas vezes o mesmo (8 a 80 caracteres).
        #[serde(default)]
        chave: Option<String>,
    },
    /// `GET /v1/requests`.
    Pedidos {
        #[serde(default)]
        estados: Vec<String>,
        #[serde(default)]
        limite: Option<usize>,
        /// Só os mudados depois disto (segundos Unix).
        #[serde(default)]
        desde: Option<i64>,
    },
    /// `GET /v1/requests/{id}`.
    Pedido {
        id: String,
    },
    Cancelar {
        id: String,
    },
    /// "Baixar no celular também", num pedido já feito: marca ou desmarca para este aparelho.
    PedidoNoCelular {
        id: String,
        sim: bool,
    },
    TentarDeNovo {
        id: String,
    },
    AceitarQuarentena {
        id: String,
    },
    Escolher {
        id: String,
        candidato: String,
    },
    ParaWishlist {
        id: String,
    },
    TrocarFonte {
        id: String,
        #[serde(default)]
        candidato: Option<String>,
    },

    // ---- biblioteca ----
    /// `GET /v1/library/lookup`.
    JaTenho {
        #[serde(default)]
        artista: String,
        #[serde(default)]
        album: String,
        #[serde(default)]
        faixa: String,
    },
    /// `POST /v1/library/actions`. O álbum é dado pelos arquivos dos prontos (como o celular os vê)
    /// ou por artista + álbum.
    Biblioteca {
        acao: AcaoBiblioteca,
        #[serde(default)]
        arquivos: Vec<String>,
        #[serde(default)]
        artista: String,
        #[serde(default)]
        album: String,
        #[serde(default)]
        confirmar: bool,
    },
    /// `GET /v1/library/missing`.
    Faltando {
        artista: String,
    },
    /// `GET /v1/library/pc-stats`.
    EstatisticasPc,
    /// As reproduções feitas no PC depois de `desde` (segundos Unix), da mais velha para a mais nova,
    /// até `limite`: o celular junta ao histórico dele e as estatísticas ficam iguais nos dois (1.0.1).
    /// O álbum inteiro do PC neste aparelho (o "⋯ > Receber o álbum completo" do celular): acha pelo
    /// artista e título, mesmo em outra pasta ou grafia, e põe na escolha do aparelho se ela não é "tudo".
    ReceberAlbum {
        artista: String,
        album: String,
    },
    HistoricoPc {
        #[serde(default)]
        desde: i64,
        #[serde(default)]
        limite: u32,
    },
    /// O aparelho manda as estatísticas e favoritas dele (o `phone-stats` do Syncthing).
    EstatisticasAparelho {
        dados: Value,
    },
    /// `GET /v1/library/removal`.
    Remocao,
    /// `POST /v1/library/removal/confirm`: só o próprio PC.
    ConfirmarRemocao,
    /// `GET /v1/playlists`.
    Playlists,
    /// O aparelho manda as playlists dele (a ponte de playlists).
    PlaylistsAparelho {
        dados: Value,
    },
    /// R7.10: os amigos do Soulseek do PC (só leitura, para a aba Você do celular).
    Amigos,

    // ---- aparelhos ----
    /// `GET /v1/devices`: só o próprio PC.
    Aparelhos,

    // ---- controle da reprodução no PC ----
    Tocar,
    Pausar,
    Proxima,
    Anterior,
    Volume {
        volume: f32,
    },
    /// O que está tocando no PC.
    Tocando,

    // ---- sincronização (R5.3/R5.4) ----
    /// O que este aparelho deve ter (álbuns completos, com o BLAKE3 de cada arquivo).
    /// `livre`: os bytes livres no aparelho; a escolha não passa do que cabe nele.
    Manifesto {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        livre: Option<u64>,
    },
    /// Um arquivo pelo hash, a partir do byte `desde` (fluxo longo: cabeçalho e os bytes).
    Arquivo {
        hash: String,
        #[serde(default)]
        desde: u64,
    },
    /// O aparelho conta o que tem (caminho e hash): a cada álbum que chega e, com `tudo`, a lista inteira
    /// no fim da rodada. Sincronizando → No celular.
    Recebidos {
        arquivos: Vec<RecebidoArquivo>,
        #[serde(default)]
        tudo: bool,
    },
    /// Muda o que vai para este aparelho. `base`: a escolha de onde a edição partiu; se a do PC já é outra,
    /// nada é gravado e volta `conflict` (a prévia junta as duas). `sair`: quantos arquivos a pessoa confirmou
    /// que saem do aparelho; se agora sairiam mais, também `conflict`.
    Selecao {
        selecao: Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sair: Option<usize>,
    },
    /// O que aconteceria com esta escolha: o que vai, o que falta baixar e o que sai do aparelho. Não grava
    /// nada. Com `base` diferente da escolha do PC, a resposta traz as duas edições juntas.
    PreviaSelecao {
        selecao: Value,
        #[serde(default)]
        base: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        livre: Option<u64>,
    },
    /// O que há nos prontos para escolher, em páginas. `versao`: a que o aparelho tem guardada; se ainda é a
    /// mesma, volta só o que muda sempre (as mais tocadas e as curtidas). `desde`: o álbum onde a página começa.
    Catalogo {
        #[serde(default)]
        versao: String,
        #[serde(default)]
        desde: usize,
    },

    // ---- streaming (R11, 2.0) ----
    /// Como o PC vê a rede dele e esta conexão (a tela "Diagnóstico da conexão").
    Diagnostico,
    /// Manda `bytes` quaisquer (até [`MEDIR_MAX`]), para medir a velocidade do caminho em uso.
    Medir {
        bytes: u64,
    },
    /// A coleção inteira do PC, só o que mudou desde `versao` (fluxo: cabeçalho e uma página comprimida).
    /// `era`: de qual banco é a versão que o aparelho tem; se não é a do PC, vem tudo de novo.
    Colecao {
        #[serde(default)]
        era: String,
        #[serde(default)]
        versao: i64,
        /// O último ID da página anterior (vazio: a primeira).
        #[serde(default)]
        depois: String,
        /// A versão do app do aparelho, para o PC avisar quando ele precisa ser atualizado.
        #[serde(default)]
        app: String,
    },
    /// Uma capa pelo hash, maior que a miniatura do catálogo (fluxo: cabeçalho e o JPEG).
    Capa {
        hash: String,
        lado: u32,
    },
    /// Uma faixa da coleção para ouvir, a partir do byte `desde` (fluxo: cabeçalho e os bytes). `rev`: de qual
    /// arquivo são os bytes que o aparelho já tem; se o arquivo mudou, volta `conflict`.
    Ouvir {
        faixa: String,
        #[serde(default)]
        qualidade: Qualidade,
        #[serde(default)]
        desde: u64,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        rev: String,
    },
    /// O que o aparelho toca agora (`tocando`, vazio: parou; `de_fora`: por streaming, e não de um arquivo dele) e
    /// as próximas da fila, que o PC converte antes de elas serem pedidas.
    Preparar {
        #[serde(default)]
        tocando: String,
        #[serde(default)]
        de_fora: bool,
        faixas: Vec<String>,
        /// Em que qualidade elas vão ser pedidas.
        #[serde(default)]
        qualidade: Qualidade,
        /// A do que toca agora, quando é outra: o caminho mudou no meio da faixa.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        qualidade_tocando: Option<Qualidade>,
    },
    /// O que tocou no aparelho, para o histórico do PC. Mandar de novo não conta duas vezes.
    Ouvidas {
        vezes: Vec<Ouvida>,
    },
    /// "Amei" posto ou tirado no aparelho.
    Amar {
        faixas: Vec<String>,
        amada: bool,
    },
    /// O PC tem estes arquivos, agora, no disco? (antes de o aparelho apagar os dele)
    Conferir {
        arquivos: Vec<RecebidoArquivo>,
    },
    /// Miniaturas de capas do catálogo (JPEG pequeno, em base64), até 48 por vez.
    Capas {
        hashes: Vec<String>,
    },
}

/// Teto de [`Operacao::Medir`].
pub const MEDIR_MAX: u64 = 8 << 20;

/// Em que qualidade ouvir. Da melhor para a mais leve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Qualidade {
    /// O arquivo da coleção, sem mexer (se o celular toca o formato; senão, Opus 256k).
    Original,
    Opus256,
    #[default]
    Opus160,
    Opus96,
    Opus64,
}

impl Qualidade {
    pub const TODAS: [Qualidade; 5] = [
        Qualidade::Original,
        Qualidade::Opus256,
        Qualidade::Opus160,
        Qualidade::Opus96,
        Qualidade::Opus64,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Qualidade::Original => "original",
            Qualidade::Opus256 => "opus256",
            Qualidade::Opus160 => "opus160",
            Qualidade::Opus96 => "opus96",
            Qualidade::Opus64 => "opus64",
        }
    }

    pub fn de(s: &str) -> Option<Self> {
        Self::TODAS.into_iter().find(|q| q.nome() == s)
    }

    /// Bits por segundo do Opus (0: o original).
    pub fn bits(self) -> u32 {
        match self {
            Qualidade::Original => 0,
            Qualidade::Opus256 => 256_000,
            Qualidade::Opus160 => 160_000,
            Qualidade::Opus96 => 96_000,
            Qualidade::Opus64 => 64_000,
        }
    }

    /// Um nível abaixo (o 64k é o último).
    pub fn abaixo(self) -> Self {
        match self {
            Qualidade::Original => Qualidade::Opus256,
            Qualidade::Opus256 => Qualidade::Opus160,
            Qualidade::Opus160 => Qualidade::Opus96,
            _ => Qualidade::Opus64,
        }
    }
}

/// Uma reprodução no aparelho.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ouvida {
    pub faixa: String,
    /// Começo, em segundos Unix.
    pub quando: i64,
    pub ms: u64,
}

/// Um arquivo que o aparelho tem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecebidoArquivo {
    pub caminho: String,
    pub hash: String,
}

fn tipo_celular() -> String {
    "celular".into()
}

/// Quem pode chamar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acesso {
    /// Qualquer um, até chave desconhecida.
    Livre,
    /// Aparelho conhecido, mesmo pendente (para saber se já foi permitido).
    Conhecido,
    /// Aparelho permitido, com esta permissão.
    Exige(Permission),
    /// Só o próprio PC (nunca por aqui).
    SoPc,
}

impl Operacao {
    pub fn acesso(&self) -> Acesso {
        use Operacao::*;
        match self {
            Saude | Parear { .. } => Acesso::Livre,
            Eu | Diagnostico => Acesso::Conhecido,
            Medir { .. }
            | Colecao { .. }
            | Capa { .. }
            | Ouvir { .. }
            | Preparar { .. }
            | Ouvidas { .. }
            | Amar { .. } => Acesso::Exige(Permission::Listen),
            Eventos { .. }
            | Estado
            | Buscar { .. }
            | Busca { .. }
            | Candidato { .. }
            | Pedir { .. }
            | Pedidos { .. }
            | Pedido { .. }
            | Cancelar { .. }
            | PedidoNoCelular { .. }
            | TentarDeNovo { .. }
            | AceitarQuarentena { .. }
            | Escolher { .. }
            | ParaWishlist { .. }
            | TrocarFonte { .. }
            | JaTenho { .. }
            | Biblioteca { .. }
            | Faltando { .. }
            | Amigos
            | Remocao => Acesso::Exige(Permission::Request),
            Tocar | Pausar | Proxima | Anterior | Volume { .. } | Tocando => Acesso::Exige(Permission::RemoteControl),
            EstatisticasPc
            | HistoricoPc { .. }
            | ReceberAlbum { .. }
            | EstatisticasAparelho { .. }
            | Playlists
            | PlaylistsAparelho { .. }
            | Manifesto { .. }
            | Arquivo { .. }
            | Recebidos { .. }
            | Conferir { .. }
            | Selecao { .. }
            | PreviaSelecao { .. }
            | Catalogo { .. }
            | Capas { .. } => Acesso::Exige(Permission::Receive),
            ConfirmarRemocao | Aparelhos => Acesso::SoPc,
        }
    }

    /// Muda alguma coisa no PC (só estas entram na fila sem rede, como na caixa postal do Python).
    pub fn muda_algo(&self) -> bool {
        use Operacao::*;
        matches!(
            self,
            Pedir { .. }
                | Cancelar { .. }
                | PedidoNoCelular { .. }
                | TentarDeNovo { .. }
                | AceitarQuarentena { .. }
                | Escolher { .. }
                | ParaWishlist { .. }
                | TrocarFonte { .. }
                | Biblioteca { .. }
                | EstatisticasAparelho { .. }
                | PlaylistsAparelho { .. }
                | Selecao { .. }
                | Ouvidas { .. }
                | Amar { .. }
        )
    }

    /// Nome no fio (para registro e limites).
    pub fn nome(&self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| v.get("op").and_then(Value::as_str).map(str::to_owned))
            .unwrap_or_default()
    }
}

/// Códigos de erro (os da API v1).
pub mod codigos {
    pub const PEDIDO_INVALIDO: &str = "invalid_request";
    pub const NAO_ACHADO: &str = "not_found";
    pub const CONFLITO: &str = "conflict";
    pub const PROIBIDO: &str = "forbidden";
    pub const NAO_APROVADO: &str = "pending_approval";
    pub const REVOGADO: &str = "revoked";
    pub const DESCONHECIDO: &str = "unknown_device";
    pub const CODIGO_ERRADO: &str = "bad_code";
    pub const RITMO: &str = "rate_limited";
    pub const INDISPONIVEL: &str = "unavailable";
    pub const SOULSEEK: &str = "soulseek_disconnected";
    pub const VENCIDO: &str = "expired";
    pub const INTERNO: &str = "internal";
    pub const VERSAO: &str = "version_mismatch";
}

/// Um erro para o aparelho.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErroRemoto {
    pub codigo: String,
    pub mensagem: String,
    /// Vale tentar de novo depois (Soulseek fora, limite de ritmo).
    #[serde(default)]
    pub repetir: bool,
    /// Segundos para tentar de novo, quando se sabe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depois: Option<i64>,
}

impl ErroRemoto {
    pub fn novo(codigo: &str, mensagem: impl Into<String>) -> Self {
        Self {
            codigo: codigo.into(),
            mensagem: mensagem.into(),
            repetir: false,
            depois: None,
        }
    }

    pub fn repetivel(mut self, depois: Option<i64>) -> Self {
        self.repetir = true;
        self.depois = depois;
        self
    }
}

impl std::fmt::Display for ErroRemoto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.mensagem, self.codigo)
    }
}

impl std::error::Error for ErroRemoto {}

/// A resposta de uma chamada.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "r", rename_all = "snake_case")]
pub enum Resposta {
    Ok { dados: Value },
    Erro(ErroRemoto),
}

impl From<Result<Value, ErroRemoto>> for Resposta {
    fn from(r: Result<Value, ErroRemoto>) -> Self {
        match r {
            Ok(dados) => Resposta::Ok { dados },
            Err(e) => Resposta::Erro(e),
        }
    }
}

impl From<Resposta> for Result<Value, ErroRemoto> {
    fn from(r: Resposta) -> Self {
        match r {
            Resposta::Ok { dados } => Ok(dados),
            Resposta::Erro(e) => Err(e),
        }
    }
}

/// Um evento para o aparelho: o número (para retomar) e o conteúdo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventoRemoto {
    pub seq: i64,
    #[serde(flatten)]
    pub dados: Value,
}

/// Primeiro quadro do fluxo de eventos: de onde começa e se o aparelho tem de recarregar tudo
/// (o `desde` pedido já foi apagado).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InicioEventos {
    pub ultimo: i64,
    pub recarregar: bool,
}

/// ID válido da fila sem rede (o mesmo formato da caixa postal do Python).
pub fn id_valido(id: &str) -> bool {
    (12..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[cfg(test)]
mod testes {
    /// Um relato diz sempre qual foi o erro: nenhum código do protocolo vira código anônimo.
    #[test]
    fn os_codigos_saem_no_registro() {
        let fonte = include_str!("protocolo.rs");
        let i = fonte.find("pub mod codigos").unwrap();
        let bloco = &fonte[i..i + fonte[i..].find("\n}").unwrap()];
        let v: Vec<&str> = bloco.lines().filter_map(|l| l.split('"').nth(1)).collect();
        assert!(v.len() > 10);
        for c in v.into_iter().chain(["local", "direto", "relay"]) {
            assert_eq!(
                format!("{:?}", feedback::trilha::Valor::chave(c)),
                format!("Limpo({c:?})")
            );
        }
    }

    use super::*;

    #[test]
    fn quem_atualiza_pela_versao_do_protocolo() {
        let v = u64::from(VERSAO);
        assert_eq!(quem_atualiza(Some(v)), None);
        assert_eq!(quem_atualiza(None), None, "PC de antes do campo `api` fala a versão 1");
        assert_eq!(quem_atualiza(Some(v + 1)), Some("celular"));
        assert_eq!(quem_atualiza(Some(v - 1)), Some("pc"));
    }

    #[test]
    fn chamada_no_fio() {
        // o ID da fila sem rede fica em `fila`, para não colidir com o `id` das operações
        let c = Chamada {
            fila: Some("abcdefabcdef".into()),
            feita: Some(5),
            rastro: None,
            op: Operacao::Cancelar { id: "p1".into() },
        };
        let j = serde_json::to_value(&c).unwrap();
        assert_eq!(
            j,
            serde_json::json!({"fila": "abcdefabcdef", "feita": 5, "op": "cancelar", "id": "p1"})
        );
        assert_eq!(serde_json::from_value::<Chamada>(j).unwrap(), c);
    }

    #[test]
    fn operacoes_vao_e_voltam() {
        let ops = [
            Operacao::Saude,
            Operacao::Parear {
                codigo: "123456".into(),
                nome: "Pixel".into(),
                tipo: "celular".into(),
            },
            Operacao::Buscar {
                consulta: "Massive Attack Mezzanine".into(),
                tipo: TipoBusca::Album,
                permitir_perdas: false,
            },
            Operacao::Pedir {
                candidato: None,
                consulta: Some("x".into()),
                tipo: TipoBusca::Artista,
                auto: Some(true),
                wishlist: true,
                permitir_perdas: true,
                no_celular: true,
                chave: Some("k-12345678".into()),
            },
            Operacao::Volume { volume: 0.5 },
            Operacao::Arquivo {
                hash: "ab".into(),
                desde: 10,
            },
        ];
        for op in ops {
            let s = serde_json::to_string(&Chamada::agora(op.clone())).unwrap();
            let c: Chamada = serde_json::from_str(&s).unwrap();
            assert_eq!(c.op, op, "{s}");
        }
        // um aparelho da 1.1 pede o manifesto sem campo nenhum; e um PC da 1.1 lê o da 2.0 sem estranhar o campo novo
        let c: Chamada = serde_json::from_str(r#"{"op":"manifesto"}"#).unwrap();
        assert_eq!(c.op, Operacao::Manifesto { livre: None });
        let c: Chamada = serde_json::from_str(r#"{"op":"estado","livre":5}"#).unwrap();
        assert_eq!(c.op, Operacao::Estado);
        let c: Chamada = serde_json::from_str(r#"{"op":"parear","codigo":"1","nome":"x"}"#).unwrap();
        assert_eq!(
            c.op,
            Operacao::Parear {
                codigo: "1".into(),
                nome: "x".into(),
                tipo: "celular".into()
            }
        );
        assert_eq!(Operacao::TentarDeNovo { id: "x".into() }.nome(), "tentar_de_novo");
    }

    #[test]
    fn acesso_por_operacao() {
        assert_eq!(Operacao::Saude.acesso(), Acesso::Livre);
        assert_eq!(Operacao::Eu.acesso(), Acesso::Conhecido);
        assert_eq!(Operacao::Amigos.acesso(), Acesso::Exige(Permission::Request));
        assert_eq!(
            serde_json::to_value(Operacao::Amigos).unwrap(),
            serde_json::json!({"op": "amigos"})
        );
        assert!(!Operacao::Amigos.muda_algo());
        assert_eq!(Operacao::Estado.acesso(), Acesso::Exige(Permission::Request));
        assert_eq!(Operacao::Tocar.acesso(), Acesso::Exige(Permission::RemoteControl));
        assert_eq!(
            Operacao::Manifesto { livre: None }.acesso(),
            Acesso::Exige(Permission::Receive)
        );
        assert_eq!(Operacao::ConfirmarRemocao.acesso(), Acesso::SoPc);
        assert_eq!(Operacao::Aparelhos.acesso(), Acesso::SoPc);
        assert!(Operacao::Cancelar { id: "x".into() }.muda_algo());
        assert!(!Operacao::Estado.muda_algo());
        assert!(
            !Operacao::Parear {
                codigo: String::new(),
                nome: String::new(),
                tipo: String::new()
            }
            .muda_algo()
        );
    }

    #[test]
    fn resposta_no_fio() {
        let r: Resposta = Ok(serde_json::json!({"a": 1})).into();
        assert_eq!(
            serde_json::to_value(&r).unwrap(),
            serde_json::json!({"r": "ok", "dados": {"a": 1}})
        );
        let r: Resposta = Err(ErroRemoto::novo(codigos::RITMO, "espere").repetivel(Some(3))).into();
        let j = serde_json::to_value(&r).unwrap();
        assert_eq!(j["r"], "erro");
        assert_eq!(j["codigo"], "rate_limited");
        assert_eq!(j["depois"], 3);
        let volta: Resposta = serde_json::from_value(j).unwrap();
        assert_eq!(volta, r);
    }

    #[test]
    fn ids_da_fila() {
        assert!(id_valido("abcDEF012_-x"));
        assert!(!id_valido("curto"));
        assert!(!id_valido("tem espaço no meio"));
        assert!(!id_valido(&"a".repeat(65)));
    }
}
