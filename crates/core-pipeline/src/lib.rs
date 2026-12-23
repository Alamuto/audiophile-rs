//! A esteira (R4): verificação, FLAC falso, importação, conversão, ReplayGain e curadoria.
//!
//! Etapas e decisões em `docs/R4.md`.

pub mod arquivos;
pub mod busca;
pub mod conversao;
pub mod cue;
pub mod curadoria;
pub mod espectro;
pub mod espectrograma;
pub mod estados;
pub mod esteira;
pub mod ffmpeg;
pub mod flac;
pub mod importar;
pub mod ja_tenho;
pub mod metadados;
pub mod nomes;
pub mod ogg;
pub mod opus;
pub mod organizar;
pub mod pedidos;
pub mod saidas;
pub mod sonoridade;
pub mod substituir;
pub mod texto;
pub mod verificar;

#[cfg(test)]
pub(crate) mod testes_comuns;

// dependência ligada desde a R0 (as camadas do plano, seção 6.4)
use tracing as _;

/// Nome do módulo, usado no diagnóstico.
pub const MODULE: &str = "core-pipeline";

#[cfg(test)]
mod testes {
    use std::sync::atomic::AtomicBool;

    use crate::testes_comuns::{Tmp, flac};
    use crate::verificar::conferir_todos;

    #[test]
    fn module_name() {
        assert_eq!(super::MODULE, "core-pipeline");
    }

    #[test]
    fn integro_e_danificado() {
        let t = Tmp::new("verif");
        let bom = flac(&t.0.join("ok.flac"), 1.0);
        let ruim = flac(&t.0.join("ruim.flac"), 3.0);
        let mut d = std::fs::read(&ruim).unwrap();
        let meio = d.len() / 2;
        // estraga um trecho no meio, como um download corrompido
        for b in &mut d[meio..meio + 4000] {
            *b = 0;
        }
        std::fs::write(&ruim, &d).unwrap();
        let cortado = flac(&t.0.join("cortado.flac"), 3.0);
        let d = std::fs::read(&cortado).unwrap();
        std::fs::write(&cortado, &d[..d.len() / 2]).unwrap();
        let nada = AtomicBool::new(false);
        let r = conferir_todos(&[bom.clone(), ruim.clone(), cortado.clone()], 4, &nada);
        assert!(!r.ok());
        let reprovados: Vec<_> = r
            .reprovados()
            .map(|c| c.caminho.file_name().unwrap().to_owned())
            .collect();
        assert_eq!(reprovados, ["ruim.flac", "cortado.flac"]);
        assert!(r.reprovados().all(|c| !c.problema.is_empty()));
        assert!(conferir_todos(std::slice::from_ref(&bom), 4, &nada).ok());
        assert!(conferir_todos(&[], 4, &nada).ok());
    }

    #[test]
    fn md5_diferente_reprova() {
        let t = Tmp::new("md5");
        let f = flac(&t.0.join("a.flac"), 1.0);
        let mut d = std::fs::read(&f).unwrap();
        // STREAMINFO: 'fLaC' + cabeçalho do bloco (4) + 18 bytes antes do MD5 (16)
        let md5 = 4 + 4 + 18;
        d[md5] ^= 0xFF;
        std::fs::write(&f, &d).unwrap();
        let r = conferir_todos(&[f], 1, &AtomicBool::new(false));
        assert!(!r.ok());
        assert!(r.conferidos[0].problema.contains("MD5"), "{}", r.conferidos[0].problema);
    }
}
