//! Playlists que apontam para um arquivo que saiu da coleção: passam para a outra cópia da mesma música.
//!
//! - [`Banco::religar_playlists`] (no fim de cada varredura) é automático e só age com certeza: mesmo
//!   título, mesmo artista principal e duração a até 3 s, pelos dados guardados quando a faixa saiu
//!   (`faixas_saidas`).
//! - [`Banco::consertos_de_playlists`] sugere, para a pessoa confirmar, o que saiu antes de existir esse
//!   registro: só há o nome do arquivo.

use std::collections::{HashMap, HashSet};

use rusqlite::params;

use crate::texto::dobrar;
use crate::{Banco, Res, agora_s};

/// Diferença de duração em que duas cópias ainda são a mesma gravação.
pub(crate) const FOLGA_MS: i64 = 3000;

/// Uma troca sugerida numa playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conserto {
    pub playlist: i64,
    pub nome_playlist: String,
    pub posicao: i64,
    pub de: String,
    pub para: String,
    pub titulo: String,
    pub artista: String,
    pub album: String,
    /// Há músicas com este título de mais de um artista, ou de mais de uma gravação: confira.
    pub duvida: bool,
}

struct Candidata {
    caminho: String,
    titulo: String,
    artistas: String,
    album: String,
    duracao_ms: i64,
    qualidade: i64,
}

/// Só letras e números, sem acento nem caixa ("Weird Fishes_ Arpeggi" = "Weird Fishes/Arpeggi").
pub(crate) fn chave(s: &str) -> String {
    dobrar(s).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// O primeiro artista de ";A;;B;".
pub(crate) fn principal(artistas: &str) -> &str {
    artistas.split(';').find(|a| !a.trim().is_empty()).unwrap_or("").trim()
}

/// Os títulos que um nome de arquivo pode ter: "07 - Nude", "Radiohead - In Rainbows - 03 - Nude".
pub(crate) fn titulos_do_arquivo(caminho: &str) -> Vec<String> {
    let nome = caminho.rsplit(['/', '\\']).next().unwrap_or(caminho);
    let nome = nome.rsplit_once('.').map_or(nome, |(n, _)| n);
    let sem_numero = nome
        .trim_start_matches(|c: char| c.is_ascii_digit() || c == '-' || c == '.')
        .trim_start_matches([' ', '-', '.', '_']);
    let mut v = Vec::new();
    // "19 - Wave": o número é da faixa; "15 Step": é do título
    let partes: Vec<&str> = nome.split(" - ").collect();
    if partes.len() > 1 {
        let numero = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit() || c == '-' || c == '.');
        if let Some(i) = partes.iter().rposition(|p| numero(p.trim())) {
            v.push(partes[i + 1..].join(" - "));
        }
        v.push(partes[partes.len() - 1].to_owned());
    } else {
        v.push(nome.to_owned());
        v.push(sem_numero.to_owned());
    }
    let mut vistos = HashSet::new();
    v.into_iter()
        .map(|t| chave(&t))
        .filter(|t| !t.is_empty() && vistos.insert(t.clone()))
        .collect()
}

impl Banco {
    fn candidatas(&self) -> Res<HashMap<String, Vec<Candidata>>> {
        let mut st = self.conn.prepare(
            "SELECT caminho, titulo, artistas, album, duracao_ms, bits * 1000000 + taxa + kbps
               FROM faixas WHERE titulo <> '' AND leitura_ok <> 0 ORDER BY caminho",
        )?;
        let mut m: HashMap<String, Vec<Candidata>> = HashMap::new();
        for c in st.query_map([], |r| {
            Ok(Candidata {
                caminho: r.get(0)?,
                titulo: r.get(1)?,
                artistas: r.get(2)?,
                album: r.get(3)?,
                duracao_ms: r.get(4)?,
                qualidade: r.get(5)?,
            })
        })? {
            let c = c?;
            m.entry(chave(&c.titulo)).or_default().push(c);
        }
        Ok(m)
    }

