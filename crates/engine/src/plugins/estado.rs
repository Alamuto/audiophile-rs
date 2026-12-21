//! O que a pessoa escolheu para cada plugin: ligado ou não, e as opções dele (`plugins/estado.json`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Estado {
    pub desligados: BTreeSet<String>,
    /// id do plugin → opção → valor
    pub opcoes: BTreeMap<String, BTreeMap<String, String>>,
    /// Todo pedido tenta primeiro os plugins de baixar; o Soulseek fica de reserva.
    pub primeiro: bool,
    /// Quantos plugins baixam ao mesmo tempo.
    pub juntos: usize,
    /// Quantos plugins usam o navegador ao mesmo tempo, qualquer que seja `juntos`.
    pub navegadores: usize,
    /// Velocidade máxima de quem a respeita, em KB/s; 0: sem limite.
    pub limite_kbps: u64,
}

impl Default for Estado {
    fn default() -> Self {
        Estado {
            desligados: BTreeSet::new(),
            opcoes: BTreeMap::new(),
            primeiro: true,
            juntos: 2,
            navegadores: 1,
            limite_kbps: 0,
        }
    }
}

impl Estado {
    pub fn ler(arquivo: &Path) -> Self {
        std::fs::read_to_string(arquivo)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn gravar(&self, arquivo: &Path) -> std::io::Result<()> {
        if let Some(p) = arquivo.parent() {
            std::fs::create_dir_all(p)?;
        }
        let tmp = arquivo.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, arquivo)
    }
}
