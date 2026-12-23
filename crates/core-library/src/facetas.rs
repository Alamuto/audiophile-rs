//! Filtros da lista de faixas além do texto: artista, álbum, gênero, estrelas e qualidade. Servem à tela
//! Faixas da biblioteca e ao chip "Faixas" do Início (a mesma tela).

use std::collections::HashMap;

use core_store::dobrar;

use crate::colecao::Faixa;

/// A qualidade, em três degraus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Qualidade {
    /// sem perdas com mais de 16 bits ou mais de 48 kHz
    AltaResolucao,
    /// qualquer sem perdas
    SemPerdas,
    ComPerdas,
}

impl Qualidade {
    pub const TODAS: [Qualidade; 3] = [Qualidade::AltaResolucao, Qualidade::SemPerdas, Qualidade::ComPerdas];
}

/// A faixa é sem perdas? (O mesmo critério do rótulo de qualidade: formato com perdas ou sem bits, não. Nem o FLAC
/// que o Verificador achou falso.)
pub fn sem_perdas(f: &Faixa) -> bool {
    let fmt = f.formato.to_uppercase();
    let perdas = matches!(fmt.as_str(), "MP3" | "AAC" | "M4A" | "OGG" | "OPUS" | "VORBIS" | "WMA");
    !perdas && f.bits > 0 && f.fonte_kbps == 0
}

fn degrau(f: &Faixa, q: Qualidade) -> bool {
    match q {
        Qualidade::AltaResolucao => sem_perdas(f) && (f.bits > 16 || f.taxa > 48_000),
        Qualidade::SemPerdas => sem_perdas(f),
        Qualidade::ComPerdas => !sem_perdas(f),
    }
}

/// Os filtros ligados (vazio: todos desligados).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Facetas {
    pub artista: Option<String>,
    pub album: Option<String>,
    pub genero: Option<String>,
    /// estrelas mínimas (0: tanto faz)
    pub estrelas: u32,
    pub qualidade: Option<Qualidade>,
}

impl Facetas {
    pub fn ativas(&self) -> usize {
        usize::from(self.artista.is_some())
            + usize::from(self.album.is_some())
            + usize::from(self.genero.is_some())
            + usize::from(self.estrelas > 0)
            + usize::from(self.qualidade.is_some())
    }

    pub fn aceita(&self, f: &Faixa) -> bool {
        let igual = |a: &str, b: &str| dobrar(a) == dobrar(b);
        self.artista
            .as_deref()
            .is_none_or(|a| f.artistas.iter().any(|x| igual(x, a)))
            && self.album.as_deref().is_none_or(|a| igual(&f.album, a))
            && self
                .genero
                .as_deref()
                .is_none_or(|g| f.generos.iter().any(|x| igual(x, g)))
            && f.nota >= self.estrelas
            && self.qualidade.is_none_or(|q| degrau(f, q))
    }

    /// Fica só com as faixas que passam.
    pub fn filtrar(&self, faixas: &[Faixa], v: &mut Vec<usize>) {
        if self.ativas() > 0 {
            v.retain(|&i| self.aceita(&faixas[i]));
        }
    }
}

/// Os valores de um campo entre as faixas da lista, os mais comuns primeiro (empate: ordem alfabética),
/// até `limite`. `campo` devolve os valores de uma faixa.
pub fn valores<'a>(
    faixas: &'a [Faixa],
    lista: &[usize],
    campo: impl Fn(&'a Faixa) -> Vec<&'a str>,
    limite: usize,
) -> Vec<(String, usize)> {
    let mut m: HashMap<String, (String, usize)> = HashMap::new();
    for &i in lista {
        for x in campo(&faixas[i]) {
            if x.trim().is_empty() {
                continue;
            }
            m.entry(dobrar(x)).or_insert_with(|| (x.to_owned(), 0)).1 += 1;
        }
    }
    let mut v: Vec<(String, usize)> = m.into_values().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| dobrar(&a.0).cmp(&dobrar(&b.0))));
    v.truncate(limite);
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    fn f(artista: &str, album: &str, genero: &str, nota: u32, formato: &str, bits: u32, taxa: u32) -> Faixa {
        Faixa {
            artistas: vec![artista.into()],
            album: album.into(),
            generos: vec![genero.into()],
            nota,
            formato: formato.into(),
            bits,
            taxa,
            ..Default::default()
        }
    }

    #[test]
    fn cada_faceta_filtra() {
        let fx = vec![
            f("Björk", "Homogenic", "Eletrônica", 5, "flac", 24, 96_000),
            f("Bjork", "Post", "Eletrônica", 3, "flac", 16, 44_100),
            f("Jobim", "Wave", "Bossa", 0, "mp3", 0, 44_100),
        ];
        let todas = || (0..fx.len()).collect::<Vec<_>>();
        let conta = |fa: Facetas| {
            let mut v = todas();
            fa.filtrar(&fx, &mut v);
            v
        };
        let base = Facetas::default();
        assert_eq!(conta(base.clone()).len(), 3);
        assert_eq!(
            conta(Facetas {
                artista: Some("bjork".into()),
                ..base.clone()
            }),
            [0, 1],
            "sem acento nem caixa"
        );
        assert_eq!(
            conta(Facetas {
                estrelas: 4,
                ..base.clone()
            }),
            [0]
        );
        assert_eq!(
            conta(Facetas {
                qualidade: Some(Qualidade::AltaResolucao),
                ..base.clone()
            }),
            [0]
        );
        assert_eq!(
            conta(Facetas {
                qualidade: Some(Qualidade::ComPerdas),
                ..base.clone()
            }),
            [2]
        );
        assert_eq!(
            conta(Facetas {
                genero: Some("Bossa".into()),
                album: Some("Wave".into()),
                ..base
            }),
            [2]
        );
        let v = valores(&fx, &todas(), |x| x.generos.iter().map(String::as_str).collect(), 10);
        assert_eq!(v[0], ("Eletrônica".to_owned(), 2));
    }
}
