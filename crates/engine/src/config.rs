//! Preferências do usuário num TOML legível e editável à mão. O banco guarda dados; este arquivo
//! guarda escolhas. Campo que falta no arquivo assume o padrão; campo desconhecido é ignorado.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Versão do formato do arquivo. Sobe quando um campo muda de sentido.
pub const VERSAO: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub versao: u32,
    pub biblioteca: Biblioteca,
    pub logs: Logs,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Biblioteca {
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
            logs: Logs::default(),
        }
    }
}

impl Default for Biblioteca {
    fn default() -> Self {
        Self {
            pastas: Vec::new(),
            separadores_artista: core_library::agrupar::SEPARADORES_PADRAO
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            nao_separar: Vec::new(),
            observar_pastas: true,
            calma_ms: 2000,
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
            Ok(s) => toml::from_str(&s).map_err(|e| ErroConfig::Formato(caminho.into(), e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(ErroConfig::Ler(caminho.into(), e)),
        }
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
}
