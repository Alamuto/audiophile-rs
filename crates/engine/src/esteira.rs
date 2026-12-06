//! A esteira dentro do motor: uma linha de execução própria, com a sua conexão ao banco, que recebe
//! avisos (pasta concluída no Soulseek, faixa solta, pasta escolhida à mão) e ações do usuário, e leva
//! cada pedido adiante. A interface lê os pedidos pelo banco do motor e ouve `Event::RequestChanged`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use core_model::Event;
use core_pipeline::esteira::{Ajustes, Controle, Esteira};
use core_pipeline::ja_tenho::{self, Entrada, JaTenho};
use core_pipeline::pedidos::{Evento, Pedido, Pedidos};
use core_store::Banco;
use tracing::warn;

use crate::{Motor, Res, config};

/// O que a linha da esteira recebe.
#[derive(Debug)]
pub enum Comando {
    /// Pasta (álbum) ou arquivo que terminou de chegar.
    Avisar(PathBuf, String),
    /// Faixa solta baixada numa pasta raiz: junta com as vizinhas.
    Solto(PathBuf),
    TentarDeNovo(String),
    AceitarQuarentena(String),
    Cancelar(String),
    Ajustes(Ajustes),
}

/// Ponta da esteira guardada no motor.
pub(crate) struct Ligada {
    tx: Sender<Comando>,
    controle: Controle,
}

impl Drop for Ligada {
    fn drop(&mut self) {
        self.controle.parar();
    }
}

/// Os ajustes da esteira a partir da configuração; `None` sem coleção escolhida.
pub fn ajustes(c: &config::Config) -> Option<Ajustes> {
    let e = &c.esteira;
    if e.colecao.as_os_str().is_empty() {
        return None;
    }
    let mut a = Ajustes::new(e.colecao.clone());
    a.recebidos = Some(if e.recebidos.as_os_str().is_empty() {
        c.soulseek.transferencias.pasta_downloads.clone()
    } else {
        e.recebidos.clone()
    });
    a.verificar = e.verificar;
    a.tarefas = e.tarefas.max(1);
    a.silencio_soltos = Duration::from_secs(e.silencio_soltos_s);
    a.flac_falso = e.flac_falso;
    a.quarentena_flac_falso = e.quarentena_flac_falso;
    a.organizar_arquivos = e.organizar_arquivos;
    a.organizar_generos = e.organizar_generos;
    a.prontos = Some(e.prontos.clone()).filter(|p| !p.as_os_str().is_empty());
    if core_pipeline::conversao::formatos::taxa_bits(&e.taxa_opus).is_some() {
        a.taxa_opus = e.taxa_opus.clone();
    } else {
        warn!(
            "esteira: taxa do Opus inválida ({:?}); usando {}",
            e.taxa_opus, a.taxa_opus
        );
    }
    a.capa_max = if e.capa_max == 0 || e.capa_max >= core_pipeline::conversao::capas::MINIMO_PX {
        e.capa_max
    } else {
        core_pipeline::conversao::capas::MINIMO_PX
    };
    a.letras_lrc = e.letras_lrc;
    a.letras_online = e.letras_online;
    Some(a)
}

/// Liga o completar de metadados (se pedido) e o cache de letras, com os caches na pasta de dados do
/// motor. Separado de [`ajustes`] porque abre arquivos.
pub fn ligar_metadados(a: &mut Ajustes, c: &config::Config, dados: &Path, chave_acoustid: &str) {
    use core_pipeline::metadados::{Completar, Internet};
    use core_store::consultas::Consultas;
    let e = &c.esteira;
    core_meta::musicbrainz::definir_contato(&e.contato_musicbrainz);
    if e.letras_lrc && e.letras_online {
        a.cache_letras = Some(Arc::new(Consultas::abrir(
            &dados.join("letras.db"),
            Duration::from_secs(30 * 86_400),
        )));
    }
    a.completar = None;
    if !e.completar_metadados {
        return;
    }
    let base = Internet::em(&dados.join("metadados"));
    let (consultas, pasta_capas) = (base.consultas, base.pasta_capas);
    let (chave, revisar, capa_max) = (chave_acoustid.trim().to_owned(), e.revisar_incertas, a.capa_max);
    a.completar = Some(core_pipeline::esteira::FabricaCompletar(Arc::new(move || {
        let fonte = Internet {
            consultas: consultas.clone(),
            pasta_capas: pasta_capas.clone(),
        };
        let mut k = Completar::novo(Box::new(fonte), Some(consultas.clone()));
        k.chave_acoustid.clone_from(&chave);
        k.revisar = revisar;
        k.capa_max = capa_max;
        k
    })));
}

