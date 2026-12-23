//! O que vem antes do Soulseek nos pedidos (a [`Direta`] da esteira): cada pedido vira uma linha de execução que
//! descobre onde a música está e entrega a pasta com ela. Um link vem primeiro do próprio site, se ele oferecer o
//! arquivo; depois, do plugin que cuida daquele lugar. Se nada serve, diz por quê e a esteira segue para a rede.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use core_meta::links::{self, DoLink, FaixaDoLink, ListaDoLink};
use core_pipeline::arquivos::{self, limpar_nome};
use core_pipeline::esteira::{Andamento, Direta, Encomenda, Faltou, e_link};
use core_pipeline::texto::tokens;
use tracing::{info, warn};

use super::regras::site_do_link;
use super::rodar::{Aviso, ErroRodar};
use super::{Plugin, Plugins, Tipo};

/// Quem sabe onde as músicas estão (trocável nos testes).
pub trait Onde: Send + Sync {
    fn identificar(&self, link: &str) -> Option<DoLink>;
    fn links(&self, consulta: &str, faixa: bool) -> Vec<String>;
    /// As faixas de um link de álbum ou de playlist (`None`: não é lista, ou ninguém soube dizer).
    fn faixas(&self, _link: &str) -> Option<ListaDoLink> {
        None
    }
}

/// O MusicBrainz e as consultas públicas dos sites.
pub struct Internet;

impl Onde for Internet {
    fn identificar(&self, link: &str) -> Option<DoLink> {
        links::identificar(link).unwrap_or_else(|e| {
            warn!("identificar o link: {e}");
            None
        })
    }

    fn links(&self, consulta: &str, faixa: bool) -> Vec<String> {
        links::onde_esta(consulta, faixa, |achado| mesma_coisa(consulta, achado)).unwrap_or_else(|e| {
            warn!("procurar os links: {e}");
            Vec::new()
        })
    }

    fn faixas(&self, link: &str) -> Option<ListaDoLink> {
        links::faixas(link).unwrap_or_else(|e| {
            warn!("as faixas do link: {e}");
            None
        })
    }
}

/// Como terminou o trabalho de um pedido.
enum Fim {
    Chegou(String, PathBuf),
    /// um álbum faixa por faixa, com as que faltaram
    Parte(String, PathBuf, Vec<Faltou>),
    /// uma playlist: o que pedir de cada faixa
    Lista(Vec<String>),
}

/// Que pedaço do pedido é este: a faixa `i` de `n` (o progresso conta o álbum inteiro).
#[derive(Clone, Copy)]
struct Parte {
    i: usize,
    n: usize,
}

impl Parte {
    const TUDO: Parte = Parte { i: 0, n: 1 };

    fn de(self, f: f32) -> f32 {
        (self.i as f32 + f.clamp(0.0, 1.0)) / self.n.max(1) as f32
    }

    fn sozinha(self) -> bool {
        self.n <= 1
    }
}

/// Todas as palavras pedidas estão no que se achou, e ele não tem muito mais que isso ("ao vivo", "remix"…): na
/// dúvida, melhor deixar para o Soulseek, que compara candidatos.
fn mesma_coisa(pedido: &str, achado: &str) -> bool {
    let (p, a) = (tokens(pedido), tokens(achado));
    !p.is_empty() && p.iter().all(|t| a.contains(t)) && a.len() <= p.len() + p.len().div_ceil(2)
}

struct Trabalho {
    andamento: Andamento,
    cancelar: Arc<AtomicBool>,
}

#[derive(Default)]
struct Mesa {
    trabalhos: Mutex<HashMap<String, Trabalho>>,
    /// quantos plugins baixam agora
    vagas: Mutex<usize>,
    vagou: Condvar,
}

impl Mesa {
    /// Conta como vai, se ainda interessa a alguém.
    fn contar(&self, pedido: &str, eu: &Arc<AtomicBool>, a: Andamento) -> bool {
        let mut t = self.trabalhos.lock().unwrap();
        match t.get_mut(pedido).filter(|t| Arc::ptr_eq(&t.cancelar, eu)) {
            Some(t) => {
                t.andamento = a;
                true
            }
            None => false,
        }
    }

