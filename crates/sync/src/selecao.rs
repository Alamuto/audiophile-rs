//! O que vai para cada aparelho (R5.4): tudo, ou artistas, álbuns, playlists e as mais tocadas; um limite
//! de espaço; e a limpeza do que não toca no aparelho há meses (desligada por padrão).
//!
//! As opções se somam. Umas levam o **álbum inteiro** (artistas, álbuns, `playlists`, `mais_tocadas`, tudo);
//! as outras levam **só a música** (`musicas`, `playlists_musicas`, `curtidas`, `mais_musicas`, `pedidos`), e
//! aí o álbum vai **parcial**: as músicas escolhidas, as letras delas, a capa e os outros arquivos da pasta,
//! menos as listas `.m3u` (apontariam para faixas que não foram).
//!
//! `mais_tocadas` sempre contou **álbuns** e continua assim (o que já está salvo não muda de sentido);
//! "as N músicas mais tocadas" é `mais_musicas`.
//!
//! Com limite de espaço entra primeiro o que foi marcado música por música; depois o resto escolhido à mão
//! (álbuns, artistas, playlists, pedidos do celular); depois as mais tocadas; depois as curtidas (2.0); depois o
//! resto (com "tudo"). Cada grupo vai do mais tocado para o menos; o que não cabe fica de fora e é contado.
//!
//! A escolha é uma só por aparelho, guardada no PC e editada pelos dois lados. Quem grava diz de qual escolha
//! partiu; se ela mudou no meio, [`Selecao::juntar`] soma as duas edições e quem edita confere de novo.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::manifesto::Achado;

/// Músicas marcadas uma a uma, no máximo (mais que isso é caso de álbum, artista ou playlist).
pub const MAX_MUSICAS: usize = 20_000;

/// A escolha guardada de um aparelho (`aparelhos.selecao`). Campos que faltam valem o padrão.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Selecao {
    /// Tudo dos prontos (o comportamento do Syncthing). Com `false`, só o escolhido abaixo.
    pub tudo: bool,
    /// Artistas: a pasta de primeiro nível dos prontos (sem diferença de maiúsculas).
    pub artistas: Vec<String>,
    /// Álbuns: a pasta relativa aos prontos, com `/`.
    pub albuns: Vec<String>,
    /// Playlists, com os álbuns inteiros das faixas delas: o nome em `Playlists/` (sem a extensão).
    pub playlists: Vec<String>,
    /// Os N **álbuns** mais tocados (no PC e neste aparelho). 0: nenhum.
    pub mais_tocadas: u32,
    /// Limite de espaço em MB. 0: sem limite.
    pub limite_mb: u64,
    /// Tira o que não toca no aparelho há N meses (só o que veio por "tudo"). 0: desligada.
    pub limpeza_meses: u32,
    /// Músicas uma a uma: o arquivo relativo aos prontos, com `/`. Comparado sem a extensão e sem diferença
    /// de maiúsculas ([`chave_musica`]): a música convertida de novo continua escolhida.
    pub musicas: Vec<String>,
    /// Playlists, só com as músicas delas.
    pub playlists_musicas: Vec<String>,
    /// As N **músicas** mais tocadas (no PC e neste aparelho). 0: nenhuma.
    pub mais_musicas: u32,
    /// As curtidas (o "amei" do PC, que já soma as amadas do celular).
    pub curtidas: bool,
    /// O que foi pedido pelo celular.
    pub pedidos: bool,
}

impl Default for Selecao {
    fn default() -> Self {
        Selecao {
            tudo: true,
            artistas: Vec::new(),
            albuns: Vec::new(),
            playlists: Vec::new(),
            mais_tocadas: 0,
            limite_mb: 0,
            limpeza_meses: 0,
            musicas: Vec::new(),
            playlists_musicas: Vec::new(),
            mais_musicas: 0,
            curtidas: false,
            pedidos: false,
        }
    }
}

/// O caminho de uma música sem a extensão e em minúsculas: é assim que a escolha a reconhece. A letra
/// (`.lrc`) tem a mesma chave da música dela.
pub fn chave_musica(rel: &str) -> String {
    let (pasta, nome) = rel.rsplit_once('/').map_or(("", rel), |(p, n)| (p, n));
    let nome = nome.rsplit_once('.').map_or(nome, |(n, _)| n);
    if pasta.is_empty() {
        nome.to_lowercase()
    } else {
        format!("{}/{}", pasta.to_lowercase(), nome.to_lowercase())
    }
}