fn rodar(mut e: Esteira, rx: Receiver<Comando>) {
    match e.retomar() {
        Ok(0) => {}
        Ok(n) => tracing::info!("esteira: {n} pedido(s) retomado(s)"),
        Err(err) => warn!("esteira: não deu para retomar: {err}"),
    }
    loop {
        let cmd = match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let andar = match cmd {
            None => None,
            Some(Comando::Avisar(p, origem)) => match e.avisar(&p, &origem) {
                Ok(p) => p.map(|p| p.id),
                Err(err) => {
                    warn!("esteira: aviso recusado: {err}");
                    None
                }
            },
            Some(Comando::Solto(p)) => {
                e.anotar_solto(&p, Instant::now());
                None
            }
            Some(Comando::TentarDeNovo(id)) => e.tentar_de_novo(&id).ok().map(|p| p.id),
            Some(Comando::AceitarQuarentena(id)) => e.aceitar_quarentena(&id).ok().map(|p| p.id),
            Some(Comando::Cancelar(id)) => {
                let _ = e.cancelar(&id);
                None
            }
            Some(Comando::Ajustes(a)) => {
                e.trocar_ajustes(a);
                None
            }
        };
        if let Some(id) = andar {
            e.andar(&id);
        }
        match e.juntar_soltos(Instant::now(), false) {
            Ok(novos) => {
                for p in novos {
                    e.andar(&p.id);
                }
            }
            Err(err) => warn!("esteira: faixas soltas: {err}"),
        }
    }
}

impl Motor {
    /// Sobe a esteira se estiver ligada na configuração e tiver coleção. Chamar de novo só repassa os
    /// ajustes novos.
    pub fn esteira_ligar(&self) -> Res<bool> {
        let c = self.config();
        let mut g = self.0.esteira.lock().unwrap();
        let Some(mut a) = ajustes(&c).filter(|_| c.esteira.ligada) else {
            *g = None;
            return Ok(false);
        };
        ligar_metadados(&mut a, &c, &self.locais().dados, &self.credenciais().acoustid.chave);
        if let Some(l) = g.as_ref() {
            let _ = l.tx.send(Comando::Ajustes(a));
            return Ok(true);
        }
        std::fs::create_dir_all(&a.colecao)?;
        let mut pedidos = Pedidos::new(Banco::abrir(&self.locais().banco())?);
        let eu = self.clone();
        pedidos.ouvir(Box::new(move |p, _| {
            eu.avisar(Event::RequestChanged {
                id: p.id_numerico(),
                state: p.estado.into(),
            });
        }));
        let mut e = Esteira::new(pedidos, a);
        let eu = self.clone();
        e.ao_avisar(Box::new(move |titulo, texto, atencao| {
            eu.avisar(Event::Notice {
                title: titulo.into(),
                message: texto.into(),
                warn: atencao,
            });
        }));
        let controle = e.controle();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("esteira".into())
            .spawn(move || rodar(e, rx))?;
        *g = Some(Ligada { tx, controle });
        Ok(true)
    }

    pub fn esteira_desligar(&self) {
        self.0.esteira.lock().unwrap().take();
    }

    pub fn esteira_ligada(&self) -> bool {
        self.0.esteira.lock().unwrap().is_some()
    }

    /// Manda um comando; `false` se a esteira estiver desligada.
    pub fn esteira(&self, c: Comando) -> bool {
        let g = self.0.esteira.lock().unwrap();
        let Some(l) = g.as_ref() else { return false };
        if let Comando::Cancelar(id) = &c {
            // o passo em andamento para já, sem esperar a fila de comandos
            l.controle.cancelar(id);
        }
        l.tx.send(c).is_ok()
    }

    /// O pedido que está sendo trabalhado agora.
    pub fn esteira_atual(&self) -> Option<String> {
        self.0.esteira.lock().unwrap().as_ref().and_then(|l| l.controle.atual())
    }

    /// Pedidos, os mais recentes primeiro.
    pub fn pedidos(&self, limite: usize) -> Res<Vec<Pedido>> {
        let salvos = self.com_banco(|b| b.pedidos(&[], limite))?;
        Ok(salvos.into_iter().filter_map(|s| Pedido::de(s).ok()).collect())
    }

    pub fn pedido(&self, id: &str) -> Res<Option<Pedido>> {
        let s = self.com_banco(|b| b.pedido(id))?;
        Ok(s.and_then(|s| Pedido::de(s).ok()))
    }

    pub fn linha_do_tempo(&self, id: &str) -> Res<Vec<Evento>> {
        let banco = Banco::abrir(&self.locais().banco())?;
        Ok(Pedidos::new(banco).linha_do_tempo(id).unwrap_or_default())
    }

    /// "Já tenho": o que a coleção da esteira já tem de (artista, álbum[, faixa]), pela biblioteca.
    pub fn ja_tenho(&self, artista: &str, album: &str, faixa: &str) -> Res<JaTenho> {
        let c = self.config();
        let colecao = c
            .esteira
            .colecao
            .to_string_lossy()
            .trim_end_matches(['/', '\\'])
            .to_owned();
        if colecao.is_empty() {
            return Ok(JaTenho::default());
        }
        let faixas = self.com_banco(|b| b.faixas_sob(&colecao))?;
        let pular = colecao.chars().count() + 1;
        let primeiro = |s: &str| core_library::delimitado::de_delimitado(s).into_iter().next();
        let entradas: Vec<Entrada> = faixas
            .iter()
            .map(|f| {
                let rel: String = f.caminho.chars().skip(pular).collect();
                let artista = primeiro(&f.artistas_album)
                    .or_else(|| primeiro(&f.artistas))
                    .unwrap_or_default();
                Entrada::nova(&rel, &artista, &f.album, &f.titulo, f.bits, f.taxa)
            })
            .collect();
        let prontos = Some(c.esteira.prontos.as_path()).filter(|p| !p.as_os_str().is_empty());
        Ok(ja_tenho::procurar(&entradas, artista, album, faixa, prontos))
    }