    /// Espera uma vaga; `None`: cancelaram antes.
    fn entrar(&self, limite: usize, cancelar: &AtomicBool) -> Option<Vaga<'_>> {
        let mut n = self.vagas.lock().unwrap();
        while *n >= limite.max(1) {
            if cancelar.load(Ordering::Relaxed) {
                return None;
            }
            n = self.vagou.wait_timeout(n, Duration::from_millis(500)).unwrap().0;
        }
        *n += 1;
        Some(Vaga(self))
    }
}

struct Vaga<'a>(&'a Mesa);

impl Drop for Vaga<'_> {
    fn drop(&mut self) {
        *self.0.vagas.lock().unwrap() -= 1;
        self.0.vagou.notify_one();
    }
}

/// A pasta dos recebidos agora (a pessoa pode trocar).
type Recebidos = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;

#[derive(Clone)]
pub struct Fonte {
    casa: Plugins,
    recebidos: Recebidos,
    onde: Arc<dyn Onde>,
    mesa: Arc<Mesa>,
}

impl Fonte {
    pub fn nova(casa: Plugins, recebidos: Recebidos, onde: Arc<dyn Onde>) -> Self {
        if let Some(r) = recebidos() {
            super::usar::varrer(&r.join(".plugins"));
        }
        Fonte {
            casa,
            recebidos,
            onde,
            mesa: Arc::default(),
        }
    }

    /// O pedido inteiro. Um link de álbum ou de playlist vira a lista de faixas: a playlist vira um pedido por
    /// faixa; o álbum é tentado inteiro e, se não vier, faixa por faixa (o plugin de links só aceita uma faixa).
    fn trabalhar(&self, e: &Encomenda, eu: &Arc<AtomicBool>) -> Result<Fim, String> {
        let link = e_link(&e.consulta).then(|| links::limpar(e.consulta.trim()));
        let lista = link
            .as_deref()
            .filter(|l| !e.so_plugins && !e.faixa && !links::e_de_faixa(l))
            .and_then(|l| self.onde.faixas(l));
        if let Some(l) = lista.as_ref().filter(|l| l.playlist) {
            self.identificou(e, eu, &l.titulo, true, Parte::TUDO);
            info!(faixas = l.faixas.len(), "playlist pelo link");
            return Ok(Fim::Lista(l.faixas.iter().map(FaixaDoLink::consulta).collect()));
        }
        let conhecida = lista.as_ref().filter(|l| !l.artista.is_empty()).map(|l| DoLink {
            artista: l.artista.clone(),
            titulo: l.titulo.clone(),
        });
        let recusa = match self.buscar(e, eu, Parte::TUDO, conhecida) {
            Ok((quem, pasta)) => return Ok(Fim::Chegou(quem, pasta)),
            Err(r) => r,
        };
        match lista {
            Some(l) if !eu.load(Ordering::Relaxed) => self.faixa_por_faixa(e, eu, &l, recusa),
            _ => Err(recusa),
        }
    }

    /// O link (ou as palavras) diz que música é: a esteira anota.
    fn identificou(&self, e: &Encomenda, eu: &Arc<AtomicBool>, consulta: &str, incerto: bool, parte: Parte) {
        if !parte.sozinha() {
            return; // uma faixa do álbum: o pedido continua sendo o álbum
        }
        self.mesa.contar(
            &e.pedido,
            eu,
            Andamento::Identificou {
                consulta: consulta.to_owned(),
                incerto,
            },
        );
        // a esteira anota no próximo segundo; sem a pausa, a etapa seguinte escreveria por cima
        std::thread::sleep(Duration::from_millis(1500));
    }

