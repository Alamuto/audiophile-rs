//! Onde os plugins entram no app: a letra que falta, os dados de um arquivo, os links equivalentes e o
//! download de um link.
//!
//! Plugin de letra ou de dados nunca mexe no arquivo da pessoa: recebe uma cópia numa pasta temporária, e
//! o app decide o que aproveitar.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use tracing::{debug, info};

use super::regras::Regras;
use super::rodar::{Aviso, ErroRodar, Trabalho, pode, rodar};
use super::{Efeito, Plugin, Plugins, Tipo};
use crate::Motor;

const PRAZO_CURTO: Duration = Duration::from_secs(60);
/// Resultados de cada plugin numa procura.
const MAX_RESULTADOS: usize = 60;
const PRAZO_BAIXAR: Duration = Duration::from_secs(6 * 3600);

/// Pasta temporária que some no fim.
pub(super) struct Bancada(pub(super) PathBuf);

impl Bancada {
    pub(super) fn em(raiz: &Path) -> std::io::Result<Self> {
        static N: AtomicU64 = AtomicU64::new(0);
        let d = raiz.join(format!("{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&d)?;
        Ok(Bancada(d))
    }

    fn copia_de(&self, arquivo: &Path) -> std::io::Result<PathBuf> {
        let nome = arquivo.file_name().ok_or(std::io::ErrorKind::InvalidInput)?;
        let d = self.0.join(nome);
        std::fs::copy(arquivo, &d)?;
        // a cópia herda o "só leitura" do original, e o plugin precisa gravar nela
        let mut p = std::fs::metadata(&d)?.permissions();
        #[allow(
            clippy::permissions_set_readonly_false,
            reason = "cópia temporária, só deste usuário"
        )]
        p.set_readonly(false);
        let _ = std::fs::set_permissions(&d, p);
        Ok(d)
    }
}

/// O app fechou no meio de um download: a pasta dele não serve mais. As de menos de um dia ficam (pode haver
/// outro programa aberto com os mesmos recebidos).
pub(super) fn varrer(raiz: &Path) {
    for e in std::fs::read_dir(raiz).into_iter().flatten().flatten() {
        let velha = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|t| t > Duration::from_secs(24 * 3600));
        if velha {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

impl Drop for Bancada {
    fn drop(&mut self) {
        // no Windows, um arquivo recém-fechado pode ficar preso por um instante (antivírus)
        for _ in 0..20 {
            match std::fs::remove_dir_all(&self.0) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(100)),
                _ => break,
            }
        }
    }
}

fn arquivos(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    v.sort();
    v
}

/// A pasta e as de dentro dela.
fn pastas(raiz: &Path) -> Vec<PathBuf> {
    let mut v = vec![raiz.to_path_buf()];
    let mut i = 0;
    while i < v.len() {
        let dentro = std::fs::read_dir(&v[i]).into_iter().flatten().flatten();
        // `file_type` não segue atalhos: nada fora da pasta
        let novas: Vec<PathBuf> = dentro
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .collect();
        v.extend(novas);
        i += 1;
    }
    v
}

fn com_extensao(p: &Path, quais: &[&str]) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| quais.iter().any(|q| q.eq_ignore_ascii_case(e)))
}

/// Uma imagem que um plugin de dados trouxe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImagemDePlugin {
    pub plugin: String,
    pub dados: Vec<u8>,
}

const IMAGENS: &[&str] = &["jpg", "jpeg", "png", "webp"];

/// O que um plugin de links disse de uma música.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Achado {
    pub titulo: String,
    pub artista: String,
    pub album: String,
    /// (serviço, link)
    pub links: Vec<(String, String)>,
}

/// Uma música que um plugin achou por palavras.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Resultado {
    pub titulo: String,
    pub artista: String,
    pub album: String,
    /// Como o plugin escreve ("FLAC 24/96").
    pub qualidade: String,
    pub link: String,
    pub plugin: String,
}

impl Plugins {
    /// Os ligados deste tipo que podem trabalhar aqui.
    pub fn ativos(&self, tipo: Tipo) -> Vec<Plugin> {
        let e = self.estado();
        self.listar()
            .into_iter()
            .filter(|p| {
                p.ficha.tipo == tipo
                    && !p.ficha.so_catalogo
                    && p.decisao.efeito != Efeito::Recusar
                    && p.ficha.programa().is_some()
                    && !e.desligados.contains(&p.ficha.id)
            })
            .collect()
    }

