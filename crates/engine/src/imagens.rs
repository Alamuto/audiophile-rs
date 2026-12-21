//! Capas de álbum e fotos de artista: a escolha automática, a busca da oficial e a escolha da pessoa. Nada muda nos
//! arquivos de música: tudo fica no banco e nas pastas de capas e de artistas.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use core_library::capa_album::{Assinatura, Imagens, coletanea};
use core_library::capas;
use core_library::colecao::{Album, Colecao};
use core_meta::http::ErroRede;
use core_meta::imagens as fontes;
use core_model::Event;

use crate::Motor;
use crate::fundo::{arquivo_do_artista, chave_do_artista};
use crate::plugins::ImagemDePlugin;

/// De onde vem uma opção da tela de escolher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origem {
    /// Já está nas faixas do disco.
    Faixas,
    /// Já está no app, mas não nas faixas: a oficial baixada antes, a foto automática.
    Guardada,
    /// Trazida pela pessoa.
    Arquivo,
    /// Trazida por um plugin de dados (o nome dele vai no detalhe).
    Plugin,
    Lancamento(String),
    Grupo(String),
    /// Uma foto do Commons (endereço).
    Commons(String),
}

/// Uma imagem que pode ser oferecida; baixar é outro passo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidata {
    pub origem: Origem,
    /// O que a distingue das outras (edição, ano; nas fotos, autor e licença).
    pub detalhe: String,
    /// O nome do arquivo no Commons, guardado como crédito da foto.
    pub arquivo: String,
}

/// Uma imagem pronta para mostrar e escolher.
#[derive(Debug, Clone, PartialEq)]
pub struct Opcao {
    /// A reduzida e quadrada, para mostrar.
    pub imagem: PathBuf,
    /// A inteira, para guardar.
    pub inteira: PathBuf,
    pub detalhe: String,
    pub arquivo: String,
    pub origem: Origem,
    pub assinatura: Option<Assinatura>,
}

/// Quem é o álbum, para procurar a capa dele.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Disco {
    pub chave: String,
    pub titulo: String,
    pub artistas: Vec<String>,
    pub ano: u32,
    pub coletanea: bool,
    pub ids: Vec<i64>,
}

/// Uma cópia quadrada e pequena da imagem, para a grade de escolher: a tela só recorta em retângulo, e uma foto em
/// pé passaria dos cantos arredondados. Corta no meio; numa foto em pé, mais para cima, onde costuma estar o rosto.
fn quadrada(mini: &Path, pasta: &Path) -> Option<PathBuf> {
    let nome = mini.file_stem()?.to_string_lossy().replace("-512", "");
    let destino = pasta.join(format!("{nome}-q.jpg"));
    if destino.exists() {
        return Some(destino);
    }
    let img = image::open(mini).ok()?;
    let (l, a) = (img.width(), img.height());
    let lado = l.min(a).max(1);
    let y = ((a - lado) as f32 * 0.2) as u32;
    let q = img
        .crop_imm((l - lado) / 2, y, lado, lado)
        .resize_exact(256, 256, image::imageops::FilterType::Triangle);
    std::fs::create_dir_all(pasta).ok()?;
    q.to_rgb8().save(&destino).ok()?;
    Some(destino)
}

/// Como estão as capas da coleção ("artista · álbum").
#[derive(Debug, Clone, Default)]
pub struct ResumoCapas {
    pub albuns: usize,
    pub sem_capa: Vec<String>,
    pub incertas: Vec<String>,
}

const OPCOES: usize = 24;

impl Disco {
    pub fn de(c: &Colecao, a: &Album) -> Self {
        let mut artistas = vec![a.artista.clone()];
        for &i in &a.faixas {
            for n in c.faixas[i].artistas_album.iter().chain(c.faixas[i].artistas.first()) {
                if !artistas.contains(n) {
                    artistas.push(n.clone());
                }
            }
        }
        let sem_nome = a.faixas.first().is_none_or(|&i| c.faixas[i].album.trim().is_empty());
        Self {
            chave: a.chave.clone(),
            titulo: if sem_nome { String::new() } else { a.titulo.clone() },
            coletanea: coletanea(&a.artista),
            artistas,
            ano: a.ano,
            ids: a.faixas.iter().map(|&i| c.faixas[i].id).collect(),
        }
    }