    /// O álbum que não veio inteiro: cada faixa pelo link dela (ou pelas palavras), todas numa pasta só, com o
    /// número na frente. As que nenhum plugin trouxer seguem para o caminho normal.
    fn faixa_por_faixa(
        &self,
        e: &Encomenda,
        eu: &Arc<AtomicBool>,
        l: &ListaDoLink,
        recusa: String,
    ) -> Result<Fim, String> {
        if self.casa.ativos(Tipo::Baixar).is_empty() {
            return Err(recusa);
        }
        let recebidos =
            (self.recebidos)().ok_or_else(|| i18n::tr!("escolha a pasta da coleção primeiro").to_owned())?;
        let nome = if l.artista.is_empty() {
            l.titulo.clone()
        } else {
            format!("{} - {}", l.artista, l.titulo)
        };
        let album = arquivos::livre(&recebidos.join(limpar_nome(&nome)));
        let n = l.faixas.len();
        let mut faltam = Vec::new();
        let mut fontes: Vec<String> = Vec::new();
        info!(faixas = n, "álbum faixa por faixa");
        for (i, f) in l.faixas.iter().enumerate() {
            if eu.load(Ordering::Relaxed) {
                let _ = std::fs::remove_dir_all(&album);
                return Err(i18n::tr!("cancelado").to_owned());
            }
            let sub = Encomenda {
                pedido: e.pedido.clone(),
                consulta: f.consulta(),
                faixa: true,
                so_plugins: e.so_plugins,
            };
            let conhecida = DoLink {
                artista: f.artista.clone(),
                titulo: f.titulo.clone(),
            };
            let veio = self
                .buscar(&sub, eu, Parte { i, n }, Some(conhecida))
                .map_err(|x| x.to_string())
                .and_then(|(quem, pasta)| juntar_faixa(&pasta, &album, f.numero).map(|()| quem));
            match veio {
                Ok(quem) => fontes.push(quem),
                Err(x) => {
                    info!(faixa = f.numero, "faixa não veio pelos plugins: {x}");
                    faltam.push(Faltou {
                        titulo: f.titulo.clone(),
                        numero: f.numero,
                    });
                }
            }
        }
        let Some(quem) = mais_comum(&fontes) else {
            let _ = std::fs::remove_dir_all(&album);
            let nenhuma = i18n::tr!("nenhuma faixa do álbum veio pelos plugins");
            return Err(format!("{recusa}; {nenhuma}"));
        };
        Ok(if faltam.is_empty() {
            Fim::Chegou(quem, album)
        } else {
            Fim::Parte(quem, album, faltam)
        })
    }

