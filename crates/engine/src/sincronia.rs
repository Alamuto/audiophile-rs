//! A sincronização com os aparelhos do lado do motor (R5.3): o manifesto de cada aparelho e os
//! pedidos passando de Pronto a Sincronizando e a No celular conforme os aparelhos confirmam.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use core_model::{Event, RequestState};
use core_pipeline::estados::Estado;
use core_pipeline::pedidos::Pedidos;
use core_store::Banco;
use sync::aparelhos::Aparelho;
use sync::manifesto::{self, Manifesto, Regras};
use sync::selecao::{self, AlbumPronto, Contexto, Escolha, Selecao, chave_musica, e_audio};
use tracing::warn;

use crate::esteira::Comando;

/// Artista + álbum de cada álbum do manifesto, lidos da primeira faixa (sem a capa) e guardados pelo
/// hash do arquivo: a segunda rodada não lê nada (retorno 1.0: duplicatas no celular).
fn preencher_chaves(m: &mut Manifesto, prontos: &Path) {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    // o álbum parcial leva a chave em outro campo (ver `AlbumNoManifesto::chave`)
    let por = |al: &mut manifesto::AlbumNoManifesto, c: String| {
        if al.musicas_no_pc.is_some() {
            al.chave_parcial = c;
        } else {
            al.chave = c;
        }
    };
    for al in &mut m.albuns {
        let Some(a) = al.arquivos.iter().find(|a| {
            a.caminho
                .rsplit_once('.')
                .is_some_and(|(_, e)| manifesto::AUDIO.contains(&e.to_lowercase().as_str()))
        }) else {
            continue;
        };
        if let Some(c) = cache.lock().ok().and_then(|g| g.get(&a.hash).cloned()) {
            por(al, c);
            continue;
        }
        let p = prontos.join(a.caminho.replace('/', std::path::MAIN_SEPARATOR_STR));
        let c = core_library::tags::album_e_artista(&p)
            .map(|(ar, al)| manifesto::chave_aproximada(&ar, &al))
            .unwrap_or_default();
        if let Ok(mut g) = cache.lock() {
            g.insert(a.hash.clone(), c.clone());
        }
        por(al, c);
    }
}
use crate::{Erro, Motor, Res};

/// Arquivo mexido há menos que isto adia o álbum (o conversor ainda pode estar escrevendo).
pub const QUIETO_S: i64 = 60;

pub(crate) fn agora_s() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// Em quanto tempo uma reprodução passa a valer metade nas "mais ouvidas" (decisão de 21/12: 90 dias).
const MEIA_VIDA_S: f64 = 90.0 * 86_400.0;

/// O que sempre fica livre no aparelho: a sincronização nunca enche o celular.
pub const RESERVA_NO_APARELHO: u64 = 1 << 30;

