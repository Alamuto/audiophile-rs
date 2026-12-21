//! O padrão de nomes da pessoa no que chega: depois de importado, o álbum vai para as pastas e os nomes do
//! padrão ([`crate::nomes`]). Só vale para o que veio de fora; o que já estava na coleção fica onde está.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::mover_pasta;
use crate::arquivos::{self, dentro_de, mesmo_lugar};
use crate::conversao::arquivo::tags_para_nome;
use crate::nomes;
use crate::organizar::tags_da_fonte;

/// O que mudou de lugar.
#[derive(Debug, Default, PartialEq)]
pub struct Nomeado {
    /// Onde o álbum ficou.
    pub pasta: PathBuf,
    /// Cada música: antes → agora.
    pub mudou: HashMap<PathBuf, PathBuf>,
}

/// O nome de uma música pelo padrão, a partir das tags dela. `None`: o padrão não vale.
pub fn destino_de(musica: &Path, colecao: &Path, padrao: &str) -> Option<PathBuf> {
    nomes::alvo(musica, padrao, &tags_para_nome(&tags_da_fonte(musica).0), Some(colecao))
}

fn vazia(d: &Path) -> bool {
    std::fs::read_dir(d).is_ok_and(|mut r| r.next().is_none())
}

/// Tira as pastas que ficaram vazias, de dentro para fora, sem passar da coleção.
fn varrer(pasta: &Path, colecao: &Path) {
    let mut v: Vec<PathBuf> = walkdir::WalkDir::new(pasta)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_dir())
        .map(walkdir::DirEntry::into_path)
        .collect();
    v.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for d in v {
        if vazia(&d) {
            let _ = std::fs::remove_dir(d);
        }
    }
    let mut d = pasta.parent();
    while let Some(p) = d.filter(|p| !mesmo_lugar(p, colecao) && dentro_de(p, colecao) && vazia(p)) {
        if std::fs::remove_dir(p).is_err() {
            break;
        }
        d = p.parent();
    }
}

/// Dá os nomes do padrão às músicas de `pasta` (só às `soltas`, se vierem). O que acompanha uma música (a letra
/// de mesmo nome) vai junto; o resto da pasta (capa, encarte) segue o álbum quando ele cabe numa pasta só.
/// Nunca escreve por cima: nome ocupado ganha um número.
pub fn nomear(pasta: &Path, colecao: &Path, padrao: &str, soltas: Option<&[PathBuf]>) -> std::io::Result<Nomeado> {
    let musicas = soltas.map_or_else(|| arquivos::audio_em(pasta), <[PathBuf]>::to_vec);
    let mut r = Nomeado {
        pasta: pasta.to_path_buf(),
        ..Default::default()
    };
    for m in &musicas {
        let Some(alvo) = destino_de(m, colecao, padrao) else {
            continue;
        };
        if mesmo_lugar(&alvo, m) {
            r.mudou.insert(m.clone(), m.clone());
            continue;
        }
        let alvo = nomes::sem_colisao(&alvo, None);
        mover_pasta(m, &alvo)?;
        for ext in ["lrc", "ttml", "txt"] {
            let l = m.with_extension(ext);
            let para = alvo.with_extension(ext);
            if l.is_file() && !para.exists() {
                mover_pasta(&l, &para)?;
            }
        }
        r.mudou.insert(m.clone(), alvo);
    }
    // a pasta nova: a de todas as músicas, se for uma só; com discos em subpastas, a que as contém
    let mut comum: Option<PathBuf> = None;
    for d in r.mudou.values().filter_map(|p| p.parent()) {
        comum = Some(match comum {
            None => d.to_path_buf(),
            Some(mut c) => {
                while !(mesmo_lugar(d, &c) || dentro_de(d, &c)) && c.pop() {}
                c
            }
        });
    }
    let Some(nova) = comum.filter(|c| dentro_de(c, colecao) && !mesmo_lugar(c, colecao)) else {
        // cada música para um lado (ou soltas na raiz): não há uma pasta do álbum para acompanhar
        varrer(pasta, colecao);
        return Ok(r);
    };
    if soltas.is_none() && !mesmo_lugar(&nova, pasta) && !dentro_de(&nova, pasta) {
        let resto: Vec<PathBuf> = walkdir::WalkDir::new(pasta)
            .into_iter()
            .flatten()
            .filter(|e| e.file_type().is_file())
            .map(walkdir::DirEntry::into_path)
            .collect();
        for f in resto {
            let rel = f.strip_prefix(pasta).unwrap_or(&f);
            mover_pasta(&f, &arquivos::livre(&nova.join(rel)))?;
        }
    }
    varrer(pasta, colecao);
    r.pasta = nova;
    Ok(r)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::{Tmp, gravar_flac};

    fn musica(p: &Path, titulo: &str, n: &str) {
        gravar_flac(
            p,
            &vec![0; 4410],
            &[
                ("TITLE", titulo),
                ("ARTIST", "Banda"),
                ("ALBUM", "Disco"),
                ("DATE", "1999"),
                ("TRACKNUMBER", n),
            ],
        );
    }

    #[test]
    fn o_album_vai_para_o_padrao_com_tudo_que_e_dele() {
        let t = Tmp::new("nomear");
        let col = t.0.join("col");
        let a = col.join("recebido qualquer");
        musica(&a.join("a.flac"), "Sol", "1");
        musica(&a.join("b.flac"), "Lua", "2");
        std::fs::write(a.join("a.lrc"), "x").unwrap();
        std::fs::write(a.join("cover.jpg"), "x").unwrap();
        let padrao = "{albumartist}/({year}) {album}/{track:02d} {title}";
        let r = nomear(&a, &col, padrao, None).unwrap();
        let nova = col.join("Banda").join("(1999) Disco");
        assert_eq!(r.pasta, nova);
        for f in ["01 Sol.flac", "01 Sol.lrc", "02 Lua.flac", "cover.jpg"] {
            assert!(nova.join(f).is_file(), "{f}");
        }
        assert!(!a.exists());
        // de novo não muda nada
        assert_eq!(nomear(&nova, &col, padrao, None).unwrap().pasta, nova);
        assert!(nova.join("01 Sol.flac").is_file());
    }

    #[test]
    fn soltas_nao_levam_o_que_e_dos_outros_nem_apagam_o_que_existe() {
        let t = Tmp::new("nomear-soltas");
        let col = t.0.join("col");
        let a = col.join("Soltas");
        musica(&a.join("a.flac"), "Sol", "1");
        musica(&a.join("b.flac"), "Lua", "2");
        musica(&col.join("Banda").join("01 Sol.flac"), "Sol", "1");
        let r = nomear(&a, &col, "{artist}/{track:02d} {title}", Some(&[a.join("a.flac")])).unwrap();
        assert!(a.join("b.flac").is_file());
        assert_ne!(r.mudou[&a.join("a.flac")], col.join("Banda").join("01 Sol.flac"));
        assert_eq!(std::fs::read_dir(col.join("Banda")).unwrap().count(), 2);
    }

    #[test]
    fn padrao_que_nao_vale_deixa_tudo_como_esta() {
        let t = Tmp::new("nomear-ruim");
        let col = t.0.join("col");
        let a = col.join("x");
        musica(&a.join("a.flac"), "Sol", "1");
        assert_eq!(nomear(&a, &col, "{nada}/{title}", None).unwrap().pasta, a);
        assert!(a.join("a.flac").is_file());
    }
}
