//! A ordem de qualidade das versões melhores: sem perdas ganha de com perdas; entre sem perdas, mais bits e
//! maior amostragem (as duas no mínimo iguais, uma maior); entre com perdas, taxa bem maior. No empate de
//! qualidade, vale o mesmo master (a mesma edição do álbum que a pessoa já tem).
//!
//! Reaproveita a qualidade da busca de versão melhor da esteira (`core_pipeline::busca::qualidade`) e as
//! palavras de comparar nomes (`core_pipeline::texto`).

use core_pipeline::busca::qualidade::qualidade_de;
use core_pipeline::esteira::titulo_de_busca;
use core_pipeline::texto::tokens;
use serde::{Deserialize, Serialize};

/// Quanto a taxa de um arquivo com perdas precisa subir para valer a troca (kbps).
const SALTO_COM_PERDAS: u32 = 64;

/// A qualidade de um arquivo ou de uma oferta. Zero: não se sabe.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Nivel {
    pub sem_perdas: bool,
    pub bits: u32,
    pub taxa: u32,
    pub kbps: u32,
    /// o formato em maiúsculas ("FLAC", "MP3"), para mostrar
    #[serde(default)]
    pub formato: String,
}

impl Nivel {
    /// De um arquivo da coleção.
    pub fn do_arquivo(formato: &str, bits: u32, taxa: u32, kbps: u32) -> Self {
        let f = formato.trim_start_matches('.').to_ascii_lowercase();
        let (sp, _, _) = qualidade_de(&f, None, None);
        Nivel {
            sem_perdas: sp,
            bits,
            taxa,
            kbps,
            formato: f.to_ascii_uppercase(),
        }
    }