    /// O primeiro plugin deste tipo que cuida do link; o erro diz por que nenhum serve.
    pub fn para_link(&self, tipo: Tipo, link: &str) -> Result<Plugin, ErroRodar> {
        let (regras, _) = self.regras();
        // a regra do link vale antes de olhar os plugins: a resposta é a mesma com ou sem eles
        let d = regras.link(tipo, link);
        if d.efeito == Efeito::Recusar {
            return Err(ErroRodar::Recusado(d.frase()));
        }
        let mut nenhum = ErroRodar::OutroSite;
        for p in self.ativos(tipo) {
            if pode(&regras, &p, link).is_err() {
                continue;
            }
            // sem navegador, a vez é do próximo que cuide do mesmo site
            match self.pronto_para(&p.ficha) {
                Ok(()) => return Ok(p),
                Err(e) => nenhum = e,
            }
        }
        Err(nenhum)
    }

    fn opcoes_de(&self, p: &Plugin) -> Vec<(String, String)> {
        self.estado()
            .opcoes
            .get(&p.ficha.id)
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default()
    }

    fn bancada(&self) -> std::io::Result<Bancada> {
        Bancada::em(&self.raiz.join("tmp"))
    }

    fn letra_de(&self, p: &Plugin, arquivo: &Path, cancelar: &AtomicBool) -> Option<String> {
        self.letra_em(p, arquivo, cancelar)
            .inspect_err(|e| debug!(plugin = %p.ficha.id, erro = %e, "letra"))
            .ok()
            .flatten()
    }

    /// A letra de um plugin: `Ok(None)` quando ele rodou e não achou; o erro quando ele não respondeu.
    pub fn letra_em(&self, p: &Plugin, arquivo: &Path, cancelar: &AtomicBool) -> Result<Option<String>, ErroRodar> {
        let falha = |e: std::io::Error| ErroRodar::Falhou(e.to_string());
        let b = self.bancada().map_err(falha)?;
        let copia = b.copia_de(arquivo).map_err(falha)?;
        let t = Trabalho {
            link: "",
            arquivo: &copia,
            saida: &b.0,
            opcoes: &self.opcoes_de(p),
            prazo: PRAZO_CURTO,
        };
        rodar(self, p, &t, cancelar, |_| {})?;
        Ok(arquivos(&b.0)
            .into_iter()
            .filter(|f| com_extensao(f, &["lrc", "txt"]))
            .find_map(|f| std::fs::read_to_string(f).ok())
            .filter(|t| !t.trim().is_empty())
            .inspect(|_| info!(plugin = %p.ficha.id, "letra por plugin")))
    }

    /// A letra (texto do `.lrc` ou simples) pelo primeiro plugin que a trouxer.
    pub fn letra(&self, arquivo: &Path, cancelar: &AtomicBool) -> Option<String> {
        self.ativos(Tipo::Letras)
            .into_iter()
            .take_while(|_| !cancelar.load(Ordering::Relaxed))
            .find_map(|p| self.letra_de(&p, arquivo, cancelar))
    }

    /// A melhor letra dos plugins, na ordem deles: a primeira sincronizada (e para aí); sem nenhuma, a
    /// primeira simples.
    pub fn letra_melhor(&self, arquivo: &Path, cancelar: &AtomicBool) -> Option<String> {
        let mut simples = None;
        for p in self.ativos(Tipo::Letras) {
            if cancelar.load(Ordering::Relaxed) {
                break;
            }
            let Some(t) = self.letra_de(&p, arquivo, cancelar) else {
                continue;
            };
            if core_meta::letras::interpretar(&t).is_some_and(|l| l.sincronizada()) {
                return Some(t);
            }
            simples.get_or_insert(t);
        }
        simples
    }

    /// A letra de cada plugin que a tiver: (nome do plugin, texto).
    pub fn letras(&self, arquivo: &Path, cancelar: &AtomicBool) -> Vec<(String, String)> {
        self.ativos(Tipo::Letras)
            .into_iter()
            .take_while(|_| !cancelar.load(Ordering::Relaxed))
            .filter_map(|p| Some((p.ficha.nome.clone(), self.letra_de(&p, arquivo, cancelar)?)))
            .collect()
    }

