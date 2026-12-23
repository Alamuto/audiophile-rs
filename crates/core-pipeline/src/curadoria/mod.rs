//! Curadoria da coleção (R4.7, porte do `hub/curation.py`, `playlist_bridge.py`, `pc_stats.py` e
//! `phone_stats.py`): apagar com lixeira de 30 dias, remoção propagada para os prontos (e o celular),
//! `biblioteca.json`, playlists nos dois sentidos e estatísticas.
//!
//! Nada é apagado de vez na hora: o que sai vai para a lixeira (`.audiophile-lixeira`, ao lado dos
//! prontos e fora do Syncthing) ou para `_substituidos`, e a limpeza diária apaga o que tem mais de 30 dias.

pub mod biblioteca;
pub mod estatisticas;
pub mod playlists;
pub mod remocao;

use std::io;
use std::path::{Path, PathBuf};

use crate::arquivos::{self, dentro_de, mesmo_lugar};
use crate::conversao::lote::remover_pastas_vazias;
use crate::substituir::{carimbo, outro_audio};

/// Pasta dos arquivos para o celular dentro dos prontos.
pub const AUDIOFILO: &str = ".audiofilo";
pub const LIXEIRA: &str = ".audiophile-lixeira";
/// Dias na lixeira e em `_substituidos` antes de sair de vez.
pub const DIAS: u64 = 30;
/// Acompanhantes de uma faixa que saem junto com ela.
const ACOMPANHANTES: &[&str] = &["lrc", "cue", "log"];

/// A lixeira: ao lado dos prontos (mesmo disco, fora do Syncthing). Sem prontos, ao lado da coleção.
pub fn raiz_lixeira(prontos: Option<&Path>, colecao: &Path) -> PathBuf {
    let base = prontos.unwrap_or(colecao);
    match base.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.join(LIXEIRA),
        _ => base.join(LIXEIRA),
    }
}

/// Move arquivo ou pasta; entre discos diferentes, copia e apaga a origem.
pub fn mover(de: &Path, para: &Path) -> io::Result<()> {
    if let Some(p) = para.parent() {
        std::fs::create_dir_all(p)?;
    }
    if std::fs::rename(de, para).is_ok() {
        return Ok(());
    }
    copiar(de, para)?;
    if de.is_dir() {
        std::fs::remove_dir_all(de)
    } else {
        std::fs::remove_file(de)
    }
}