    /// Do jeito que um plugin escreve a qualidade: "FLAC 24/96", "FLAC 16/44.1", "MP3 320", "ALAC 24-bit
    /// 192kHz", "Hi-Res", "lossless". `None`: nada reconhecível.
    pub fn do_texto(t: &str) -> Option<Self> {
        let baixo = t.to_lowercase();
        let palavras: Vec<&str> = baixo
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '/' || c == '-'))
            .filter(|p| !p.is_empty())
            .collect();
        const SP: &[&str] = &["flac", "alac", "wav", "aiff", "aif", "ape", "wv", "dsf", "dff"];
        const CP: &[&str] = &["mp3", "aac", "m4a", "ogg", "opus", "vorbis", "wma", "mpc"];
        let formato = palavras
            .iter()
            .find(|p| SP.contains(p) || CP.contains(p))
            .map(|p| (*p).to_owned());
        let hires = palavras
            .iter()
            .any(|p| matches!(*p, "hi-res" | "hires" | "hi-fi" | "hifi"))
            || baixo.contains("hi res")
            || baixo.contains("high resolution");
        let lossless = baixo.contains("lossless") || baixo.contains("sem perda");
        let (mut bits, mut taxa, mut kbps) = (0u32, 0u32, 0u32);
        for p in &palavras {
            if let Some((a, b)) = p.split_once('/') {
                if let (Ok(a), Ok(b)) = (a.parse::<u32>(), b.trim_end_matches("khz").parse::<f64>()) {
                    bits = a;
                    taxa = khz(b);
                }
            } else if let Some(n) = p.strip_suffix("-bit").or_else(|| p.strip_suffix("bit")) {
                bits = n.trim_end_matches('-').parse().unwrap_or(bits);
            } else if let Some(n) = p.strip_suffix("khz") {
                taxa = n.trim_end_matches('-').parse::<f64>().map(khz).unwrap_or(taxa);
            } else if let Some(n) = p.strip_suffix("kbps").or_else(|| p.strip_suffix('k')) {
                kbps = n.parse().unwrap_or(kbps);
            }
        }
        // "MP3 320": o número solto depois de um formato com perdas é a taxa
        if kbps == 0 && formato.as_deref().is_some_and(|f| CP.contains(&f)) {
            kbps = palavras
                .iter()
                .filter_map(|p| p.parse::<u32>().ok())
                .find(|n| (32..=2000).contains(n))
                .unwrap_or(0);
        }
        // palavras soltas que dão bits: "24 bit", "24 bits"
        for w in palavras.windows(2) {
            if matches!(w[1], "bit" | "bits") {
                bits = w[0].parse().unwrap_or(bits);
            }
            if w[1] == "khz" {
                taxa = w[0].parse::<f64>().map(khz).unwrap_or(taxa);
            }
        }
        let sem_perdas = match formato.as_deref() {
            Some(f) => SP.contains(&f),
            None => hires || lossless || bits >= 16,
        };
        if formato.is_none() && !sem_perdas && kbps == 0 {
            return None;
        }
        if hires && bits == 0 {
            bits = 24;
        }
        Some(Nivel {
            sem_perdas,
            bits,
            taxa,
            kbps,
            formato: formato.map_or_else(
                || if sem_perdas { "FLAC".into() } else { String::new() },
                |f| f.to_ascii_uppercase(),
            ),
        })
    }

    /// Sem perdas e desconhecido = 16 bits/44,1 kHz (a mesma regra da esteira).
    fn bits_taxa(&self) -> (u32, u32) {
        if self.sem_perdas {
            (
                if self.bits > 0 { self.bits } else { 16 },
                if self.taxa > 0 { self.taxa } else { 44_100 },
            )
        } else {
            (self.bits, self.taxa)
        }
    }

    /// "FLAC 24/96", "MP3 320 kbps".
    pub fn descrever(&self) -> String {
        let f = if self.formato.is_empty() {
            if self.sem_perdas { "FLAC" } else { "?" }
        } else {
            self.formato.as_str()
        };
        if self.sem_perdas {
            let (b, t) = self.bits_taxa();
            let k = f64::from(t) / 1000.0;
            let k = if k.fract() == 0.0 {
                format!("{}", k as u64)
            } else {
                format!("{k:.1}")
            };
            format!("{f} {b}/{k}")
        } else if self.kbps > 0 {
            format!("{f} {} kbps", self.kbps)
        } else {
            f.to_owned()
        }
    }

    /// Tamanho aproximado de `duracao_ms` nesta qualidade, em bytes (FLAC ≈ 60% do PCM, dois canais).
    pub fn tamanho_estimado(&self, duracao_ms: u64) -> u64 {
        let s = duracao_ms as f64 / 1000.0;
        if self.sem_perdas {
            let (b, t) = self.bits_taxa();
            (s * f64::from(b) * f64::from(t) * 2.0 / 8.0 * 0.6) as u64
        } else if self.kbps > 0 {
            (s * f64::from(self.kbps) * 1000.0 / 8.0) as u64
        } else {
            0
        }
    }

    /// A chave da ordem: maior é melhor.
    pub fn chave(&self) -> (bool, u32, u32, u32) {
        let (b, t) = self.bits_taxa();
        (self.sem_perdas, b, t, self.kbps)
    }
}

fn khz(n: f64) -> u32 {
    if n < 1000.0 {
        (n * 1000.0).round() as u32
    } else {
        n as u32
    }
}

/// A oferta é melhor que o arquivo? Sem perdas ganha de com perdas. Entre sem perdas, bits e amostragem no
/// mínimo iguais e um maior; qualidade que a oferta não diz não prova nada. Entre com perdas, taxa bem maior.
pub fn melhor(oferta: &Nivel, atual: &Nivel) -> bool {
    match (oferta.sem_perdas, atual.sem_perdas) {
        (true, false) => true,
        (false, true) => false,
        (true, true) => {
            if oferta.bits == 0 && oferta.taxa == 0 {
                return false;
            }
            let (ob, ot) = oferta.bits_taxa();
            let (ab, at) = atual.bits_taxa();
            ob >= ab && ot >= at && (ob, ot) != (ab, at)
        }
        (false, false) => oferta.kbps > 0 && atual.kbps > 0 && oferta.kbps >= atual.kbps + SALTO_COM_PERDAS,
    }
}

/// Palavras que dizem que é outra gravação.
const OUTRA_GRAVACAO: &[&str] = &[
    "live",
    "vivo",
    "karaoke",
    "instrumental",
    "remix",
    "remixes",
    "mix",
    "cover",
    "tribute",
    "acapella",
    "acoustic",
    "acustico",
    "demo",
    "edit",
    "8bit",
    "lullaby",
    "sped",
    "slowed",
    "reverb",
    "nightcore",
];