    /// Procura por palavras em todos os plugins de baixar que sabem procurar. Quem não sabe listar entra com um
    /// resultado só: a própria procura. O erro só volta se ninguém respondeu.
    pub fn procurar(&self, q: &str, cancelar: &AtomicBool) -> Result<Vec<Resultado>, ErroRodar> {
        let regras = self.regras().0;
        let (mut v, mut erro, mut foi) = (Vec::new(), None, false);
        for p in self.ativos(Tipo::Baixar) {
            if p.ficha.busca.is_none() {
                continue;
            }
            if cancelar.load(Ordering::Relaxed) {
                return Err(ErroRodar::Cancelado);
            }
            match self.procurar_em(p, &regras, q, cancelar) {
                Ok(deste) => {
                    foi = true;
                    v.extend(deste);
                }
                Err(ErroRodar::Cancelado) => return Err(ErroRodar::Cancelado),
                Err(e) => erro = Some(e),
            }
        }
        match erro {
            Some(e) if !foi && v.is_empty() => Err(e),
            _ => Ok(v),
        }
    }

    /// A procura por palavras num plugin de baixar só (`regras` de [`Plugins::regras`]). Quem não sabe listar
    /// responde com um resultado só: a própria procura.
    pub fn procurar_em(
        &self,
        mut p: Plugin,
        regras: &Regras,
        q: &str,
        cancelar: &AtomicBool,
    ) -> Result<Vec<Resultado>, ErroRodar> {
        let Some(m) = p.ficha.busca.clone() else {
            return Ok(Vec::new());
        };
        let link = core_meta::links::com_consulta(&m, q);
        let nome = p.ficha.nome.clone();
        pode(regras, &p, &link).and_then(|()| self.pronto_para(&p.ficha))?;
        let Some(lista) = p.ficha.lista.take() else {
            return Ok(vec![Resultado {
                titulo: q.to_owned(),
                link,
                plugin: nome,
                ..Default::default()
            }]);
        };
        p.ficha.args = lista;
        let b = self.bancada().map_err(|e| ErroRodar::Falhou(e.to_string()))?;
        let t = Trabalho {
            link: &link,
            arquivo: Path::new(""),
            saida: &b.0,
            opcoes: &self.opcoes_de(&p),
            prazo: PRAZO_CURTO,
        };
        let mut deste: Vec<Resultado> = Vec::new();
        let r = rodar(self, &p, &t, cancelar, |a| {
            if let Aviso::Resultado(r) = a
                && deste.len() < MAX_RESULTADOS
            {
                deste.push(Resultado {
                    plugin: nome.clone(),
                    ..r.clone()
                });
            }
        });
        // o que veio antes de um erro vale (o cancelado, não)
        match r {
            Err(e) if deste.is_empty() || e == ErroRodar::Cancelado => return Err(e),
            _ => {}
        }
        // o que as regras recusam nem aparece
        Ok(deste
            .into_iter()
            .filter(|r| pode(regras, &p, &r.link).is_ok())
            .collect())
    }

    /// Onde mais está uma música, pelo nome: os links públicos dela e o que os plugins de links dizem deles.
    pub fn onde_mais(&self, consulta: &str, cancelar: &AtomicBool) -> Result<Achado, ErroRodar> {
        use super::fonte::{Internet, Onde};
        self.juntar_lugares(Internet.links(consulta, true), cancelar)
    }

    fn juntar_lugares(&self, achados: Vec<String>, cancelar: &AtomicBool) -> Result<Achado, ErroRodar> {
        let mut r = Achado::default();
        for l in &achados {
            match self.links(l, cancelar) {
                Ok(a) => {
                    r = a;
                    break;
                }
                Err(ErroRodar::Cancelado) => return Err(ErroRodar::Cancelado),
                Err(e) => debug!(erro = %e, "links"),
            }
        }
        for l in achados {
            if !r.links.iter().any(|(_, x)| *x == l)
                && let Some(s) = super::regras::site_do_link(&l)
            {
                r.links.push((s, l));
            }
        }
        Ok(r)
    }

