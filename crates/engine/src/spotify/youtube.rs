//! "Trazer do YouTube": o mesmo caminho do Spotify para uma playlist do YouTube ou do YouTube Music. A
//! pessoa cola o link; a lista vem primeiro do plugin de links que cuidar do site e, se nenhum servir, da
//! página pública (`core_meta::youtube`). Depois é tudo igual: a prévia compara com a coleção, aplicar cria
//! ou atualiza a playlist (a chave é o código da lista, então trazer de novo não duplica) e o que falta vai
//! para a fila de pedidos de sempre. O app nunca baixa áudio do YouTube: só lê a lista.
//!
//! A confiança de cada faixa fica no começo da chave do item, para valer também quando o banco a relê:
//! `youtube:` (faixa do YouTube Music, com a duração da faixa), `youtube-video:` (clipe: a duração tem
//! introdução) e `youtube-incerto:` (o artista é só o nome do canal: nada casa sem a pessoa conferir).

use std::path::Path;
use std::sync::atomic::AtomicBool;

use core_meta::youtube::{self as yt, Certeza, PlaylistYt};
use tracing::{info, warn};

use super::Previa;
use super::ler::{FaixaSpotify, Fonte, Pacote, PlaylistSpotify};
use crate::{Erro, Motor, Res};

const FAIXA: &str = "youtube:";
const VIDEO: &str = "youtube-video:";
const INCERTO: &str = "youtube-incerto:";
/// A chave da playlist trazida (a do Exportify é o nome do arquivo; esta, o código da lista).
const LISTA: &str = "youtube-lista:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confianca {
    Faixa,
    Video,
    Incerta,
}

/// De onde a faixa veio e quanto confiar nela; `None`: não veio do YouTube.
pub fn confianca(chave: &str) -> Option<Confianca> {
    if chave.starts_with(VIDEO) {
        Some(Confianca::Video)
    } else if chave.starts_with(INCERTO) {
        Some(Confianca::Incerta)
    } else if chave.starts_with(FAIXA) {
        Some(Confianca::Faixa)
    } else {
        None
    }
}

/// A chave da playlist trazida, pelo código da lista.
pub fn chave_da_lista(id: &str) -> String {
    format!("{LISTA}{id}")
}

/// As faixas da playlist, já com o título do vídeo limpo.
pub fn faixas(p: &PlaylistYt) -> Vec<FaixaSpotify> {
    p.videos
        .iter()
        .map(|v| {
            let l = yt::limpar(&v.titulo, &v.canal, v.oficial);
            let prefixo = match l.certeza {
                Certeza::Faixa => FAIXA,
                Certeza::Video => VIDEO,
                Certeza::Incerta => INCERTO,
            };
            FaixaSpotify {
                uri: format!("{prefixo}{}", v.id),
                titulo: l.titulo,
                artistas: l.artistas,
                album: String::new(),
                duracao_ms: v.duracao_s * 1000,
                isrc: String::new(),
            }
        })
        .collect()
}

fn pacote(p: &PlaylistYt) -> Pacote {
    Pacote {
        fonte: Fonte::YouTube,
        curtidas: Vec::new(),
        playlists: vec![PlaylistSpotify {
            chave: chave_da_lista(&p.id),
            nome: if p.titulo.is_empty() {
                i18n::tr!("Playlist do YouTube").to_owned()
            } else {
                p.titulo.clone()
            },
            faixas: faixas(p),
        }],
        albuns: Vec::new(),
        ouvidas: Vec::new(),
    }
}

impl Motor {
    /// A lista da playlist: pelo plugin de links do site, se algum souber listar; senão, pela página
    /// pública. Não guarda nada.
    pub fn youtube_ler(&self, link: &str) -> Res<PlaylistYt> {
        let id = yt::lista_do_link(link).ok_or_else(|| {
            Erro::Arquivo(i18n::tr!("Este link não é de uma playlist do YouTube ou do YouTube Music.").into())
        })?;
        let nunca = AtomicBool::new(false);
        match self.plugins().lista(link, &nunca) {
            Ok(v) if !v.is_empty() => {
                info!(faixas = v.len(), "YouTube: lista pelo plugin de links");
                let videos = v
                    .into_iter()
                    .enumerate()
                    .map(|(n, a)| yt::VideoYt {
                        // o plugin não dá o código do vídeo: a posição e o nome bastam para não repetir
                        id: format!("{id}-{n}-{}", core_store::dobrar(&format!("{}{}", a.artista, a.titulo))),
                        titulo: a.titulo,
                        canal: a.artista,
                        oficial: true,
                        duracao_s: 0,
                    })
                    .collect();
                return Ok(PlaylistYt {
                    id,
                    videos,
                    ..Default::default()
                });
            }
            Ok(_) => {}
            Err(e) => info!("YouTube: o plugin de links não listou: {e}"),
        }
        let p = yt::ler(link, yt::MAX_VIDEOS)
            .map_err(|e| Erro::Arquivo(e.to_string()))?
            .filter(|p| !p.videos.is_empty())
            .ok_or_else(|| Erro::Arquivo(yt::erro_sem_lista().to_string()))?;
        info!(
            videos = p.videos.len(),
            ignorados = p.ignorados,
            cortada = p.cortada,
            "YouTube: lista pela página"
        );
        if p.cortada {
            warn!(
                videos = p.videos.len(),
                "YouTube: a playlist passou do teto e foi cortada"
            );
        }
        Ok(p)
    }

    /// Lê a playlist do link e compara com a coleção. Nada muda antes de [`Motor::spotify_aplicar`].
    pub fn youtube_previa(&self, link: &str, andar: impl Fn(usize, usize)) -> Res<Previa> {
        let p = self.youtube_ler(link)?;
        self.youtube_previa_de(&p, andar)
    }

    /// A prévia de uma lista já lida.
    pub fn youtube_previa_de(&self, p: &PlaylistYt, andar: impl Fn(usize, usize)) -> Res<Previa> {
        self.previa_do_pacote(pacote(p), andar)
    }

    /// A prévia a partir de uma página salva (a bancada e os testes: nada sai do PC). `id` faz as vezes
    /// do código da lista.
    pub fn youtube_previa_arquivo(&self, pagina: &Path, id: &str) -> Res<Previa> {
        self.youtube_previa_html(&std::fs::read_to_string(pagina)?, id)
    }

    /// O mesmo, com a página já lida.
    pub fn youtube_previa_html(&self, html: &str, id: &str) -> Res<Previa> {
        let mut so_ela = |_: &str| Ok(html.to_owned());
        let mut sem_mais = |_: &serde_json::Value| Ok(serde_json::Value::Null);
        let p = yt::ler_com(id, yt::MAX_VIDEOS, &mut so_ela, &mut sem_mais)
            .map_err(|e| Erro::Arquivo(e.to_string()))?
            .ok_or_else(|| Erro::Arquivo(yt::erro_sem_lista().to_string()))?;
        self.youtube_previa_de(&p, |_, _| {})
    }
}
