//! Qual imagem representa um álbum. As faixas de um disco nem sempre trazem a mesma: vêm de fontes diferentes, em
//! tamanhos diferentes, ou com a capa de uma coletânea. Pela ordem: a que a pessoa escolheu; a da maioria das faixas
//! (imagens que se parecem contam juntas); a oficial, da internet; e, na dúvida, a de uma das faixas. Uma coletânea de
//! vários artistas não ganha a capa do disco de uma faixa só.

use std::collections::{HashMap, HashSet};

use core_store::dobrar;
use core_store::imagens::{CapaDoAlbum, LinhaCapa};

use crate::colecao::Colecao;

/// Como uma imagem se parece: o desenho em 64 bits (cada um diz se um ponto é mais claro que o seguinte) e a cor
/// média, para duas capas lisas de cores diferentes não darem no mesmo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Assinatura {
    desenho: u64,
    cor: [u8; 3],
}

/// Bits do desenho que podem diferir entre duas versões da mesma capa (compressão, tamanho, corte leve).
const BITS: u32 = 8;
const COR: u8 = 28;

impl Assinatura {
    pub fn de(img: &image::DynamicImage) -> Self {
        let rgb = img.to_rgb8();
        let cor = image::imageops::resize(&rgb, 1, 1, image::imageops::FilterType::Triangle)
            .get_pixel(0, 0)
            .0;
        let p = image::DynamicImage::ImageRgb8(rgb)
            .resize_exact(9, 8, image::imageops::FilterType::Triangle)
            .to_luma8();
        let mut desenho = 0;
        for y in 0..8 {
            for x in 0..8 {
                desenho = desenho << 1 | u64::from(p.get_pixel(x, y).0[0] > p.get_pixel(x + 1, y).0[0]);
            }
        }
        Self { desenho, cor }
    }

    pub fn texto(&self) -> String {
        let [r, g, b] = self.cor;
        format!("{:016x}{r:02x}{g:02x}{b:02x}", self.desenho)
    }

    pub fn ler(s: &str) -> Option<Self> {
        if s.len() != 22 || !s.is_ascii() {
            return None;
        }
        let c = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
        Some(Self {
            desenho: u64::from_str_radix(&s[..16], 16).ok()?,
            cor: [c(16)?, c(18)?, c(20)?],
        })
    }

    pub fn parecida(&self, o: &Self) -> bool {
        (self.desenho ^ o.desenho).count_ones() <= BITS
            && self.cor.iter().zip(&o.cor).all(|(a, b)| a.abs_diff(*b) <= COR)
    }
}

/// As imagens conhecidas, prontas para comparar.
#[derive(Default)]
pub struct Imagens {
    v: HashMap<String, (Option<Assinatura>, u32, u32)>,
    /// capas que aparecem em discos de artistas diferentes: são de uma coletânea ou de um site
    alheias: HashSet<String>,
}

impl Imagens {
    pub fn novas(v: &HashMap<String, LinhaCapa>) -> Self {
        Self {
            v: v.iter()
                .map(|(h, l)| (h.clone(), (Assinatura::ler(&l.assinatura), l.largura, l.altura)))
                .collect(),
            alheias: HashSet::new(),
        }
    }

    fn iguais(&self, a: &str, b: &str) -> bool {
        a == b
            || matches!(
                (self.v.get(a), self.v.get(b)),
                (Some((Some(x), ..)), Some((Some(y), ..))) if x.parecida(y)
            )
    }

    /// Uma página de encarte ou a capa de outra coisa, e não a de um disco.
    fn suspeita(&self, h: &str) -> bool {
        let torta = self.v.get(h).is_some_and(|&(_, l, a)| {
            let (l, a) = (l as f32, a as f32);
            l > 0.0 && a > 0.0 && (l / a - 1.0).abs() > 0.15 && (a / l - 1.0).abs() > 0.15
        });
        torta || self.alheias.contains(h)
    }

    fn area(&self, h: &str) -> u64 {
        self.v.get(h).map_or(0, |&(_, l, a)| u64::from(l) * u64::from(a))
    }
}

/// A capa tirada das faixas e se dá para confiar nela.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DasFaixas {
    pub capa: Option<String>,
    pub certa: bool,
}