    /// As imagens que os plugins de dados têm para esta música: a que puseram dentro da cópia e as que deixaram ao
    /// lado dela. Com `do_artista`, só as soltas chamadas `artist.*`; sem, todas as outras.
    pub fn imagens(&self, arquivo: &Path, do_artista: bool, cancelar: &AtomicBool) -> Vec<ImagemDePlugin> {
        use core_pipeline::metadados::editor::capa;
        let antes = capa(arquivo).map(|i| i.dados);
        let mut v: Vec<ImagemDePlugin> = Vec::new();
        for p in self.ativos(Tipo::Dados) {
            if cancelar.load(Ordering::Relaxed) {
                break;
            }
            let achadas = self.dados(&p, arquivo, "", cancelar, |copia| {
                let dentro = (!do_artista).then(|| capa(copia)).flatten().map(|i| i.dados);
                let soltas = copia.parent().map(arquivos).unwrap_or_default();
                let soltas = soltas.into_iter().filter(|f| {
                    let artista = f
                        .file_stem()
                        .is_some_and(|s| s.to_string_lossy().to_lowercase().starts_with("artist"));
                    com_extensao(f, IMAGENS)
                        && artista == do_artista
                        && std::fs::metadata(f).is_ok_and(|m| m.len() <= 20 * 1024 * 1024)
                });
                dentro
                    .into_iter()
                    .chain(soltas.filter_map(|f| std::fs::read(f).ok()))
                    .collect::<Vec<_>>()
            });
            match achadas {
                Ok(l) => {
                    for dados in l {
                        // a que a música já tinha não é novidade
                        if antes.as_ref() != Some(&dados) && !v.iter().any(|x| x.dados == dados) {
                            v.push(ImagemDePlugin {
                                plugin: p.ficha.nome.clone(),
                                dados,
                            });
                        }
                    }
                }
                Err(e) => debug!(plugin = %p.ficha.id, erro = %e, "imagem"),
            }
        }
        v
    }

    /// Roda um plugin de dados numa cópia e entrega a cópia já com as etiquetas dele a `ler`.
    pub fn dados<T>(
        &self,
        p: &Plugin,
        arquivo: &Path,
        link: &str,
        cancelar: &AtomicBool,
        ler: impl FnOnce(&Path) -> T,
    ) -> Result<T, ErroRodar> {
        let falha = |e: std::io::Error| ErroRodar::Falhou(e.to_string());
        let b = self.bancada().map_err(falha)?;
        let copia = b.copia_de(arquivo).map_err(falha)?;
        let t = Trabalho {
            link,
            arquivo: &copia,
            saida: &b.0,
            opcoes: &self.opcoes_de(p),
            prazo: PRAZO_CURTO * 2,
        };
        rodar(self, p, &t, cancelar, |_| {})?;
        Ok(ler(&copia))
    }

    /// Quem é a música de um link e onde mais ela está.
    pub fn links(&self, link: &str, cancelar: &AtomicBool) -> Result<Achado, ErroRodar> {
        let p = self.para_link(Tipo::Links, link)?;
        let b = self.bancada().map_err(|e| ErroRodar::Falhou(e.to_string()))?;
        let t = Trabalho {
            link,
            arquivo: Path::new(""),
            saida: &b.0,
            opcoes: &self.opcoes_de(&p),
            prazo: PRAZO_CURTO,
        };
        let mut a = Achado::default();
        rodar(self, &p, &t, cancelar, |x| match x {
            Aviso::Faixa { titulo, artista, album } => {
                a.titulo.clone_from(titulo);
                a.artista.clone_from(artista);
                a.album.clone_from(album);
            }
            Aviso::Links(l) => a.links.extend(l.iter().cloned()),
            _ => {}
        })?;
        Ok(a)
    }

    /// As faixas de um link de playlist, se o plugin de links do site souber listar: um evento `track` por
    /// faixa, na ordem. Um só `track` é a música do link, não uma lista (vazio).
    pub fn lista(&self, link: &str, cancelar: &AtomicBool) -> Result<Vec<Achado>, ErroRodar> {
        let p = self.para_link(Tipo::Links, link)?;
        let b = self.bancada().map_err(|e| ErroRodar::Falhou(e.to_string()))?;
        let t = Trabalho {
            link,
            arquivo: Path::new(""),
            saida: &b.0,
            opcoes: &self.opcoes_de(&p),
            prazo: PRAZO_CURTO,
        };
        let mut v = Vec::new();
        rodar(self, &p, &t, cancelar, |x| {
            if let Aviso::Faixa { titulo, artista, album } = x
                && !titulo.is_empty()
            {
                v.push(Achado {
                    titulo: titulo.clone(),
                    artista: artista.clone(),
                    album: album.clone(),
                    links: Vec::new(),
                });
            }
        })?;
        if v.len() < 2 {
            v.clear();
        }
        Ok(v)
    }