    fn nomes(&self) -> Vec<&str> {
        self.artistas.iter().map(String::as_str).collect()
    }
}

impl Motor {
    /// Escolhe a capa de cada álbum e guarda a que cada faixa passa a mostrar. Devolve os álbuns sem capa certa.
    pub(crate) fn acertar_capas(&self, col: &mut Colecao) -> crate::Res<Vec<usize>> {
        let (imagens, guardadas) = self.com_banco(|b| Ok((b.linhas_de_capas()?, b.capas_dos_albuns()?)))?;
        let (vistas, duvidas) = col.acertar_capas(Imagens::novas(&imagens), &guardadas);
        self.com_banco(|b| b.acertar_capas_vistas(&vistas))?;
        Ok(duvidas)
    }

    /// Lê como são as imagens dos discos com mais de uma (só elas precisam de comparação). Devolve quantas leu.
    pub(crate) fn ler_assinaturas(&self) -> crate::Res<usize> {
        let sem = self.com_banco(|b| b.capas_a_comparar())?;
        let dir = self.locais().capas();
        for lote in sem.chunks(100) {
            let ler = |h: &String| {
                let a = capas::assinatura(&dir, h).map_or_else(|| "-".to_owned(), |a| a.texto());
                (h.clone(), a)
            };
            let v: Vec<(String, String)> = lote.iter().map(ler).collect();
            self.com_banco(|b| b.gravar_assinaturas(&v))?;
        }
        Ok(sem.len())
    }

    /// Os álbuns cuja capa oficial ainda não foi procurada (ou foi antes de `antes_de`); os sem capa vêm primeiro.
    pub(crate) fn discos_sem_capa_certa(&self, antes_de: i64) -> crate::Res<Vec<Disco>> {
        let (col, mut duvidas) = self.colecao_e_duvidas()?;
        let ja = self.com_banco(|b| b.capas_dos_albuns())?;
        duvidas.sort_by_key(|&i| col.albuns[i].capa.is_some());
        Ok(duvidas
            .into_iter()
            .map(|i| &col.albuns[i])
            .filter(|a| ja.get(&a.chave).is_none_or(|g| g.tentada < antes_de))
            .map(|a| Disco::de(&col, a))
            .filter(|d| !d.titulo.is_empty())
            .collect())
    }

    pub fn resumo_das_capas(&self) -> crate::Res<ResumoCapas> {
        let (col, duvidas) = self.colecao_e_duvidas()?;
        let nome = |a: &Album| format!("{} · {}", a.artista, a.titulo);
        Ok(ResumoCapas {
            albuns: col.albuns.len(),
            sem_capa: col.albuns.iter().filter(|a| a.capa.is_none()).map(nome).collect(),
            incertas: duvidas.into_iter().map(|i| nome(&col.albuns[i])).collect(),
        })
    }

    /// Procura a capa oficial de um disco e a guarda. `true`: achou.
    pub(crate) fn buscar_capa_oficial(&self, d: &Disco) -> Result<bool, ErroRede> {
        let dir = self.locais().capas();
        let capa = self
            .capa_oficial(d)?
            .and_then(|b| capas::guardar(&dir, &b).ok())
            .or_else(|| {
                // a internet não tem: os plugins de dados da pessoa tentam
                let v = self.imagens_de_plugins(self.uma_faixa(&d.ids), false, &AtomicBool::new(false));
                v.iter().find_map(|i| capas::guardar(&dir, &i.dados).ok())
            });
        let agora = crate::sincronia::agora_s();
        let _ = self.com_banco(|b| b.gravar_capa_oficial(&d.chave, capa.as_ref(), agora));
        Ok(capa.is_some())
    }