/// `capas`: a de cada faixa, na ordem do disco.
pub fn das_faixas(capas: &[Option<&str>], coletanea: bool, im: &Imagens) -> DasFaixas {
    // (a que representa o grupo, quantas faixas)
    let mut grupos: Vec<(&str, usize)> = Vec::new();
    for c in capas.iter().flatten() {
        match grupos.iter_mut().find(|(g, _)| im.iguais(g, c)) {
            Some((g, n)) => {
                *n += 1;
                if im.area(c) > im.area(g) {
                    *g = c;
                }
            }
            None => grupos.push((c, 1)),
        }
    }
    // no empate, a primeira do disco
    let Some(&(capa, n)) = grupos
        .iter()
        .enumerate()
        .max_by_key(|&(i, &(c, n))| (n, !im.suspeita(c), std::cmp::Reverse(i)))
        .map(|(_, g)| g)
    else {
        return DasFaixas::default();
    };
    let maioria = n * 2 > capas.len();
    // uma só imagem no disco todo serve, menos se quase nenhuma faixa a traz
    let boa = maioria || (grupos.len() == 1 && n * 4 >= capas.len());
    // metade ou mais das faixas sem capa numa coletânea: a que há é de outro disco
    if coletanea && !maioria && capas.len() > 2 {
        return DasFaixas::default();
    }
    DasFaixas {
        capa: Some(capa.to_owned()),
        certa: boa && !im.suspeita(capa),
    }
}

/// O álbum junta faixas de vários artistas.
pub fn coletanea(artista: &str) -> bool {
    let a = dobrar(artista);
    a == dobrar(crate::colecao::varios_artistas())
        || matches!(
            a.replace(' ', "").as_str(),
            "variousartists" | "variosartistas" | "va" | "various" | "varios"
        )
}

impl Colecao {
    /// Escolhe a capa de cada álbum com o que se sabe das imagens e troca a das faixas que não concordam. Devolve o
    /// que cada faixa passa a mostrar (só as que mudaram: id → capa) e os álbuns que precisam da capa oficial.
    pub fn acertar_capas(
        &mut self,
        mut im: Imagens,
        guardadas: &HashMap<String, CapaDoAlbum>,
    ) -> (HashMap<i64, String>, Vec<usize>) {
        im.alheias = self.capas_alheias();
        let mut vistas = HashMap::new();
        let mut duvidas = Vec::new();
        let mut do_album: Vec<(Option<String>, bool)> = Vec::with_capacity(self.albuns.len());
        for (ai, a) in self.albuns.iter().enumerate() {
            let capas: Vec<Option<&str>> = a.faixas.iter().map(|&i| self.faixas[i].capa.as_deref()).collect();
            let junta = coletanea(&a.artista);
            let d = das_faixas(&capas, junta, &im);
            let g = guardadas.get(&a.chave);
            let guardada = |f: fn(&CapaDoAlbum) -> &String| g.map(f).filter(|h| !h.is_empty()).cloned();
            let (capa, manda) = if let Some(h) = guardada(|g| &g.escolhida) {
                (Some(h), true)
            } else if d.certa {
                (d.capa, false)
            } else if let Some(h) = guardada(|g| &g.online) {
                (Some(h), !junta)
            } else {
                duvidas.push(ai);
                (d.capa, false)
            };
            do_album.push((capa, manda));
        }
        for f in &mut self.faixas {
            let Some((Some(capa), manda)) = do_album.get(f.album_idx) else {
                continue;
            };
            let troca = match &f.capa {
                _ if *manda => true,
                None => true,
                Some(c) => im.iguais(c, capa),
            };
            if troca && f.capa.as_ref() != Some(capa) {
                vistas.insert(f.id, capa.clone());
                f.capa = Some(capa.clone());
            }
        }
        for (a, (capa, _)) in self.albuns.iter_mut().zip(do_album) {
            a.capa = capa;
        }
        (vistas, duvidas)
    }