    /// Baixa um link com um plugin para uma pasta nova dentro dos recebidos. Nada vai direto para a coleção: quem
    /// chama entrega a pasta à esteira, que confere como qualquer outro arquivo.
    pub fn baixar(
        &self,
        p: &Plugin,
        link: &str,
        recebidos: &Path,
        nome: &str,
        cancelar: &AtomicBool,
        contar: impl FnMut(&Aviso),
    ) -> Result<PathBuf, ErroRodar> {
        let falha = |e: std::io::Error| ErroRodar::Falhou(e.to_string());
        let opcoes = self.opcoes_de(p);
        // no mesmo disco dos recebidos, com ponto na frente: a esteira não olha enquanto baixa
        let raiz = recebidos.join(".plugins");
        let marca = super::retomar::Marca::de(p, link, &opcoes);
        let (b, ponto) = match super::retomar::achar(&raiz, &marca) {
            Some((pasta, ponto)) => (Bancada(pasta), Some(ponto)),
            None => (Bancada::em(&raiz).map_err(falha)?, None),
        };
        let mut p = p.clone();
        if let Some(ponto) = &ponto {
            let mais = p
                .ficha
                .retomar
                .iter()
                .map(|a| if a == "{checkpoint}" { ponto.clone() } else { a.clone() });
            p.ficha.args.extend(mais);
        }
        let t = Trabalho {
            link,
            arquivo: Path::new(""),
            saida: &b.0,
            opcoes: &opcoes,
            prazo: PRAZO_BAIXAR,
        };
        let mut novo_ponto = None;
        let mut contar = contar;
        let r = rodar(self, &p, &t, cancelar, |a| {
            if let Aviso::Ponto(x) = a {
                novo_ponto = Some(x.clone());
            }
            contar(a);
        });
        let salvos = match r {
            Ok(v) => v,
            // parou no meio: guarda a pasta e o marcador para a próxima tentativa do mesmo link
            Err(e) => {
                if !matches!(e, ErroRodar::Cancelado)
                    && let Some(x) = novo_ponto.filter(|_| marca.serve())
                    && super::retomar::guardar(&b.0, &marca, &x).is_ok()
                {
                    std::mem::forget(b);
                }
                return Err(e);
            }
        };
        super::retomar::esquecer(&b.0);
        if salvos.is_empty() {
            return Err(ErroRodar::Falhou(
                i18n::tr!("o plugin terminou sem trazer nenhum arquivo").to_owned(),
            ));
        }
        let servico = p
            .ficha
            .servicos
            .iter()
            .find(|s| super::retomar::do_link(s, link))
            .cloned();
        if let (Some(pedida), menor) = p.ficha.qualidade_pedida(&opcoes, servico.as_deref())
            && !menor
            && let Some(veio) = salvos.iter().filter_map(|f| bits(f)).min()
        {
            let precisa = match pedida {
                super::ficha::Qualidade::Hires => 24,
                super::ficha::Qualidade::Cd => 16,
                super::ficha::Qualidade::Best => 0,
            };
            if veio < precisa {
                return Err(ErroRodar::Falhou(i18n::trf!(
                    "o plugin prometia {p} bits e trouxe {v}",
                    p = precisa,
                    v = veio
                )));
            }
        }
        for d in pastas(&b.0) {
            core_pipeline::conversao::capas::ajeitar_da_pasta(&d);
        }
        let destino = livre(&recebidos.join(nome));
        std::fs::rename(&b.0, &destino).map_err(falha)?;
        Ok(destino)
    }
}

impl Motor {
    pub fn plugins(&self) -> Plugins {
        Plugins::em(&self.locais().dados)
    }

    /// Os pedidos tentam primeiro um plugin de baixar.
    pub fn traz_por_plugin(&self) -> bool {
        let p = self.plugins();
        p.estado().primeiro && !p.ativos(Tipo::Baixar).is_empty()
    }
}

/// Os bits de um arquivo sem perdas; os outros não contam.
fn bits(f: &Path) -> Option<u32> {
    if !com_extensao(f, &["flac", "wav", "aiff", "aif", "alac", "m4a", "wv", "ape"]) {
        return None;
    }
    let l = core_library::tags::ler(f).faixa;
    (l.leitura_ok && l.bits > 0).then_some(l.bits)
}

