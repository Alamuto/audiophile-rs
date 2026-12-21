//! Configuração do Soulseek: as opções do Nicotine+ que fazem sentido aqui, com nomes em português.
//! Fica na seção `[soulseek]` do `config.toml`; a senha fica no arquivo de credenciais.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::filtro::Filtros;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigSoulseek {
    pub ligado: bool,
    pub servidor: String,
    pub porta_servidor: u16,
    pub usuario: String,
    /// IP local para usar (vazio: automático)
    pub interface: String,
    pub conectar_ao_iniciar: bool,
    pub porta_de: u16,
    pub porta_ate: u16,
    pub mapear_porta: bool,
    pub ausente: bool,
    /// minutos sem mexer no computador até ficar ausente (0: nunca)
    pub ausente_apos: u32,
    /// resposta automática a mensagens privadas quando ausente (vazio: nenhuma)
    pub resposta_automatica: String,
    pub salas_ao_entrar: Vec<String>,
    /// aceitar convites para salas privadas
    pub salas_privadas: bool,
    pub amigos: Vec<Amigo>,
    pub banidos: Vec<String>,
    pub ignorados: Vec<String>,
    /// IP → nome (ou nota)
    pub ips_ignorados: BTreeMap<String, String>,
    pub ips_bloqueados: BTreeMap<String, String>,
    pub transferencias: Transferencias,
    pub busca: Busca,
    pub perfil: Perfil,
    pub interesses: Interesses,
    pub conversas: Conversas,
    pub notificacoes: Notificacoes,
    pub tocando_agora: TocandoAgora,
    pub estatisticas: Estatisticas,
}