    /// As imagens que estão em discos de artistas e títulos diferentes.
    fn capas_alheias(&self) -> HashSet<String> {
        let mut onde: HashMap<&str, usize> = HashMap::new();
        let mut v = HashSet::new();
        let partes = |ai: usize| {
            let a = &self.albuns[ai];
            (dobrar(&a.artista), dobrar(&a.titulo))
        };
        for f in &self.faixas {
            let Some(c) = f.capa.as_deref() else { continue };
            let outro = *onde.entry(c).or_insert(f.album_idx);
            if outro == f.album_idx || v.contains(c) {
                continue;
            }
            let ((a1, t1), (a2, t2)) = (partes(outro), partes(f.album_idx));
            // o mesmo disco com as etiquetas divididas não conta ("A" e "A & B"; "X" e "X (Deluxe)")
            if !a1.contains(&a2) && !a2.contains(&a1) && !t1.contains(&t2) && !t2.contains(&t1) {
                v.insert(c.to_owned());
            }
        }
        v
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use core_store::LinhaColecao;

    /// Uma imagem de `lado` px com um desenho que depende de `semente`.
    fn figura(semente: u32, lado: u32) -> image::DynamicImage {
        image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(lado, lado, |x, y| {
            let (i, j) = (x * 8 / lado, y * 8 / lado);
            let mut n = (i + j * 8 + semente * 64).wrapping_mul(0x9e37_79b1);
            n = (n ^ (n >> 15)).wrapping_mul(0x85eb_ca77);
            let v = (n >> 24) as u8;
            image::Rgb([v, v.wrapping_add(semente as u8 * 20), 128])
        }))
    }

    fn linha(assinatura: &str, l: u32, a: u32) -> LinhaCapa {
        LinhaCapa {
            assinatura: assinatura.into(),
            largura: l,
            altura: a,
        }
    }

    fn faixa(id: i64, artista: &str, album: &str, capa: &str) -> LinhaColecao {
        LinhaColecao {
            id,
            caminho: format!("D:/m/{artista}/{album}/{id}.flac"),
            titulo: format!("T{id}"),
            artistas: format!(";{artista};"),
            album: album.into(),
            chave_album: album.into(),
            faixa: id as u32,
            duracao_ms: 200_000 + id as u64 * 5_000,
            capa: (!capa.is_empty()).then(|| capa.to_owned()),
            ..Default::default()
        }
    }

    fn montar(v: Vec<LinhaColecao>) -> Colecao {
        Colecao::montar(v, &[], &[], &[])
    }

