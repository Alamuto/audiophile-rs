//! Troca de versão (porte do `retire_album`/`retire_files` do Audiophile em Python): quando um álbum
//! chega para substituir outro (versão melhor, R4.6), a versão antiga sai da coleção para
//! `coleção/_substituidos/<data> <nome>`, de onde a limpeza de 30 dias (R4.7) a apaga. Nada é apagado na
//! hora. A data vai no nome da pasta (`20261206-153000 Álbum`): é por ela que a limpeza conta os dias.

use std::io;
use std::path::{Path, PathBuf};

use crate::arquivos::{self, dentro_de, limpar_nome, mesmo_lugar};
use crate::organizar::SUBSTITUIDOS;

/// Arquivos que acompanham uma faixa e saem junto com ela.
const ACOMPANHANTES: &[&str] = &["lrc", "cue", "log"];

/// Carimbo do momento, no fuso do computador: `20261206-153000`.
pub fn carimbo(agora: jiff::Timestamp) -> String {
    agora
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .strftime("%Y%m%d-%H%M%S")
        .to_string()
}

fn mover(de: &Path, para: &Path) -> io::Result<()> {
    if let Some(p) = para.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::rename(de, para)
}

/// Move a pasta antiga inteira. `None` se ela não existe, não é da coleção ou é a própria coleção.
pub fn aposentar_album(antigo: &Path, colecao: &Path, agora: jiff::Timestamp) -> io::Result<Option<PathBuf>> {
    if !antigo.is_dir() || !dentro_de(antigo, colecao) || mesmo_lugar(antigo, colecao) {
        return Ok(None);
    }
    let nome = antigo
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let destino = arquivos::livre(&colecao.join(SUBSTITUIDOS).join(format!("{} {nome}", carimbo(agora))));
    mover(antigo, &destino)?;
    Ok(Some(destino))
}

/// A pasta tem áudio que não está em `manter`? (pasta de coletânea com vários álbuns misturados)
pub fn outro_audio(pasta: &Path, manter: &[PathBuf]) -> bool {
    walkdir::WalkDir::new(pasta)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .any(|e| arquivos::e_fonte(e.path()) && !manter.iter().any(|m| mesmo_lugar(m, e.path())))
}

/// Como [`aposentar_album`], mas só com as faixas (a pasta tem outras coisas). A letra, o cue e o log de
/// mesmo nome vão junto. O caminho relativo à pasta comum das faixas é mantido.
pub fn aposentar_arquivos(
    faixas: &[PathBuf],
    colecao: &Path,
    nome: &str,
    agora: jiff::Timestamp,
) -> io::Result<Option<PathBuf>> {
    let faixas: Vec<&PathBuf> = faixas.iter().filter(|f| f.is_file() && dentro_de(f, colecao)).collect();
    let Some(primeira) = faixas.first() else {
        return Ok(None);
    };
    let mut base = primeira.parent().unwrap_or(colecao).to_path_buf();
    while !faixas.iter().all(|f| f.starts_with(&base)) {
        if !base.pop() {
            break;
        }
    }
    let alvo = arquivos::livre(
        &colecao
            .join(SUBSTITUIDOS)
            .join(format!("{} {}", carimbo(agora), limpar_nome(nome))),
    );
    for f in faixas {
        let rel = f
            .strip_prefix(&base)
            .map(Path::to_path_buf)
            .unwrap_or_else(|_| PathBuf::from(f.file_name().unwrap_or_default()));
        let junto = ACOMPANHANTES
            .iter()
            .map(|e| f.with_extension(e))
            .filter(|p| p.is_file());
        for de in std::iter::once(f.to_path_buf()).chain(junto) {
            let para = alvo.join(rel.with_extension(de.extension().unwrap_or_default()));
            mover(&de, &para)?;
        }
    }
    Ok(Some(alvo))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;

    fn agora() -> jiff::Timestamp {
        "2026-12-06T15:30:00Z".parse().unwrap()
    }

    #[test]
    fn album_inteiro_vai_com_a_data_no_nome() {
        let t = Tmp::new("subst-album");
        let colecao = t.0.join("flacs");
        let antigo = colecao.join("Banda - Disco");
        std::fs::create_dir_all(&antigo).unwrap();
        std::fs::write(antigo.join("01.flac"), b"x").unwrap();
        std::fs::write(antigo.join("cover.jpg"), b"j").unwrap();
        let destino = aposentar_album(&antigo, &colecao, agora()).unwrap().unwrap();
        assert!(!antigo.exists());
        assert!(destino.join("cover.jpg").exists());
        let nome = destino.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            nome.ends_with(" Banda - Disco") && nome.len() == "20261206-153000 Banda - Disco".len(),
            "{nome}"
        );
        assert!(destino.starts_with(colecao.join(SUBSTITUIDOS)));
        assert!(
            aposentar_album(&colecao, &colecao, agora()).unwrap().is_none(),
            "a coleção fica"
        );
        assert!(aposentar_album(&t.0.join("fora"), &colecao, agora()).unwrap().is_none());
    }

    #[test]
    fn so_as_faixas_quando_a_pasta_tem_outras() {
        let t = Tmp::new("subst-faixas");
        let colecao = t.0.join("flacs");
        let pasta = colecao.join("Coletanea");
        std::fs::create_dir_all(pasta.join("CD1")).unwrap();
        let velhas = [pasta.join("CD1").join("01.flac"), pasta.join("02.flac")];
        for f in &velhas {
            std::fs::write(f, b"x").unwrap();
        }
        std::fs::write(pasta.join("02.lrc"), b"[00:01]oi").unwrap();
        std::fs::write(pasta.join("outra.flac"), b"y").unwrap();
        assert!(outro_audio(&pasta, &velhas));
        assert!(!outro_audio(
            &pasta,
            &[velhas[0].clone(), velhas[1].clone(), pasta.join("outra.flac")]
        ));
        let alvo = aposentar_arquivos(&velhas, &colecao, "Banda: Disco", agora())
            .unwrap()
            .unwrap();
        assert!(alvo.file_name().unwrap().to_string_lossy().ends_with(" Banda_ Disco"));
        assert!(alvo.join("CD1").join("01.flac").exists());
        assert!(alvo.join("02.lrc").exists(), "a letra vai junto");
        assert!(pasta.join("outra.flac").exists());
        assert!(!pasta.join("02.flac").exists());
    }
}