fn copiar(de: &Path, para: &Path) -> io::Result<()> {
    if de.is_dir() {
        std::fs::create_dir_all(para)?;
        for e in std::fs::read_dir(de)? {
            let e = e?;
            copiar(&e.path(), &para.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(de, para).map(|_| ())
    }
}

/// Idade de um item da lixeira: pela data no nome (`20261206-153000 …`) ou pela data do arquivo.
fn idade_s(p: &Path, agora: jiff::Timestamp) -> Option<i64> {
    let nome = p.file_name()?.to_string_lossy().into_owned();
    let pelo_nome = nome.get(..15).and_then(|c| {
        let dt = jiff::civil::DateTime::strptime("%Y%m%d-%H%M%S", c).ok()?;
        jiff::tz::TimeZone::system().to_timestamp(dt).ok()
    });
    let quando = match pelo_nome {
        Some(t) => t,
        None => {
            let m = std::fs::metadata(p).ok()?.modified().ok()?;
            jiff::Timestamp::try_from(m).ok()?
        }
    };
    Some(agora.as_second() - quando.as_second())
}

/// Apaga de vez o que está há mais de `dias` na lixeira ou em `_substituidos`. Devolve quantos itens.
pub fn limpar_antigos(pasta: &Path, dias: u64, agora: jiff::Timestamp) -> usize {
    let Ok(lista) = std::fs::read_dir(pasta) else {
        return 0;
    };
    let limite = (dias * 86_400) as i64;
    let mut n = 0;
    for e in lista.flatten() {
        let p = e.path();
        if idade_s(&p, agora).is_some_and(|i| i > limite) {
            let r = if p.is_dir() {
                std::fs::remove_dir_all(&p)
            } else {
                std::fs::remove_file(&p)
            };
            if r.is_ok() {
                n += 1;
            }
        }
    }
    n
}

/// O que foi para a lixeira: (de onde saiu, onde ficou). Arquivo ou pasta inteira.
pub type Movidos = Vec<(PathBuf, PathBuf)>;

/// Move as faixas (e a letra, o cue e o log de mesmo nome) para `alvo`, mantendo o caminho relativo a
/// `base`. `v` recebe cada mudança na hora, também se uma falhar no meio.
fn mover_faixas(faixas: &[&PathBuf], base: &Path, alvo: &Path, v: &mut Movidos) -> io::Result<()> {
    for f in faixas {
        let rel = f
            .strip_prefix(base)
            .map(Path::to_path_buf)
            .unwrap_or_else(|_| PathBuf::from(f.file_name().unwrap_or_default()));
        let junto = ACOMPANHANTES
            .iter()
            .map(|e| f.with_extension(e))
            .filter(|p| p.is_file());
        for de in std::iter::once(f.to_path_buf()).chain(junto) {
            let para = alvo.join(rel.with_extension(de.extension().unwrap_or_default()));
            mover(&de, &para)?;
            v.push((de, para));
        }
    }
    Ok(())
}

/// Desfaz a ida para a lixeira: cada coisa volta para onde estava, do último para o primeiro. O que já tem
/// outro arquivo no lugar fica na lixeira e entra na lista devolvida; nada é sobrescrito.
pub fn devolver(movidos: &[(PathBuf, PathBuf)]) -> Vec<(PathBuf, io::Error)> {
    let mut falhas = Vec::new();
    for (de, para) in movidos.iter().rev() {
        juntar_de_volta(para, de, &mut falhas);
        // as pastas da lixeira que ficaram vazias saem (a da data, "flacs", as do artista)
        let mut p = para.parent();
        while let Some(d) = p.filter(|d| d.file_name().is_some_and(|n| n != LIXEIRA)) {
            if std::fs::remove_dir(d).is_err() {
                break;
            }
            p = d.parent();
        }
    }
    falhas
}

fn juntar_de_volta(guardado: &Path, lugar: &Path, falhas: &mut Vec<(PathBuf, io::Error)>) {
    if !lugar.exists() {
        if let Err(e) = mover(guardado, lugar) {
            falhas.push((lugar.to_path_buf(), e));
        }
        return;
    }
    // a pasta já existe de novo (outra faixa voltou antes): entra o que falta nela
    if guardado.is_dir() && lugar.is_dir() {
        for e in std::fs::read_dir(guardado).into_iter().flatten().flatten() {
            juntar_de_volta(&e.path(), &lugar.join(e.file_name()), falhas);
        }
        let _ = std::fs::remove_dir(guardado);
        return;
    }
    falhas.push((lugar.to_path_buf(), io::ErrorKind::AlreadyExists.into()));
}

/// Apagar um álbum: as faixas vão para a lixeira (`<lixeira>/<data>/flacs/…`), nada sai de vez. Se a pasta
/// ficar sem áudio, vai a pasta inteira (capa, encarte). A remoção propagada tira os Opus dos prontos
/// depois. `None`: nenhuma das faixas existe na coleção.
pub fn apagar_para_lixeira(
    faixas: &[PathBuf],
    colecao: &Path,
    lixeira: &Path,
    agora: jiff::Timestamp,
) -> io::Result<Option<PathBuf>> {
    let mut v = Movidos::new();
    mandar_para_lixeira(faixas, colecao, lixeira, agora, &mut v)
}

/// O mesmo que [`apagar_para_lixeira`], anotando cada mudança em `movidos` (também o que já foi quando uma
/// falha no meio), para [`devolver`].
pub fn mandar_para_lixeira(
    faixas: &[PathBuf],
    colecao: &Path,
    lixeira: &Path,
    agora: jiff::Timestamp,
    movidos: &mut Movidos,
) -> io::Result<Option<PathBuf>> {
    let faixas: Vec<&PathBuf> = faixas.iter().filter(|f| f.is_file() && dentro_de(f, colecao)).collect();
    if faixas.is_empty() {
        return Ok(None);
    }
    let alvo = arquivos::livre(&lixeira.join(carimbo(agora))).join("flacs");
    let pastas: Vec<&Path> = {
        let mut v: Vec<&Path> = faixas.iter().filter_map(|f| f.parent()).collect();
        v.sort();
        v.dedup_by(|a, b| mesmo_lugar(a, b));
        v
    };
    if let [pasta] = pastas.as_slice()
        && !mesmo_lugar(pasta, colecao)
    {
        let donas: Vec<PathBuf> = faixas.iter().map(|f| (*f).clone()).collect();
        if !outro_audio(pasta, &donas) {
            let rel = pasta.strip_prefix(colecao).unwrap_or(pasta);
            let destino = alvo.join(rel);
            mover(pasta, &destino)?;
            movidos.push((pasta.to_path_buf(), destino.clone()));
            // a pasta do artista que ficou vazia sai também (nunca a coleção)
            remover_pastas_vazias(pasta.parent().into_iter(), colecao);
            return Ok(Some(destino));
        }
    }
    mover_faixas(&faixas, colecao, &alvo, movidos)?;
    remover_pastas_vazias(pastas.iter().copied(), colecao);
    Ok(Some(alvo))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;

    fn toca(p: &Path) -> PathBuf {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
        p.to_path_buf()
    }

    fn agora() -> jiff::Timestamp {
        "2026-12-06T15:30:00Z".parse().unwrap()
    }

    #[test]
    fn apagar_so_as_faixas_do_album_e_depois_a_pasta() {
        let t = Tmp::new("cur-apagar");
        let (colecao, lixeira) = (t.0.join("flacs"), t.0.join(LIXEIRA));
        let pasta = colecao.join("ROCK DO BOM");
        let a = vec![toca(&pasta.join("01 - A.flac")), toca(&pasta.join("02 - B.flac"))];
        toca(&pasta.join("01 - A.lrc"));
        let outro = toca(&pasta.join("03 - Outro.flac"));
        let para = apagar_para_lixeira(&a, &colecao, &lixeira, agora()).unwrap().unwrap();
        assert!(para.join("ROCK DO BOM").join("01 - A.flac").exists());
        assert!(para.join("ROCK DO BOM").join("01 - A.lrc").exists());
        assert!(outro.exists() && !a[0].exists());
        // o último álbum da pasta leva a pasta inteira, com a capa
        toca(&pasta.join("cover.jpg"));
        let para = apagar_para_lixeira(&[outro], &colecao, &lixeira, agora())
            .unwrap()
            .unwrap();
        assert!(!pasta.exists());
        assert!(colecao.exists(), "a coleção nunca sai, mesmo vazia");
        assert!(para.join("cover.jpg").exists() && para.join("03 - Outro.flac").exists());
        assert!(dentro_de(&para, &lixeira));
        assert!(
            apagar_para_lixeira(&[t.0.join("fora.flac")], &colecao, &lixeira, agora())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn a_lixeira_devolve_tudo_em_qualquer_ordem() {
        let t = Tmp::new("cur-devolver");
        let (colecao, lixeira) = (t.0.join("flacs"), t.0.join(LIXEIRA));
        let pasta = colecao.join("Art").join("Disco");
        let (a, b) = (toca(&pasta.join("01.flac")), toca(&pasta.join("02.flac")));
        toca(&pasta.join("01.lrc"));
        toca(&pasta.join("cover.jpg"));
        let (mut m1, mut m2) = (Movidos::new(), Movidos::new());
        mandar_para_lixeira(std::slice::from_ref(&a), &colecao, &lixeira, agora(), &mut m1).unwrap();
        // a segunda leva a pasta inteira
        mandar_para_lixeira(std::slice::from_ref(&b), &colecao, &lixeira, agora(), &mut m2).unwrap();
        assert!(!colecao.join("Art").exists());
        assert!(devolver(&m1).is_empty());
        assert!(a.exists() && !b.exists());
        assert!(devolver(&m2).is_empty());
        assert!(b.exists() && pasta.join("01.lrc").exists() && pasta.join("cover.jpg").exists());
        assert!(!lixeira.exists() || std::fs::read_dir(&lixeira).unwrap().next().is_none());
        // outro arquivo no lugar nunca é sobrescrito
        let mut m = Movidos::new();
        mandar_para_lixeira(std::slice::from_ref(&a), &colecao, &lixeira, agora(), &mut m).unwrap();
        std::fs::write(&a, b"novo").unwrap();
        assert_eq!(devolver(&m).len(), 1);
        assert_eq!(std::fs::read(&a).unwrap(), b"novo");
    }

    #[test]
    fn limpeza_depois_de_30_dias() {
        let t = Tmp::new("cur-limpar");
        let bin = t.0.join("bin");
        let velho = toca(&bin.join("20261001-120000").join("a.opus"));
        let novo = toca(&bin.join("20261201-120000 Disco").join("a.opus"));
        let sem_data = toca(&bin.join("solto").join("a.opus"));
        assert_eq!(limpar_antigos(&bin, DIAS, agora()), 1);
        assert!(!velho.exists() && novo.exists() && sem_data.exists());
        // sem data no nome vale a do arquivo, que é a do relógio de verdade (não a fixa do `agora()`)
        let daqui_a_40 = jiff::Timestamp::now() + jiff::SignedDuration::from_hours(40 * 24);
        assert_eq!(limpar_antigos(&bin, DIAS, daqui_a_40), 2);
    }

    #[test]
    fn lixeira_ao_lado_dos_prontos() {
        assert_eq!(
            raiz_lixeira(Some(Path::new("E:/Musica/Prontos")), Path::new("D:/flacs")),
            Path::new("E:/Musica").join(LIXEIRA)
        );
        assert_eq!(
            raiz_lixeira(None, Path::new("D:/flacs")),
            Path::new("D:/").join(LIXEIRA)
        );
    }
}