    fn capa_oficial(&self, d: &Disco) -> Result<Option<Vec<u8>>, ErroRede> {
        if !d.coletanea {
            let achados = fontes::grupos(&d.artistas[0], &d.titulo)?;
            if let Some(g) = fontes::o_disco(&achados, &d.nomes(), &d.titulo, d.ano)
                && let Some(b) = fontes::capa_do_grupo(&g.mbid)?
            {
                return Ok(Some(b));
            }
        }
        // o ID nas etiquetas, se for mesmo o deste disco (uma faixa pode trazer o de uma coletânea)
        let mut ids: Vec<String> = Vec::new();
        for (_, _, mbid) in self.com_banco(|b| b.capas_das_faixas(&d.ids)).unwrap_or_default() {
            if !mbid.is_empty() && !ids.contains(&mbid) && ids.len() < 3 {
                ids.push(mbid);
            }
        }
        for mbid in ids {
            let Some(l) = core_meta::musicbrainz::lancamento(&mbid)? else {
                continue;
            };
            if !fontes::mesmo_titulo(&l.titulo, &d.titulo) {
                continue;
            }
            if let Some(b) = core_meta::musicbrainz::capa_frente(&mbid)? {
                return Ok(Some(b));
            }
            if let Some(b) = fontes::capa_do_grupo(&l.grupo)? {
                return Ok(Some(b));
            }
        }
        Ok(None)
    }

    // ------------------------------------------------------------------ a escolha da pessoa

    fn pasta_das_opcoes(&self) -> PathBuf {
        self.locais().dados.join("cache").join("opcoes")
    }

    /// Apaga as imagens baixadas para a última escolha.
    pub fn limpar_opcoes_de_imagem(&self) {
        let _ = std::fs::remove_dir_all(self.pasta_das_opcoes());
    }

    /// As imagens que já estão aqui para este disco, sem as repetidas; `atual`, a que ele mostra hoje, vem primeiro.
    pub fn capas_do_disco(&self, d: &Disco, atual: Option<&str>) -> Vec<Opcao> {
        let dir = self.locais().capas();
        let (guardada, faixas) = self
            .com_banco(|b| Ok((b.capas_dos_albuns()?.remove(&d.chave), b.capas_das_faixas(&d.ids)?)))
            .unwrap_or_default();
        let das_faixas: Vec<String> = faixas.into_iter().filter_map(|f| f.1).collect();
        let guardada = guardada.unwrap_or_default();
        let todas = atual
            .map(str::to_owned)
            .into_iter()
            .chain([guardada.escolhida, guardada.online])
            .chain(das_faixas.iter().cloned());
        let mut v: Vec<Opcao> = Vec::new();
        for h in todas.filter(|h| !h.is_empty()) {
            let mini = capas::miniatura(&dir, &h);
            let Some(imagem) = quadrada(&mini, &self.pasta_das_opcoes()) else {
                continue;
            };
            if !v.iter().any(|o| o.imagem == imagem) {
                let o = Opcao {
                    inteira: capas::inteira(&dir, &h).unwrap_or(mini),
                    imagem,
                    detalhe: String::new(),
                    arquivo: String::new(),
                    origem: if das_faixas.contains(&h) {
                        Origem::Faixas
                    } else {
                        Origem::Guardada
                    },
                    assinatura: capas::assinatura(&dir, &h),
                };
                somar_opcao(&mut v, o);
            }
        }
        v
    }

    /// As fotos do artista que já estão aqui: a de hoje primeiro, depois a automática.
    pub fn fotos_do_artista(&self, nome: &str) -> Vec<Opcao> {
        let chave = chave_do_artista(nome);
        let (hoje, automatica) = self
            .com_banco(|b| Ok((b.artista_info(&chave)?, b.foto_automatica(&chave)?)))
            .unwrap_or_default();
        let hoje = hoje.map(|a| (a.imagem, a.imagem_credito));
        let dir = self.locais().artistas();
        let mut v = Vec::new();
        for (imagem, credito) in hoje.into_iter().chain(automatica) {
            if !imagem.is_empty()
                && let Some(mut o) = self.opcao_de_arquivo(&dir.join(&imagem))
            {
                o.origem = Origem::Guardada;
                o.arquivo = credito;
                somar_opcao(&mut v, o);
            }
        }
        v
    }

    /// Uma imagem do disco como opção. `None`: não é uma imagem que dê para usar (JPEG, PNG, WebP…, até 20 MB).
    pub fn opcao_de_arquivo(&self, p: &Path) -> Option<Opcao> {
        let tamanho = std::fs::metadata(p).ok()?.len();
        if tamanho > 20 * 1024 * 1024 {
            return None;
        }
        let bytes = std::fs::read(p).ok()?;
        let c = Candidata {
            origem: Origem::Arquivo,
            detalhe: String::new(),
            arquivo: String::new(),
        };
        self.opcao_de_bytes(&c, &bytes)
    }

