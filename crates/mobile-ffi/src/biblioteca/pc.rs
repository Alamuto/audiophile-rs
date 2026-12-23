//! A coleção do PC dentro da biblioteca do celular (R11.4): importa o catálogo, casa cada faixa com o arquivo que já
//! está aqui, e manda ao PC o que mudou deste lado (o que tocou, "Amei").
//!
//! O caminho de uma faixa do PC é `pc:/<id>`, com ou sem arquivo no celular; ver `core_store::remoto`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Deref;
use std::sync::Arc;

use core_library::agrupar;
use core_library::colecao::Colecao;
use core_library::delimitado::de_delimitado;
use core_model::trava::Trava as _;
use core_store::remoto::{LinhaRemota, PREFIXO, Par, Remota, caminho_de, id_de};
use core_store::{Banco, Faixa};
use sync::catalogo::{Cabecalho, FaixaPc, PAGINA_MAX, Pagina, PlaylistPc};
use sync::celular::Celular;
use sync::protocolo::{Operacao, Ouvida, codigos};

use super::{Biblioteca, ErroBiblioteca, falhou};
use crate::{Aparelho, ErroAparelho, RT, invalido};

/// Onde a biblioteca guarda até onde leu do PC, e o que ainda não mandou.
const ERA: &str = "pc.era";
const VERSAO: &str = "pc.versao";
const APP: &str = "pc.app";
const AMEI: &str = "pc.amei";
const PASTA_SYNC: &str = "celular.pasta_sync";
/// Dois arquivos com a mesma identidade e até esta diferença de duração são a mesma gravação.
const FOLGA_MS: u64 = 3_000;
/// Num arquivo com outro título, só a mesma duração (o título foi corrigido num dos lados) prova que é a música: uma
/// cópia convertida difere da original em bem menos que isto.
const FOLGA_OUTRO_TITULO_MS: u64 = 500;
/// Reproduções por mensagem ao PC.
const OUVIDAS_POR_VEZ: usize = 500;

/// A coleção montada e o arquivo de cada faixa do PC que está no celular.
pub struct Montada {
    c: Colecao,
    /// `pc:/<id>` → (arquivo, é do próprio usuário).
    pub locais: HashMap<String, (String, bool)>,
}

impl Deref for Montada {
    type Target = Colecao;
    fn deref(&self) -> &Colecao {
        &self.c
    }
}

impl Montada {
    pub fn nova(c: Colecao, locais: HashMap<String, (String, bool)>) -> Self {
        Self { c, locais }
    }
}

/// Como terminou uma leitura do catálogo.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct LeituraDoPc {
    /// O PC sabe mandar a coleção (2.0). `false`: o app de lá precisa ser atualizado.
    pub suportado: bool,
    /// Mudou alguma coisa: releia a coleção.
    pub mudou: bool,
    pub recebidas: u32,
    pub sairam: u32,
    /// Faixas na coleção do PC.
    pub total: u64,
    /// A versão do app do PC.
    pub app: String,
}

/// O que se sabe da coleção do PC sem falar com ele.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct SituacaoDoPc {
    /// Já leu a coleção inteira ao menos uma vez.
    pub lida: bool,
    pub faixas: u32,
    /// Quantas têm o arquivo aqui, e quantas dessas são do próprio usuário.
    pub no_celular: u32,
    pub proprias: u32,
    pub app: String,
}

/// O que o player precisa para uma faixa do PC sem arquivo aqui.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FaixaDoPcInfo {
    pub id: String,
    /// Muda quando o som muda: faz parte da chave do cache.
    pub rev: String,
    pub local: Option<String>,
    pub proprio: bool,
}

/// O PC respondeu que conhece a operação? (o `eu` da 2.0 traz `recursos`)
fn sabe_ouvir(eu: &serde_json::Value) -> bool {
    eu["recursos"]
        .as_array()
        .is_some_and(|v| v.iter().any(|r| r.as_str() == Some("ouvir")))
}