/// O caminho relativo aos prontos, com `/`.
pub fn rel_de(prontos: &Path, p: &Path) -> Option<String> {
    let r = p.strip_prefix(prontos).ok()?;
    Some(
        r.components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

/// As playlists dos prontos: nome e o texto do `.m3u8`.
pub(crate) fn playlists_dos_prontos(prontos: &Path) -> Vec<(String, String)> {
    std::fs::read_dir(prontos.join("Playlists"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let ext = p.extension()?.to_string_lossy().to_lowercase();
            if ext != "m3u8" && ext != "m3u" {
                return None;
            }
            Some((
                p.file_stem()?.to_string_lossy().into_owned(),
                std::fs::read_to_string(&p).ok()?,
            ))
        })
        .collect()
}

impl Motor {
    /// O BLAKE3 de um arquivo dos prontos, pelo cache (recalculado se o tamanho ou a data mudaram).
    pub fn hash_de(&self, a: &manifesto::Achado) -> Option<String> {
        self.hashes_de(std::slice::from_ref(a)).remove(&a.abs)
    }

    /// Os BLAKE3 de vários arquivos dos prontos: o cache lido de uma vez, os que faltam calculados em
    /// paralelo sem segurar o banco e guardados numa transação só. Antes era uma consulta e um commit
    /// por arquivo: o primeiro manifesto de 50 mil faixas levava 13 minutos e prendia as telas.
    pub fn hashes_de(&self, achados: &[manifesto::Achado]) -> HashMap<PathBuf, String> {
        let cache = self.com_banco(|b| b.sync_hashes()).unwrap_or_default();
        let mut feitos = HashMap::with_capacity(achados.len());
        let mut faltam: Vec<&manifesto::Achado> = Vec::new();
        for a in achados {
            match cache.get(a.abs.to_string_lossy().as_ref()) {
                Some((t, m, h)) if *t == a.tamanho && *m == a.modificado => {
                    feitos.insert(a.abs.clone(), h.clone());
                }
                _ => faltam.push(a),
            }
        }
        drop(cache);
        if faltam.is_empty() {
            return feitos;
        }
        // poucas linhas: o disco da coleção costuma ser um HD, onde ler muitos de uma vez piora
        let linhas = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 4);
        let lote = faltam.len().div_ceil(linhas);
        let novos: Vec<(String, u64, i64, String)> = std::thread::scope(|sc| {
            let tarefas: Vec<_> = faltam
                .chunks(lote)
                .map(|parte| {
                    sc.spawn(move || {
                        parte
                            .iter()
                            .filter_map(|a| {
                                let h = manifesto::hash_arquivo(&a.abs).ok()?;
                                Some((a.abs.to_string_lossy().into_owned(), a.tamanho, a.modificado, h))
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            tarefas.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
        });
        for parte in novos.chunks(2000) {
            if let Err(e) = self.com_banco(|b| b.sync_guardar_hashes(parte)) {
                warn!(erro = %e, "cache de hashes");
            }
        }
        feitos.extend(novos.into_iter().map(|(c, _, _, h)| (PathBuf::from(c), h)));
        feitos
    }

    fn achado_de(p: &Path, prontos: &Path) -> Option<manifesto::Achado> {
        let md = std::fs::metadata(p).ok()?;
        let modificado = md
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs() as i64;
        Some(manifesto::Achado {
            rel: rel_de(prontos, p)?,
            abs: p.to_path_buf(),
            tamanho: md.len(),
            modificado,
        })
    }

    /// O que a escolha precisa saber: vezes tocadas por álbum e por música dos prontos (PC + aparelho), a
    /// última vez no aparelho, quando cada álbum chegou nele, as playlists dos prontos, as curtidas e o que o
    /// celular pediu.
    pub(crate) fn contexto_da_escolha(&self, a: &Aparelho, prontos: &Path) -> Contexto {
        let mut cx = Contexto {
            agora: agora_s(),
            ..Default::default()
        };
        let pasta_de = |rel: &str| rel.rsplit_once('/').map(|(p, _)| p.to_owned());
        let colecao = self.config().esteira.colecao.clone();
        if !colecao.as_os_str().is_empty() {
            let mapa = core_pipeline::curadoria::playlists::MapaFaixas::new(&colecao, prontos);
            let dos_prontos =
                |c: &str| rel_de(prontos, Path::new(c)).or_else(|| rel_de(prontos, &mapa.opus_de(Path::new(c))?));
            // R11.5: o que tocou há pouco vale mais. Do histórico, cada vez perde metade a cada 90 dias; as vezes sem
            // data (de antes do histórico) contam como se fossem todas da última
            let historico = self
                .com_banco(|b| b.historico_pesado(&a.nome, cx.agora, MEIA_VIDA_S))
                .unwrap_or_default();
            for (c, h) in &historico {
                if let Some(rel) = dos_prontos(c) {
                    *cx.pontos.entry(chave_musica(&rel)).or_default() += (h.peso * 1000.0).ceil() as u64;
                }
            }
            let sem_data = |vezes: u64, no_historico: u64, ultima: i64| {
                let n = vezes.saturating_sub(no_historico) as f64;
                // sem data nenhuma: como se fosse de há um ano
                let ha = if ultima > 0 {
                    (agora_s() - ultima).max(0)
                } else {
                    365 * 86_400
                };
                (n * 1000.0 * 0.5f64.powf(ha as f64 / MEIA_VIDA_S)).ceil() as u64
            };
            for l in self.com_banco(|b| b.linhas_colecao()).unwrap_or_default() {
                if (l.tocada_vezes > 0 || l.amada)
                    && let Some(rel) = dos_prontos(&l.caminho)
                {
                    let k = chave_musica(&rel);
                    if l.amada {
                        cx.curtidas.insert(k.clone());
                    }
                    if l.tocada_vezes > 0 {
                        let n = u64::from(l.tocada_vezes);
                        let no_pc = historico.get(&l.caminho).map_or(0, |h| h.no_pc);
                        *cx.pontos.entry(k.clone()).or_default() += sem_data(n, no_pc, l.tocada_em);
                        *cx.vezes_musica.entry(k).or_default() += n;
                        if let Some(p) = pasta_de(&rel) {
                            *cx.vezes.entry(p).or_default() += n;
                        }
                    }
                }
            }
            for t in self.com_banco(|b| b.aparelho_tocadas(&a.id)).unwrap_or_default() {
                let Some(rel) = dos_prontos(&t.caminho) else { continue };
                let no_aparelho = historico.get(&t.caminho).map_or(0, |h| h.no_aparelho);
                *cx.pontos.entry(chave_musica(&rel)).or_default() += sem_data(t.vezes, no_aparelho, t.ultima);
                *cx.vezes_musica.entry(chave_musica(&rel)).or_default() += t.vezes;
                if let Some(p) = pasta_de(&rel) {
                    *cx.vezes.entry(p.clone()).or_default() += t.vezes;
                    let u = cx.ultima_no_aparelho.entry(p).or_default();
                    *u = (*u).max(t.ultima);
                }
            }
        }
        for (rel, em) in self.com_banco(|b| b.sync_entregues_em(&a.id)).unwrap_or_default() {
            cx.no_aparelho.insert(chave_musica(&rel));
            if let Some(p) = pasta_de(&rel) {
                let c = cx.chegou.entry(p).or_insert(em);
                *c = (*c).min(em);
            }
        }
        for (nome, texto) in playlists_dos_prontos(prontos) {
            let nome = nome.to_lowercase();
            cx.playlists_musicas
                .entry(nome.clone())
                .or_default()
                .extend(selecao::musicas_da_playlist(&texto));
            cx.playlists
                .entry(nome)
                .or_default()
                .extend(selecao::pastas_da_playlist(&texto));
        }
        // o que o celular pediu; as saídas da esteira são relativas aos prontos, as do Audiophile antigo são
        // absolutas
        let marcados = self.pedidos_no_celular(&a.id);
        for p in self.pedidos(1000).unwrap_or_default() {
            let marcado = marcados.contains(&p.id);
            if p.origem == "celular" || marcado {
                let chaves: Vec<String> = p
                    .saidas
                    .iter()
                    .filter_map(|s| {
                        let abs = if s.is_absolute() { s.clone() } else { prontos.join(s) };
                        Some(chave_musica(&rel_de(prontos, &abs)?))
                    })
                    .collect();
                if marcado {
                    cx.pedidos_marcados.extend(chaves.iter().cloned());
                }
                if p.origem == "celular" {
                    cx.pedidos.extend(chaves);
                }
            }
        }
        cx
    }

    /// Os pedidos marcados com "Baixar no celular também" para este aparelho.
    pub fn pedidos_no_celular(&self, aparelho: &str) -> HashSet<String> {
        self.com_banco(|b| b.ajuste(&format!("pedidos_no_celular.{aparelho}")))
            .ok()
            .flatten()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// Marca (ou desmarca) um pedido para baixar no aparelho. Os que não existem mais saem da lista.
    pub fn pedido_no_celular(&self, aparelho: &str, pedido: &str, sim: bool) -> Res<()> {
        let vivos: HashSet<String> = self.pedidos(1000)?.into_iter().map(|p| p.id).collect();
        let mut v: HashSet<String> = self
            .com_banco(|b| b.ajuste(&format!("pedidos_no_celular.{aparelho}")))?
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        v.retain(|p| vivos.contains(p) && p != pedido);
        if sim {
            v.insert(pedido.to_owned());
        }
        let txt = serde_json::to_string(&v).unwrap_or_default();
        self.com_banco(|b| b.definir_ajuste(&format!("pedidos_no_celular.{aparelho}"), &txt))?;
        self.escolha_mudou(aparelho);
        Ok(())
    }

    /// As faixas da coleção que um pedido pronto trouxe, pelos IDs do catálogo.
    pub(crate) fn faixas_do_pedido(&self, p: &core_pipeline::pedidos::Pedido) -> Vec<String> {
        let c = self.config().esteira.clone();
        // o que acabou de chegar pode ainda não estar no catálogo
        let _ = self.catalogo_do_celular();
        let ids = self.com_banco(|b| b.catalogo_ids()).unwrap_or_default();
        let mapa = core_pipeline::curadoria::playlists::MapaFaixas::new(&c.colecao, &c.prontos);
        let saidas: HashSet<String> = p
            .saidas
            .iter()
            .filter_map(|s| {
                let abs = if s.is_absolute() { s.clone() } else { c.prontos.join(s) };
                Some(chave_musica(&rel_de(&c.prontos, &abs)?))
            })
            .collect();
        let mut v: Vec<(&String, &String)> = ids
            .iter()
            .filter(|(caminho, _)| {
                let caminho = Path::new(caminho.as_str());
                p.arquivos.iter().any(|a| a == caminho)
                    || mapa
                        .opus_de(caminho)
                        .and_then(|o| rel_de(&c.prontos, &o))
                        .is_some_and(|r| saidas.contains(&chave_musica(&r)))
            })
            .collect();
        v.sort();
        v.into_iter().map(|(_, id)| id.clone()).collect()
    }

    /// Guarda o que vai para um aparelho e reavalia os pedidos, sem conferir de que escolha se partiu (linha de
    /// comando). As telas usam [`Motor::aparelho_escolher_de`].
    pub fn aparelho_escolher(&self, id: &str, s: Selecao) -> Res<Selecao> {
        let s = s.validar().map_err(Erro::Arquivo)?;
        let txt = s.para_json().to_string();
        if !self.com_banco(|b| b.aparelho_selecao(id, &txt))? {
            return Err(Erro::Arquivo(format!("aparelho {id} não existe")));
        }
        self.escolha_mudou(id);
        Ok(s)
    }

    /// As estatísticas que o aparelho mandou (`estatisticas.json` do celular): cada faixa achada na
    /// coleção pelas tags vira "tocada no aparelho" (para as mais tocadas e a limpeza) e as favoritas
    /// viram "amei" no PC (só soma, nunca tira). Devolve (achadas, total).
    pub fn estatisticas_do_aparelho(&self, id: &str, dados: &serde_json::Value) -> Res<(usize, usize)> {
        use core_pipeline::curadoria::estatisticas::{FaixaColecao, resolver_celular};
        use core_store::sincronia::TocadaNoAparelho;
        let colecao = self.config().esteira.colecao.clone();
        if colecao.as_os_str().is_empty() {
            return Ok((0, 0));
        }
        let primeiro = |s: &str| {
            s.split(';')
                .map(str::trim)
                .find(|x| !x.is_empty())
                .unwrap_or("")
                .to_owned()
        };
        let faixas: Vec<FaixaColecao> = self
            .com_banco(|b| b.linhas_colecao())?
            .into_iter()
            .filter_map(|l| {
                let rel = Path::new(&l.caminho).strip_prefix(&colecao).ok()?.to_path_buf();
                let artista = match primeiro(&l.artistas) {
                    a if a.is_empty() => primeiro(&l.artistas_album),
                    a => a,
                };
                Some(FaixaColecao {
                    rel,
                    artista,
                    album: l.album,
                    titulo: l.titulo,
                })
            })
            .collect();
        let r = resolver_celular(dados, &faixas, &colecao, usize::MAX / 8);
        let num = |v: &serde_json::Value, c: &str| v.get(c).and_then(serde_json::Value::as_f64).unwrap_or(0.0);
        let mut linhas: Vec<TocadaNoAparelho> = Vec::new();
        for p in r["plays"].as_array().into_iter().flatten() {
            if let Some(c) = p["path"].as_str() {
                linhas.push(TocadaNoAparelho {
                    caminho: c.to_owned(),
                    vezes: num(p, "count") as u64,
                    ultima: segundos(&p["last"]),
                    favorita: false,
                });
            }
        }
        let favoritas: Vec<String> = r["favorites"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| f["path"].as_str().map(str::to_owned))
            .collect();
        linhas.extend(favoritas.iter().map(|c| TocadaNoAparelho {
            caminho: c.clone(),
            favorita: true,
            ..Default::default()
        }));
        self.com_banco(|b| b.aparelho_tocadas_trocar(id, &linhas))?;
        if !favoritas.is_empty() {
            self.com_banco(|b| b.definir_amada(&favoritas, true))?;
        }
        let achadas = r["matched"].as_u64().unwrap_or(0) as usize;
        let total = r["total"].as_u64().unwrap_or(0) as usize;
        Ok((achadas, total))
    }

    /// O que vai para o aparelho, pela escolha dele (R5.4).
    pub fn escolha_de(&self, a: &Aparelho, albuns: &manifesto::Albuns) -> Escolha {
        self.escolher_para(a, &Selecao::de(&a.selecao), albuns, None)
    }

    /// O que vai com esta escolha. `livre`: os bytes livres no aparelho. O que ele já tem não sai por falta de
    /// espaço: só não entra mais nada além do que cabe, com [`RESERVA_NO_APARELHO`] de folga.
    pub(crate) fn escolher_para(
        &self,
        a: &Aparelho,
        s: &Selecao,
        albuns: &manifesto::Albuns,
        livre: Option<u64>,
    ) -> Escolha {
        let prontos = self.config().esteira.prontos.clone();
        let vistos: Vec<AlbumPronto> = albuns.iter().map(|(p, arqs)| AlbumPronto::de(p, arqs)).collect();
        let teto = livre.map(|l| {
            let tem = self.com_banco(|b| b.sync_entregues(&a.id)).unwrap_or_default();
            let ja: u64 = albuns
                .iter()
                .flat_map(|(_, v)| v.iter())
                .filter(|x| tem.contains_key(&x.rel))
                .map(|x| x.tamanho)
                .sum();
            // um teto 0 seria "sem limite"
            (ja + l.saturating_sub(RESERVA_NO_APARELHO)).max(1)
        });
        let cabe_tudo = teto.is_none_or(|t| vistos.iter().map(AlbumPronto::bytes).sum::<u64>() <= t);
        let mut cx = if s.tudo_mesmo() && cabe_tudo {
            Contexto::default()
        } else {
            self.contexto_da_escolha(a, &prontos)
        };
        cx.teto_bytes = teto;
        selecao::escolher(&vistos, s, &cx)
    }

    /// Acha nos prontos o álbum de `artista` + `album` (pela [`manifesto::chave_aproximada`]: primeiro pelas
    /// pastas, depois pelas tags) e garante que ele vai para o aparelho. Devolve a pasta e quantas faixas.
    pub fn receber_album(&self, a: &Aparelho, artista: &str, album: &str) -> Res<Option<(String, usize)>> {
        let alvo = manifesto::chave_aproximada(artista, album);
        if alvo.is_empty() {
            return Ok(None);
        }
        let c = self.config();
        let prontos = c.esteira.prontos.clone();
        if prontos.as_os_str().is_empty() || !prontos.is_dir() {
            return Err(Erro::Arquivo("o PC não tem pasta de prontos".into()));
        }
        let regras = Regras {
            ignorar: c.rede.ignorar.clone(),
            quieto_s: 0,
            ocupadas: Vec::new(),
        };
        let (albuns, _, _) = manifesto::listar(&prontos, &regras, agora_s());
        let e_audio = |r: &str| {
            r.rsplit_once('.')
                .is_some_and(|(_, e)| manifesto::AUDIO.contains(&e.to_lowercase().as_str()))
        };
        let pela_pasta = albuns.iter().find(|(pasta, _)| {
            let mut v = pasta.rsplit('/');
            let alb = v.next().unwrap_or("");
            let art = v.next().unwrap_or("");
            manifesto::chave_aproximada(art, alb) == alvo
        });
        let achado = pela_pasta.or_else(|| {
            albuns.iter().find(|(_, arqs)| {
                arqs.iter().find(|x| e_audio(&x.rel)).is_some_and(|x| {
                    core_library::tags::album_e_artista(&x.abs)
                        .is_some_and(|(ar, al)| manifesto::chave_aproximada(&ar, &al) == alvo)
                })
            })
        });
        let Some((pasta, arqs)) = achado else { return Ok(None) };
        let mut s = Selecao::de(&a.selecao);
        if !s.tudo && !s.albuns.iter().any(|x| x == pasta) {
            s.albuns.push(pasta.clone());
            self.aparelho_escolher(&a.id, s)?;
        }
        Ok(Some((pasta.clone(), arqs.iter().filter(|x| e_audio(&x.rel)).count())))
    }

    /// O que o aparelho deve ter agora.
    pub fn manifesto_para(&self, a: &Aparelho) -> Res<Manifesto> {
        self.manifesto_para_com(a, None)
    }

    /// Como [`Motor::manifesto_para`], sabendo o espaço livre no aparelho.
    pub fn manifesto_para_com(&self, a: &Aparelho, livre: Option<u64>) -> Res<Manifesto> {
        let c = self.config();
        let prontos = c.esteira.prontos.clone();
        if prontos.as_os_str().is_empty() || !prontos.is_dir() {
            return Err(Erro::Arquivo("o PC não tem pasta de prontos".into()));
        }
        let regras = Regras {
            ignorar: c.rede.ignorar.clone(),
            quieto_s: c.rede.sossego_s.max(0),
            ocupadas: Vec::new(),
        };
        let (mut albuns, extras, mut adiados) = manifesto::listar(&prontos, &regras, agora_s());
        let s = Selecao::de(&a.selecao);
        let escolha = self.escolher_para(a, &s, &albuns, livre);
        // a escolha que não leva nada (vazia, ou a playlist dela sumiu) não esvazia o celular: as pastas do que
        // ele já tem vão como "adiadas", que nem um celular antigo apaga
        if !s.tudo && escolha.vao.is_empty() {
            let tem: HashSet<String> = self
                .com_banco(|b| b.sync_entregues(&a.id))
                .unwrap_or_default()
                .into_keys()
                .filter_map(|k| k.rsplit_once('/').map(|x| x.0.to_owned()))
                .collect();
            adiados.extend(tem);
            adiados.sort();
            adiados.dedup();
        }
        let no_pc: HashMap<String, usize> = albuns
            .iter()
            .filter(|(p, _)| escolha.parciais.contains_key(p))
            .map(|(p, v)| (p.clone(), v.iter().filter(|x| e_audio(&x.rel)).count()))
            .collect();
        for (_, arqs) in &mut albuns {
            arqs.retain(|x| escolha.leva(&x.rel));
        }
        albuns.retain(|(_, arqs)| !arqs.is_empty());
        let precisa: Vec<manifesto::Achado> = albuns
            .iter()
            .flat_map(|(_, arqs)| arqs.iter().cloned())
            .chain(extras.iter().cloned())
            .collect();
        let hashes = self.hashes_de(&precisa);
        drop(precisa);
        let mut m = manifesto::montar(albuns, extras, adiados, |_, _| true, |x| hashes.get(&x.abs).cloned());
        m.fora_por_espaco = escolha.fora_por_espaco;
        m.fora_por_limpeza = escolha.fora_por_limpeza;
        m.musicas_fora_por_espaco = escolha.musicas_fora_por_espaco;
        m.escolha = s.impressao();
        for al in &mut m.albuns {
            al.musicas_no_pc = no_pc.get(&al.pasta).copied();
        }
        preencher_chaves(&mut m, &prontos);
        Ok(m)
    }

    fn aparelhos_que_recebem(&self) -> Vec<Aparelho> {
        let todos: Vec<Aparelho> = match self.remoto() {
            Some(r) => r.servidor().aparelhos(),
            None => self
                .com_banco(|b| b.aparelhos())
                .unwrap_or_default()
                .into_iter()
                .map(Aparelho::from)
                .collect(),
        };
        todos
            .into_iter()
            .filter(|a| a.pode(core_model::Permission::Receive))
            .collect()
    }

    /// Passa os pedidos convertidos para "Sincronizando" (algum aparelho deve receber) ou "No celular"
    /// (um aparelho que deve receber tem todos os arquivos, com o hash de agora). Devolve quantos
    /// mudaram.
    pub fn sincronia_avaliar(&self) -> usize {
        let prontos = self.config().esteira.prontos.clone();
        if prontos.as_os_str().is_empty() {
            return 0;
        }
        let aparelhos = self.aparelhos_que_recebem();
        let entregues: HashMap<String, HashMap<String, String>> = aparelhos
            .iter()
            .map(|a| {
                (
                    a.id.clone(),
                    self.com_banco(|b| b.sync_entregues(&a.id)).unwrap_or_default(),
                )
            })
            .collect();
        let Ok(pedidos) = self.pedidos(1000) else { return 0 };
        // a escolha de cada aparelho sobre os álbuns de agora (sem a espera do "sendo escrito")
        let (albuns, _, _) = manifesto::listar(
            &prontos,
            &Regras {
                ignorar: self.config().rede.ignorar.clone(),
                ..Default::default()
            },
            agora_s(),
        );
        let escolhas: HashMap<String, Escolha> = aparelhos
            .iter()
            .map(|a| (a.id.clone(), self.escolha_de(a, &albuns)))
            .collect();
        // os hashes de todas as saídas de uma vez (o cache numa consulta só)
        let achados: Vec<manifesto::Achado> = pedidos
            .iter()
            .filter(|p| matches!(p.estado, Estado::Pronto | Estado::Sincronizando))
            .flat_map(|p| p.saidas.iter())
            .filter_map(|s| Self::achado_de(&if s.is_absolute() { s.clone() } else { prontos.join(s) }, &prontos))
            .collect();
        let todos_hashes = self.hashes_de(&achados);
        drop(achados);
        let mut moves: Vec<(String, Vec<Estado>, String)> = Vec::new();
        for p in pedidos
            .iter()
            .filter(|p| matches!(p.estado, Estado::Pronto | Estado::Sincronizando))
        {
            let saidas: Vec<(String, PathBuf)> = p
                .saidas
                .iter()
                .filter_map(|s| {
                    // a esteira guarda as saídas relativas aos prontos; as do Audiophile antigo
                    // (migração) vêm absolutas
                    let abs = if s.is_absolute() { s.clone() } else { prontos.join(s) };
                    Some((rel_de(&prontos, &abs)?, abs))
                })
                .collect();
            if saidas.is_empty() {
                continue;
            }
            // quem recebe alguma coisa do pedido (o álbum pode ir em parte)
            let querem: Vec<&Aparelho> = aparelhos
                .iter()
                .filter(|a| saidas.iter().any(|(rel, _)| escolhas[&a.id].leva(rel)))
                .collect();
            if querem.is_empty() {
                if p.estado == Estado::Sincronizando {
                    moves.push((p.id.clone(), vec![Estado::Pronto], "nenhum aparelho recebe".into()));
                }
                continue;
            }
            let hashes: Vec<Option<String>> = saidas.iter().map(|(_, abs)| todos_hashes.get(abs).cloned()).collect();
            let quem_tem = querem.iter().find(|a| {
                let (e, escolha) = (&entregues[&a.id], &escolhas[&a.id]);
                saidas
                    .iter()
                    .zip(&hashes)
                    .filter(|((rel, _), _)| escolha.leva(rel))
                    .all(|((rel, _), h)| h.as_ref().is_some_and(|h| e.get(rel) == Some(h)))
            });
            match (p.estado, quem_tem) {
                (Estado::Pronto, Some(a)) => moves.push((
                    p.id.clone(),
                    vec![Estado::Sincronizando, Estado::NoCelular],
                    format!("em {}", a.nome),
                )),
                (Estado::Sincronizando, Some(a)) => {
                    moves.push((p.id.clone(), vec![Estado::NoCelular], format!("em {}", a.nome)))
                }
                (Estado::Pronto, None) => {
                    let nomes: Vec<&str> = querem.iter().map(|a| a.nome.as_str()).collect();
                    moves.push((
                        p.id.clone(),
                        vec![Estado::Sincronizando],
                        format!("para {}", nomes.join(", ")),
                    ))
                }
                _ => {}
            }
        }
        let n = moves.len();
        for (id, passos, motivo) in moves {
            for para in passos {
                self.mover_pedido(&id, para, &motivo);
            }
        }
        n
    }

    /// Move um pedido pela linha da esteira (que avisa a interface); com a esteira desligada, direto
    /// no banco.
    fn mover_pedido(&self, id: &str, para: Estado, motivo: &str) {
        if self.esteira(Comando::Mover(id.into(), para, motivo.into())) {
            return;
        }
        let r = Banco::abrir(&self.locais().banco())
            .map_err(|e| e.to_string())
            .and_then(|b| Pedidos::new(b).mover(id, para, motivo).map_err(|e| e.to_string()));
        match r {
            Ok(p) => self.avisar(Event::RequestChanged {
                id: p.id_numerico(),
                state: RequestState::from(p.estado),
            }),
            Err(e) => warn!("sincronização: {id}: {e}"),
        }
    }
}

/// "last" do celular: ISO 8601, ou um número (segundos, ou milissegundos se for grande).
fn segundos(v: &serde_json::Value) -> i64 {
    if let Some(n) = v.as_f64() {
        return if n > 1e11 { (n / 1000.0) as i64 } else { n as i64 };
    }
    v.as_str()
        .and_then(|s| s.parse::<jiff::Timestamp>().ok())
        .map_or(0, |t| t.as_second())
}

/// O que fazer com um aparelho pela tela (com o canal ligado passa pelo servidor, que fecha as conexões
/// na hora; desligado, direto no banco).
#[derive(Debug, Clone, PartialEq)]
pub enum MudarAparelho {
    Permitir,
    Revogar,
    Esquecer,
    Permissoes(Vec<core_model::Permission>),
    Renomear(String),
}

/// Quanto da escolha já está no aparelho (para a tela Aparelhos).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Andamento {
    /// Álbuns que vão (pela escolha) e quantos deles o aparelho já tem inteiros, com o hash de agora
    /// ou não (o hash é conferido na sincronização; aqui só o caminho).
    pub escolhidos: usize,
    pub no_aparelho: usize,
    pub bytes_escolhidos: u64,
    pub fora_por_espaco: usize,
    pub fora_por_limpeza: usize,
    /// O mesmo em músicas, e quantos dos álbuns vão só em parte.
    pub musicas: usize,
    pub musicas_no_aparelho: usize,
    pub parciais: usize,
    pub musicas_fora_por_espaco: usize,
}

impl Motor {
    /// Os aparelhos pareados (do servidor com o canal ligado; do banco, desligado).
    pub fn aparelhos_lista(&self) -> Vec<Aparelho> {
        match self.remoto() {
            Some(r) => r.servidor().aparelhos(),
            None => self
                .com_banco(|b| b.aparelhos())
                .unwrap_or_default()
                .into_iter()
                .map(Aparelho::from)
                .collect(),
        }
    }

    pub fn aparelho_mudar(&self, id: &str, m: MudarAparelho) -> Res<()> {
        use sync::aparelhos::escrever_permissoes;
        let ok = match (self.remoto(), m.clone()) {
            (Some(r), MudarAparelho::Permitir) => r.servidor().permitir(id),
            (Some(r), MudarAparelho::Revogar) => r.servidor().revogar(id),
            (Some(r), MudarAparelho::Esquecer) => r.servidor().esquecer(id),
            (Some(r), MudarAparelho::Permissoes(ps)) => r.servidor().mudar_permissoes(id, &ps),
            (Some(r), MudarAparelho::Renomear(n)) => r.servidor().renomear(id, &n),
            (None, MudarAparelho::Permitir) => self.com_banco(|b| b.aparelho_estado(id, "permitido"))?,
            (None, MudarAparelho::Revogar) => self.com_banco(|b| b.aparelho_estado(id, "revogado"))?,
            (None, MudarAparelho::Esquecer) => self.com_banco(|b| b.aparelho_esquecer(id))?,
            (None, MudarAparelho::Permissoes(ps)) => {
                self.com_banco(|b| b.aparelho_permissoes(id, &escrever_permissoes(&ps)))?
            }
            (None, MudarAparelho::Renomear(n)) => {
                self.com_banco(|b| b.aparelho_renomear(id, &sync::pareamento::limpar_nome(&n)))?
            }
        };
        if matches!(m, MudarAparelho::Esquecer) {
            let _ = self.com_banco(|b| b.sync_esquecer(id));
        }
        if !ok {
            return Err(Erro::Arquivo(format!("aparelho {id} não existe")));
        }
        self.avisar(Event::DevicesChanged);
        if matches!(
            m,
            MudarAparelho::Permitir | MudarAparelho::Revogar | MudarAparelho::Esquecer | MudarAparelho::Permissoes(_)
        ) {
            self.sincronia_avaliar();
        }
        Ok(())
    }

    /// Quanto da escolha do aparelho já chegou (lê os prontos, sem calcular hash).
    pub fn andamento(&self, a: &Aparelho) -> Andamento {
        let prontos = self.config().esteira.prontos.clone();
        if prontos.as_os_str().is_empty() || !a.pode(core_model::Permission::Receive) {
            return Andamento::default();
        }
        let regras = Regras {
            ignorar: self.config().rede.ignorar.clone(),
            ..Default::default()
        };
        let (albuns, _, _) = manifesto::listar(&prontos, &regras, agora_s());
        let e = self.escolha_de(a, &albuns);
        let tem = self.com_banco(|b| b.sync_entregues(&a.id)).unwrap_or_default();
        let mut r = Andamento {
            fora_por_espaco: e.fora_por_espaco,
            fora_por_limpeza: e.fora_por_limpeza,
            parciais: e.parciais.len(),
            musicas_fora_por_espaco: e.musicas_fora_por_espaco,
            ..Default::default()
        };
        for (pasta, arqs) in &albuns {
            if e.vao.contains(pasta) {
                r.escolhidos += 1;
                let mut inteiro = true;
                for x in arqs.iter().filter(|x| e.leva(&x.rel)) {
                    let chegou = tem.contains_key(&x.rel);
                    inteiro &= chegou;
                    r.bytes_escolhidos += x.tamanho;
                    if e_audio(&x.rel) {
                        r.musicas += 1;
                        r.musicas_no_aparelho += usize::from(chegou);
                    }
                }
                r.no_aparelho += usize::from(inteiro);
            }
        }
        r
    }

    /// As pastas de primeiro nível dos prontos (os "artistas" da escolha) e as playlists de
    /// `Playlists/`, para a tela escolher.
    pub fn opcoes_de_escolha(&self) -> (Vec<String>, Vec<String>) {
        let prontos = self.config().esteira.prontos.clone();
        let ignorar = self.config().rede.ignorar.clone();
        let mut artistas: Vec<String> = std::fs::read_dir(&prontos)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| {
                !n.starts_with('.')
                    && !n.eq_ignore_ascii_case("Playlists")
                    && n != "_substituidos"
                    && !ignorar.iter().any(|i| i.trim().eq_ignore_ascii_case(n))
            })
            .collect();
        artistas.sort_by_key(|a| a.to_lowercase());
        let mut playlists: Vec<String> = std::fs::read_dir(prontos.join("Playlists"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let ext = p.extension()?.to_string_lossy().to_lowercase();
                (ext == "m3u8" || ext == "m3u").then(|| p.file_stem().map(|s| s.to_string_lossy().into_owned()))?
            })
            .collect();
        playlists.sort_by_key(|p| p.to_lowercase());
        playlists.dedup();
        (artistas, playlists)
    }
}
