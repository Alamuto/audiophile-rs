//! Listas inteligentes: regras sobre os campos da faixa, calculadas na hora sobre a coleção em memória.
//!
//! Cobre o que o Dopamine faz nas suas (`.dsmart`): casar todas ou qualquer regra, os mesmos campos e
//! operadores, limite por faixas, minutos ou tamanho e ordem aleatória. Acrescenta campos que o
//! Audiophile já tem (qualidade, data de inclusão, última vez tocada) e a ordem por qualquer coluna.
//! As regras ficam em JSON na coluna `playlists.regras`.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::colecao::Faixa;
use core_store::dobrar;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Campo {
    Titulo,
    Artista,
    ArtistaAlbum,
    Album,
    Genero,
    Ano,
    Nota,
    Amada,
    TocadaVezes,
    /// dias desde a última vez tocada
    TocadaEm,
    /// dias desde que entrou na coleção
    AdicionadaEm,
    /// segundos
    Duracao,
    Formato,
    Bits,
    /// kHz
    Taxa,
    Kbps,
    Caminho,
}

impl Campo {
    pub const TODOS: [Campo; 17] = [
        Campo::Titulo,
        Campo::Artista,
        Campo::ArtistaAlbum,
        Campo::Album,
        Campo::Genero,
        Campo::Ano,
        Campo::Nota,
        Campo::Amada,
        Campo::TocadaVezes,
        Campo::TocadaEm,
        Campo::AdicionadaEm,
        Campo::Duracao,
        Campo::Formato,
        Campo::Bits,
        Campo::Taxa,
        Campo::Kbps,
        Campo::Caminho,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Campo::Titulo => i18n::tr!("Título"),
            Campo::Artista => i18n::tr!("Artista"),
            Campo::ArtistaAlbum => i18n::tr!("Artista do álbum"),
            Campo::Album => i18n::tr!("Álbum"),
            Campo::Genero => i18n::tr!("Gênero"),
            Campo::Ano => i18n::tr!("Ano"),
            Campo::Nota => i18n::tr!("Estrelas"),
            Campo::Amada => i18n::tr!("Amei"),
            Campo::TocadaVezes => i18n::tr!("Vezes tocada"),
            Campo::TocadaEm => i18n::tr!("Tocada pela última vez"),
            Campo::AdicionadaEm => i18n::tr!("Adicionada"),
            Campo::Duracao => i18n::tr!("Duração"),
            Campo::Formato => i18n::tr!("Formato"),
            Campo::Bits => i18n::tr!("Bits"),
            Campo::Taxa => i18n::tr!("Taxa (kHz)"),
            Campo::Kbps => i18n::tr!("Kbps"),
            Campo::Caminho => i18n::tr!("Caminho"),
        }
    }

    /// Campo de número (os operadores de comparação valem), de data (em dias) ou de texto.
    pub fn tipo(self) -> TipoCampo {
        match self {
            Campo::Ano
            | Campo::Nota
            | Campo::TocadaVezes
            | Campo::Duracao
            | Campo::Bits
            | Campo::Taxa
            | Campo::Kbps => TipoCampo::Numero,
            Campo::TocadaEm | Campo::AdicionadaEm => TipoCampo::Dias,
            Campo::Amada => TipoCampo::SimNao,
            _ => TipoCampo::Texto,
        }
    }

    /// Operadores que fazem sentido para o campo (a interface oferece só estes).
    pub fn operadores(self) -> &'static [Op] {
        match self.tipo() {
            TipoCampo::Texto => &[
                Op::Contem,
                Op::NaoContem,
                Op::E,
                Op::NaoE,
                Op::ComecaCom,
                Op::TerminaCom,
            ],
            TipoCampo::Numero => &[Op::E, Op::NaoE, Op::Maior, Op::Menor],
            TipoCampo::Dias => &[Op::NosUltimos, Op::NaoNosUltimos],
            TipoCampo::SimNao => &[Op::E],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoCampo {
    Texto,
    Numero,
    Dias,
    SimNao,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Contem,
    NaoContem,
    E,
    NaoE,
    ComecaCom,
    TerminaCom,
    Maior,
    Menor,
    NosUltimos,
    NaoNosUltimos,
}

impl Op {
    pub fn nome(self) -> &'static str {
        match self {
            Op::Contem => i18n::tr!("contém"),
            Op::NaoContem => i18n::tr!("não contém"),
            Op::E => i18n::tr!("é"),
            Op::NaoE => i18n::tr!("não é"),
            Op::ComecaCom => i18n::tr!("começa com"),
            Op::TerminaCom => i18n::tr!("termina com"),
            Op::Maior => i18n::tr!("maior que"),
            Op::Menor => i18n::tr!("menor que"),
            Op::NosUltimos => i18n::tr!("nos últimos (dias)"),
            Op::NaoNosUltimos => i18n::tr!("não nos últimos (dias)"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Regra {
    pub campo: Campo,
    pub op: Op,
    pub valor: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Medida {
    Faixas,
    Minutos,
    Megabytes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limite {
    pub quanto: u64,
    pub medida: Medida,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ordem {
    Aleatoria,
    Titulo,
    Artista,
    Album,
    Ano,
    AdicionadaEm,
    TocadaVezes,
    TocadaEm,
    Nota,
    Duracao,
}

impl Ordem {
    pub const TODAS: [Ordem; 10] = [
        Ordem::Aleatoria,
        Ordem::Titulo,
        Ordem::Artista,
        Ordem::Album,
        Ordem::Ano,
        Ordem::AdicionadaEm,
        Ordem::TocadaVezes,
        Ordem::TocadaEm,
        Ordem::Nota,
        Ordem::Duracao,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Ordem::Aleatoria => i18n::tr!("Aleatória"),
            Ordem::Titulo => i18n::tr!("Título"),
            Ordem::Artista => i18n::tr!("Artista"),
            Ordem::Album => i18n::tr!("Álbum"),
            Ordem::Ano => i18n::tr!("Ano"),
            Ordem::AdicionadaEm => i18n::tr!("Adicionada"),
            Ordem::TocadaVezes => i18n::tr!("Vezes tocada"),
            Ordem::TocadaEm => i18n::tr!("Tocada pela última vez"),
            Ordem::Nota => i18n::tr!("Estrelas"),
            Ordem::Duracao => i18n::tr!("Duração"),
        }
    }
}

/// Uma lista inteligente inteira.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Regras {
    /// `true`: a faixa precisa casar todas as regras; `false`: qualquer uma.
    pub todas: bool,
    pub regras: Vec<Regra>,
    pub limite: Option<Limite>,
    pub ordem: Ordem,
    pub decrescente: bool,
}

impl Default for Regras {
    fn default() -> Self {
        Self {
            todas: true,
            regras: vec![Regra {
                campo: Campo::Nota,
                op: Op::Maior,
                valor: "3".into(),
            }],
            limite: None,
            ordem: Ordem::Artista,
            decrescente: false,
        }
    }
}

impl Regras {
    pub fn de_json(s: &str) -> Option<Self> {
        serde_json::from_str(s).ok()
    }

    pub fn para_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// R7.9, playlist dinâmica a partir de filtros: estas regras mais "`campo` é `valor`". Só quando
    /// dá para somar sem mudar o sentido: "todas" (ou uma regra só, que vira "todas"). Com "qualquer
    /// uma" e duas ou mais regras, `None` (precisaria de grupos de regras).
    pub fn com_filtro(&self, campo: Campo, valor: &str) -> Option<Regras> {
        if !self.todas && self.regras.len() > 1 {
            return None;
        }
        let mut r = self.clone();
        r.todas = true;
        let nova = Regra {
            campo,
            op: Op::E,
            valor: valor.to_owned(),
        };
        if !r.regras.contains(&nova) {
            r.regras.push(nova);
        }
        Some(r)
    }

    /// Modelos prontos oferecidos ao criar uma lista.
    pub fn modelos() -> Vec<(&'static str, Regras)> {
        let r = |campo, op, valor: &str| Regra {
            campo,
            op,
            valor: valor.into(),
        };
        vec![
            (
                "Mais tocadas",
                Regras {
                    todas: true,
                    regras: vec![r(Campo::TocadaVezes, Op::Maior, "0")],
                    limite: Some(Limite {
                        quanto: 100,
                        medida: Medida::Faixas,
                    }),
                    ordem: Ordem::TocadaVezes,
                    decrescente: true,
                },
            ),
            (
                "Amei",
                Regras {
                    todas: true,
                    regras: vec![r(Campo::Amada, Op::E, "sim")],
                    limite: None,
                    ordem: Ordem::Artista,
                    decrescente: false,
                },
            ),
            (
                "Adicionadas nos últimos 30 dias",
                Regras {
                    todas: true,
                    regras: vec![r(Campo::AdicionadaEm, Op::NosUltimos, "30")],
                    limite: None,
                    ordem: Ordem::AdicionadaEm,
                    decrescente: true,
                },
            ),
            (
                "Quatro estrelas ou mais",
                Regras {
                    todas: true,
                    regras: vec![r(Campo::Nota, Op::Maior, "3")],
                    limite: None,
                    ordem: Ordem::Aleatoria,
                    decrescente: false,
                },
            ),
            (
                "Esquecidas (não tocadas há 6 meses)",
                Regras {
                    todas: true,
                    regras: vec![
                        r(Campo::TocadaVezes, Op::Maior, "0"),
                        r(Campo::TocadaEm, Op::NaoNosUltimos, "180"),
                    ],
                    limite: Some(Limite {
                        quanto: 120,
                        medida: Medida::Minutos,
                    }),
                    ordem: Ordem::Aleatoria,
                    decrescente: false,
                },
            ),
            (
                "Hi-Res",
                Regras {
                    todas: false,
                    regras: vec![r(Campo::Bits, Op::Maior, "16"), r(Campo::Taxa, Op::Maior, "48")],
                    limite: None,
                    ordem: Ordem::Artista,
                    decrescente: false,
                },
            ),
        ]
    }
}

fn texto_do_campo(f: &Faixa, c: Campo) -> Vec<String> {
    match c {
        Campo::Titulo => vec![f.titulo_ou_arquivo().to_owned()],
        Campo::Artista => f.artistas.clone(),
        Campo::ArtistaAlbum => f.artistas_album.clone(),
        Campo::Album => vec![f.album.clone()],
        Campo::Genero => f.generos.clone(),
        Campo::Formato => vec![f.formato.clone()],
        Campo::Caminho => vec![f.caminho.clone()],
        _ => Vec::new(),
    }
}

fn numero_do_campo(f: &Faixa, c: Campo, agora_s: i64) -> f64 {
    let dias = |t: i64| {
        if t <= 0 {
            f64::INFINITY
        } else {
            // as datas do banco vêm em segundos ou nanossegundos, conforme a origem
            let s = if t > 100_000_000_000 { t / 1_000_000_000 } else { t };
            ((agora_s - s).max(0) as f64) / 86_400.0
        }
    };
    match c {
        Campo::Ano => f64::from(f.ano),
        Campo::Nota => f64::from(f.nota),
        Campo::Amada => f64::from(u8::from(f.amada)),
        Campo::TocadaVezes => f64::from(f.tocada_vezes),
        Campo::TocadaEm => dias(f.tocada_em),
        Campo::AdicionadaEm => dias(f.adicionada_em),
        Campo::Duracao => f.duracao_ms as f64 / 1000.0,
        Campo::Bits => f64::from(f.bits),
        Campo::Taxa => f64::from(f.taxa) / 1000.0,
        Campo::Kbps => f64::from(f.kbps),
        _ => 0.0,
    }
}

fn sim(s: &str) -> bool {
    matches!(dobrar(s.trim()).as_str(), "sim" | "s" | "1" | "true" | "yes")
}

impl Regra {
    pub fn casa(&self, f: &Faixa, agora_s: i64) -> bool {
        match self.campo.tipo() {
            TipoCampo::Texto => {
                let v = dobrar(self.valor.trim());
                let textos: Vec<String> = texto_do_campo(f, self.campo).iter().map(|t| dobrar(t)).collect();
                let algum = |p: &dyn Fn(&str) -> bool| textos.iter().any(|t| p(t));
                match self.op {
                    Op::Contem => algum(&|t| t.contains(&v)),
                    Op::NaoContem => !algum(&|t| t.contains(&v)),
                    Op::E => algum(&|t| t == v),
                    Op::NaoE => !algum(&|t| t == v),
                    Op::ComecaCom => algum(&|t| t.starts_with(&v)),
                    Op::TerminaCom => algum(&|t| t.ends_with(&v)),
                    _ => false,
                }
            }
            TipoCampo::SimNao => f.amada == sim(&self.valor),
            TipoCampo::Numero | TipoCampo::Dias => {
                let Ok(v) = self.valor.trim().replace(',', ".").parse::<f64>() else {
                    return false;
                };
                let x = numero_do_campo(f, self.campo, agora_s);
                match self.op {
                    Op::E => (x - v).abs() < 1e-9,
                    Op::NaoE => (x - v).abs() >= 1e-9,
                    Op::Maior => x > v,
                    Op::Menor => x < v,
                    Op::NosUltimos => x <= v,
                    Op::NaoNosUltimos => x > v,
                    _ => false,
                }
            }
        }
    }
}

/// Um gerador simples e determinístico por semente (a ordem aleatória muda só quando a lista é
/// recalculada com outra semente, para a lista não embaralhar a cada quadro).
fn misturar(v: &mut [usize], semente: u64) {
    let mut x = semente | 1;
    for i in (1..v.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.swap(i, (x % (i as u64 + 1)) as usize);
    }
}

/// Índices (em `faixas`) da lista, na ordem e dentro do limite. `tamanho` dá o tamanho em bytes de
/// uma faixa (para o limite em megabytes); sem ele, estima pela taxa de bits.
pub fn avaliar(r: &Regras, faixas: &[Faixa], agora_s: i64, semente: u64) -> Vec<usize> {
    let mut v: Vec<usize> = (0..faixas.len())
        .filter(|&i| {
            let f = &faixas[i];
            if r.regras.is_empty() {
                return true;
            }
            if r.todas {
                r.regras.iter().all(|x| x.casa(f, agora_s))
            } else {
                r.regras.iter().any(|x| x.casa(f, agora_s))
            }
        })
        .collect();
    let chave_texto = |f: &Faixa, o: Ordem| -> String {
        match o {
            Ordem::Titulo => dobrar(f.titulo_ou_arquivo()),
            Ordem::Artista => dobrar(f.artistas.first().map_or("", String::as_str)),
            Ordem::Album => dobrar(&f.album),
            _ => String::new(),
        }
    };
    match r.ordem {
        Ordem::Aleatoria => misturar(&mut v, semente),
        o => {
            v.sort_by(|&a, &b| {
                let (fa, fb) = (&faixas[a], &faixas[b]);
                let c = match o {
                    Ordem::Titulo | Ordem::Artista | Ordem::Album => chave_texto(fa, o).cmp(&chave_texto(fb, o)),
                    Ordem::Ano => fa.ano.cmp(&fb.ano),
                    Ordem::AdicionadaEm => fa.adicionada_em.cmp(&fb.adicionada_em),
                    Ordem::TocadaVezes => fa.tocada_vezes.cmp(&fb.tocada_vezes),
                    Ordem::TocadaEm => fa.tocada_em.cmp(&fb.tocada_em),
                    Ordem::Nota => fa.nota.cmp(&fb.nota),
                    Ordem::Duracao => fa.duracao_ms.cmp(&fb.duracao_ms),
                    Ordem::Aleatoria => Ordering::Equal,
                };
                let c = if r.decrescente { c.reverse() } else { c };
                // desempate estável: álbum, disco, número
                c.then_with(|| fa.album_idx.cmp(&fb.album_idx))
                    .then_with(|| (fa.disco, fa.numero).cmp(&(fb.disco, fb.numero)))
            });
        }
    }
    if let Some(l) = r.limite {
        let mut soma = 0u64;
        let mut n = 0;
        for &i in &v {
            let f = &faixas[i];
            let custo = match l.medida {
                Medida::Faixas => 1,
                Medida::Minutos => f.duracao_ms / 60_000,
                Medida::Megabytes => f.duracao_ms / 1000 * u64::from(f.kbps.max(1)) / 8 / 1000,
            };
            if n > 0 && soma + custo > l.quanto {
                break;
            }
            soma += custo;
            n += 1;
            if l.medida == Medida::Faixas && n as u64 >= l.quanto {
                break;
            }
        }
        v.truncate(n);
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn filtro_soma_regra_so_quando_cabe() {
        let amei = Regras {
            todas: false,
            regras: vec![Regra {
                campo: Campo::Amada,
                op: Op::E,
                valor: "sim".into(),
            }],
            ..Regras::default()
        };
        let r = amei.com_filtro(Campo::Artista, "Angra").unwrap();
        assert!(r.todas);
        assert_eq!(r.regras.len(), 2);
        assert_eq!(r.regras[1].op, Op::E);
        // repetir o mesmo filtro não duplica
        assert_eq!(r.com_filtro(Campo::Artista, "Angra").unwrap().regras.len(), 2);
        let ou = Regras {
            todas: false,
            regras: vec![r.regras[0].clone(), r.regras[1].clone()],
            ..Regras::default()
        };
        assert!(ou.com_filtro(Campo::Genero, "Metal").is_none());
    }

    fn f(titulo: &str, artista: &str, nota: u32, vezes: u32, bits: u32) -> Faixa {
        Faixa {
            titulo: titulo.into(),
            artistas: vec![artista.into()],
            nota,
            tocada_vezes: vezes,
            bits,
            taxa: 44_100,
            duracao_ms: 180_000,
            kbps: 900,
            ..Default::default()
        }
    }

    fn colecao() -> Vec<Faixa> {
        vec![
            f("Águas de Março", "Elis Regina", 5, 10, 24),
            f("Airbag", "Radiohead", 3, 2, 16),
            f("Karma Police", "Radiohead", 4, 7, 16),
            f("Teo", "Miles Davis", 0, 0, 24),
        ]
    }

    #[test]
    fn todas_ou_qualquer_regra_sem_acento() {
        let c = colecao();
        let mut r = Regras {
            todas: true,
            regras: vec![
                Regra {
                    campo: Campo::Artista,
                    op: Op::E,
                    valor: "radiohead".into(),
                },
                Regra {
                    campo: Campo::Nota,
                    op: Op::Maior,
                    valor: "3".into(),
                },
            ],
            limite: None,
            ordem: Ordem::Titulo,
            decrescente: false,
        };
        assert_eq!(avaliar(&r, &c, 0, 1), vec![2]);
        r.todas = false;
        // por título, sem acento: "aguas" vem antes de "airbag"
        assert_eq!(avaliar(&r, &c, 0, 1), vec![0, 1, 2]);
        // "aguas" casa "Águas"
        let r = Regras {
            regras: vec![Regra {
                campo: Campo::Titulo,
                op: Op::ComecaCom,
                valor: "aguas".into(),
            }],
            ..r
        };
        assert_eq!(avaliar(&r, &c, 0, 1), vec![0]);
    }

    #[test]
    fn ordem_e_limites() {
        let c = colecao();
        let (_, mais) = Regras::modelos().into_iter().next().unwrap();
        assert_eq!(avaliar(&mais, &c, 0, 1), vec![0, 2, 1]);
        let r = Regras {
            limite: Some(Limite {
                quanto: 2,
                medida: Medida::Faixas,
            }),
            ..mais.clone()
        };
        assert_eq!(avaliar(&r, &c, 0, 1), vec![0, 2]);
        // 3 min cada: 7 minutos cabem duas
        let r = Regras {
            limite: Some(Limite {
                quanto: 7,
                medida: Medida::Minutos,
            }),
            ..mais
        };
        assert_eq!(avaliar(&r, &c, 0, 1).len(), 2);
    }

    #[test]
    fn datas_em_dias_e_json_ida_e_volta() {
        let mut c = colecao();
        let agora = 1_000 * 86_400;
        c[0].adicionada_em = agora - 5 * 86_400;
        c[1].adicionada_em = (agora - 40 * 86_400) * 1_000_000_000; // em nanossegundos
        let r = Regras {
            regras: vec![Regra {
                campo: Campo::AdicionadaEm,
                op: Op::NosUltimos,
                valor: "30".into(),
            }],
            ..Regras::default()
        };
        assert_eq!(avaliar(&r, &c, agora, 1), vec![0]);
        let j = r.para_json();
        assert_eq!(Regras::de_json(&j), Some(r));
        // aleatória é determinística pela semente
        let a = Regras {
            regras: vec![],
            ordem: Ordem::Aleatoria,
            ..Regras::default()
        };
        assert_eq!(avaliar(&a, &c, 0, 7), avaliar(&a, &c, 0, 7));
        assert_eq!(avaliar(&a, &c, 0, 7).len(), 4);
    }
}