    #[test]
    fn a_mesma_capa_em_outro_tamanho_se_parece_e_outra_nao() {
        let a = Assinatura::de(&figura(1, 1200));
        let b = Assinatura::de(&figura(1, 300));
        assert!(a.parecida(&b));
        assert!(!a.parecida(&Assinatura::de(&figura(2, 300))));
        assert_eq!(Assinatura::ler(&a.texto()), Some(a));
        assert_eq!(Assinatura::ler("-"), None);
        let lisa = |c| {
            Assinatura::de(&image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
                50,
                50,
                image::Rgb([c; 3]),
            )))
        };
        assert!(!lisa(0).parecida(&lisa(255)), "preta e branca não são a mesma");
    }

    #[test]
    fn a_mesma_capa_em_arquivos_diferentes_vale_como_uma() {
        let s = |l| Assinatura::de(&figura(1, l)).texto();
        let caps = HashMap::from([
            ("a".to_owned(), linha(&s(300), 300, 300)),
            ("b".to_owned(), linha(&s(600), 600, 600)),
            ("c".to_owned(), linha(&s(500), 500, 500)),
        ]);
        let mut c = montar(vec![
            faixa(1, "X", "D", "a"),
            faixa(2, "X", "D", "b"),
            faixa(3, "X", "D", "c"),
        ]);
        let (vistas, duvidas) = c.acertar_capas(Imagens::novas(&caps), &HashMap::new());
        assert_eq!(c.albuns[0].capa.as_deref(), Some("b"), "a maior");
        assert!(duvidas.is_empty());
        assert_eq!(vistas.len(), 2, "as outras faixas mostram a mesma");
    }

    /// O caso do Clancy: três faixas, cada uma com a imagem de outra coisa.
    #[test]
    fn sem_acordo_mostra_uma_e_pede_a_oficial_que_depois_vale_para_todas() {
        let faixas = || {
            vec![
                faixa(1, "twenty one pilots", "Clancy", "encarte"),
                faixa(2, "twenty one pilots", "Clancy", "pop"),
                faixa(3, "twenty one pilots", "Clancy", "rock"),
            ]
        };
        let caps = HashMap::from([
            ("encarte".to_owned(), linha("-", 809, 1200)),
            ("pop".to_owned(), linha("-", 500, 500)),
            ("rock".to_owned(), linha("-", 500, 500)),
        ]);
        let mut c = montar(faixas());
        assert!(c.albuns[0].capa.is_some(), "no celular, sem saber das imagens");
        let (vistas, duvidas) = c.acertar_capas(Imagens::novas(&caps), &HashMap::new());
        assert_eq!(c.albuns[0].capa.as_deref(), Some("pop"), "a primeira que parece capa");
        assert_eq!((vistas.len(), duvidas), (0, vec![0]));

        let mut g = HashMap::from([(
            "Clancy".to_owned(),
            CapaDoAlbum {
                online: "oficial".into(),
                ..Default::default()
            },
        )]);
        let mut c = montar(faixas());
        let (vistas, duvidas) = c.acertar_capas(Imagens::novas(&caps), &g);
        assert_eq!(c.albuns[0].capa.as_deref(), Some("oficial"));
        assert!(duvidas.is_empty() && vistas.len() == 3 && c.faixas.iter().all(|f| f.capa == c.albuns[0].capa));

        g.get_mut("Clancy").unwrap().escolhida = "minha".into();
        let mut c = montar(faixas());
        c.acertar_capas(Imagens::novas(&caps), &g);
        assert_eq!(c.albuns[0].capa.as_deref(), Some("minha"));
    }

    #[test]
    fn a_capa_certa_das_faixas_vence_a_da_internet_e_a_que_falta_e_completada() {
        let g = HashMap::from([(
            "D".to_owned(),
            CapaDoAlbum {
                online: "oficial".into(),
                ..Default::default()
            },
        )]);
        let mut c = montar(vec![
            faixa(1, "X", "D", "a"),
            faixa(2, "X", "D", "a"),
            faixa(3, "X", "D", ""),
        ]);
        let (vistas, _) = c.acertar_capas(Imagens::default(), &g);
        assert_eq!(c.albuns[0].capa.as_deref(), Some("a"));
        assert_eq!(vistas, HashMap::from([(3, "a".to_owned())]));
    }

    #[test]
    fn coletanea_nao_ganha_a_capa_de_uma_faixa_nem_perde_as_de_cada_uma() {
        let v = || {
            vec![
                faixa(1, "Thundercat", "Caixas", ""),
                faixa(2, "Can", "Caixas", "can"),
                faixa(3, "Tom Waits", "Caixas", "waits"),
            ]
        };
        let mut c = montar(v());
        assert_eq!(c.albuns[0].capa, None);
        let (vistas, _) = c.acertar_capas(Imagens::default(), &HashMap::new());
        assert!(c.albuns[0].capa.is_none() && vistas.is_empty());
        // com a oficial, só a faixa sem capa a mostra
        let g = HashMap::from([(
            "Caixas".to_owned(),
            CapaDoAlbum {
                online: "of".into(),
                ..Default::default()
            },
        )]);
        let mut c = montar(v());
        let (vistas, _) = c.acertar_capas(Imagens::default(), &g);
        assert_eq!(c.albuns[0].capa.as_deref(), Some("of"));
        assert_eq!(vistas, HashMap::from([(1, "of".to_owned())]));
    }

    #[test]
    fn a_mesma_imagem_em_discos_de_artistas_diferentes_e_suspeita() {
        let mut c = montar(vec![
            faixa(1, "Um", "Azul", "site"),
            faixa(2, "Outro", "Verde", "site"),
            faixa(3, "Dupla", "Mar", "mar"),
            faixa(4, "Dupla & Trio", "Mar (Deluxe)", "mar"),
        ]);
        let (_, duvidas) = c.acertar_capas(Imagens::default(), &HashMap::new());
        let nomes: Vec<&str> = duvidas.iter().map(|&i| c.albuns[i].titulo.as_str()).collect();
        assert_eq!(nomes, ["Azul", "Verde"]);
        assert!(
            c.albuns.iter().all(|a| a.capa.is_some()),
            "sem a oficial, fica a que há"
        );
    }
}