/// O caminho, ou o primeiro "caminho 2", "caminho 3"… que ainda não existe.
pub(super) fn livre(p: &Path) -> PathBuf {
    let nome = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    (1..)
        .map(|n| {
            if n == 1 {
                p.to_path_buf()
            } else {
                p.with_file_name(format!("{nome} {n}"))
            }
        })
        .find(|c| !c.exists())
        .expect("sempre há um nome livre")
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::plugins::Ficha;

    fn casa(nome: &str) -> (PathBuf, Plugins) {
        let d = std::env::temp_dir().join(format!("usar-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = Plugins::em(&d);
        (d, p)
    }

    fn instalar(c: &Plugins, f: &Ficha, script: &str) {
        let d = c.instalados().join(&f.id);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("extension.json"), serde_json::to_string(f).unwrap()).unwrap();
        let prog = d.join(f.programa().unwrap());
        std::fs::write(&prog, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(prog, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
    }

    fn ficha(id: &str, tipo: Tipo, args: &[&str]) -> Ficha {
        let nome = if cfg!(windows) { "p.cmd" } else { "p.sh" };
        Ficha {
            tipo,
            sites: vec!["rede.example".into()],
            executavel: [(crate::plugins::ficha::plataforma().to_owned(), nome.to_owned())].into(),
            args: args.iter().map(|a| (*a).into()).collect(),
            ..Ficha::de_teste(id)
        }
    }

    #[cfg(windows)]
    const LETRA: &str = "@echo off\r\necho mexi>> \"%~1\"\r\necho [00:01.00]oi> \"%~dpn1.lrc\"\r\n";
    #[cfg(unix)]
    const LETRA: &str = "#!/bin/sh\necho mexi >> \"$1\"\necho '[00:01.00]oi' > \"${1%.*}.lrc\"\n";

    #[test]
    fn a_letra_vem_da_copia_e_o_original_nao_muda() {
        let (d, c) = casa("letra");
        instalar(&c, &ficha("l", Tipo::Letras, &["{file}"]), LETRA);
        let m = d.join("a.flac");
        std::fs::write(&m, b"original").unwrap();
        let nao = AtomicBool::new(false);
        assert_eq!(c.letra(&m, &nao).unwrap().trim(), "[00:01.00]oi");
        assert_eq!(std::fs::read(&m).unwrap(), b"original");
        assert!(!d.join("a.lrc").exists());
        assert!(arquivos(&c.raiz.join("tmp")).is_empty());
        // desligado, não roda
        c.ligar("l", false).unwrap();
        assert!(c.letra(&m, &nao).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(windows)]
    const LISTA: &str = "@echo off\r\necho @audiophile {\"event\":\"result\",\"title\":\"Sol\",\"quality\":\"FLAC\",\"url\":\"https://rede.example/1\"}\r\necho @audiophile {\"event\":\"result\",\"title\":\"Lua\",\"url\":\"https://loja.example/2\"}\r\n";
    #[cfg(unix)]
    const LISTA: &str = "#!/bin/sh\necho '@audiophile {\"event\":\"result\",\"title\":\"Sol\",\"quality\":\"FLAC\",\"url\":\"https://rede.example/1\"}'\necho '@audiophile {\"event\":\"result\",\"title\":\"Lua\",\"url\":\"https://loja.example/2\"}'\n";

    #[test]
    fn a_procura_lista_e_tira_o_link_de_que_o_plugin_nao_cuida() {
        let (d, c) = casa("procura");
        let mut f = ficha("r", Tipo::Baixar, &["{url}"]);
        f.busca = Some("https://rede.example/s?q={query}".into());
        f.lista = Some(vec!["--listar".into(), "{url}".into()]);
        instalar(&c, &f, LISTA);
        let nao = AtomicBool::new(false);
        let r = c.procurar("sol", &nao).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].titulo.as_str(), r[0].qualidade.as_str()), ("Sol", "FLAC"));
        assert_eq!(r[0].plugin, f.nome);
        // sem saber listar: um resultado só, a própria procura
        f.lista = None;
        instalar(&c, &f, LISTA);
        let r = c.procurar("sol", &nao).unwrap();
        assert_eq!(r[0].link, "https://rede.example/s?q=sol");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(windows)]
    const FAIXAS: &str = "@echo off\r\necho @audiophile {\"event\":\"track\",\"title\":\"Sol\",\"artist\":\"Banda\"}\r\necho @audiophile {\"event\":\"track\",\"title\":\"Lua\",\"artist\":\"Banda\"}\r\necho @audiophile {\"event\":\"track\",\"title\":\"\"}\r\n";
    #[cfg(unix)]
    const FAIXAS: &str = "#!/bin/sh\necho '@audiophile {\"event\":\"track\",\"title\":\"Sol\",\"artist\":\"Banda\"}'\necho '@audiophile {\"event\":\"track\",\"title\":\"Lua\",\"artist\":\"Banda\"}'\necho '@audiophile {\"event\":\"track\",\"title\":\"\"}'\n";
    #[cfg(windows)]
    const UMA: &str = "@echo off\r\necho @audiophile {\"event\":\"track\",\"title\":\"Sol\"}\r\n";
    #[cfg(unix)]
    const UMA: &str = "#!/bin/sh\necho '@audiophile {\"event\":\"track\",\"title\":\"Sol\"}'\n";

    #[test]
    fn varias_faixas_de_um_plugin_de_links_viram_a_lista() {
        let (d, c) = casa("lista");
        instalar(&c, &ficha("k", Tipo::Links, &["{url}"]), FAIXAS);
        let nao = AtomicBool::new(false);
        let v = c.lista("https://rede.example/lista", &nao).unwrap();
        let nomes: Vec<_> = v.iter().map(|a| (a.artista.as_str(), a.titulo.as_str())).collect();
        assert_eq!(nomes, [("Banda", "Sol"), ("Banda", "Lua")]);
        // uma faixa só não é lista: quem chama lê a página
        instalar(&c, &ficha("k", Tipo::Links, &["{url}"]), UMA);
        assert!(c.lista("https://rede.example/lista", &nao).unwrap().is_empty());
        // outro site: nenhum plugin cuida
        assert_eq!(
            c.lista("https://outro.example/lista", &nao).unwrap_err(),
            ErroRodar::OutroSite
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(windows)]
    const IMAGEM: &str = "@echo off\r\necho capa> \"%~dp1cover.jpg\"\r\necho foto> \"%~dp1artist.png\"\r\n";
    #[cfg(unix)]
    const IMAGEM: &str =
        "#!/bin/sh\necho capa > \"$(dirname \"$1\")/cover.jpg\"\necho foto > \"$(dirname \"$1\")/artist.png\"\n";

    #[test]
    fn a_capa_e_a_foto_de_um_plugin_vem_separadas_e_o_original_fica_so() {
        let (d, c) = casa("imagem");
        let mut f = ficha("i", Tipo::Dados, &["{file}"]);
        f.sites.clear();
        instalar(&c, &f, IMAGEM);
        let m = d.join("musica");
        std::fs::create_dir_all(&m).unwrap();
        let m = m.join("a.flac");
        std::fs::write(&m, b"original").unwrap();
        let nao = AtomicBool::new(false);
        let texto = |artista: bool| {
            let v = c.imagens(&m, artista, &nao);
            assert_eq!(v.len(), 1);
            assert_eq!(v[0].plugin, f.nome);
            String::from_utf8(v[0].dados.clone()).unwrap().trim().to_owned()
        };
        assert_eq!((texto(false), texto(true)), ("capa".to_owned(), "foto".to_owned()));
        assert_eq!(arquivos(m.parent().unwrap()), std::slice::from_ref(&m));
        c.ligar("i", false).unwrap();
        assert!(c.imagens(&m, false, &nao).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn os_lugares_de_uma_musica_valem_mesmo_sem_plugin_que_os_conheca() {
        let (d, c) = casa("lugares");
        let l = "https://rede.example/1".to_owned();
        let r = c.juntar_lugares(vec![l.clone()], &AtomicBool::new(false)).unwrap();
        assert_eq!(r.links, [("rede.example".to_owned(), l)]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn link_recusado_diz_a_regra_mesmo_sem_plugin() {
        let (d, c) = casa("para");
        crate::plugins::regras::recusar_loja_de_teste(&c);
        assert!(matches!(
            c.para_link(Tipo::Baixar, "https://www.loja.example/1"),
            Err(ErroRodar::Recusado(_))
        ));
        assert_eq!(
            c.para_link(Tipo::Baixar, "https://rede.example/1").unwrap_err(),
            ErroRodar::OutroSite
        );
        instalar(&c, &ficha("r", Tipo::Baixar, &["{url}"]), LETRA);
        assert_eq!(
            c.para_link(Tipo::Baixar, "https://rede.example/1").unwrap().ficha.id,
            "r"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