    /// O arquivo de uma destas faixas que esteja mesmo no disco.
    fn uma_faixa(&self, ids: &[i64]) -> Option<PathBuf> {
        let v = self.com_banco(|b| b.capas_das_faixas(ids)).ok()?;
        v.into_iter().map(|f| PathBuf::from(f.0)).find(|p| p.is_file())
    }

    fn imagens_de_plugins(
        &self,
        arquivo: Option<PathBuf>,
        do_artista: bool,
        cancelar: &AtomicBool,
    ) -> Vec<ImagemDePlugin> {
        arquivo.map_or_else(Vec::new, |p| self.plugins().imagens(&p, do_artista, cancelar))
    }

    fn opcoes_de_plugins(&self, v: Vec<ImagemDePlugin>) -> Vec<Opcao> {
        v.into_iter()
            .filter_map(|i| {
                let c = Candidata {
                    origem: Origem::Plugin,
                    detalhe: i.plugin,
                    arquivo: String::new(),
                };
                self.opcao_de_bytes(&c, &i.dados)
            })
            .collect()
    }

    /// As capas que os plugins de dados trazem para este disco. Demora: cada um roda numa cópia de uma faixa.
    pub fn capas_dos_plugins(&self, d: &Disco, cancelar: &AtomicBool) -> Vec<Opcao> {
        self.opcoes_de_plugins(self.imagens_de_plugins(self.uma_faixa(&d.ids), false, cancelar))
    }

    /// As fotos do artista que os plugins de dados deixam ao lado da cópia.
    pub fn fotos_dos_plugins(&self, nome: &str, cancelar: &AtomicBool) -> Vec<Opcao> {
        if self.plugins().ativos(crate::plugins::Tipo::Dados).is_empty() {
            return Vec::new();
        }
        let chave = chave_do_artista(nome);
        let dele = |f: &core_library::colecao::Faixa| f.artistas.first().is_some_and(|a| chave_do_artista(a) == chave);
        let ids: Vec<i64> = self
            .colecao()
            .map(|c| c.faixas.iter().filter(|f| dele(f)).map(|f| f.id).take(50).collect())
            .unwrap_or_default();
        self.opcoes_de_plugins(self.imagens_de_plugins(self.uma_faixa(&ids), true, cancelar))
    }

    /// As capas da internet para este disco, por baixar: a de cada edição; sem o disco certo, as dos parecidos.
    pub fn capas_da_internet(&self, d: &Disco) -> Result<Vec<Candidata>, ErroRede> {
        self.preparar_contato();
        if d.titulo.is_empty() {
            return Ok(Vec::new());
        }
        let grupo = |g: &fontes::Grupo| {
            let ano = if g.ano > 0 { g.ano.to_string() } else { String::new() };
            Candidata {
                origem: Origem::Grupo(g.mbid.clone()),
                detalhe: juntar(&[&g.titulo, &ano, &g.detalhe]),
                arquivo: String::new(),
            }
        };
        let achados = fontes::grupos(&d.artistas[0], &d.titulo)?;
        let mut v = Vec::new();
        if let Some(g) = fontes::o_disco(&achados, &d.nomes(), &d.titulo, d.ano) {
            v.push(grupo(&g));
            for (id, detalhe) in fontes::edicoes_com_capa(&g.mbid)? {
                v.push(Candidata {
                    origem: Origem::Lancamento(id),
                    detalhe,
                    arquivo: String::new(),
                });
            }
        } else {
            v.extend(fontes::do_artista(&achados, &d.nomes()).into_iter().map(grupo));
        }
        v.truncate(OPCOES);
        Ok(v)
    }