fn enxuto(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Quem é a música: artista, álbum (sem "Deluxe", ano...) e título. Vazia sem título ou sem artista: não casa.
fn identidade(artistas_album: &str, artistas: &str, album: &str, titulo: &str) -> String {
    let artista = de_delimitado(artistas_album)
        .into_iter()
        .chain(de_delimitado(artistas))
        .find(|a| !a.trim().is_empty())
        .unwrap_or_default();
    let t = enxuto(titulo);
    if t.is_empty() || enxuto(&artista).is_empty() {
        return String::new();
    }
    format!(
        "{}|{}|{t}",
        enxuto(&artista),
        sync::manifesto::chave_aproximada(&artista, album)
    )
}

fn para_gravar(f: &FaixaPc) -> Remota {
    let nome = f.rel.rsplit('/').next().unwrap_or("").to_owned();
    Remota {
        id: f.id.clone(),
        faixa: Faixa {
            nome_arquivo: if nome.is_empty() { f.titulo.clone() } else { nome },
            tamanho: f.bytes,
            titulo: f.titulo.clone(),
            artistas: f.artistas.clone(),
            artistas_album: f.artistas_album.clone(),
            album: f.album.clone(),
            generos: f.generos.clone(),
            faixa_numero: f.faixa,
            disco_numero: f.disco,
            ano: f.ano,
            nota: f.nota,
            formato: f.formato.clone(),
            duracao_ms: f.duracao_ms,
            kbps: f.kbps,
            taxa: f.taxa,
            bits: f.bits,
            canais: 2,
            rg_faixa_ganho: f.rg_faixa_ganho,
            rg_faixa_pico: f.rg_faixa_pico,
            rg_album_ganho: f.rg_album_ganho,
            rg_album_pico: f.rg_album_pico,
            chave_album: agrupar::chave_album(&f.album, &de_delimitado(&f.artistas_album)),
            chave_album2: agrupar::chave_album2(&f.album),
            chave_artistas: agrupar::chave_artistas(&f.artistas, agrupar::SEPARADORES_PADRAO, &[]),
            capa: (!f.capa.is_empty()).then(|| core_store::Capa {
                hash: f.capa.clone(),
                mime: "image/jpeg".into(),
                largura: 0,
                altura: 0,
                bytes: 0,
            }),
            capa_origem: if f.capa.is_empty() { "" } else { "pc" }.into(),
            leitura_ok: true,
            ..Default::default()
        },
        amada: f.amada,
        adicionada_em: f.adicionada_em,
        rel: f.rel.clone(),
        rev: f.rev.clone(),
        chave: identidade(&f.artistas_album, &f.artistas, &f.album, &f.titulo),
        original: f.original,
        foto: f.foto.clone(),
    }
}

/// O arquivo que está no lugar da faixa é mesmo ela? O lugar sozinho não basta: o PC pode ter trocado o que há ali, e
/// tocaria uma música com o nome de outra. O que não se sabe (arquivo sem etiquetas, duração não lida) não reprova.
fn mesma_musica(r: &LinhaRemota, l: &core_store::LinhaColecao) -> bool {
    let (dela, daqui) = (r.chave.rsplit('|').next().unwrap_or(""), enxuto(&l.titulo));
    let mesmo_titulo = dela.is_empty() || daqui.is_empty() || dela == daqui;
    if r.duracao_ms == 0 || l.duracao_ms == 0 {
        return mesmo_titulo;
    }
    let folga = if mesmo_titulo { FOLGA_MS } else { FOLGA_OUTRO_TITULO_MS };
    r.duracao_ms.abs_diff(l.duracao_ms) <= folga
}

/// Acha o par de cada faixa do PC: pelo lugar (veio pela sincronização), pelo par de antes, e pela identidade com
/// duração parecida. Nos três é preciso ser a mesma música ([`mesma_musica`]). Cada arquivo serve a uma faixa só. Devolve os pares que mudaram e os que acabaram.
fn parear(
    remotas: &[LinhaRemota],
    locais: &[core_store::LinhaColecao],
    pasta: &str,
    veio_do_pc: &dyn Fn(&str) -> bool,
) -> (Vec<Par>, Vec<String>) {
    let barra = |s: &str| s.replace('\\', "/");
    let raiz = barra(pasta).trim_end_matches('/').to_owned();
    let por_caminho: HashMap<String, &core_store::LinhaColecao> =
        locais.iter().map(|l| (barra(&l.caminho), l)).collect();
    let mut usados: HashSet<&str> = HashSet::new();
    let mut par: BTreeMap<&str, (&str, bool)> = BTreeMap::new();
    if !raiz.is_empty() {
        for r in remotas.iter().filter(|r| !r.rel.is_empty()) {
            if let Some(l) = por_caminho.get(&format!("{raiz}/{}", r.rel))
                && mesma_musica(r, l)
                && usados.insert(&l.caminho)
            {
                par.insert(&r.id, (&l.caminho, !veio_do_pc(&r.rel)));
            }
        }
    }
    // o que é nosso: um arquivo baixado cujo álbum mudou de pasta no PC continua sendo o que veio de lá
    let proprio = |c: &str| match barra(c).strip_prefix(&format!("{raiz}/")) {
        Some(rel) if !raiz.is_empty() => !veio_do_pc(rel),
        _ => true,
    };
    for r in remotas {
        if let Some(a) = &r.local
            && !par.contains_key(r.id.as_str())
            && let Some(l) = por_caminho.get(&barra(a))
            && mesma_musica(r, l)
            && usados.insert(&l.caminho)
        {
            par.insert(&r.id, (&l.caminho, proprio(&l.caminho)));
        }
    }
    let mut livres: HashMap<String, Vec<&core_store::LinhaColecao>> = HashMap::new();
    for l in locais.iter().filter(|l| !usados.contains(l.caminho.as_str())) {
        let k = identidade(&l.artistas_album, &l.artistas, &l.album, &l.titulo);
        if !k.is_empty() {
            livres.entry(k).or_default().push(l);
        }
    }
    for r in remotas {
        if r.chave.is_empty() || par.contains_key(r.id.as_str()) {
            continue;
        }
        let Some(v) = livres.get_mut(&r.chave) else { continue };
        let melhor = v
            .iter()
            .enumerate()
            .map(|(i, l)| (l.duracao_ms.abs_diff(r.duracao_ms), i))
            .filter(|(d, _)| *d <= FOLGA_MS)
            .min();
        if let Some((_, i)) = melhor {
            let l = v.swap_remove(i);
            par.insert(&r.id, (&l.caminho, proprio(&l.caminho)));
        }
    }
    let mut novos = Vec::new();
    let mut fim = Vec::new();
    for r in remotas {
        match par.get(r.id.as_str()) {
            Some((l, p)) if r.local.as_deref() != Some(*l) || r.proprio != *p => novos.push(Par {
                id: r.id.clone(),
                local: (*l).to_owned(),
                proprio: *p,
            }),
            Some(_) => {}
            None if r.local.is_some() => fim.push(r.id.clone()),
            None => {}
        }
    }
    (novos, fim)
}

fn amei_pendente(b: &Banco) -> BTreeMap<String, bool> {
    b.ajuste(AMEI)
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn guardar_amei(b: &Banco, v: &BTreeMap<String, bool>) -> Result<(), ErroBiblioteca> {
    b.definir_ajuste(AMEI, &serde_json::to_string(v).unwrap_or_default())
        .map_err(falhou)
}

fn local(e: ErroBiblioteca) -> ErroAparelho {
    invalido(e)
}

impl Biblioteca {
    /// O caminho com que a coleção conhece este arquivo: `pc:/<id>` se ele é o par de uma faixa do PC.
    pub(super) fn canonico(&self, caminho: &str) -> String {
        if caminho.starts_with(PREFIXO) {
            return caminho.to_owned();
        }
        self.banco()
            .remoto_locais()
            .ok()
            .and_then(|m| m.get(caminho).map(|(id, _)| caminho_de(id)))
            .unwrap_or_else(|| caminho.to_owned())
    }

    pub(super) fn canonicos(&self, v: Vec<String>) -> Vec<String> {
        if v.iter().all(|c| c.starts_with(PREFIXO)) {
            return v;
        }
        let m = self.banco().remoto_locais().unwrap_or_default();
        v.into_iter()
            .map(|c| m.get(&c).map_or(c, |(id, _)| caminho_de(id)))
            .collect()
    }

    /// O arquivo de verdade, para ler etiquetas, letra e onda: o próprio, ou o par da faixa do PC.
    pub(super) fn no_disco(&self, caminho: &str) -> Option<String> {
        match id_de(caminho) {
            None => Some(caminho.to_owned()),
            Some(id) => self.banco().remoto_faixa(id).ok()??.local,
        }
    }

    /// Anota o "Amei" das faixas do PC, para mandar a ele.
    pub(super) fn anotar_amei(b: &Banco, caminhos: &[String], amada: bool) -> Result<(), ErroBiblioteca> {
        let ids: Vec<&str> = caminhos.iter().filter_map(|c| id_de(c)).collect();
        if ids.is_empty() {
            return Ok(());
        }
        let mut v = amei_pendente(b);
        for id in ids {
            v.insert(id.to_owned(), amada);
        }
        guardar_amei(b, &v)
    }

    fn casar(&self) -> Result<bool, ErroBiblioteca> {
        let mut b = Banco::abrir(&self.arquivo_banco).map_err(falhou)?;
        let remotas = b.remoto_linhas().map_err(falhou)?;
        if remotas.is_empty() {
            return Ok(false);
        }
        let cfg = self.config.trava().clone();
        let locais: Vec<_> = b
            .linhas_colecao()
            .map_err(falhou)?
            .into_iter()
            .filter(|l| !l.caminho.starts_with(PREFIXO) && !super::caminho_excluido(&l.caminho, &cfg))
            .collect();
        let pasta = b.ajuste(PASTA_SYNC).map_err(falhou)?.unwrap_or_default();
        let indice = if pasta.is_empty() {
            Default::default()
        } else {
            sync::recepcao::Indice::ler(std::path::Path::new(&pasta))
        };
        let (pares, fim) = parear(&remotas, &locais, &pasta, &|rel| indice.arquivos.contains_key(rel));
        if pares.is_empty() && fim.is_empty() {
            return Ok(false);
        }
        let amadas = b.remoto_casar(&pares, &fim).map_err(falhou)?;
        let c: Vec<String> = amadas.iter().map(|id| caminho_de(id)).collect();
        Self::anotar_amei(&b, &c, true)?;
        Ok(true)
    }

    /// Casa as faixas do PC com os arquivos daqui; chamado depois de cada varredura e de cada leitura do catálogo.
    pub(super) fn casar_com_o_pc(&self) -> Result<bool, ErroBiblioteca> {
        let mudou = self.casar()?;
        if mudou {
            self.sujar();
        }
        Ok(mudou)
    }

    fn playlists_do_catalogo(&self, v: Vec<PlaylistPc>) -> Result<u32, ErroBiblioteca> {
        self.aplicar_playlists(
            v.into_iter()
                .map(|p| (p.nome, p.faixas.iter().map(|id| caminho_de(id)).collect()))
                .collect(),
        )
    }

    async fn ler_catalogo(&self, cel: &Celular) -> Result<LeituraDoPc, ErroAparelho> {
        let eu = cel.chamar(Operacao::Eu).await?;
        let app_pc = eu["versao"].as_str().unwrap_or_default().to_owned();
        if !sabe_ouvir(&eu) {
            return Ok(LeituraDoPc {
                app: app_pc,
                ..Default::default()
            });
        }
        let (era, versao, conhecidas) = {
            let b = self.banco();
            let le = |k| b.ajuste(k).map_err(falhou).map_err(local);
            (
                le(ERA)?.unwrap_or_default(),
                le(VERSAO)?.and_then(|v| v.parse::<i64>().ok()).unwrap_or(0),
                b.remoto_linhas()
                    .map_err(invalido)?
                    .into_iter()
                    .map(|l| l.id)
                    .collect::<HashSet<_>>(),
            )
        };
        let mut r = LeituraDoPc {
            suportado: true,
            app: app_pc,
            ..Default::default()
        };
        let mut depois = String::new();
        let mut primeira: Option<Cabecalho> = None;
        let mut vistas: HashSet<String> = HashSet::new();
        let mut sairam: Vec<String> = Vec::new();
        let mut playlists = None;
        loop {
            let op = Operacao::Colecao {
                era: era.clone(),
                versao,
                depois: depois.clone(),
                app: env!("CARGO_PKG_VERSION").into(),
            };
            let (cab, corpo) = cel.cliente().baixar_corpo(op, PAGINA_MAX).await?;
            let cab: Cabecalho = serde_json::from_value(cab).map_err(invalido)?;
            // o PC trocou de banco no meio da leitura: recomeça na próxima vez
            if primeira.as_ref().is_some_and(|p| p.era != cab.era) {
                return Err(ErroAparelho::Remoto {
                    codigo: codigos::CONFLITO.into(),
                    mensagem: "a coleção do PC mudou; recomece a lista".into(),
                    repetir: true,
                });
            }
            let pagina: Pagina = sync::catalogo::abrir(&corpo).map_err(invalido)?;
            let (mais, total, tudo) = (cab.mais, cab.total, cab.tudo);
            if primeira.is_none() {
                primeira = Some(cab);
                playlists = pagina.playlists;
            }
            let ultimo = pagina.faixas.last().map(|f| f.id.clone());
            let mut novas = Vec::with_capacity(pagina.faixas.len());
            for f in pagina.faixas.iter().filter(|f| sync::catalogo::id_de_faixa(&f.id)) {
                if f.sumiu {
                    sairam.push(f.id.clone());
                } else {
                    novas.push(para_gravar(f));
                    if tudo {
                        vistas.insert(f.id.clone());
                    }
                }
            }
            r.total = total;
            r.recebidas += novas.len() as u32;
            {
                let mut b = self.banco();
                let minhas = amei_pendente(&b).into_keys().collect();
                b.remoto_gravar(&novas, &minhas).map_err(invalido)?;
            }
            match ultimo {
                Some(u) if mais && u > depois => depois = u,
                _ => break,
            }
        }
        let Some(cab) = primeira else { return Ok(r) };
        if cab.tudo {
            sairam.extend(conhecidas.iter().filter(|id| !vistas.contains(*id)).cloned());
        }
        sairam.retain(|id| conhecidas.contains(id));
        r.sairam = sairam.len() as u32;
        self.banco().remoto_sumiram(&sairam).map_err(invalido)?;
        let casou = self.casar_com_o_pc().map_err(local)?;
        let listas = match playlists {
            Some(p) => self.playlists_do_catalogo(p).map_err(local)?,
            None => 0,
        };
        {
            let b = self.banco();
            for (k, v) in [(ERA, cab.era), (VERSAO, cab.versao.to_string()), (APP, cab.app)] {
                b.definir_ajuste(k, &v).map_err(invalido)?;
            }
        }
        r.mudou = casou || listas > 0 || r.recebidas > 0 || r.sairam > 0;
        if r.mudou {
            self.sujar();
        }
        Ok(r)
    }

    async fn mandar(&self, cel: &Celular) -> Result<u32, ErroAparelho> {
        let mut n = 0;
        let pend = amei_pendente(&self.banco());
        for amada in [true, false] {
            let v: Vec<String> = pend
                .iter()
                .filter(|(_, a)| **a == amada)
                .map(|(id, _)| id.clone())
                .collect();
            for lote in v.chunks(OUVIDAS_POR_VEZ) {
                cel.chamar(Operacao::Amar {
                    faixas: lote.to_vec(),
                    amada,
                })
                .await?;
                n += lote.len() as u32;
                // o que a pessoa mudou de novo enquanto ia fica para a próxima
                let b = self.banco();
                let mut agora = amei_pendente(&b);
                agora.retain(|id, a| !(*a == amada && lote.contains(id)));
                guardar_amei(&b, &agora).map_err(local)?;
            }
        }
        loop {
            let v = self.banco().ouvidas_para_mandar(OUVIDAS_POR_VEZ).map_err(invalido)?;
            if v.is_empty() {
                return Ok(n);
            }
            let vezes = v
                .iter()
                .map(|(_, id, quando, ms)| Ouvida {
                    faixa: id.clone(),
                    quando: *quando,
                    ms: *ms,
                })
                .collect();
            cel.chamar(Operacao::Ouvidas { vezes }).await?;
            let linhas: Vec<i64> = v.iter().map(|l| l.0).collect();
            self.banco().ouvidas_mandadas(&linhas).map_err(invalido)?;
            n += v.len() as u32;
        }
    }
}

#[uniffi::export]
impl Biblioteca {
    /// A pasta em que a sincronização põe os arquivos (é por ela que a faixa do PC acha o arquivo daqui).
    pub fn definir_pasta_sync(&self, pasta: String) -> Result<(), ErroBiblioteca> {
        self.banco().definir_ajuste(PASTA_SYNC, &pasta).map_err(falhou)
    }

    /// Lê do PC o que mudou na coleção dele desde a última vez. Na primeira, tudo.
    pub async fn atualizar_do_pc(self: Arc<Self>, aparelho: Arc<Aparelho>) -> Result<LeituraDoPc, ErroAparelho> {
        let cel = aparelho.cel.clone();
        RT.spawn(async move {
            let _uma = self.lendo_pc.lock().await;
            self.ler_catalogo(&cel).await
        })
        .await
        .map_err(invalido)?
    }

    /// Manda ao PC o que tocou aqui e o que mudou no "Amei". Sem rede, fica para a próxima. Devolve quantos foram.
    pub async fn mandar_ao_pc(self: Arc<Self>, aparelho: Arc<Aparelho>) -> Result<u32, ErroAparelho> {
        let cel = aparelho.cel.clone();
        RT.spawn(async move {
            let _uma = self.lendo_pc.lock().await;
            self.mandar(&cel).await
        })
        .await
        .map_err(invalido)?
    }

    pub fn situacao_do_pc(&self) -> SituacaoDoPc {
        let b = self.banco();
        let l = b.remoto_linhas().unwrap_or_default();
        SituacaoDoPc {
            lida: b.ajuste(VERSAO).ok().flatten().is_some(),
            faixas: l.len() as u32,
            no_celular: l.iter().filter(|x| x.local.is_some()).count() as u32,
            proprias: l.iter().filter(|x| x.local.is_some() && x.proprio).count() as u32,
            app: b.ajuste(APP).ok().flatten().unwrap_or_default(),
        }
    }

    /// Uma faixa do PC pelo caminho `pc:/<id>`. `None`: não é do PC.
    pub fn faixa_do_pc(&self, caminho: String) -> Option<FaixaDoPcInfo> {
        let r = self.banco().remoto_faixa(id_de(&caminho)?).ok()??;
        Some(FaixaDoPcInfo {
            id: r.id,
            rev: r.rev,
            local: r.local,
            proprio: r.proprio,
        })
    }

    /// Os caminhos como a coleção os conhece (a fila guardada de antes da 2.0 tinha os dos arquivos).
    pub fn canonizar(&self, caminhos: Vec<String>) -> Vec<String> {
        self.canonicos(caminhos)
    }

    /// Esqueceu o PC: as faixas dele saem, e o uso das que têm arquivo aqui volta a ele.
    pub fn esquecer_pc(&self) -> Result<(), ErroBiblioteca> {
        self.banco().remoto_esquecer().map_err(falhou)?;
        self.sujar();
        Ok(())
    }

    /// Guarda uma capa que veio do PC, no lugar em que [`Self::caminho_capa`] a acha.
    pub fn guardar_capa(&self, hash: String, grande: bool, bytes: Vec<u8>) -> Option<String> {
        // o nome vira caminho: só o que um hash pode ter
        if !sync::catalogo::id_de_faixa(&hash) || !bytes.starts_with(&[0xff, 0xd8]) {
            return None;
        }
        let p = if grande {
            core_library::capas::miniatura(&self.capas, &hash)
        } else {
            core_library::capas::miniatura_grade(&self.capas, &hash)
        };
        std::fs::create_dir_all(p.parent()?).ok()?;
        let tmp = p.with_extension("parte");
        std::fs::write(&tmp, bytes).ok()?;
        std::fs::rename(&tmp, &p).ok()?;
        Some(p.to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use core_store::LinhaColecao;

    fn l(caminho: &str, titulo: &str, ms: u64) -> LinhaColecao {
        LinhaColecao {
            caminho: caminho.into(),
            titulo: titulo.into(),
            artistas: ";The Band;".into(),
            album: "Disco (Deluxe)".into(),
            duracao_ms: ms,
            ..Default::default()
        }
    }

    fn r(id: &str, titulo: &str, ms: u64, rel: &str) -> LinhaRemota {
        LinhaRemota {
            id: id.into(),
            rel: rel.into(),
            chave: identidade(";The Band;", "", "Disco", titulo),
            duracao_ms: ms,
            ..Default::default()
        }
    }

    #[test]
    fn casa_pelo_lugar_pela_identidade_e_um_para_um() {
        let locais = [
            l("/m/B/D/um.opus", "Um", 1_005),
            l("/x/dois.mp3", "Dois", 100_000),
            l("/x/dois ao vivo.mp3", "Dois", 300_000),
            l("/x/dois de novo.mp3", "Dois!", 100_500),
        ];
        let mut remotas = vec![
            r("1", "Um", 1_000, "B/D/um.opus"),
            r("2", "Dois", 101_000, "B/D/dois.opus"),
            r("3", "Três", 5, "B/D/tres.opus"),
        ];
        let (p, f) = parear(&remotas, &locais, "/m/", &|rel| rel == "B/D/um.opus");
        assert!(f.is_empty());
        let v: Vec<_> = p.iter().map(|p| (p.id.as_str(), p.local.as_str(), p.proprio)).collect();
        assert_eq!(
            v,
            [("1", "/m/B/D/um.opus", false), ("2", "/x/dois de novo.mp3", true)],
            "a duração mais perto vence"
        );
        // com os pares gravados, nada muda; o arquivo que saiu desfaz o par
        remotas[0].local = Some("/m/B/D/um.opus".into());
        remotas[1].local = Some("/x/dois de novo.mp3".into());
        remotas[1].proprio = true;
        let (p, f) = parear(&remotas, &locais, "/m", &|rel| rel == "B/D/um.opus");
        assert!(p.is_empty() && f.is_empty());
        let (p, f) = parear(&remotas, &locais[1..], "/m", &|_| true);
        assert!(p.is_empty());
        assert_eq!(f, ["1"]);
        // outra gravação da mesma música não casa, e sem título nada casa
        assert!(
            parear(&[r("9", "Dois", 200_000, "")], &locais, "/m", &|_| true)
                .0
                .is_empty()
        );
        assert_eq!(identidade(";A;", "", "B", "?!"), "");
    }

    #[test]
    fn o_lugar_nao_basta_tem_de_ser_a_mesma_musica() {
        let par = |r: LinhaRemota, l: &[LinhaColecao]| {
            let (p, f) = parear(&[r], l, "/m", &|_| true);
            (p.into_iter().map(|p| p.local).next(), f)
        };
        let aqui = "/m/B/D/01.opus";
        // o PC trocou o que há naquele lugar, e o celular ainda tem o de antes
        let outra = [l(aqui, "Outra", 200_000)];
        let de_antes = |mut x: LinhaRemota| {
            x.local = Some(aqui.into());
            x
        };
        let um = || r("1", "Um", 180_000, "B/D/01.opus");
        assert_eq!(par(um(), &outra), (None, vec![]));
        assert_eq!(
            par(de_antes(um()), &outra),
            (None, vec!["1".into()]),
            "e o par errado se desfaz"
        );
        // o arquivo recusado continua servindo à faixa que ele é
        let duas = [um(), r("2", "Outra", 200_100, "B/D/02.opus")];
        let (p, _) = parear(&duas, &outra, "/m", &|_| true);
        assert_eq!((p.len(), p[0].id.as_str(), p[0].local.as_str()), (1, "2", aqui));
        // a mesma música com o título corrigido, ou sem etiquetas, ou de duração não lida, continua casada
        let certo = |t: &str, ms| par(um(), &[l(aqui, t, ms)]).0.as_deref() == Some(aqui);
        assert!(certo("Um (corrigido)", 180_050) && certo("", 181_000) && certo("Um", 0) && certo("UM!", 182_000));
        // o mesmo nome noutra gravação (ao vivo, outra edição) não
        assert!(!certo("Um", 240_000));
    }
}