    /// A entrada `posicao` passa a apontar para `para`; se a playlist já tem essa faixa, a morta sai.
    fn trocar_na_playlist(&self, playlist: i64, posicao: i64, de: &str, para: &str) -> Res<bool> {
        let ja: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM playlist_faixas WHERE playlist = ?1 AND caminho = ?2)",
            params![playlist, para],
            |r| r.get(0),
        )?;
        let n = if ja {
            self.conn.execute(
                "DELETE FROM playlist_faixas WHERE playlist = ?1 AND posicao = ?2 AND caminho = ?3",
                params![playlist, posicao, de],
            )?
        } else {
            self.conn.execute(
                "UPDATE playlist_faixas SET caminho = ?4 WHERE playlist = ?1 AND posicao = ?2 AND caminho = ?3",
                params![playlist, posicao, de, para],
            )?
        };
        if n > 0 {
            self.conn.execute(
                "UPDATE playlists SET modificada = ?2 WHERE id = ?1",
                params![playlist, agora_s()],
            )?;
        }
        Ok(n > 0)
    }

    /// As playlists com faixa que saiu passam para a cópia que ficou. Devolve quantas entradas mudaram.
    pub fn religar_playlists(&mut self) -> Res<usize> {
        // o arquivo voltou, ou nenhuma playlist o usa mais
        self.conn.execute(
            "DELETE FROM faixas_saidas WHERE caminho IN (SELECT caminho FROM faixas)
                OR caminho NOT IN (SELECT caminho FROM playlist_faixas)",
            [],
        )?;
        let mortas: Vec<(i64, i64, String, String, String, String, i64)> = {
            let mut st = self.conn.prepare(
                "SELECT p.playlist, p.posicao, s.caminho, s.titulo, s.artistas, s.album, s.duracao_ms
                   FROM faixas_saidas s JOIN playlist_faixas p ON p.caminho = s.caminho
                  ORDER BY p.playlist, p.posicao",
            )?;
            st.query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            })?
            .collect::<Result<_, _>>()?
        };
        if mortas.is_empty() {
            return Ok(0);
        }
        let cand = self.candidatas()?;
        let tx = self.conn.unchecked_transaction()?;
        let mut n = 0;
        for (pl, pos, de, titulo, artistas, album, dur) in mortas {
            let quem = chave(principal(&artistas));
            let Some(c) = cand.get(&chave(&titulo)).and_then(|v| {
                v.iter()
                    .filter(|c| {
                        !quem.is_empty()
                            && chave(principal(&c.artistas)) == quem
                            && dur > 0
                            && (c.duracao_ms - dur).abs() <= FOLGA_MS
                    })
                    .max_by_key(|c| (!c.caminho.contains("_substituidos"), c.album == album, c.qualidade))
            }) else {
                continue;
            };
            n += usize::from(self.trocar_na_playlist(pl, pos, &de, &c.caminho)?);
        }
        tx.commit()?;
        Ok(n)
    }

    /// O que dá para consertar nas playlists comuns, pelo nome do arquivo que falta.
    pub fn consertos_de_playlists(&self) -> Res<Vec<Conserto>> {
        let mortas: Vec<(i64, String, i64, String, Option<String>)> = {
            let mut st = self.conn.prepare(
                "SELECT p.id, p.nome, f.posicao, f.caminho, s.artistas
                   FROM playlist_faixas f JOIN playlists p ON p.id = f.playlist
                   LEFT JOIN faixas_saidas s ON s.caminho = f.caminho
                  WHERE p.regras = '' AND f.caminho NOT IN (SELECT caminho FROM faixas)
                  ORDER BY p.nome COLLATE NOCASE, p.id, f.posicao",
            )?;
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
                .collect::<Result<_, _>>()?
        };
        if mortas.is_empty() {
            return Ok(Vec::new());
        }
        let cand = self.candidatas()?;
        let mut v = Vec::new();
        for (playlist, nome_playlist, posicao, de, artistas) in mortas {
            let quem = artistas.as_deref().map(|a| chave(principal(a))).unwrap_or_default();
            let achadas: Vec<&Candidata> = titulos_do_arquivo(&de)
                .iter()
                .find_map(|t| cand.get(t))
                .map(|v| {
                    v.iter()
                        .filter(|c| quem.is_empty() || chave(principal(&c.artistas)) == quem)
                        .collect()
                })
                .unwrap_or_default();
            // a pasta do arquivo que falta, quando ainda existe, costuma ter a outra cópia
            let pasta = de.rsplit_once(['/', '\\']).map_or("", |(d, _)| d);
            let Some(c) = achadas.iter().max_by_key(|c| {
                (
                    !c.caminho.contains("_substituidos"),
                    c.caminho.rsplit_once(['/', '\\']).map_or("", |(d, _)| d) == pasta,
                    c.qualidade,
                )
            }) else {
                continue;
            };
            let duvida = achadas.iter().any(|o| {
                chave(principal(&o.artistas)) != chave(principal(&c.artistas))
                    || (o.duracao_ms - c.duracao_ms).abs() > FOLGA_MS
            });
            v.push(Conserto {
                playlist,
                nome_playlist,
                posicao,
                de,
                para: c.caminho.clone(),
                titulo: c.titulo.clone(),
                artista: principal(&c.artistas).to_owned(),
                album: c.album.clone(),
                duvida,
            });
        }
        Ok(v)
    }

    /// Aplica as trocas confirmadas. Devolve quantas entradas mudaram.
    pub fn consertar_playlists(&mut self, trocas: &[Conserto]) -> Res<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let mut n = 0;
        for t in trocas {
            n += usize::from(self.trocar_na_playlist(t.playlist, t.posicao, &t.de, &t.para)?);
        }
        tx.commit()?;
        Ok(n)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::Faixa;

    fn f(caminho: &str, titulo: &str, artista: &str, album: &str, dur: u64) -> Faixa {
        Faixa {
            caminho: caminho.into(),
            nome_arquivo: caminho.rsplit('\\').next().unwrap().into(),
            titulo: titulo.into(),
            artistas: format!(";{artista};"),
            album: album.into(),
            duracao_ms: dur as _,
            leitura_ok: true,
            ..Default::default()
        }
    }

    fn lista(b: &mut Banco, nome: &str, c: &[&str]) -> i64 {
        let id = b.criar_playlist(nome, None, "").unwrap();
        let c: Vec<String> = c.iter().map(|s| (*s).to_owned()).collect();
        b.definir_faixas_da_playlist(id, &c).unwrap();
        id
    }

    #[test]
    fn a_playlist_passa_para_a_copia_que_ficou() {
        let mut b = Banco::em_memoria().unwrap();
        let p = b.adicionar_pasta("D:\\m").unwrap();
        b.gravar_faixas(
            p,
            &[
                f("D:\\m\\l\\07 - Nude.flac", "Nude", "Radiohead", "In Rainbows", 255_000),
                f("D:\\m\\r\\03.flac", "Nude", "Radiohead", "In Rainbows", 255_400),
                f("D:\\m\\v\\03.flac", "Nude", "Radiohead", "Ao Vivo", 290_000),
                f("D:\\m\\o\\01.flac", "Nude", "Outro", "Z", 255_000),
                f("D:\\m\\s\\01.flac", "Sozinha", "Alguém", "Y", 200_000),
            ],
        )
        .unwrap();
        let a = lista(&mut b, "A", &["D:\\m\\s\\01.flac", "D:\\m\\l\\07 - Nude.flac"]);
        let j = lista(&mut b, "Já tem", &["D:\\m\\r\\03.flac", "D:\\m\\l\\07 - Nude.flac"]);
        b.apagar_faixas(&["D:\\m\\l\\07 - Nude.flac".into(), "D:\\m\\s\\01.flac".into()])
            .unwrap();
        assert_eq!(b.religar_playlists().unwrap(), 2);
        assert_eq!(
            b.faixas_da_playlist(a).unwrap(),
            ["D:\\m\\s\\01.flac", "D:\\m\\r\\03.flac"],
            "a sem cópia fica como estava"
        );
        assert_eq!(b.faixas_da_playlist(j).unwrap(), ["D:\\m\\r\\03.flac"]);
        assert_eq!(b.religar_playlists().unwrap(), 0);
        // o arquivo da sozinha reaparece em outro lugar (movido): a playlist acha
        b.gravar_faixas(p, &[f("D:\\m\\n\\x.flac", "Sozinha", "Alguém", "Y", 200_000)])
            .unwrap();
        assert_eq!(b.religar_playlists().unwrap(), 1);
        assert_eq!(b.faixas_da_playlist(a).unwrap()[0], "D:\\m\\n\\x.flac");
    }

    #[test]
    fn tirar_a_pasta_inteira_tambem_guarda() {
        let mut b = Banco::em_memoria().unwrap();
        let p = b.adicionar_pasta("D:\\a").unwrap();
        let q = b.adicionar_pasta("D:\\b").unwrap();
        b.gravar_faixas(p, &[f("D:\\a\\1.flac", "X", "Y", "Z", 1_000)]).unwrap();
        b.gravar_faixas(q, &[f("D:\\b\\1.flac", "X", "Y", "Z", 1_000)]).unwrap();
        let l = lista(&mut b, "L", &["D:\\a\\1.flac"]);
        b.conn.execute("DELETE FROM pastas WHERE id = ?1", [p]).unwrap();
        assert_eq!(b.religar_playlists().unwrap(), 1);
        assert_eq!(b.faixas_da_playlist(l).unwrap(), ["D:\\b\\1.flac"]);
    }

    #[test]
    fn conserto_pelo_nome_do_arquivo() {
        let mut b = Banco::em_memoria().unwrap();
        let p = b.adicionar_pasta("D:\\m").unwrap();
        b.gravar_faixas(
            p,
            &[
                f(
                    "D:\\m\\r\\04.flac",
                    "Weird Fishes/Arpeggi",
                    "Radiohead",
                    "In Rainbows",
                    318_000,
                ),
                f("D:\\m\\r\\01.flac", "15 Step", "Radiohead", "In Rainbows", 238_000),
                f("D:\\m\\j\\01.flac", "Wave", "Jobim", "Wave", 176_000),
                f("D:\\m\\s\\18.flac", "Wave", "Sinatra", "Reprise", 201_000),
            ],
        )
        .unwrap();
        let l = lista(
            &mut b,
            "L",
            &[
                "D:\\m\\l\\14 - Weird Fishes _ Arpeggi.flac",
                "D:\\m\\l\\234 - 15 Step.flac",
                "D:\\m\\l\\19 - Wave.flac",
                "D:\\m\\l\\20 - Não Tem.flac",
            ],
        );
        let c = b.consertos_de_playlists().unwrap();
        let resumo: Vec<_> = c.iter().map(|c| (c.para.as_str(), c.duvida)).collect();
        assert_eq!(
            resumo[..2],
            [("D:\\m\\r\\04.flac", false), ("D:\\m\\r\\01.flac", false)]
        );
        assert_eq!((c.len(), c[2].duvida), (3, true));
        assert_eq!(b.consertar_playlists(&c[..2]).unwrap(), 2);
        assert_eq!(b.faixas_da_playlist(l).unwrap()[1], "D:\\m\\r\\01.flac");
        assert_eq!(b.consertos_de_playlists().unwrap().len(), 1);
    }
}