    /// As fotos do Commons para este artista, por baixar; a principal primeiro.
    pub fn fotos_da_internet(&self, nome: &str) -> Result<Vec<Candidata>, ErroRede> {
        self.preparar_contato();
        let chave = chave_do_artista(nome);
        let sabido = self.com_banco(|b| b.artista_info(&chave)).ok().flatten();
        let mut q = sabido.map(|a| a.wikidata).filter(|q| !q.is_empty());
        if q.is_none()
            && let Some(a) = core_meta::musicbrainz::buscar_artista(nome)?
        {
            q = core_meta::musicbrainz::artista(&a.mbid)?.and_then(|a| a.wikidata);
        }
        let Some(q) = q else { return Ok(Vec::new()) };
        let Some(ent) = core_meta::wikidata::entidade(&q)? else {
            return Ok(Vec::new());
        };
        let mut fotos = Vec::new();
        if let Some(arq) = &ent.imagem {
            fotos.extend(fontes::foto(arq)?);
        }
        if let Some(c) = &ent.categoria {
            for f in fontes::fotos(c, 60)? {
                if !fotos.contains(&f) {
                    fotos.push(f);
                }
            }
        }
        fotos.truncate(OPCOES);
        let candidata = |f: fontes::Foto| Candidata {
            origem: Origem::Commons(f.url),
            detalhe: f.credito,
            arquivo: f.arquivo,
        };
        Ok(fotos.into_iter().map(candidata).collect())
    }

    fn preparar_contato(&self) {
        core_meta::musicbrainz::definir_contato(&self.config().esteira.contato_musicbrainz);
    }

    /// Baixa uma candidata para mostrar. `Ok(None)`: não existe mais ou não abre.
    pub fn baixar_opcao(&self, c: &Candidata) -> Result<Option<Opcao>, ErroRede> {
        let bytes = match &c.origem {
            Origem::Grupo(id) => fontes::capa_do_grupo(id),
            Origem::Lancamento(id) => core_meta::musicbrainz::capa_frente(id),
            Origem::Commons(url) => fontes::baixar_do_commons(url),
            Origem::Faixas | Origem::Guardada | Origem::Arquivo | Origem::Plugin => Ok(None),
        }?;
        Ok(bytes.and_then(|b| self.opcao_de_bytes(c, &b)))
    }

    fn opcao_de_bytes(&self, c: &Candidata, bytes: &[u8]) -> Option<Opcao> {
        let dir = self.pasta_das_opcoes();
        std::fs::create_dir_all(&dir).ok()?;
        let hash = capas::guardar(&dir, bytes).ok()?.hash;
        let mini = capas::miniatura(&dir, &hash);
        Some(Opcao {
            imagem: quadrada(&mini, &dir)?,
            inteira: capas::inteira(&dir, &hash).unwrap_or(mini),
            detalhe: c.detalhe.clone(),
            arquivo: c.arquivo.clone(),
            origem: c.origem.clone(),
            assinatura: capas::assinatura(&dir, &hash),
        })
    }

    /// A pessoa escolheu a capa deste álbum?
    pub fn capa_foi_escolhida(&self, chave: &str) -> bool {
        self.com_banco(|b| b.capas_dos_albuns())
            .is_ok_and(|v| v.get(chave).is_some_and(|c| !c.escolhida.is_empty()))
    }

    /// A pessoa escolheu a foto deste artista?
    pub fn foto_foi_escolhida(&self, nome: &str) -> bool {
        self.com_banco(|b| b.foto_escolhida(&chave_do_artista(nome)))
            .is_ok_and(|v| v)
    }

    /// A capa deste álbum passa a ser esta imagem (`None`: volta ao automático).
    pub fn escolher_capa(&self, chave: &str, imagem: Option<&Path>) -> Result<(), String> {
        let capa = match imagem {
            Some(p) => {
                let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
                Some(capas::guardar(&self.locais().capas(), &bytes).map_err(|e| e.to_string())?)
            }
            None => None,
        };
        self.com_banco(|b| b.escolher_capa_do_album(chave, capa.as_ref()))
            .map_err(|e| e.to_string())?;
        self.avisar(Event::CoversChanged { tracks: 1 });
        Ok(())
    }

    /// A foto deste artista passa a ser esta imagem, com o crédito dela (`None`: volta à automática).
    pub fn escolher_foto(&self, nome: &str, imagem: Option<(&Path, &str)>) -> Result<(), String> {
        let chave = chave_do_artista(nome);
        let (mut arquivo, mut credito) = (String::new(), "");
        if let Some((p, c)) = imagem {
            let dir = self.locais().artistas();
            let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
            // o nome muda com a imagem: a tela guarda as imagens pelo caminho e mostraria a anterior
            let base = arquivo_do_artista(&chave);
            let marca = &blake3::hash(&bytes).to_hex()[..12];
            arquivo = format!("{}-{marca}.jpg", base.trim_end_matches(".jpg"));
            credito = c;
            let destino = dir.join(&arquivo);
            std::fs::create_dir_all(&dir)
                .and_then(|()| std::fs::write(&destino, &bytes))
                .map_err(|e| e.to_string())?;
            if let Err(e) = capas::derivar_foto(&destino) {
                let _ = std::fs::remove_file(&destino);
                return Err(e.to_string());
            }
        }
        self.com_banco(|b| b.escolher_foto_do_artista(&chave, &arquivo, credito))
            .map_err(|e| e.to_string())?;
        self.acertar_mini(&chave);
        self.avisar(Event::ArtistInfoFound { key: chave });
        Ok(())
    }