/// Três pontas para uma lista: o que o outro lado tem, mais o que eu pus, menos o que eu tirei.
fn juntar_lista(base: &[String], minha: &[String], deles: &[String]) -> Vec<String> {
    let chaves = |v: &[String]| -> HashSet<String> { v.iter().map(|x| x.to_lowercase()).collect() };
    let (b, m, d) = (chaves(base), chaves(minha), chaves(deles));
    let mut r: Vec<String> = deles
        .iter()
        .filter(|x| {
            let k = x.to_lowercase();
            m.contains(&k) || !b.contains(&k)
        })
        .cloned()
        .collect();
    r.extend(
        minha
            .iter()
            .filter(|x| {
                let k = x.to_lowercase();
                !b.contains(&k) && !d.contains(&k)
            })
            .cloned(),
    );
    r
}

impl Selecao {
    /// Lê o JSON guardado (nulo ou inválido: o padrão, tudo).
    pub fn de(v: &serde_json::Value) -> Selecao {
        if v.is_null() {
            return Selecao::default();
        }
        serde_json::from_value(v.clone()).unwrap_or_default()
    }

    pub fn para_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_default()
    }

    /// Limpa nomes vazios e repetidos e confere os limites. Erro com a mensagem para o aparelho.
    pub fn validar(mut self) -> Result<Selecao, String> {
        let limpar = |v: &mut Vec<String>| {
            for x in v.iter_mut() {
                *x = x.trim().replace('\\', "/").trim_matches('/').to_owned();
            }
            let mut vistos = HashSet::new();
            // ".." só como pasta: "...And Justice for All" é um nome como outro qualquer
            v.retain(|x| !x.is_empty() && !x.split('/').any(|p| p == "..") && vistos.insert(x.to_lowercase()));
        };
        limpar(&mut self.artistas);
        limpar(&mut self.albuns);
        limpar(&mut self.playlists);
        limpar(&mut self.musicas);
        limpar(&mut self.playlists_musicas);
        if self.artistas.len() + self.albuns.len() + self.playlists.len() + self.playlists_musicas.len() > 5000
            || self.musicas.len() > MAX_MUSICAS
        {
            return Err("escolha grande demais".into());
        }
        if self.mais_tocadas > 5000 || self.mais_musicas > 20_000 || self.limpeza_meses > 120 {
            return Err("número fora do intervalo".into());
        }
        Ok(self)
    }

    /// Nada escolhido: o aparelho não recebe nada (e o que já está nele fica).
    pub fn vazia(&self) -> bool {
        !self.tudo
            && self.artistas.is_empty()
            && self.albuns.is_empty()
            && self.playlists.is_empty()
            && self.mais_tocadas == 0
            && self.musicas.is_empty()
            && self.playlists_musicas.is_empty()
            && self.mais_musicas == 0
            && !self.curtidas
            && !self.pedidos
    }

    /// "Tudo" sem limite nem limpeza: vai tudo, sem precisar de estatísticas, playlists ou pedidos.
    pub fn tudo_mesmo(&self) -> bool {
        self.tudo && self.limite_mb == 0 && self.limpeza_meses == 0
    }

    /// Identifica esta escolha (o aparelho confirma o que sai **desta** escolha, não de outra).
    pub fn impressao(&self) -> String {
        blake3::hash(self.para_json().to_string().as_bytes()).to_hex()[..16].to_owned()
    }

    /// Junta duas edições que partiram da mesma escolha (`base`): nas listas somam-se as entradas e as saídas
    /// das duas; nos outros campos vale o que `minha` mudou e, no que ela não mudou, o que está em `deles`.
    pub fn juntar(base: &Selecao, minha: &Selecao, deles: &Selecao) -> Selecao {
        fn v<T: PartialEq + Copy>(b: T, m: T, d: T) -> T {
            if m != b { m } else { d }
        }
        Selecao {
            tudo: v(base.tudo, minha.tudo, deles.tudo),
            artistas: juntar_lista(&base.artistas, &minha.artistas, &deles.artistas),
            albuns: juntar_lista(&base.albuns, &minha.albuns, &deles.albuns),
            playlists: juntar_lista(&base.playlists, &minha.playlists, &deles.playlists),
            mais_tocadas: v(base.mais_tocadas, minha.mais_tocadas, deles.mais_tocadas),
            limite_mb: v(base.limite_mb, minha.limite_mb, deles.limite_mb),
            limpeza_meses: v(base.limpeza_meses, minha.limpeza_meses, deles.limpeza_meses),
            musicas: juntar_lista(&base.musicas, &minha.musicas, &deles.musicas),
            playlists_musicas: juntar_lista(
                &base.playlists_musicas,
                &minha.playlists_musicas,
                &deles.playlists_musicas,
            ),
            mais_musicas: v(base.mais_musicas, minha.mais_musicas, deles.mais_musicas),
            curtidas: v(base.curtidas, minha.curtidas, deles.curtidas),
            pedidos: v(base.pedidos, minha.pedidos, deles.pedidos),
        }
    }
}

