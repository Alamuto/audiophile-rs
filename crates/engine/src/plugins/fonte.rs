//! O que vem antes do Soulseek nos pedidos (a [`Direta`] da esteira): cada pedido vira uma linha de execução que
//! descobre onde a música está e entrega a pasta com ela. Um link vem primeiro do próprio site, se ele oferecer o
//! arquivo; depois, do plugin que cuida daquele lugar. Se nada serve, diz por quê e a esteira segue para a rede.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use core_meta::links::{self, DoLink};
use core_pipeline::arquivos::limpar_nome;
use core_pipeline::esteira::{Andamento, Direta, Encomenda, e_link};
use core_pipeline::texto::tokens;
use tracing::{info, warn};

use super::regras::site_do_link;
use super::rodar::{Aviso, ErroRodar};
use super::{Plugin, Plugins, Tipo};

/// Quem sabe onde as músicas estão (trocável nos testes).
pub trait Onde: Send + Sync {
    fn identificar(&self, link: &str) -> Option<DoLink>;
    fn links(&self, consulta: &str, faixa: bool) -> Vec<String>;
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

    fn trabalhar(&self, e: &Encomenda, eu: &Arc<AtomicBool>) -> Result<(String, PathBuf), String> {
        let nao = || i18n::tr!("nenhum plugin tem esta música").to_owned();
        let parou = || eu.load(Ordering::Relaxed);
        let tem = !self.casa.ativos(Tipo::Baixar).is_empty();
        let prontos = self.casa.estado().primeiro && tem;
        let mut consulta = e.consulta.trim().to_owned();
        let mut candidatos: Vec<String> = Vec::new();
        let mut recusa = None;
        if e_link(&consulta) {
            let link = links::limpar(&consulta);
            let mut d = self.onde.identificar(&link);
            // o plugin de links também conhece a música, e diz onde mais ela está
            match self.casa.links(&link, eu) {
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
                let incerto = d.incerto();
                self.mesa.contar(
                    &e.pedido,
                    eu,
                    Andamento::Identificou {
                        consulta: consulta.clone(),
                        incerto,
                    },
                );
                // a esteira anota no próximo segundo; sem a pausa, a etapa seguinte escreveria por cima
                std::thread::sleep(Duration::from_millis(1500));
            }
        }
        if let Some(l) = candidatos.first().filter(|_| !parou()) {
            match self.do_site(e, l, &consulta, eu) {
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
                match self.baixar(e, l, &consulta, eu) {
                    Ok(x) => return Ok(x),
                    Err(ErroRodar::OutroSite) if *l == candidatos[0] => {
                        let nenhum = i18n::tr!("nenhum plugin ligado atende este site");
                        recusa = Some(recusa.map_or_else(|| nenhum.to_owned(), |r| format!("{r}; {nenhum}")));
                    }
                    Err(ErroRodar::OutroSite) => {}
                    Err(x) => recusa = Some(x.to_string()),
                }
            }
            if prontos && !e_link(&consulta) {
                // quem sabe procurar por palavras vem antes: não depende de ninguém ter guardado o link
                for p in self.casa.ativos(Tipo::Baixar) {
                    if let Some(m) = p.ficha.busca.as_deref().filter(|_| !parou()) {
                        match self.baixar_com(e, &p, &links::com_consulta(m, &consulta), &consulta, eu) {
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
                        match self.baixar(e, &l, &consulta, eu) {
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
            self.mesa.contar(&e.pedido, eu, Andamento::Baixando(quem.clone(), f));
        })?;
        Ok((quem, pasta))
    }

    fn baixar(
        &self,
        e: &Encomenda,
        link: &str,
        nome: &str,
        eu: &Arc<AtomicBool>,
    ) -> Result<(String, PathBuf), ErroRodar> {
        let p = self.casa.para_link(Tipo::Baixar, link)?;
        self.baixar_com(e, &p, link, nome, eu)
    }

    fn baixar_com(
        &self,
        e: &Encomenda,
        p: &Plugin,
        link: &str,
        nome: &str,
        eu: &Arc<AtomicBool>,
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
                self.mesa.contar(&e.pedido, eu, Andamento::Baixando(quem.clone(), f));
            }
        })?;
        Ok((quem, pasta))
    }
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
                    Ok((quem, pasta)) => (Andamento::Chegou(quem, pasta.clone()), Some(pasta)),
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

    fn fonte(nome: &str, com_plugin: bool, busca: Option<&str>, onde: Falso) -> (PathBuf, Fonte) {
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
}