    /// A foto quadrada do artista vai para a pasta de capas, de onde o celular a pede pelo hash.
    pub(crate) fn acertar_mini(&self, chave: &str) {
        if let Ok((a, minis)) = self.com_banco(|b| Ok((b.artista_info(chave)?, b.minis_dos_artistas()?))) {
            self.acertar_mini_de(chave, &a.map(|a| a.imagem).unwrap_or_default(), minis.get(chave));
        }
    }

    pub(crate) fn acertar_mini_de(&self, chave: &str, imagem: &str, antes: Option<&(String, String)>) {
        let mini = capas::miniatura_foto(&self.locais().artistas().join(imagem));
        // a foto automática guarda sempre o mesmo nome: o tamanho diz se ela mudou
        let de = if imagem.is_empty() {
            String::new()
        } else {
            format!("{imagem}|{}", std::fs::metadata(&mini).map_or(0, |m| m.len()))
        };
        if antes.map_or("", |a| a.1.as_str()) == de {
            return;
        }
        let hash = if imagem.is_empty() {
            String::new()
        } else {
            let feita = std::fs::read(&mini)
                .ok()
                .and_then(|b| capas::guardar(&self.locais().capas(), &b).ok());
            match feita {
                Some(c) => c.hash,
                None => return,
            }
        };
        let _ = self.com_banco(|b| b.gravar_mini_do_artista(chave, &hash, &de));
    }
}

/// Junta uma opção à lista se ela não se parece com outra que já está nela.
pub fn somar_opcao(v: &mut Vec<Opcao>, o: Opcao) -> bool {
    let repetida = v
        .iter()
        .any(|x| x.imagem == o.imagem || matches!((&x.assinatura, &o.assinatura), (Some(a), Some(b)) if a.parecida(b)));
    if !repetida {
        v.push(o);
    }
    !repetida
}