    /// Uma tentativa: o site do link, o plugin do site, os outros lugares onde a música está. `conhecida`: já se
    /// sabe que música é (veio da lista do álbum), e não é preciso perguntar.
    fn buscar(
        &self,
        e: &Encomenda,
        eu: &Arc<AtomicBool>,
        parte: Parte,
        conhecida: Option<DoLink>,
    ) -> Result<(String, PathBuf), String> {
        let nao = || i18n::tr!("nenhum plugin tem esta música").to_owned();
        let parou = || eu.load(Ordering::Relaxed);
        let tem = !self.casa.ativos(Tipo::Baixar).is_empty();
        let prontos = self.casa.estado().primeiro && tem;
        let mut consulta = e.consulta.trim().to_owned();
        let mut candidatos: Vec<String> = Vec::new();
        let mut recusa = None;
        if e_link(&consulta) {
            let link = links::limpar(&consulta);
            // só plugins: quem diz que música é são eles (as fontes abertas ficam de fora)
            let mut d = conhecida.or_else(|| (!e.so_plugins).then(|| self.onde.identificar(&link)).flatten());
            // o plugin de links também conhece a música, e diz onde mais ela está (um por vez: um álbum de
            // muitas faixas não abre um programa por faixa de uma vez)
            let achado = match self.mesa.entrar(self.casa.estado().juntos, eu) {
                Some(_vaga) => self.casa.links(&link, eu),
                None => Err(ErroRodar::Cancelado),
            };
            match achado {
                Ok(a) => {
                    if d.as_ref().is_none_or(DoLink::incerto) && !a.titulo.is_empty() {
                        d = Some(DoLink {
                            artista: a.artista,
                            titulo: a.titulo,
                        });
                    }
                    candidatos.extend(a.links.into_iter().map(|(_, l)| l));
                }
                Err(ErroRodar::OutroSite) => {}
                Err(e) => info!("plugin de links: {e}"),
            }
            candidatos.insert(0, consulta.clone());
            if let Some(d) = d {
                consulta = d.consulta();
                self.identificou(e, eu, &consulta, d.incerto(), parte);
            }
        }
        if let Some(l) = candidatos.first().filter(|_| !parou() && !e.so_plugins) {
            match self.do_site(e, l, &consulta, eu, parte) {
                Ok(x) => return Ok(x),
                Err(x) => {
                    info!("o site do link: {x}");
                    recusa = Some(x.to_string());
                }
            }
        }
        if tem && !parou() {
            // o link que a pessoa escolheu vale sempre; os outros lugares, só com os plugins na frente
            let quantos = if prontos { candidatos.len() } else { 1 };
            for l in candidatos.iter().take(quantos) {
                match self.baixar(e, l, &consulta, eu, parte) {
                    Ok(x) => return Ok(x),
                    Err(ErroRodar::OutroSite) if *l == candidatos[0] => {
                        let nenhum = i18n::tr!("nenhum plugin ligado atende este site");
                        recusa = Some(recusa.map_or_else(|| nenhum.to_owned(), |r| format!("{r}; {nenhum}")));
                    }
                    Err(ErroRodar::OutroSite) => {}
                    Err(x) => recusa = Some(x.to_string()),
                }
            }
            if prontos && !e_link(&consulta) && !e.so_plugins {
                // quem sabe procurar por palavras vem antes: não depende de ninguém ter guardado o link
                for p in self.casa.ativos(Tipo::Baixar) {
                    if let Some(m) = p.ficha.busca.as_deref().filter(|_| !parou()) {
                        match self.baixar_com(e, &p, &links::com_consulta(m, &consulta), &consulta, eu, parte) {
                            Ok(x) => return Ok(x),
                            Err(x) => recusa = Some(x.to_string()),
                        }
                    }
                }
                let mut vistos = candidatos.clone();
                for l in self.onde.links(&consulta, e.faixa) {
                    if parou() {
                        break;
                    }
                    let mut todos = vec![l.clone()];
                    if let Ok(a) = self.casa.links(&l, eu) {
                        todos.extend(a.links.into_iter().map(|(_, l)| l));
                    }
                    for l in todos {
                        if vistos.contains(&l) {
                            continue;
                        }
                        vistos.push(l.clone());
                        match self.baixar(e, &l, &consulta, eu, parte) {
                            Ok(x) => return Ok(x),
                            Err(ErroRodar::OutroSite) => {}
                            Err(x) => recusa = Some(x.to_string()),
                        }
                    }
                }
            }
        }
        Err(match recusa {
            _ if e_link(&consulta) && recusa.is_none() => {
                i18n::tr!("não consegui saber que música é a deste link").to_owned()
            }
            Some(r) => r,
            None => nao(),
        })
    }

    /// O arquivo que o próprio site do link oferece.
    fn do_site(
        &self,
        e: &Encomenda,
        link: &str,
        nome: &str,
        eu: &Arc<AtomicBool>,
        parte: Parte,
    ) -> Result<(String, PathBuf), ErroRodar> {
        let recebidos = (self.recebidos)()
            .ok_or_else(|| ErroRodar::Falhou(i18n::tr!("escolha a pasta da coleção primeiro").to_owned()))?;
        let _vaga = self
            .mesa
            .entrar(self.casa.estado().juntos, eu)
            .ok_or(ErroRodar::Cancelado)?;
        let quem = site_do_link(link).unwrap_or_default();
        let quem = quem.trim_start_matches("www.").to_owned();
        let nome = if e_link(nome) { "" } else { nome };
        let pasta = self.casa.baixar_do_site(link, &recebidos, nome, e.faixa, eu, |f| {
            self.mesa
                .contar(&e.pedido, eu, Andamento::Baixando(quem.clone(), parte.de(f)));
        })?;
        Ok((quem, pasta))
    }

    fn baixar(
        &self,
        e: &Encomenda,
        link: &str,
        nome: &str,
        eu: &Arc<AtomicBool>,
        parte: Parte,
    ) -> Result<(String, PathBuf), ErroRodar> {
        let p = self.casa.para_link(Tipo::Baixar, link)?;
        self.baixar_com(e, &p, link, nome, eu, parte)
    }