    /// Para o Soulseek: decide o que fazer com cada evento de download que terminou.
    pub(crate) fn esteira_do_soulseek(&self, ev: &slsk_client::Evento) {
        match ev {
            slsk_client::Evento::PastaConcluida { pasta, .. } => {
                self.esteira(Comando::Avisar(pasta.clone(), "soulseek".into()));
            }
            slsk_client::Evento::DownloadConcluido { arquivo, usuario, .. } => {
                let t = self.config().soulseek.transferencias;
                if solto(
                    arquivo,
                    &t.pasta_downloads,
                    t.subpasta_por_usuario.then_some(usuario.as_str()),
                ) {
                    self.esteira(Comando::Solto(arquivo.clone()));
                }
            }
            _ => {}
        }
    }
}

/// O arquivo caiu na pasta padrão do Soulseek (a de downloads, ou a subpasta do usuário quando essa
/// opção está ligada), sem pasta de álbum.
fn solto(arquivo: &Path, downloads: &Path, usuario: Option<&str>) -> bool {
    let padrao = match usuario {
        Some(u) => downloads.join(slsk_client::download::limpar_nome(u)),
        None => downloads.to_path_buf(),
    };
    arquivo
        .parent()
        .is_some_and(|p| core_pipeline::arquivos::mesmo_lugar(p, &padrao))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ajustes_seguem_a_configuracao() {
        let mut c = config::Config::default();
        assert!(ajustes(&c).is_none(), "sem coleção não há esteira");
        c.esteira.colecao = "D:/flacs".into();
        c.soulseek.transferencias.pasta_downloads = "D:/slsk".into();
        c.esteira.tarefas = 0;
        let a = ajustes(&c).unwrap();
        assert_eq!(a.recebidos.as_deref(), Some(Path::new("D:/slsk")));
        assert_eq!(a.tarefas, 1);
        c.esteira.recebidos = "E:/rec".into();
        assert_eq!(ajustes(&c).unwrap().recebidos.as_deref(), Some(Path::new("E:/rec")));
        assert!(a.flac_falso && !a.quarentena_flac_falso, "padrão: procura e só avisa");
        c.esteira.quarentena_flac_falso = true;
        assert!(ajustes(&c).unwrap().quarentena_flac_falso);
        assert!(a.prontos.is_none() && a.taxa_opus == "160k" && a.capa_max == 600);
        c.esteira.prontos = "E:/prontos".into();
        c.esteira.taxa_opus = "lixo".into();
        c.esteira.capa_max = 1;
        let a = ajustes(&c).unwrap();
        assert_eq!(a.prontos.as_deref(), Some(Path::new("E:/prontos")));
        assert_eq!(
            (a.taxa_opus.as_str(), a.capa_max),
            ("160k", 100),
            "valores ruins não passam"
        );
    }

    #[test]
    fn metadados_so_quando_pedidos() {
        let dados = std::env::temp_dir().join(format!("motor-meta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dados);
        let mut c = config::Config::default();
        c.esteira.colecao = "D:/flacs".into();
        let mut a = ajustes(&c).unwrap();
        assert!(a.letras_lrc && a.letras_online);
        ligar_metadados(&mut a, &c, &dados, "");
        assert!(a.completar.is_none(), "como no Python: desligado por padrão");
        assert!(a.cache_letras.as_ref().is_some_and(|k| k.ligado()));
        c.esteira.completar_metadados = true;
        c.esteira.letras_online = false;
        let mut a = ajustes(&c).unwrap();
        ligar_metadados(&mut a, &c, &dados, " chave ");
        assert!(a.cache_letras.is_none());
        let k = (a.completar.as_ref().unwrap().0)();
        assert_eq!((k.chave_acoustid.as_str(), k.revisar, k.capa_max), ("chave", true, 600));
        assert!(dados.join("metadados").join("consultas.db").exists());
        drop((a, k));
        let _ = std::fs::remove_dir_all(&dados);
    }

    #[test]
    fn solto_so_na_pasta_padrao() {
        let d = Path::new("D:/slsk");
        assert!(solto(&d.join("a.flac"), d, None));
        assert!(!solto(&d.join("Album").join("a.flac"), d, None));
        assert!(solto(&d.join("fulano").join("a.flac"), d, Some("fulano")));
        assert!(!solto(&d.join("a.flac"), d, Some("fulano")));
        assert!(!solto(&d.join("Album").join("a.flac"), d, Some("fulano")));
    }
}