fn juntar(p: &[&str]) -> String {
    p.iter()
        .filter(|x| !x.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::Locais;

    fn motor(nome: &str) -> (Motor, PathBuf) {
        let d = std::env::temp_dir().join(format!("audiophile-imagens-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        (Motor::abrir(Locais::em(&d.join("dados"))).unwrap(), d)
    }

    /// Um PNG de listras; o nome do arquivo diz `.jpg` (é o que acontece com as fotos do Commons).
    fn figura(d: &Path, passo: u32) -> PathBuf {
        let p = d.join(format!("figura{passo}.jpg"));
        let img = image_de_listras(passo);
        std::fs::write(&p, img).unwrap();
        p
    }

    fn image_de_listras(passo: u32) -> Vec<u8> {
        // BMP de 24 bits, 64×64: não precisa de biblioteca para escrever
        let mut v = b"BM".to_vec();
        for x in [54 + 64 * 64 * 3, 0, 54, 40, 64, 64, 1 | 24 << 16, 0, 0, 0, 0, 0, 0_u32] {
            v.extend(x.to_le_bytes());
        }
        for i in 0..64 * 64_u32 {
            let c = if ((i % 64) / passo).is_multiple_of(2) { 230 } else { 20 };
            v.extend([c; 3]);
        }
        v
    }

    fn por_faixas(m: &Motor, dir: &Path, figuras: &[&Path]) {
        let faixas: Vec<core_store::Faixa> = figuras
            .iter()
            .enumerate()
            .map(|(i, f)| core_store::Faixa {
                caminho: format!("{}/{i}.flac", dir.display()),
                titulo: format!("T{i}"),
                artistas: ";Banda;".into(),
                album: "Disco".into(),
                chave_album: "disco".into(),
                duracao_ms: 200_000 + i as u64 * 9_000,
                leitura_ok: true,
                capa: Some(capas::guardar(&m.locais().capas(), &std::fs::read(f).unwrap()).unwrap()),
                capa_origem: "embutida".into(),
                ..Default::default()
            })
            .collect();
        m.com_banco(|b| {
            let p = b.adicionar_pasta(&dir.display().to_string())?;
            b.gravar_faixas(p, &faixas)
        })
        .unwrap();
    }

    #[test]
    fn a_capa_escolhida_vale_em_tudo_e_desfazer_devolve_a_de_cada_faixa() {
        let (m, d) = motor("capa");
        let (a, b, c) = (figura(&d, 4), figura(&d, 8), figura(&d, 16));
        por_faixas(&m, &d.join("m"), &[&a, &b, &c]);
        assert_eq!(m.ler_assinaturas().unwrap(), 3);
        assert_eq!(m.ler_assinaturas().unwrap(), 0, "uma vez só");
        let (col, duvidas) = m.colecao_e_duvidas().unwrap();
        assert_eq!(duvidas, [0], "três imagens diferentes: procura a oficial");
        assert!(col.albuns[0].capa.is_some(), "e mostra uma enquanto isso");
        let disco = Disco::de(&col, &col.albuns[0]);
        let opcoes = m.capas_do_disco(&disco, col.albuns[0].capa.as_deref());
        assert_eq!(opcoes.len(), 3);

        let minha = figura(&d, 32);
        let antes = std::fs::read(&minha).unwrap();
        m.escolher_capa(&disco.chave, Some(&m.opcao_de_arquivo(&minha).unwrap().inteira))
            .unwrap();
        assert!(m.capa_foi_escolhida(&disco.chave));
        let (col, duvidas) = m.colecao_e_duvidas().unwrap();
        let hash = blake3::hash(&antes).to_hex().to_string();
        assert!(duvidas.is_empty() && col.albuns[0].capa.as_ref() == Some(&hash));
        // o que o celular recebe é a mesma, em todas as faixas
        let versao = m.catalogo_do_celular().unwrap();
        let pc = m.com_banco(|b| b.faixas_do_pc()).unwrap();
        assert!(versao > 0 && pc.iter().all(|f| f.capa.as_ref() == Some(&hash)));

        m.escolher_capa(&disco.chave, None).unwrap();
        m.colecao().unwrap();
        let pc = m.com_banco(|b| b.faixas_do_pc()).unwrap();
        let capas: std::collections::HashSet<_> = pc.iter().map(|f| f.capa.clone()).collect();
        assert_eq!(capas.len(), 3, "cada faixa com a dela");
        assert!(m.catalogo_do_celular().unwrap() > versao, "o celular fica sabendo");
        drop(m);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_foto_escolhida_vai_ao_celular_e_a_ruim_e_recusada() {
        let (m, d) = motor("foto");
        let a = figura(&d, 4);
        por_faixas(&m, &d.join("m"), &[&a]);
        m.escolher_foto("Banda", Some((&figura(&d, 8), "Ana.jpg"))).unwrap();
        assert!(m.foto_foi_escolhida("Banda"));
        let info = m.com_banco(|b| b.artista_info("banda")).unwrap().unwrap();
        assert_eq!(info.imagem_credito, "Ana.jpg");
        assert!(m.locais().artistas().join(&info.imagem).exists());
        let mini = m.com_banco(|b| b.minis_dos_artistas()).unwrap()["banda"].0.clone();
        assert!(capas::miniatura(&m.locais().capas(), &mini).exists());
        // a faxina das capas não a leva
        assert!(m.com_banco(|b| b.capas_em_uso()).unwrap().contains(&mini));
        assert_eq!(m.fotos_do_artista("Banda").len(), 1);

        let texto = d.join("nota.jpg");
        std::fs::write(&texto, b"isto nao e uma imagem").unwrap();
        assert!(m.opcao_de_arquivo(&texto).is_none());
        assert!(m.escolher_foto("Banda", Some((&texto, ""))).is_err());
        assert!(m.foto_foi_escolhida("Banda"), "a de antes fica");

        m.escolher_foto("Banda", None).unwrap();
        assert!(!m.foto_foi_escolhida("Banda"));
        assert!(m.com_banco(|b| b.minis_dos_artistas()).unwrap().is_empty());
        drop(m);
        let _ = std::fs::remove_dir_all(&d);
    }
}