/// A oferta é a mesma música? Todas as palavras do título (sem "(Remastered)" e afins) e do artista estão
/// nela, e ela não diz ser outra gravação (ao vivo, remix…) que a da pessoa não é.
pub fn mesma_musica(titulo: &str, artista: &str, o_titulo: &str, o_artista: &str) -> bool {
    let t = tokens(&titulo_de_busca(titulo));
    if t.is_empty() {
        return false;
    }
    let ot = tokens(o_titulo);
    let oa = tokens(o_artista);
    let a = tokens(artista);
    let tudo: Vec<&String> = ot.iter().chain(oa.iter()).collect();
    let titulo_ok = t.iter().all(|x| ot.contains(x));
    // o artista pode vir no campo do artista ou no título ("Artista - Faixa")
    let artista_ok = a.is_empty() || oa.is_empty() || a.iter().any(|x| tudo.contains(&x));
    let minhas: Vec<String> = tokens(titulo);
    let outra = ot
        .iter()
        .any(|x| OUTRA_GRAVACAO.contains(&x.as_str()) && !minhas.contains(x));
    // muito mais palavras que o título: é outra coisa ("Faixa (Remix de Fulano feat. Beltrano)")
    let parecido = ot.len() <= t.len() * 2 + 3;
    titulo_ok && artista_ok && !outra && parecido
}

/// O mesmo master: a mesma edição do álbum (as palavras do álbum, sem "(Deluxe)" e afins, batem).
pub fn mesmo_master(album: &str, o_album: &str) -> bool {
    let a = tokens(&titulo_de_busca(album));
    let o = tokens(&titulo_de_busca(o_album));
    !a.is_empty() && a == o
}

/// Uma oferta de um plugin.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Oferta {
    pub titulo: String,
    pub artista: String,
    pub album: String,
    /// como o plugin escreve
    pub qualidade: String,
    pub link: String,
    pub plugin: String,
}