impl Default for ConfigSoulseek {
    fn default() -> Self {
        Self {
            ligado: false,
            servidor: slsk_net::proto::servidor::SERVIDOR.0.into(),
            porta_servidor: slsk_net::proto::servidor::SERVIDOR.1,
            usuario: String::new(),
            interface: String::new(),
            conectar_ao_iniciar: true,
            porta_de: 2234,
            porta_ate: 2234,
            mapear_porta: true,
            ausente: false,
            ausente_apos: 15,
            resposta_automatica: String::new(),
            salas_ao_entrar: Vec::new(),
            salas_privadas: false,
            amigos: Vec::new(),
            banidos: Vec::new(),
            ignorados: Vec::new(),
            ips_ignorados: BTreeMap::new(),
            ips_bloqueados: BTreeMap::new(),
            transferencias: Transferencias::default(),
            busca: Busca::default(),
            perfil: Perfil::default(),
            interesses: Interesses::default(),
            conversas: Conversas::default(),
            notificacoes: Notificacoes::default(),
            tocando_agora: TocandoAgora::default(),
            estatisticas: Estatisticas::default(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Amigo {
    pub nome: String,
    pub nota: String,
    /// avisar quando entra e sai
    pub avisar: bool,
    /// tem acesso às pastas de confiança
    pub confiavel: bool,
    /// envios dele passam na frente
    pub prioridade: bool,
    /// segundos desde 1970 (0: nunca visto)
    pub visto: u64,
    pub pais: String,
}

/// Quem pode baixar de nós.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuemBaixa {
    Ninguem,
    Todos,
    Amigos,
    Confiaveis,
}

/// Limite de velocidade em uso.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Limite {
    Sem,
    Principal,
    Alternativo,
}

/// Como juntar as transferências na lista.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Agrupar {
    Nada,
    Usuario,
    Pasta,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pasta {
    /// nome mostrado aos outros (o caminho real não sai daqui)
    pub nome: String,
    pub caminho: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transferencias {
    pub pasta_incompletos: PathBuf,
    pub pasta_downloads: PathBuf,
    /// arquivos que outros nos mandam (envio remoto)
    pub pasta_recebidos: PathBuf,
    pub subpasta_por_usuario: bool,
    pub compartilhadas: Vec<Pasta>,
    pub so_amigos: Vec<Pasta>,
    pub de_confianca: Vec<Pasta>,
    /// padrões de nome que não entram no compartilhamento (`*`, `?`; terminado em `\` é pasta)
    pub filtros_compartilhar: Vec<String>,
    pub quem_baixa: QuemBaixa,
    pub vagas_por_banda: bool,
    /// KiB/s de envio total que encerra a entrada de novas vagas (vagas_por_banda)
    pub banda_envio: u32,
    pub vagas: u32,
    pub limite_envio: Limite,
    pub envio_kib: u32,
    pub envio_alt_kib: u32,
    pub limite_por_transferencia: bool,
    pub limite_download: Limite,
    pub download_kib: u32,
    pub download_alt_kib: u32,
    pub amigos_primeiro: bool,
    pub amigos_sem_limite: bool,
    /// fila em ordem de chegada (senão, um arquivo por usuário em rodízio)
    pub fila_em_ordem: bool,
    /// limite por usuário: megabytes na fila
    pub fila_mb: u32,
    /// limite por usuário: arquivos na fila
    pub fila_arquivos: u32,
    /// mostrar aos outros que existem pastas de amigos / de confiança (marcadas privadas)
    pub revelar_amigos: bool,
    pub revelar_confianca: bool,
    pub motivo_banido: String,
    pub usar_motivo_banido: bool,
    pub bloqueio_paises: bool,
    pub paises_bloqueados: Vec<String>,
    pub motivo_pais: String,
    pub usar_motivo_pais: bool,
    /// aceitar arquivos mandados por outros
    pub envio_remoto: bool,
    /// quem pode mandar (0 ninguém, 1 todos, 2 lista de usuários, 3 amigos de confiança)
    pub quem_envia: u32,
    pub limpar_downloads: bool,
    pub limpar_envios: bool,
    pub reescanear_ao_iniciar: bool,
    pub reescanear_diario: bool,
    pub reescanear_hora: u32,
    pub filtros_download_ligados: bool,
    /// padrões que não são baixados (com `*`, ou expressão regular)
    pub filtros_download: Vec<(String, bool)>,
    /// comando ao terminar um arquivo (`$` é o caminho)
    pub ao_terminar: String,
    /// comando ao terminar uma pasta
    pub ao_terminar_pasta: String,
    /// a fila de downloads espera até esta hora (época em segundos; 0: sem hora marcada)
    pub comecar_em: i64,
    pub agrupar_downloads: Agrupar,
    pub agrupar_envios: Agrupar,
}

impl Default for Transferencias {
    fn default() -> Self {
        let base = dirs_padrao();
        Self {
            pasta_incompletos: base.join("incompletos"),
            pasta_downloads: base.join("downloads"),
            pasta_recebidos: base.join("recebidos"),
            subpasta_por_usuario: false,
            compartilhadas: Vec::new(),
            so_amigos: Vec::new(),
            de_confianca: Vec::new(),
            filtros_compartilhar: [
                ".*",
                ".*\\",
                "@eaDir\\",
                "#recycle\\",
                "#snapshot\\",
                "desktop.ini",
                "Thumbs.db",
            ]
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
            quem_baixa: QuemBaixa::Todos,
            vagas_por_banda: false,
            banda_envio: 50,
            vagas: 3,
            limite_envio: Limite::Sem,
            envio_kib: 1000,
            envio_alt_kib: 100,
            limite_por_transferencia: false,
            limite_download: Limite::Sem,
            download_kib: 1000,
            download_alt_kib: 100,
            amigos_primeiro: false,
            amigos_sem_limite: false,
            fila_em_ordem: false,
            fila_mb: 10_000,
            fila_arquivos: 100,
            revelar_amigos: false,
            revelar_confianca: false,
            motivo_banido: "Banned, don't bother retrying".into(),
            usar_motivo_banido: false,
            bloqueio_paises: false,
            paises_bloqueados: Vec::new(),
            motivo_pais: "Sorry, your country is blocked".into(),
            usar_motivo_pais: false,
            envio_remoto: false,
            quem_envia: 3,
            limpar_downloads: false,
            limpar_envios: false,
            reescanear_ao_iniciar: true,
            reescanear_diario: true,
            reescanear_hora: 0,
            filtros_download_ligados: false,
            filtros_download: ["*.DS_Store", "*.exe", "*.msi", "desktop.ini", "Thumbs.db"]
                .iter()
                .map(|s| ((*s).to_owned(), true))
                .collect(),
            ao_terminar: String::new(),
            ao_terminar_pasta: String::new(),
            comecar_em: 0,
            agrupar_downloads: Agrupar::Pasta,
            agrupar_envios: Agrupar::Pasta,
        }
    }
}

fn dirs_padrao() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from)
        .join("Music")
        .join("Soulseek")
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Busca {
    /// responder às buscas dos outros
    pub responder: bool,
    /// máximo de arquivos por resposta que mandamos
    pub max_resultados: u32,
    /// máximo de resultados guardados por busca
    pub max_mostrados: u32,
    /// buscas mais curtas são ignoradas
    pub min_caracteres: u32,
    pub historico_ligado: bool,
    pub historico: Vec<String>,
    pub filtros_ligados: bool,
    /// filtros que valem para toda busca nova
    pub filtros_padrao: Filtros,
    /// histórico de cada campo de filtro (o mais recente primeiro)
    pub historico_filtros: BTreeMap<String, Vec<String>>,
    pub agrupar: Agrupar,
    pub mostrar_privados: bool,
    pub desejos: Vec<Desejo>,
}

impl Default for Busca {
    fn default() -> Self {
        Self {
            responder: true,
            max_resultados: 300,
            max_mostrados: 2500,
            min_caracteres: 3,
            historico_ligado: true,
            historico: Vec::new(),
            filtros_ligados: false,
            filtros_padrao: Filtros::default(),
            historico_filtros: BTreeMap::new(),
            agrupar: Agrupar::Pasta,
            mostrar_privados: false,
            desejos: Vec::new(),
        }
    }
}

/// Item da wishlist (buscado sozinho no intervalo que o servidor manda).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Desejo {
    pub termo: String,
    pub automatico: bool,
    /// segundos desde 1970
    pub adicionado: u64,
    pub filtros: Option<Filtros>,
    pub ignorados: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Perfil {
    pub descricao: String,
    pub imagem: PathBuf,
}

impl Default for Perfil {
    fn default() -> Self {
        Self {
            descricao: String::new(),
            imagem: PathBuf::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Interesses {
    pub gosta: Vec<String>,
    pub nao_gosta: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Conversas {
    pub guardar_privadas: bool,
    pub guardar_salas: bool,
    pub registrar_transferencias: bool,
    /// linhas do histórico mostradas ao abrir
    pub linhas_salas: u32,
    pub linhas_privadas: u32,
    /// conversas privadas abertas (reabrem ao iniciar)
    pub abertas: Vec<String>,
    pub reabrir_privadas: bool,
    /// palavras que destacam a mensagem e notificam
    pub palavras_chave: Vec<String>,
    pub vigiar_palavras: bool,
    pub lista_de_usuarios_visivel: bool,
    /// completar nomes com Tab
    pub completar: bool,
    pub completar_minimo: u32,
}

impl Default for Conversas {
    fn default() -> Self {
        Self {
            guardar_privadas: true,
            guardar_salas: true,
            registrar_transferencias: false,
            linhas_salas: 200,
            linhas_privadas: 200,
            abertas: Vec::new(),
            reabrir_privadas: true,
            palavras_chave: Vec::new(),
            vigiar_palavras: false,
            lista_de_usuarios_visivel: true,
            completar: true,
            completar_minimo: 3,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notificacoes {
    pub titulo_da_janela: bool,
    pub som: bool,
    pub arquivo_baixado: bool,
    pub pasta_baixada: bool,
    pub envio_na_fila: bool,
    pub mensagem_privada: bool,
    pub mencao_privada: bool,
    pub sala: bool,
    pub mencao_sala: bool,
    pub desejo_encontrado: bool,
    /// também na central de notificações do Windows quando a janela não está na frente
    pub windows: bool,
}

impl Default for Notificacoes {
    fn default() -> Self {
        Self {
            titulo_da_janela: true,
            som: true,
            arquivo_baixado: true,
            pasta_baixada: true,
            envio_na_fila: false,
            mensagem_privada: true,
            mencao_privada: true,
            sala: false,
            mencao_sala: true,
            desejo_encontrado: true,
            windows: true,
        }
    }
}

/// "Tocando agora" anunciado nas conversas (`/np`): o player é o próprio Audiophile.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TocandoAgora {
    /// modelo com `$t` título, `$a` artista, `$b` álbum, `$y` ano, `$l` duração
    pub formato: String,
    pub formatos_recentes: Vec<String>,
}

impl Default for TocandoAgora {
    fn default() -> Self {
        Self {
            formato: "$a - $t".into(),
            formatos_recentes: vec!["$a - $t".into(), "$a - $b - $t".into(), "$t ($a, $y)".into()],
        }
    }
}

/// Contadores de transferência desde `desde` (zerados pelo usuário).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Estatisticas {
    /// segundos desde 1970 (0: desde sempre)
    pub desde: u64,
    pub downloads_iniciados: u64,
    pub downloads_concluidos: u64,
    /// bytes dos downloads concluídos
    pub baixado: u64,
    pub envios_iniciados: u64,
    pub envios_concluidos: u64,
    /// bytes enviados nos envios concluídos
    pub enviado: u64,
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn padroes_do_nicotine() {
        let c = ConfigSoulseek::default();
        assert_eq!((c.porta_de, c.porta_ate, c.porta_servidor), (2234, 2234, 2242));
        assert_eq!(c.transferencias.vagas, 3);
        assert_eq!(c.busca.max_resultados, 300);
        assert_eq!(c.busca.min_caracteres, 3);
    }

    #[test]
    fn toml_vai_e_volta_e_aceita_campos_faltando() {
        let mut c = ConfigSoulseek {
            usuario: "ana".into(),
            ..ConfigSoulseek::default()
        };
        c.amigos.push(Amigo {
            nome: "bia".into(),
            nota: "baixista".into(),
            ..Amigo::default()
        });
        c.busca.desejos.push(Desejo {
            termo: "miles davis".into(),
            automatico: true,
            ..Desejo::default()
        });
        let t = toml::to_string(&c).unwrap();
        let d: ConfigSoulseek = toml::from_str(&t).unwrap();
        assert_eq!(c, d);
        let parcial: ConfigSoulseek = toml::from_str("usuario = \"x\"\n[transferencias]\nvagas = 5\n").unwrap();
        assert_eq!(parcial.usuario, "x");
        assert_eq!(parcial.transferencias.vagas, 5);
        assert_eq!(parcial.transferencias.fila_arquivos, 100);
    }
}
