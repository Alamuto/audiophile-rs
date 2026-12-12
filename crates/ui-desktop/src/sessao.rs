//! A fila e a posição sobrevivem ao fechar o app (`sessao.json` na pasta de dados).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sessao {
    /// itens na ordem de tocar: id no banco (0 fora da biblioteca) e caminho
    pub itens: Vec<(i64, String)>,
    pub pos: usize,
    pub segundos: f64,
    /// `desligado`, `tudo` ou `uma`
    pub repetir: String,
    pub aleatorio: bool,
    /// tela aberta
    pub tela: String,
    /// ordens lembradas das telas da coleção
    pub ordem_albuns: String,
    pub tipo_artista: String,
    pub coluna_faixas: String,
    pub faixas_desc: bool,
    /// painel do "Tocando agora": `letra` ou `fila`
    pub painel: String,
    /// playlist aberta na tela de playlists (0: nenhuma)
    pub playlist: i64,
    /// onde cada lista estava rolada (pixels do topo)
    pub rolagens: std::collections::HashMap<String, f32>,
    /// abas abertas pelo usuário (R7.2): a tela e a playlist escolhida (0: nenhuma); as fixas sempre
    /// existem e não entram aqui
    pub abas: Vec<(String, i64)>,
    /// a aba ativa (índice contando as três fixas)
    pub aba_ativa: usize,
    /// buscas feitas, a mais recente primeiro (retorno R9, item 6)
    pub buscas: Vec<String>,
    /// retorno R9, item 22: a largura da lateral arrastada pelo usuário (`None`: a do layout)
    pub largura_lateral: Option<f32>,
}

pub fn arquivo(dados: &Path) -> PathBuf {
    dados.join("sessao.json")
}

impl Sessao {
    pub fn ler(dados: &Path) -> Self {
        std::fs::read_to_string(arquivo(dados))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// Por arquivo temporário + troca: nunca fica pela metade.
    pub fn gravar(&self, dados: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dados)?;
        let destino = arquivo(dados);
        let tmp = destino.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).expect("sessão sempre serializa"))?;
        std::fs::rename(tmp, destino)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta_e_arquivo_ruim_vira_padrao() {
        let d = std::env::temp_dir().join(format!("audiophile-sessao-{}", std::process::id()));
        let s = Sessao {
            itens: vec![(3, r"D:\m\a.flac".into()), (0, r"D:\m\b.flac".into())],
            pos: 1,
            segundos: 42.5,
            repetir: "tudo".into(),
            aleatorio: true,
            tela: "inicio".into(),
            ordem_albuns: "ano_novo".into(),
            tipo_artista: "album".into(),
            coluna_faixas: "duracao".into(),
            faixas_desc: true,
            painel: "fila".into(),
            playlist: 7,
            rolagens: [("albuns".to_string(), 1234.5)].into(),
            abas: vec![("soulseek".into(), 0), ("playlists".into(), 7)],
            aba_ativa: 4,
            buscas: vec!["toxicity".into()],
            largura_lateral: Some(300.0),
        };
        s.gravar(&d).unwrap();
        assert_eq!(Sessao::ler(&d), s);
        std::fs::write(arquivo(&d), "{ quebrado").unwrap();
        assert_eq!(Sessao::ler(&d), Sessao::default());
        let _ = std::fs::remove_dir_all(&d);
    }
}
