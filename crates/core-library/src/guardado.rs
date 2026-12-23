//! Ler um arquivo JSON do app para mudar e gravar de volta.
//!
//! "Não consegui ler" não é "está vazio": quem lê com valor padrão e depois grava apaga o que a pessoa tinha. Só o
//! arquivo que não existe vale como vazio. O que não abre (preso por outro programa, disco) é erro, e quem chamou
//! não grava. O que abre mas não se entende é guardado ao lado, como `.ruim`, antes de recomeçar.

use std::io::{Error, ErrorKind, Result};
use std::path::Path;

use serde::de::DeserializeOwned;

pub fn ler_para_mudar<T: DeserializeOwned + Default>(arquivo: &Path) -> Result<T> {
    let bytes = match std::fs::read(arquivo) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(T::default()),
        Err(e) => return Err(e),
    };
    if let Ok(v) = serde_json::from_slice(&bytes) {
        return Ok(v);
    }
    let mut nome = arquivo.file_name().unwrap_or_default().to_owned();
    nome.push(".ruim");
    std::fs::write(arquivo.with_file_name(nome), &bytes).map_err(|e| {
        Error::new(
            e.kind(),
            format!("o arquivo está ilegível e não deu para guardá-lo: {e}"),
        )
    })?;
    Ok(T::default())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_o_que_nao_existe_vale_como_vazio() {
        let d = std::env::temp_dir().join(format!("guardado-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let a = d.join("a.json");
        assert!(ler_para_mudar::<Vec<u8>>(&a).unwrap().is_empty());
        std::fs::write(&a, "[1,2]").unwrap();
        assert_eq!(ler_para_mudar::<Vec<u8>>(&a).unwrap(), [1, 2]);
        std::fs::write(&a, "[1,2").unwrap();
        assert!(ler_para_mudar::<Vec<u8>>(&a).unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(d.join("a.json.ruim")).unwrap(), "[1,2");
        // existe e não abre (uma pasta no lugar do arquivo)
        std::fs::remove_file(&a).unwrap();
        std::fs::create_dir(&a).unwrap();
        assert!(ler_para_mudar::<Vec<u8>>(&a).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