    fn baixar_com(
        &self,
        e: &Encomenda,
        p: &Plugin,
        link: &str,
        nome: &str,
        eu: &Arc<AtomicBool>,
        parte: Parte,
    ) -> Result<(String, PathBuf), ErroRodar> {
        let recebidos = (self.recebidos)()
            .ok_or_else(|| ErroRodar::Falhou(i18n::tr!("escolha a pasta da coleção primeiro").to_owned()))?;
        let _vaga = self
            .mesa
            .entrar(self.casa.estado().juntos, eu)
            .ok_or(ErroRodar::Cancelado)?;
        let quem = p.ficha.nome.clone();
        info!(plugin = %p.ficha.id, "baixando por plugin");
        let nome = if e_link(nome) { quem.clone() } else { limpar_nome(nome) };
        let pasta = self.casa.baixar(p, link, &recebidos, &nome, eu, |a| {
            let f = match a {
                Aviso::Progresso(f) => *f,
                Aviso::Etapa(_) | Aviso::Faixa { .. } => 0.0,
                _ => return,
            };
            // o começo não apaga o que já andou
            if f > 0.0 || matches!(a, Aviso::Faixa { .. }) {
                self.mesa
                    .contar(&e.pedido, eu, Andamento::Baixando(quem.clone(), parte.de(f)));
            }
        })?;
        Ok((quem, pasta))
    }
}