/// O que a escolha precisa saber. Álbuns pela pasta (relativa aos prontos); músicas pela [`chave_musica`].
#[derive(Debug, Clone, Default)]
pub struct Contexto {
    /// Vezes tocadas (PC + este aparelho), por álbum e por música.
    pub vezes: HashMap<String, u64>,
    pub vezes_musica: HashMap<String, u64>,
    /// As mais ouvidas (R11.5): as vezes com peso, que cai com o tempo, em milésimos. Vazio: valem as vezes.
    pub pontos: HashMap<String, u64>,
    /// O que chegou dos pedidos marcados com "Baixar no celular também" (2.0): vale como escolhido à mão, com ou sem
    /// [`Selecao::pedidos`].
    pub pedidos_marcados: HashSet<String>,
    /// O que o aparelho já tem ([`chave_musica`]).
    pub no_aparelho: HashSet<String>,
    /// O que cabe no aparelho agora, além do limite da escolha.
    pub teto_bytes: Option<u64>,
    /// Última vez tocada **neste aparelho** (segundos).
    pub ultima_no_aparelho: HashMap<String, i64>,
    /// Quando chegou a este aparelho (segundos; o arquivo mais antigo).
    pub chegou: HashMap<String, i64>,
    /// Playlist (nome, sem diferença de maiúsculas) → pastas de álbum das faixas dela, e as faixas.
    pub playlists: HashMap<String, HashSet<String>>,
    pub playlists_musicas: HashMap<String, HashSet<String>>,
    pub curtidas: HashSet<String>,
    pub pedidos: HashSet<String>,
    pub agora: i64,
}

impl Contexto {
    /// Quanto uma música é ouvida, para pôr em ordem.
    pub fn pontos_de(&self, musica: &str) -> u64 {
        let m = if self.pontos.is_empty() {
            &self.vezes_musica
        } else {
            &self.pontos
        };
        m.get(musica).copied().unwrap_or(0)
    }
}

/// Um álbum dos prontos, como a escolha o vê.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlbumPronto {
    pub pasta: String,
    /// [`chave_musica`] e bytes de cada música (com a letra dela).
    pub musicas: Vec<(String, u64)>,
    /// Os outros arquivos da pasta (capa, encarte).
    pub resto: u64,
}

impl AlbumPronto {
    pub fn de(pasta: &str, arquivos: &[Achado]) -> Self {
        let mut a = AlbumPronto {
            pasta: pasta.to_owned(),
            ..Default::default()
        };
        let mut em: HashMap<String, usize> = HashMap::new();
        for x in arquivos.iter().filter(|x| e_audio(&x.rel)) {
            let k = chave_musica(&x.rel);
            match em.get(&k) {
                Some(i) => a.musicas[*i].1 += x.tamanho,
                None => {
                    em.insert(k.clone(), a.musicas.len());
                    a.musicas.push((k, x.tamanho));
                }
            }
        }
        for x in arquivos.iter().filter(|x| !e_audio(&x.rel)) {
            match em.get(&chave_musica(&x.rel)).filter(|_| ext(&x.rel) == "lrc") {
                Some(i) => a.musicas[*i].1 += x.tamanho,
                None => a.resto += x.tamanho,
            }
        }
        a
    }

    pub fn bytes(&self) -> u64 {
        self.resto + self.musicas.iter().map(|m| m.1).sum::<u64>()
    }
}

fn ext(rel: &str) -> String {
    rel.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default()
}

pub fn e_audio(rel: &str) -> bool {
    crate::manifesto::AUDIO.contains(&ext(rel).as_str())
}

/// O resultado: o que vai, quanto ficou de fora e por quê.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Escolha {
    /// As pastas de álbum que vão (inteiras ou em parte).
    pub vao: HashSet<String>,
    /// Das que vão em parte, as músicas ([`chave_musica`]).
    pub parciais: HashMap<String, HashSet<String>>,
    /// Álbuns e músicas avulsas que não couberam no limite.
    pub fora_por_espaco: usize,
    pub musicas_fora_por_espaco: usize,
    pub fora_por_limpeza: usize,
    /// Músicas marcadas uma a uma que não estão mais nos prontos.
    pub nao_achadas: usize,
}