/// Entre as ofertas, a melhor que é a mesma música e melhor que `atual`: a de maior qualidade e, no empate, a do
/// mesmo master; no empate de tudo, a primeira (a ordem dos plugins).
pub fn escolher<'a>(
    ofertas: &'a [Oferta],
    titulo: &str,
    artista: &str,
    album: &str,
    atual: &Nivel,
) -> Option<(&'a Oferta, Nivel)> {
    let mut melhor_ate: Option<(&Oferta, Nivel, bool)> = None;
    for o in ofertas {
        let Some(n) = Nivel::do_texto(&o.qualidade) else {
            continue;
        };
        if !melhor(&n, atual) || !mesma_musica(titulo, artista, &o.titulo, &o.artista) {
            continue;
        }
        let master = mesmo_master(album, &o.album);
        let ganha = match &melhor_ate {
            None => true,
            Some((_, m, mm)) => (n.chave(), master) > (m.chave(), *mm),
        };
        if ganha {
            melhor_ate = Some((o, n, master));
        }
    }
    melhor_ate.map(|(o, n, _)| (o, n))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn n(t: &str) -> Nivel {
        Nivel::do_texto(t).unwrap_or_else(|| panic!("não leu {t}"))
    }

    #[test]
    fn le_o_jeito_dos_plugins() {
        let a = n("FLAC 24/96");
        assert_eq!((a.sem_perdas, a.bits, a.taxa), (true, 24, 96_000));
        let b = n("FLAC 16/44.1");
        assert_eq!((b.bits, b.taxa), (16, 44_100));
        let c = n("MP3 320");
        assert_eq!((c.sem_perdas, c.kbps), (false, 320));
        let d = n("ALAC 24-bit 192kHz");
        assert_eq!((d.sem_perdas, d.bits, d.taxa), (true, 24, 192_000));
        let e = n("Hi-Res");
        assert!(e.sem_perdas && e.bits == 24);
        assert!(n("lossless").sem_perdas);
        assert_eq!(n("AAC 256 kbps").kbps, 256);
        assert_eq!(Nivel::do_texto("rápido"), None);
        assert_eq!(n("FLAC 24/96").descrever(), "FLAC 24/96");
        assert_eq!(n("FLAC 16/44.1").descrever(), "FLAC 16/44.1");
        assert_eq!(n("MP3 320").descrever(), "MP3 320 kbps");
    }

    #[test]
    fn a_ordem_de_qualidade() {
        let mp3 = Nivel::do_arquivo("mp3", 0, 44_100, 320);
        let mp3_128 = Nivel::do_arquivo("mp3", 0, 44_100, 128);
        let cd = Nivel::do_arquivo("flac", 16, 44_100, 900);
        let hi = Nivel::do_arquivo("flac", 24, 96_000, 2_500);
        // sem perdas > com perdas
        assert!(melhor(&cd, &mp3));
        assert!(!melhor(&mp3, &cd));
        // mais bits e taxa
        assert!(melhor(&hi, &cd));
        assert!(!melhor(&cd, &hi));
        assert!(!melhor(&cd, &cd), "igual não é melhor");
        assert!(!melhor(&n("FLAC 24/32"), &cd), "mais bits e menos amostragem não");
        assert!(!melhor(&n("FLAC"), &cd), "qualidade desconhecida não prova nada");
        assert!(melhor(&n("FLAC"), &mp3), "mas sem perdas ganha de com perdas");
        // com perdas: só um salto grande
        assert!(melhor(&mp3, &mp3_128));
        assert!(!melhor(&Nivel::do_arquivo("mp3", 0, 0, 160), &mp3_128));
        assert!(hi.chave() > cd.chave() && cd.chave() > mp3.chave() && mp3.chave() > mp3_128.chave());
    }

    #[test]
    fn mesma_musica_e_mesmo_master() {
        assert!(mesma_musica("Clocks (Remastered)", "Coldplay", "Clocks", "Coldplay"));
        assert!(mesma_musica("Clocks", "Coldplay", "Coldplay - Clocks", ""));
        assert!(!mesma_musica(
            "Clocks",
            "Coldplay",
            "Clocks (Live in Paris)",
            "Coldplay"
        ));
        assert!(!mesma_musica("Clocks", "Coldplay", "Clocks Remix", "Coldplay"));
        assert!(
            mesma_musica("Clocks (Live)", "Coldplay", "Clocks Live", "Coldplay"),
            "a minha também é ao vivo"
        );
        assert!(!mesma_musica("Clocks", "Coldplay", "Yellow", "Coldplay"));
        assert!(!mesma_musica("Clocks", "Coldplay", "Clocks", "Outra Banda"));
        assert!(mesmo_master(
            "A Rush of Blood to the Head",
            "A Rush of Blood to the Head (Deluxe)"
        ));
        assert!(!mesmo_master("A Rush of Blood to the Head", "Live 2003"));
    }

    #[test]
    fn escolhe_a_maior_e_no_empate_o_mesmo_master() {
        let atual = Nivel::do_arquivo("mp3", 0, 44_100, 320);
        let of = |q: &str, album: &str, link: &str| Oferta {
            titulo: "Clocks".into(),
            artista: "Coldplay".into(),
            album: album.into(),
            qualidade: q.into(),
            link: link.into(),
            plugin: "p".into(),
        };
        let v = vec![
            of("FLAC 16/44.1", "Coletânea", "a"),
            of("FLAC 24/96", "Outro", "b"),
            of("FLAC 24/96", "Rush", "c"),
            of("MP3 320", "Rush", "d"),
        ];
        let (o, nivel) = escolher(&v, "Clocks", "Coldplay", "Rush", &atual).unwrap();
        assert_eq!(o.link, "c", "a maior, e no empate a do mesmo master");
        assert_eq!(nivel.bits, 24);
        let hi = Nivel::do_arquivo("flac", 24, 96_000, 0);
        assert!(
            escolher(&v, "Clocks", "Coldplay", "Rush", &hi).is_none(),
            "nada é melhor"
        );
        // tamanho: 24/96 de 3 min fica perto de 62 MB; MP3 320 de 3 min, 7,2 MB
        let t = n("FLAC 24/96").tamanho_estimado(180_000);
        assert!((55_000_000..70_000_000).contains(&t), "{t}");
        assert_eq!(n("MP3 320").tamanho_estimado(180_000), 7_200_000);
    }
}