/// Leva o áudio de uma faixa que chegou para a pasta do álbum, com o número na frente, e apaga o que sobrou.
fn juntar_faixa(pasta: &std::path::Path, album: &std::path::Path, numero: u32) -> Result<(), String> {
    let audio = arquivos::audio_em(pasta);
    let r = (|| {
        if audio.is_empty() {
            return Err(i18n::tr!("não veio nenhuma música").to_owned());
        }
        std::fs::create_dir_all(album).map_err(|e| e.to_string())?;
        for a in &audio {
            let nome = a.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let nome = if nome.starts_with(|c: char| c.is_ascii_digit()) {
                nome
            } else {
                format!("{numero:02} - {nome}")
            };
            let alvo = arquivos::livre(&album.join(limpar_nome(&nome)));
            if std::fs::rename(a, &alvo).is_err() {
                std::fs::copy(a, &alvo).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(pasta);
    r
}

fn mais_comum(v: &[String]) -> Option<String> {
    let mut conta: Vec<(&String, usize)> = Vec::new();
    for x in v {
        match conta.iter_mut().find(|(k, _)| *k == x) {
            Some((_, n)) => *n += 1,
            None => conta.push((x, 1)),
        }
    }
    conta.iter().max_by_key(|(_, n)| *n).map(|(k, _)| (*k).clone())
}

impl Direta for Fonte {
    fn comecar(&self, e: Encomenda) -> bool {
        let est = self.casa.estado();
        // um link sempre passa por aqui: mesmo sem plugin, é aqui que se descobre que música é
        if !e_link(&e.consulta) && (!est.primeiro || self.casa.ativos(Tipo::Baixar).is_empty()) {
            return false;
        }
        let cancelar = Arc::new(AtomicBool::new(false));
        let velho = self.mesa.trabalhos.lock().unwrap().insert(
            e.pedido.clone(),
            Trabalho {
                andamento: Andamento::Procurando,
                cancelar: cancelar.clone(),
            },
        );
        if let Some(v) = velho {
            v.cancelar.store(true, Ordering::Relaxed);
        }
        let eu = self.clone();
        std::thread::Builder::new()
            .name("plugin-baixar".into())
            .spawn(move || {
                let (a, pasta) = match eu.trabalhar(&e, &cancelar) {
                    Ok(Fim::Chegou(quem, pasta)) => (Andamento::Chegou(quem, pasta.clone()), Some(pasta)),
                    Ok(Fim::Parte(fonte, pasta, faltam)) => (
                        Andamento::ChegouParte {
                            fonte,
                            pasta: pasta.clone(),
                            faltam,
                        },
                        Some(pasta),
                    ),
                    Ok(Fim::Lista(l)) => (Andamento::Lista(l), None),
                    Err(m) => (Andamento::Nada(m), None),
                };
                if !eu.mesa.contar(&e.pedido, &cancelar, a)
                    && let Some(p) = pasta
                {
                    // cancelado no último instante: ninguém mais vai buscar
                    let _ = std::fs::remove_dir_all(p);
                }
            })
            .is_ok()
    }

    fn ver(&self, pedido: &str) -> Option<Andamento> {
        self.mesa
            .trabalhos
            .lock()
            .unwrap()
            .get(pedido)
            .map(|t| t.andamento.clone())
    }

    fn cancelar(&self, pedido: &str) {
        if let Some(t) = self.mesa.trabalhos.lock().unwrap().remove(pedido) {
            t.cancelar.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod testes {
    use std::path::Path;
    use std::time::Instant;

    use super::*;
    use crate::plugins::Ficha;

    struct Falso(Option<DoLink>, Vec<String>);

    impl Onde for Falso {
        fn identificar(&self, _: &str) -> Option<DoLink> {
            self.0.clone()
        }
        fn links(&self, _: &str, _: bool) -> Vec<String> {
            self.1.clone()
        }
    }

    /// Um plugin que grava `a.flac` com o link que recebeu; com "falha" no link, sai com erro.
    #[cfg(windows)]
    const BAIXA: &str = "@echo off\r\necho %~1| findstr falha >nul && (echo @audiophile {\"event\":\"error\",\"message\":\"fora do ar\"}& exit /b 1)\r\necho @audiophile {\"event\":\"progress\",\"value\":0.5}\r\necho %~1> \"%~2\\a.flac\"\r\necho @audiophile {\"event\":\"saved\",\"path\":\"a.flac\"}\r\n";
    #[cfg(unix)]
    const BAIXA: &str = "#!/bin/sh\ncase \"$1\" in *falha*) echo '@audiophile {\"event\":\"error\",\"message\":\"fora do ar\"}'; exit 1;; esac\necho '@audiophile {\"event\":\"progress\",\"value\":0.5}'\necho \"$1\" > \"$2/a.flac\"\necho '@audiophile {\"event\":\"saved\",\"path\":\"a.flac\"}'\n";

    fn fonte(nome: &str, com_plugin: bool, busca: Option<&str>, onde: impl Onde + 'static) -> (PathBuf, Fonte) {
        let d = std::env::temp_dir().join(format!("fonte-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let rec = d.join("recebidos");
        std::fs::create_dir_all(&rec).unwrap();
        let casa = Plugins::em(&d);
        if com_plugin {
            let prog = if cfg!(windows) { "p.cmd" } else { "p.sh" };
            let f = Ficha {
                tipo: Tipo::Baixar,
                sites: vec!["rede.example".into()],
                executavel: [(crate::plugins::ficha::plataforma().to_owned(), prog.to_owned())].into(),
                args: vec!["{url}".into(), "{output}".into()],
                busca: busca.map(Into::into),
                ..Ficha::de_teste("rede")
            };
            instalar(&casa, &f, prog);
        }
        (
            d,
            Fonte::nova(casa, Arc::new(move || Some(rec.clone())), Arc::new(onde)),
        )
    }

    fn instalar(c: &Plugins, f: &Ficha, prog: &str) {
        let d = c.instalados().join(&f.id);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("extension.json"), serde_json::to_string(f).unwrap()).unwrap();
        std::fs::write(d.join(prog), BAIXA).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(d.join(prog), std::fs::Permissions::from_mode(0o700)).unwrap();
        }
    }

    fn pedir(f: &Fonte, consulta: &str) -> bool {
        f.comecar(Encomenda {
            pedido: "1".into(),
            consulta: consulta.into(),
            faixa: true,
            so_plugins: false,
        })
    }

    fn fim(f: &Fonte) -> Andamento {
        let t = Instant::now();
        loop {
            match f.ver("1") {
                Some(a @ (Andamento::Chegou(..) | Andamento::Nada(_))) => return a,
                _ if t.elapsed() > Duration::from_secs(30) => panic!("não terminou"),
                _ => std::thread::sleep(Duration::from_millis(30)),
            }
        }
    }

    fn veio(a: &Andamento) -> String {
        let Andamento::Chegou(quem, pasta) = a else {
            panic!("{a:?}")
        };
        assert_eq!(quem, "rede");
        assert!(!pasta.parent().unwrap().join(".plugins").join("x").exists());
        std::fs::read_to_string(Path::new(pasta).join("a.flac")).unwrap()
    }

    #[test]
    fn sem_plugin_o_pedido_vai_direto_para_a_rede_e_so_o_link_para_aqui() {
        let (d, f) = fonte("sem", false, None, Falso(None, vec![]));
        assert!(!pedir(&f, "banda sol"));
        let base = crate::plugins::site::testes::servir(vec![("/1", "text/html", b"<p>nada</p>".to_vec())]);
        assert!(pedir(&f, &format!("{base}/1")));
        assert!(matches!(fim(&f), Andamento::Nada(m) if m.contains("site")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn o_site_do_link_vem_antes_do_plugin() {
        let base = crate::plugins::site::testes::servir(vec![("/sol.flac", "audio/flac", b"do site".to_vec())]);
        let (d, f) = fonte("site", true, None, Falso(None, vec![]));
        assert!(pedir(&f, &format!("{base}/sol.flac")));
        let Andamento::Chegou(quem, pasta) = fim(&f) else {
            panic!("não veio")
        };
        assert_eq!(quem, "127.0.0.1");
        assert_eq!(std::fs::read_to_string(pasta.join("sol.flac")).unwrap(), "do site");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn as_palavras_viram_link_pelo_catalogo_e_o_plugin_traz() {
        let onde = Falso(
            None,
            vec!["https://outro.example/1".into(), "https://rede.example/2".into()],
        );
        let (d, f) = fonte("cat", true, None, onde);
        assert!(pedir(&f, "banda sol"));
        assert!(veio(&fim(&f)).contains("https://rede.example/2"));
        // desligada a prioridade, volta a ser só a rede
        f.casa.preferir(false).unwrap();
        assert!(!pedir(&f, "banda sol"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn plugin_que_sabe_procurar_recebe_as_palavras() {
        let (d, f) = fonte(
            "busca",
            true,
            Some("https://rede.example/s?q={query}"),
            Falso(None, vec![]),
        );
        assert!(pedir(&f, "banda sol"));
        assert!(veio(&fim(&f)).contains("https://rede.example/s?q=banda"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn o_link_escolhido_vai_ao_plugin_mesmo_com_o_soulseek_na_frente() {
        let (d, f) = fonte("escolhido", true, None, Falso(None, vec![]));
        f.casa.preferir(false).unwrap();
        assert!(!pedir(&f, "banda sol"));
        assert!(pedir(&f, "https://rede.example/1"));
        assert!(matches!(fim(&f), Andamento::Chegou(..)), "o plugin não trouxe");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_falha_do_plugin_chega_com_o_motivo() {
        let (d, f) = fonte(
            "falha",
            true,
            None,
            Falso(None, vec!["https://rede.example/falha".into()]),
        );
        assert!(pedir(&f, "banda sol"));
        assert_eq!(fim(&f), Andamento::Nada("fora do ar".into()));
        assert!(
            std::fs::read_dir(d.join("recebidos"))
                .unwrap()
                .flatten()
                .all(|e| e.file_name() == ".plugins")
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sem_navegador_a_esteira_recebe_a_frase_e_segue() {
        let (d, f) = fonte(
            "navegador",
            true,
            None,
            Falso(None, vec!["https://rede.example/1".into()]),
        );
        let ficha = f.casa.instalados().join("rede/extension.json");
        let mut p = f.casa.listar()[0].ficha.clone();
        p.navegador = true;
        std::fs::write(ficha, serde_json::to_string(&p).unwrap()).unwrap();
        assert!(pedir(&f, "banda sol"));
        assert_eq!(
            fim(&f),
            Andamento::Nada(ErroRodar::SemNavegador("rede".into()).to_string())
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn so_serve_o_que_foi_pedido() {
        assert!(mesma_coisa("banda sol", "Banda Sol"));
        assert!(!mesma_coisa("banda sol", "Banda Lua"));
        assert!(!mesma_coisa("banda sol", "Banda Sol (Live at Some Place) [Remix]"));
    }

    /// O caso do diagnóstico: o link é de um álbum, e os plugins só aceitam faixa por faixa.
    struct ComLista(ListaDoLink);

    impl Onde for ComLista {
        fn identificar(&self, _: &str) -> Option<DoLink> {
            None
        }
        fn links(&self, _: &str, _: bool) -> Vec<String> {
            Vec::new()
        }
        fn faixas(&self, link: &str) -> Option<ListaDoLink> {
            link.contains("/album/").then(|| self.0.clone())
        }
    }

    fn lista(playlist: bool, links: &[&str]) -> ListaDoLink {
        ListaDoLink {
            artista: if playlist { String::new() } else { "Banda Sol".into() },
            titulo: "Sol e Chuva".into(),
            playlist,
            faixas: links
                .iter()
                .enumerate()
                .map(|(i, l)| FaixaDoLink {
                    artista: "Banda Sol".into(),
                    titulo: format!("Faixa {}", i + 1),
                    numero: i as u32 + 1,
                    link: Some((*l).into()),
                })
                .collect(),
        }
    }

    fn pedir_album(f: &Fonte, link: &str) -> bool {
        f.comecar(Encomenda {
            pedido: "1".into(),
            consulta: link.into(),
            faixa: false,
            so_plugins: false,
        })
    }

    #[test]
    fn link_de_album_vira_faixas_numa_pasta_so() {
        let l = lista(false, &["https://rede.example/track/1", "https://rede.example/track/2"]);
        let (d, f) = fonte("album", true, None, ComLista(l));
        assert!(pedir_album(&f, "https://loja.example/album/9"));
        let Andamento::Chegou(quem, pasta) = fim(&f) else {
            panic!("não veio")
        };
        assert_eq!(quem, "rede");
        assert_eq!(pasta.file_name().unwrap(), "Banda Sol - Sol e Chuva");
        let mut nomes: Vec<String> = std::fs::read_dir(&pasta)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        nomes.sort();
        assert_eq!(nomes, ["01 - a.flac", "02 - a.flac"]);
        assert!(
            std::fs::read_to_string(pasta.join("02 - a.flac"))
                .unwrap()
                .contains("track/2")
        );
        // só a pasta do álbum ficou nos recebidos (as de cada faixa foram juntadas)
        let sobra: Vec<_> = std::fs::read_dir(d.join("recebidos"))
            .unwrap()
            .flatten()
            .filter(|e| e.file_name() != ".plugins")
            .collect();
        assert_eq!(sobra.len(), 1, "{sobra:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn faixa_que_nenhum_plugin_traz_fica_para_o_caminho_normal() {
        let l = lista(
            false,
            &[
                "https://rede.example/track/1",
                "https://rede.example/falha/2",
                "https://rede.example/track/3",
            ],
        );
        let (d, f) = fonte("album-parte", true, None, ComLista(l));
        assert!(pedir_album(&f, "https://loja.example/album/9"));
        let a = fim_parte(&f);
        let Andamento::ChegouParte { fonte, pasta, faltam } = a else {
            panic!("{a:?}")
        };
        assert_eq!(fonte, "rede");
        assert_eq!(
            faltam,
            [Faltou {
                titulo: "Faixa 2".into(),
                numero: 2
            }]
        );
        assert_eq!(arquivos::audio_em(&pasta).len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn link_de_playlist_vira_um_pedido_por_faixa() {
        let l = lista(true, &["https://rede.example/track/1", "https://rede.example/track/2"]);
        let (d, f) = fonte("playlist", true, None, ComLista(l));
        assert!(pedir_album(&f, "https://loja.example/album/7"));
        assert_eq!(
            fim_parte(&f),
            Andamento::Lista(vec![
                "https://rede.example/track/1".into(),
                "https://rede.example/track/2".into()
            ])
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sem_plugin_de_baixar_o_album_sai_com_o_motivo_e_sem_pasta() {
        let l = lista(false, &["https://rede.example/track/1"]);
        let (d, f) = fonte("album-sem", false, None, ComLista(l));
        assert!(pedir_album(&f, "https://loja.example/album/9"));
        assert!(matches!(fim(&f), Andamento::Nada(_)));
        let sobra = std::fs::read_dir(d.join("recebidos")).unwrap().flatten().count();
        assert!(sobra <= 1, "nada sobrou além de .plugins");
        let _ = std::fs::remove_dir_all(&d);
    }

    fn fim_parte(f: &Fonte) -> Andamento {
        let t = Instant::now();
        loop {
            match f.ver("1") {
                Some(
                    a @ (Andamento::Chegou(..)
                    | Andamento::ChegouParte { .. }
                    | Andamento::Lista(_)
                    | Andamento::Nada(_)),
                ) => return a,
                _ if t.elapsed() > Duration::from_secs(60) => panic!("não terminou"),
                _ => std::thread::sleep(Duration::from_millis(30)),
            }
        }
    }
}