impl Escolha {
    /// Este arquivo de um álbum (caminho relativo aos prontos) vai?
    pub fn leva(&self, rel: &str) -> bool {
        let pasta = rel.rsplit_once('/').map_or("", |x| x.0);
        if !self.vao.contains(pasta) {
            return false;
        }
        let Some(musicas) = self.parciais.get(pasta) else {
            return true;
        };
        match ext(rel).as_str() {
            "m3u" | "m3u8" => false,
            "lrc" => musicas.contains(&chave_musica(rel)),
            _ if e_audio(rel) => musicas.contains(&chave_musica(rel)),
            _ => true,
        }
    }
}

fn artista_de(pasta: &str) -> String {
    pasta.split('/').next().unwrap_or("").to_lowercase()
}

/// Um candidato a ir: o álbum inteiro, ou uma música dele.
struct Candidato<'a> {
    /// 0 marcada música por música, 1 o resto à mão, 2 mais tocadas, 3 curtidas, 4 tudo.
    prioridade: u8,
    vezes: u64,
    nome: &'a str,
    album: usize,
    musica: Option<usize>,
}

/// Escolhe entre os álbuns dos prontos.
pub fn escolher(albuns: &[AlbumPronto], s: &Selecao, cx: &Contexto) -> Escolha {
    let min = |v: &[String]| -> HashSet<String> { v.iter().map(|a| a.to_lowercase()).collect() };
    let (artistas, albuns_sel) = (min(&s.artistas), min(&s.albuns));
    let a_dedo: HashSet<String> = s.musicas.iter().map(|m| chave_musica(m)).collect();
    let de_playlists: HashSet<String> = s
        .playlists
        .iter()
        .filter_map(|p| cx.playlists.get(&p.to_lowercase()))
        .flatten()
        .map(|p| p.to_lowercase())
        .collect();
    let musicas_de_playlists: HashSet<&str> = s
        .playlists_musicas
        .iter()
        .filter_map(|p| cx.playlists_musicas.get(&p.to_lowercase()))
        .flatten()
        .map(String::as_str)
        .collect();
    let vezes = |p: &str| cx.vezes.get(p).copied().unwrap_or(0);
    let vezes_m = |m: &str| cx.pontos_de(m);
    // os mais tocados: os N com mais vezes (pelo menos uma)
    // e a folga: o que o aparelho já tem só sai abaixo de 1,25 N, para uma música na beira da lista não ficar
    // entrando e saindo
    fn mais<'a>(mut v: Vec<(&'a str, u64)>, n: u32, tem: &HashSet<String>) -> HashSet<&'a str> {
        v.retain(|x| x.1 > 0);
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let n = n as usize;
        v.into_iter()
            .take(n + n / 4)
            .enumerate()
            .filter(|(i, x)| *i < n || tem.contains(x.0))
            .map(|(_, x)| x.0)
            .collect()
    }
    let mais_albuns = mais(
        albuns.iter().map(|a| (a.pasta.as_str(), vezes(&a.pasta))).collect(),
        s.mais_tocadas,
        &HashSet::new(),
    );
    let mais_musicas = if s.mais_musicas == 0 {
        HashSet::new()
    } else {
        mais(
            albuns
                .iter()
                .flat_map(|a| a.musicas.iter())
                .map(|(m, _)| (m.as_str(), vezes_m(m)))
                .collect(),
            s.mais_musicas,
            &cx.no_aparelho,
        )
    };
    let limite_limpeza = (s.limpeza_meses > 0).then(|| cx.agora - i64::from(s.limpeza_meses) * 30 * 86_400);

    let mut candidatos: Vec<Candidato> = Vec::new();
    let mut e = Escolha::default();
    let mut achadas = 0;
    for (i, a) in albuns.iter().enumerate() {
        for (j, (m, _)) in a.musicas.iter().enumerate() {
            let m = m.as_str();
            let prioridade = if a_dedo.contains(m) {
                achadas += 1;
                0
            } else if musicas_de_playlists.contains(m)
                || cx.pedidos_marcados.contains(m)
                || (s.pedidos && cx.pedidos.contains(m))
            {
                1
            } else if mais_musicas.contains(m) {
                2
            } else if s.curtidas && cx.curtidas.contains(m) {
                3
            } else {
                continue;
            };
            candidatos.push(Candidato {
                prioridade,
                vezes: vezes_m(m),
                nome: m,
                album: i,
                musica: Some(j),
            });
        }
        let pasta = a.pasta.as_str();
        let p = pasta.to_lowercase();
        let prioridade =
            if albuns_sel.contains(&p) || artistas.contains(&artista_de(pasta)) || de_playlists.contains(&p) {
                1
            } else if mais_albuns.contains(pasta) {
                2
            } else if s.tudo {
                // a limpeza só tira o que veio por "tudo", está no aparelho há mais que o prazo e não tocou
                // nele desde então
                if let Some(lim) = limite_limpeza {
                    let chegou = cx.chegou.get(pasta).copied();
                    let tocou = cx.ultima_no_aparelho.get(pasta).copied().unwrap_or(0);
                    if chegou.is_some_and(|c| c < lim) && tocou < lim {
                        e.fora_por_limpeza += 1;
                        continue;
                    }
                }
                4
            } else {
                continue;
            };
        candidatos.push(Candidato {
            prioridade,
            vezes: vezes(pasta),
            nome: pasta,
            album: i,
            musica: None,
        });
    }
    e.nao_achadas = a_dedo.len().saturating_sub(achadas);
    candidatos.sort_by(|a, b| {
        a.prioridade
            .cmp(&b.prioridade)
            .then(b.vezes.cmp(&a.vezes))
            .then(a.nome.cmp(b.nome))
    });
    let limite = match (s.limite_mb.saturating_mul(1024 * 1024), cx.teto_bytes) {
        (l, None) => l,
        (0, Some(t)) => t,
        (l, Some(t)) => l.min(t),
    };
    let mut usado = 0u64;
    // por álbum: as músicas que já entraram
    let mut levadas: Vec<HashSet<usize>> = vec![HashSet::new(); albuns.len()];
    for c in candidatos {
        let a = &albuns[c.album];
        let l = &mut levadas[c.album];
        let mut custo = if l.is_empty() { a.resto } else { 0 };
        custo += match c.musica {
            Some(j) => a.musicas[j].1,
            None => (0..a.musicas.len())
                .filter(|j| !l.contains(j))
                .map(|j| a.musicas[j].1)
                .sum(),
        };
        if limite > 0 && usado + custo > limite {
            match c.musica {
                Some(_) => e.musicas_fora_por_espaco += 1,
                None => e.fora_por_espaco += 1,
            }
            continue;
        }
        usado += custo;
        match c.musica {
            Some(j) => {
                l.insert(j);
            }
            None => l.extend(0..a.musicas.len()),
        }
    }
    for (a, l) in albuns.iter().zip(levadas) {
        if l.is_empty() {
            continue;
        }
        e.vao.insert(a.pasta.clone());
        if l.len() < a.musicas.len() {
            e.parciais
                .insert(a.pasta.clone(), l.into_iter().map(|j| a.musicas[j].0.clone()).collect());
        }
    }
    e
}

/// As faixas de uma playlist `.m3u`/`.m3u8` dos prontos: o caminho relativo aos prontos (as linhas são
/// relativas à pasta `Playlists/`, como a ponte grava, ou aos prontos).
fn faixas_da_playlist(texto: &str) -> impl Iterator<Item = String> {
    texto
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let l = l.replace('\\', "/");
            l.trim_start_matches("../").trim_start_matches("./").to_owned()
        })
}

/// As pastas de álbum das faixas de uma playlist dos prontos.
pub fn pastas_da_playlist(texto: &str) -> HashSet<String> {
    faixas_da_playlist(texto)
        .filter_map(|l| l.rsplit_once('/').map(|(pasta, _)| pasta.to_owned()))
        .collect()
}

/// As músicas ([`chave_musica`]) de uma playlist dos prontos.
pub fn musicas_da_playlist(texto: &str) -> HashSet<String> {
    faixas_da_playlist(texto).map(|l| chave_musica(&l)).collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    const MB: u64 = 1024 * 1024;

    fn albuns() -> Vec<AlbumPronto> {
        [
            ("Massive Attack/Mezzanine", 80),
            ("Massive Attack/Blue Lines", 60),
            ("Portishead/Dummy", 50),
            ("Tim Maia/Racional", 40),
            ("Clube da Esquina/Clube da Esquina 2", 90),
        ]
        .into_iter()
        .map(|(p, b)| AlbumPronto {
            pasta: p.to_owned(),
            musicas: vec![(format!("{}/01 x", p.to_lowercase()), b * MB)],
            resto: 0,
        })
        .collect()
    }

    fn vao(e: &Escolha) -> Vec<&str> {
        let mut v: Vec<&str> = e.vao.iter().map(String::as_str).collect();
        v.sort();
        v
    }

    #[test]
    fn padrao_e_tudo() {
        let e = escolher(&albuns(), &Selecao::default(), &Contexto::default());
        assert_eq!(e.vao.len(), 5);
        assert_eq!(Selecao::de(&serde_json::Value::Null), Selecao::default());
        assert_eq!(Selecao::de(&serde_json::json!({"limite_mb": 5})).limite_mb, 5);
        assert!(Selecao::de(&serde_json::json!({"limite_mb": 5})).tudo);
    }

    #[test]
    fn artista_album_playlist_e_mais_tocadas() {
        let mut cx = Contexto::default();
        cx.playlists.insert(
            "estrada".into(),
            pastas_da_playlist("#EXTM3U\n../Portishead/Dummy/01 Mysterons.opus\n"),
        );
        cx.vezes.insert("Tim Maia/Racional".into(), 9);
        cx.vezes.insert("Clube da Esquina/Clube da Esquina 2".into(), 3);
        let s = Selecao {
            tudo: false,
            artistas: vec!["massive attack".into()],
            playlists: vec!["Estrada".into()],
            mais_tocadas: 1,
            ..Default::default()
        };
        let e = escolher(&albuns(), &s, &cx);
        assert_eq!(
            vao(&e),
            [
                "Massive Attack/Blue Lines",
                "Massive Attack/Mezzanine",
                "Portishead/Dummy",
                "Tim Maia/Racional"
            ]
        );
        let s = Selecao {
            tudo: false,
            albuns: vec!["Portishead/Dummy/".into()],
            ..Default::default()
        }
        .validar()
        .unwrap();
        assert_eq!(vao(&escolher(&albuns(), &s, &cx)), ["Portishead/Dummy"]);
        let nada = Selecao {
            tudo: false,
            ..Default::default()
        };
        assert!(nada.vazia() && escolher(&albuns(), &nada, &cx).vao.is_empty());
    }

    #[test]
    fn limite_de_espaco_por_prioridade() {
        let mut cx = Contexto::default();
        cx.vezes.insert("Tim Maia/Racional".into(), 9);
        let s = Selecao {
            albuns: vec!["Clube da Esquina/Clube da Esquina 2".into()],
            mais_tocadas: 1,
            limite_mb: 200,
            ..Default::default()
        };
        // à mão (90) + mais tocada (40) + do resto, em ordem: Blue Lines (60) cabe, o resto não
        let e = escolher(&albuns(), &s, &cx);
        assert_eq!(
            vao(&e),
            [
                "Clube da Esquina/Clube da Esquina 2",
                "Massive Attack/Blue Lines",
                "Tim Maia/Racional"
            ]
        );
        assert_eq!(e.fora_por_espaco, 2);
    }

    #[test]
    fn limpeza_so_do_que_veio_por_tudo_e_nao_toca() {
        let dia = 86_400;
        let mut cx = Contexto {
            agora: 400 * dia,
            ..Default::default()
        };
        for a in albuns() {
            cx.chegou.insert(a.pasta, 10 * dia);
        }
        cx.ultima_no_aparelho.insert("Portishead/Dummy".into(), 390 * dia);
        cx.chegou.insert("Tim Maia/Racional".into(), 380 * dia); // chegou há pouco
        let s = Selecao {
            albuns: vec!["Massive Attack/Mezzanine".into()],
            limpeza_meses: 3,
            ..Default::default()
        };
        let e = escolher(&albuns(), &s, &cx);
        assert_eq!(
            vao(&e),
            ["Massive Attack/Mezzanine", "Portishead/Dummy", "Tim Maia/Racional"]
        );
        assert_eq!(e.fora_por_limpeza, 2);
        // desligada: nada sai
        let e = escolher(&albuns(), &Selecao::default(), &cx);
        assert_eq!((e.vao.len(), e.fora_por_limpeza), (5, 0));
    }

    #[test]
    fn validar_limpa_e_recusa() {
        let s = Selecao {
            artistas: vec![" A ".into(), "a".into(), "".into(), "../x".into()],
            ..Default::default()
        }
        .validar()
        .unwrap();
        assert_eq!(s.artistas, ["A"]);
        assert!(
            Selecao {
                limpeza_meses: 999,
                ..Default::default()
            }
            .validar()
            .is_err()
        );
    }

    /// Dois álbuns de três músicas (10 MB cada, mais 1 MB de capa).
    fn com_musicas() -> Vec<AlbumPronto> {
        ["A/Um", "B/Dois"]
            .iter()
            .map(|p| {
                let mut arqs: Vec<Achado> = ["01 a.opus", "02 b.opus", "03 c.opus", "cover.jpg"]
                    .iter()
                    .map(|n| Achado {
                        rel: format!("{p}/{n}"),
                        abs: Default::default(),
                        tamanho: if n.ends_with("opus") { 10 * MB } else { MB },
                        modificado: 0,
                    })
                    .collect();
                arqs.push(Achado {
                    rel: format!("{p}/01 a.lrc"),
                    abs: Default::default(),
                    tamanho: 100,
                    modificado: 0,
                });
                AlbumPronto::de(p, &arqs)
            })
            .collect()
    }

    fn so(f: impl FnOnce(&mut Selecao)) -> Selecao {
        let mut s = Selecao {
            tudo: false,
            ..Default::default()
        };
        f(&mut s);
        s
    }

    #[test]
    fn json_antigo_continua_valendo_igual() {
        // como a 1.0.10 gravava: sem os campos novos, e "mais_tocadas" são álbuns
        let v = serde_json::json!({"tudo": false, "artistas": ["A"], "albuns": [], "playlists": ["P"],
            "mais_tocadas": 1, "limite_mb": 0, "limpeza_meses": 0});
        let s = Selecao::de(&v);
        assert_eq!((s.mais_tocadas, s.mais_musicas), (1, 0));
        assert!(s.musicas.is_empty() && !s.curtidas && !s.pedidos);
        let mut cx = Contexto::default();
        cx.vezes.insert("B/Dois".into(), 3);
        cx.vezes_musica.insert("b/dois/01 a".into(), 3);
        let e = escolher(&com_musicas(), &s, &cx);
        assert_eq!(vao(&e), ["A/Um", "B/Dois"]);
        assert!(e.parciais.is_empty(), "o que já estava salvo leva álbuns inteiros");
        // e a versão antiga lê a nova (ignora o que não conhece)
        assert!(Selecao::de(&so(|s| s.curtidas = true).para_json()).curtidas);
    }

    #[test]
    fn musica_a_musica_leva_o_album_em_parte() {
        let s = so(|s| s.musicas = vec!["a/um/01 A.flac".into(), "A/Um/99 sumiu.opus".into()]);
        let e = escolher(&com_musicas(), &s, &Contexto::default());
        assert_eq!(vao(&e), ["A/Um"]);
        assert_eq!(e.nao_achadas, 1);
        // a música, a letra dela e a capa; não as outras, nem a lista da pasta
        assert!(e.leva("A/Um/01 a.opus") && e.leva("A/Um/01 a.lrc") && e.leva("A/Um/cover.jpg"));
        assert!(!e.leva("A/Um/02 b.opus") && !e.leva("A/Um/02 b.lrc") && !e.leva("A/Um/Um.m3u8"));
        assert!(!e.leva("B/Dois/01 a.opus"));
        // todas as músicas marcadas: é o álbum inteiro
        let s = so(|s| {
            s.musicas = ["01 a", "02 b", "03 c"]
                .iter()
                .map(|n| format!("A/Um/{n}.opus"))
                .collect()
        });
        let e = escolher(&com_musicas(), &s, &Contexto::default());
        assert!(e.parciais.is_empty() && e.leva("A/Um/Um.m3u8"));
    }

    #[test]
    fn as_opcoes_por_musica_se_somam_e_com_o_album_inteiro() {
        let mut cx = Contexto::default();
        cx.vezes_musica.insert("a/um/02 b".into(), 9);
        cx.vezes_musica.insert("b/dois/03 c".into(), 2);
        cx.curtidas.insert("b/dois/01 a".into());
        cx.pedidos.insert("b/dois/02 b".into());
        cx.playlists_musicas
            .insert("estrada".into(), musicas_da_playlist("#EXTM3U\n../A/Um/03 c.opus\n"));
        let musicas = |e: &Escolha, p: &str| -> Vec<String> {
            let mut v: Vec<String> = e.parciais.get(p).into_iter().flatten().cloned().collect();
            v.sort();
            v
        };
        let e = escolher(&com_musicas(), &so(|s| s.mais_musicas = 1), &cx);
        assert_eq!((vao(&e), musicas(&e, "A/Um")), (vec!["A/Um"], vec!["a/um/02 b".into()]));
        let s = so(|s| {
            s.mais_musicas = 1;
            s.curtidas = true;
            s.playlists_musicas = vec!["Estrada".into()];
        });
        let e = escolher(&com_musicas(), &s, &cx);
        assert_eq!(musicas(&e, "A/Um"), ["a/um/02 b", "a/um/03 c"]);
        assert_eq!(musicas(&e, "B/Dois"), ["b/dois/01 a"]);
        // com o artista marcado, o álbum vai inteiro
        let mut s2 = s.clone();
        s2.artistas = vec!["b".into()];
        s2.pedidos = true;
        let e = escolher(&com_musicas(), &s2, &cx);
        assert!(!e.parciais.contains_key("B/Dois") && e.leva("B/Dois/03 c.opus"));
        // "tudo" completa todos
        s2.tudo = true;
        assert!(escolher(&com_musicas(), &s2, &cx).parciais.is_empty());
    }

    #[test]
    fn mais_ouvidas_valem_pelo_peso_e_tem_folga_para_quem_ja_esta() {
        let mut cx = Contexto::default();
        for (m, n, p) in [
            ("a/um/01 a", 50, 1),
            ("a/um/02 b", 9, 90),
            ("a/um/03 c", 8, 80),
            ("b/dois/01 a", 7, 70),
            ("b/dois/02 b", 6, 60),
            ("b/dois/03 c", 5, 50),
        ] {
            cx.vezes_musica.insert(m.into(), n);
            cx.pontos.insert(m.into(), p);
        }
        let s = so(|s| s.mais_musicas = 4);
        // a mais tocada de sempre, que ninguém ouve há tempos, fica de fora
        let e = escolher(&com_musicas(), &s, &cx);
        assert!(!e.leva("A/Um/01 a.opus") && e.leva("A/Um/02 b.opus") && !e.leva("B/Dois/03 c.opus"));
        // a 5ª de 4 (1,25 N) fica se já está no aparelho; não estando, não entra
        cx.no_aparelho.insert("b/dois/03 c".into());
        assert!(escolher(&com_musicas(), &s, &cx).leva("B/Dois/03 c.opus"));
        // a 6ª já passou da folga
        cx.no_aparelho.insert("a/um/01 a".into());
        assert!(!escolher(&com_musicas(), &s, &cx).leva("A/Um/01 a.opus"));
    }

    #[test]
    fn no_aperto_a_mais_ouvida_vem_antes_da_curtida() {
        let mut cx = Contexto::default();
        cx.pontos.insert("a/um/02 b".into(), 9);
        cx.curtidas.insert("b/dois/01 a".into());
        let s = so(|s| {
            s.mais_musicas = 1;
            s.curtidas = true;
        });
        assert!(escolher(&com_musicas(), &s, &cx).leva("B/Dois/01 a.opus"));
        // só cabe uma no aparelho: o espaço livre dele limita mesmo sem limite na escolha
        cx.teto_bytes = Some(12 << 20);
        let e = escolher(&com_musicas(), &s, &cx);
        assert!(e.leva("A/Um/02 b.opus") && !e.leva("B/Dois/01 a.opus"));
        assert_eq!(e.musicas_fora_por_espaco, 1);
    }

    #[test]
    fn com_limite_a_musica_marcada_vem_antes() {
        let s = Selecao {
            musicas: vec!["B/Dois/02 b.opus".into()],
            limite_mb: 43,
            ..Default::default()
        };
        // primeiro B/Dois 02 (10 + 1 da capa); dos 32 que sobram, "tudo" leva o A/Um inteiro (31 e pouco) e o
        // resto do B/Dois (20) não cabe
        let e = escolher(&com_musicas(), &s, &Contexto::default());
        assert_eq!(vao(&e), ["A/Um", "B/Dois"]);
        assert_eq!((e.parciais["B/Dois"].len(), e.fora_por_espaco), (1, 1));
        let s = so(|s| {
            s.musicas = vec!["B/Dois/02 b.opus".into(), "A/Um/02 b.opus".into()];
            s.limite_mb = 12;
        });
        let e = escolher(&com_musicas(), &s, &Contexto::default());
        assert_eq!((e.vao.len(), e.musicas_fora_por_espaco), (1, 1));
    }

    #[test]
    fn duas_edicoes_se_juntam_sem_perder() {
        let base = so(|s| {
            s.artistas = vec!["A".into(), "B".into()];
            s.limite_mb = 10;
        });
        let mut celular = base.clone();
        celular.musicas = vec!["C/x/1.opus".into()];
        celular.artistas = vec!["A".into()]; // tirou o B
        let mut pc = base.clone();
        pc.artistas.push("D".into());
        pc.limite_mb = 20;
        let j = Selecao::juntar(&base, &celular, &pc);
        assert_eq!(j.artistas, ["A", "D"]);
        assert_eq!((j.musicas.len(), j.limite_mb), (1, 20));
        // o mesmo campo mudado dos dois lados: vale o de quem está gravando (e confere de novo)
        celular.limite_mb = 5;
        assert_eq!(Selecao::juntar(&base, &celular, &pc).limite_mb, 5);
        assert_ne!(base.impressao(), j.impressao());
    }

    #[test]
    fn nome_com_reticencias_nao_e_caminho_para_fora() {
        let s = so(|s| {
            s.albuns = vec!["Metallica/...And Justice for All".into(), "../fora".into()];
            s.musicas = vec!["A\\b\\Wait....opus".into()];
        })
        .validar()
        .unwrap();
        assert_eq!(s.albuns, ["Metallica/...And Justice for All"]);
        assert_eq!(s.musicas, ["A/b/Wait....opus"]);
    }
}
