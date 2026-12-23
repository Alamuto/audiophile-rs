//! A esteira dentro do motor: uma linha de execução própria, com a sua conexão ao banco, que recebe
//! avisos (pasta concluída no Soulseek, faixa solta, pasta escolhida à mão) e ações do usuário, e leva
//! cada pedido adiante. A interface lê os pedidos pelo banco do motor e ouve `Event::RequestChanged`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use core_model::Event;
use core_pipeline::busca::Tipo;
use core_pipeline::esteira::{Ajustes, Controle, Esteira, PedidoDeBusca, album_da_pasta, alvos_de_melhoria};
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
    /// Busca no Soulseek (R4.6); a resposta, se pedida, leva o ID do pedido.
    Pedir(Busca, Option<Sender<Result<String, String>>>),
    /// Baixa o candidato escolhido (ID do pedido, ID do candidato).
    Escolher(String, String),
    /// Outra fonte: a alternativa da mesma pasta ou o candidato dado.
    TrocarFonte(String, Option<String>),
    /// Pedido sem resultado vai para a wishlist.
    ParaWishlist(String),
    /// Versão melhor de um álbum da coleção (pasta, álbum se a pasta tiver vários, wishlist).
    Melhorar(PathBuf, Option<String>, bool),
    /// Pede as faixas que faltam num álbum da coleção (pelo MusicBrainz).
    CompletarAlbum(PathBuf, Option<String>),
    /// Versão sem perdas de verdade para os arquivos que a conferência de qualidade achou com perdas (FLAC
    /// falso ou suspeito): o álbum inteiro quando todas as faixas dele estão na lista, senão faixa por faixa.
    MelhorarComPerdas(Vec<PathBuf>, bool),
    /// Uma rodada da curadoria agora (`true`: o usuário confirmou a remoção retida). R4.7.
    Curar(bool),
    /// Grava as revisões de metadados aprovadas (índices) e descarta as outras (R4.8).
    Revisar(String, Vec<usize>),
    /// Uma ação vinda de um aparelho (R5.2), com a resposta: os IDs dos pedidos afetados, ou o erro
    /// (`conflict`/`not_found`/...) e a mensagem.
    Remoto(AcaoRemota, Sender<Result<Vec<String>, (String, String)>>),
    /// A sincronização com os aparelhos mudou o pedido (Pronto ⇄ Sincronizando → No celular). R5.3.
    Mover(String, core_pipeline::estados::Estado, String),
    /// A troca de versão das verificações da biblioteca: o link de um plugin, só plugins; a resposta leva o ID
    /// do pedido.
    Trocar(TrocaPedida, Option<Sender<Result<String, String>>>),
}

/// Uma busca pedida na tela do app: o comando e por onde chega o ID do pedido (ou por que não deu).
pub fn pedir_do_app(consulta: &str, tipo: Tipo, auto: bool) -> (Comando, Receiver<Result<String, String>>) {
    let (tx, rx) = std::sync::mpsc::channel();
    let busca = Busca {
        consulta: consulta.to_owned(),
        tipo,
        auto,
        origem: "app".into(),
        ..Default::default()
    };
    (Comando::Pedir(busca, Some(tx)), rx)
}

/// Uma troca de versão pedida pelas verificações da biblioteca.
#[derive(Debug, Clone)]
pub struct TrocaPedida {
    /// o link do plugin que tem a versão melhor
    pub link: String,
    /// "Artista - Título", para a tela e a pasta da versão antiga
    pub nome: String,
    /// a pasta da faixa antiga, relativa à coleção
    pub substitui: String,
    /// a faixa antiga, relativa à coleção
    pub substitui_arquivo: String,
}

impl TrocaPedida {
    fn pedido(&self) -> PedidoDeBusca<'_> {
        let mut extra = serde_json::Map::new();
        extra.insert("substitui".into(), serde_json::json!(self.substitui));
        extra.insert("substitui_arquivos".into(), serde_json::json!([self.substitui_arquivo]));
        extra.insert("substitui_nome".into(), serde_json::json!(self.nome));
        extra.insert("so_plugins".into(), serde_json::json!(true));
        extra.insert("verificacao".into(), serde_json::json!("versao"));
        PedidoDeBusca {
            consulta: &self.link,
            tipo: Tipo::Faixa,
            auto: true,
            origem: "verificacao",
            extra,
            ..Default::default()
        }
    }
}

/// O que um aparelho pode pedir à esteira (as ações da API v1 do hub).
#[derive(Debug, Clone)]
pub enum AcaoRemota {
    Pedir(Busca),
    TentarDeNovo(String),
    AceitarQuarentena(String),
    Cancelar(String),
    Escolher(String, String),
    TrocarFonte(String, Option<String>),
    ParaWishlist(String),
    /// Versão melhor (pasta, álbum se a pasta tiver vários, wishlist).
    Melhorar(PathBuf, Option<String>, bool),
    CompletarAlbum(PathBuf, Option<String>),
}

fn erro_acao(e: core_pipeline::esteira::ErroAcao) -> (String, String) {
    use core_pipeline::esteira::ErroAcao;
    use core_pipeline::pedidos::ErroPedido;
    let codigo = match &e {
        ErroAcao::Conflito(_) => "conflict",
        ErroAcao::Pedido(ErroPedido::NaoExiste(_)) => "not_found",
        ErroAcao::Pedido(ErroPedido::Transicao(_)) => "conflict",
        ErroAcao::Pedido(_) => "internal",
    };
    (codigo.into(), e.to_string())
}

fn executar_remota(e: &mut Esteira, a: AcaoRemota, motor: &Motor) -> Result<Vec<String>, (String, String)> {
    let um = |r: Result<Pedido, core_pipeline::esteira::ErroAcao>| r.map(|p| vec![p.id]).map_err(erro_acao);
    match a {
        AcaoRemota::Pedir(b) => e
            .pedir(&b.como_pedido())
            .map(|p| vec![p.id])
            .map_err(|x| ("invalid_request".into(), x.to_string())),
        AcaoRemota::TentarDeNovo(id) => um(e.tentar_de_novo(&id)),
        AcaoRemota::AceitarQuarentena(id) => um(e.aceitar_quarentena(&id)),
        AcaoRemota::Cancelar(id) => {
            e.controle().cancelar(&id);
            um(e.cancelar(&id))
        }
        AcaoRemota::Escolher(id, c) => um(e.escolher(&id, &c)),
        AcaoRemota::TrocarFonte(id, c) => um(e.trocar_fonte(&id, c.as_deref())),
        AcaoRemota::ParaWishlist(id) => um(e.para_wishlist(&id)),
        AcaoRemota::Melhorar(pasta, album, wishlist) => match album_da_pasta(&pasta, album.as_deref()) {
            Some(a) => e
                .melhorar(&a, "celular", wishlist)
                .map(|p| vec![p.id])
                .map_err(|x| ("conflict".into(), x.to_string())),
            None => Err(("not_found".into(), "álbum fora da coleção".into())),
        },
        AcaoRemota::CompletarAlbum(pasta, album) => match album_da_pasta(&pasta, album.as_deref()) {
            Some(a) => {
                let mb = motor.catalogo();
                e.completar_album(&a, "celular", mb.as_ref())
                    .map(|c| c.pedidos)
                    .map_err(|x| ("not_found".into(), x.to_string()))
            }
            None => Err(("not_found".into(), "álbum fora da coleção".into())),
        },
    }
}

/// De quanto em quanto tempo a curadoria roda sozinha (como a atualização da biblioteca do Python).
const CURAR_A_CADA: Duration = Duration::from_secs(600);

/// De quanto em quanto tempo a fila do Spotify olha se cabe mais um pedido.
const SPOTIFY_A_CADA: Duration = Duration::from_secs(15);

/// Estados em que há trabalho (o PC não suspende).
const OCUPADO: &[core_pipeline::estados::Estado] = {
    use core_pipeline::estados::Estado::*;
    &[Buscando, NaFila, Baixando, Verificando, Importando, Convertendo]
};

/// Um pedido de busca com dono (o [`PedidoDeBusca`] empresta).
#[derive(Debug, Clone, Default)]
pub struct Busca {
    pub consulta: String,
    pub tipo: Tipo,
    pub auto: bool,
    pub wishlist: bool,
    pub com_perdas: bool,
    pub origem: String,
    pub chave_idem: Option<String>,
    /// Busca de álbum que só quer estas faixas (títulos): da pasta escolhida vêm só elas.
    pub faltam: Vec<String>,
}

impl Busca {
    pub fn como_pedido(&self) -> PedidoDeBusca<'_> {
        let mut extra = serde_json::Map::new();
        if !self.faltam.is_empty() {
            let v = self.faltam.iter().map(|t| serde_json::json!({"titulo": t})).collect();
            extra.insert("faltam".into(), serde_json::Value::Array(v));
        }
        // o próprio link diz se é de uma faixa ou de um álbum
        let tipo = match (
            core_pipeline::esteira::e_link(&self.consulta),
            core_meta::links::e_de_faixa(&self.consulta),
        ) {
            (true, true) => Tipo::Faixa,
            (true, false) => Tipo::Album,
            _ => self.tipo,
        };
        PedidoDeBusca {
            consulta: &self.consulta,
            tipo,
            auto: self.auto,
            wishlist: self.wishlist,
            com_perdas: self.com_perdas,
            origem: &self.origem,
            chave_idem: self.chave_idem.as_deref(),
            extra,
        }
    }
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
    a.padrao_nomes.clone_from(&e.padrao_nomes);
    a.prontos = Some(e.prontos.clone()).filter(|p| !p.as_os_str().is_empty());
    if core_pipeline::conversao::formatos::taxa_bits(&e.taxa_opus).is_some() {
        a.taxa_opus = e.taxa_opus.clone();
    } else {
        warn!(
            "esteira: taxa do Opus inválida ({:?}); usando {}",
            e.taxa_opus, a.taxa_opus
        );
    }
    a.formato_prontos = if core_pipeline::conversao::formatos::resolver(&e.formato_prontos).is_ok() {
        e.formato_prontos.clone()
    } else {
        "opus".into()
    };
    a.qualidade_prontos = e.qualidade_prontos.clone();
    a.recomprimir_com_perdas = e.recomprimir_com_perdas;
    a.saidas_extras = e
        .saidas_extras
        .iter()
        .filter(|s| s.ligada && !s.pasta.as_os_str().is_empty())
        .map(crate::saidas::da_config)
        .collect();
    a.capa_max = if e.capa_max == 0 || e.capa_max >= core_pipeline::conversao::capas::MINIMO_PX {
        e.capa_max
    } else {
        core_pipeline::conversao::capas::MINIMO_PX
    };
    a.letras_lrc = e.letras_lrc;
    a.letras_online = e.letras_online;
    a.wishlist_horas = if e.wishlist_horas >= 1.0 { e.wishlist_horas } else { 1.0 };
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

fn registrar<E: std::fmt::Display>(o_que: &str, r: Result<Pedido, E>) -> Option<String> {
    if let Err(err) = &r {
        warn!("esteira: {o_que}: {err}");
    }
    None
}

fn rodar(mut e: Esteira, rx: Receiver<Comando>, motor: Motor) {
    match e.retomar() {
        Ok(0) => {}
        Ok(n) => tracing::info!("esteira: {n} pedido(s) retomado(s)"),
        Err(err) => warn!("esteira: não deu para retomar: {err}"),
    }
    let mut curada: Option<Instant> = None;
    let mut spotify = Instant::now();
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
            Some(Comando::Pedir(b, resposta)) => {
                let r = e.pedir(&b.como_pedido());
                if let Err(err) = &r {
                    warn!("esteira: busca recusada: {err}");
                }
                if let Some(tx) = resposta {
                    let _ = tx.send(r.map(|p| p.id).map_err(|e| e.to_string()));
                }
                None
            }
            Some(Comando::Trocar(t, resposta)) => {
                let mut b = t.pedido();
                let idem = format!("troca:{}:{}", t.substitui_arquivo, t.link);
                b.chave_idem = Some(&idem);
                let r = e.pedir(&b);
                if let Err(err) = &r {
                    warn!("esteira: troca recusada: {err}");
                }
                if let Some(tx) = resposta {
                    let _ = tx.send(r.map(|p| p.id).map_err(|e| e.to_string()));
                }
                None
            }
            Some(Comando::Escolher(id, c)) => registrar("escolher", e.escolher(&id, &c)),
            Some(Comando::TrocarFonte(id, c)) => registrar("trocar a fonte", e.trocar_fonte(&id, c.as_deref())),
            Some(Comando::ParaWishlist(id)) => registrar("wishlist", e.para_wishlist(&id)),
            Some(Comando::Melhorar(pasta, album, wishlist)) => {
                match album_da_pasta(&pasta, album.as_deref()) {
                    Some(a) => {
                        if let Err(err) = e.melhorar(&a, "manual", wishlist) {
                            warn!("esteira: versão melhor: {err}");
                        }
                    }
                    None => warn!("esteira: versão melhor: sem faixas legíveis em {}", pasta.display()),
                }
                None
            }
            Some(Comando::MelhorarComPerdas(arquivos, wishlist)) => {
                for alvo in alvos_de_melhoria(&arquivos) {
                    if let Err(err) = e.melhorar_com_perdas(&alvo, "qualidade", wishlist) {
                        warn!("esteira: versão sem perdas: {err}");
                    }
                }
                None
            }
            Some(Comando::Revisar(id, aprovar)) => {
                match e.revisar(&id, &aprovar, true) {
                    Ok(r) => {
                        let erros = r.iter().filter(|(_, x)| x.is_err()).count();
                        if erros > 0 {
                            warn!("esteira: revisão: {erros} arquivo(s) não gravado(s)");
                        }
                    }
                    Err(err) => warn!("esteira: revisão: {err}"),
                }
                None
            }
            Some(Comando::Curar(confirmar)) => {
                if let Err(err) = motor.curar(confirmar) {
                    warn!("curadoria: {err}");
                }
                curada = Some(Instant::now());
                None
            }
            Some(Comando::Mover(id, para, motivo)) => {
                if let Err(err) = e.pedidos.mover(&id, para, &motivo) {
                    warn!("esteira: sincronização: {err}");
                }
                None
            }
            Some(Comando::Remoto(acao, resposta)) => {
                let r = executar_remota(&mut e, acao, &motor);
                let andar = r.as_ref().ok().and_then(|v| v.first().cloned());
                let _ = resposta.send(r);
                andar
            }
            Some(Comando::CompletarAlbum(pasta, album)) => {
                match album_da_pasta(&pasta, album.as_deref()) {
                    Some(a) => {
                        let mb = motor.catalogo();
                        if let Err(err) = e.completar_album(&a, "manual", mb.as_ref()) {
                            warn!("esteira: completar álbum: {err}");
                        }
                    }
                    None => warn!("esteira: completar álbum: sem faixas legíveis em {}", pasta.display()),
                }
                None
            }
        };
        if let Some(id) = andar {
            e.andar(&id);
        }
        // buscas que fecharam, downloads que terminaram ou falharam, wishlist vencida
        e.tique();
        if spotify.elapsed() >= SPOTIFY_A_CADA {
            motor.spotify_alimentar(|b| e.pedir(&b.como_pedido()).map(|p| p.id).map_err(|x| x.to_string()));
            spotify = Instant::now();
        }
        let ocupado = e.pedidos.listar(OCUPADO, 1).is_ok_and(|v| !v.is_empty());
        motor.manter_acordado(ocupado);
        if curada.is_none_or(|t| t.elapsed() >= CURAR_A_CADA) {
            curada = Some(Instant::now());
            if let Err(err) = motor.curar(false) {
                warn!("curadoria: {err}");
            }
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
        // recriar a pasta que sumiu (renomeada, apagada, pen drive fora) daria uma coleção vazia: a biblioteca
        // contaria tudo como apagado, e a remoção chegaria ao celular
        if !a.colecao.is_dir() {
            return Err(crate::Erro::Arquivo(
                i18n::tr!("a pasta da coleção não está no lugar").to_owned(),
            ));
        }
        let mut pedidos = Pedidos::new(Banco::abrir(&self.locais().banco())?);
        let eu = self.clone();
        pedidos.ouvir(Box::new(move |p, _| {
            eu.avisar(Event::RequestChanged {
                id: p.id_numerico(),
                state: p.estado.into(),
            });
        }));
        let eu = self.clone();
        let detector = Box::new(
            move |v: &[PathBuf], tarefas: usize, parar: &std::sync::atomic::AtomicBool| {
                Ok(eu.conferencia_da_esteira(v, tarefas, parar))
            },
        );
        let mut e = self.com_soulseek(Esteira::new(pedidos, a).com_analisador(detector));
        let eu = self.clone();
        e.ao_avisar(Box::new(move |titulo, texto, atencao| {
            eu.avisar(Event::Notice {
                title: titulo.into(),
                message: texto.into(),
                warn: atencao,
                about: if titulo == core_pipeline::esteira::FLAC_SUSPEITO {
                    core_model::NoticeAbout::FakeLossless
                } else {
                    core_model::NoticeAbout::Request
                },
            });
        }));
        let eu = self.clone();
        e.ao_aposentar(Box::new(move |faixas| {
            // a versão antiga saiu de propósito: o Opus dela sai dos prontos (e do celular) já na
            // próxima rodada, sem a carência de quem só sumiu
            eu.tirar_dos_prontos(faixas);
        }));
        let controle = e.controle();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new().name("esteira".into()).spawn({
            let motor = self.clone();
            move || {
                rodar(e, rx, motor.clone());
                motor.manter_acordado(false); // mesma linha que pediu
            }
        })?;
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

    /// Há pedido sendo buscado, baixado, conferido ou convertido agora.
    pub fn esteira_ocupada(&self) -> bool {
        self.pedidos(500)
            .is_ok_and(|v| v.iter().any(|p| OCUPADO.contains(&p.estado)))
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

    /// A esteira falando com o Soulseek do motor e sabendo o que a coleção já tem.
    pub fn com_soulseek(&self, e: Esteira) -> Esteira {
        let eu = self.clone();
        let motor = self.clone();
        let recebidos = Arc::new(move || ajustes(&motor.config()).and_then(|a| a.recebidos));
        e.com_rede(Box::new(crate::rede::RedeMotor(self.clone())))
            .com_direta(Box::new(crate::plugins::fonte::Fonte::nova(
                self.plugins(),
                recebidos,
                Arc::new(crate::plugins::fonte::Internet),
            )))
            .com_ja_tenho(Box::new(move |artista, album| {
                eu.ja_tenho(artista, album, "").is_ok_and(|j| j.na_colecao)
            }))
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
                let t = self.config().soulseek.transferencias.clone();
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
    fn pasta_que_sumiu_nao_e_recriada_vazia() {
        let dir = std::env::temp_dir().join(format!("audiophile-esteira-sumida-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let m = Motor::abrir(crate::Locais::em(&dir.join("dados"))).unwrap();
        let col = dir.join("colecao");
        m.mudar_config(|c| {
            c.esteira.ligada = true;
            c.esteira.colecao = col.clone();
        })
        .unwrap();
        assert!(m.esteira_ligar().is_err());
        assert!(!m.esteira_ligada() && !col.exists());
        // a pasta voltou: sobe normalmente
        std::fs::create_dir_all(&col).unwrap();
        assert!(m.esteira_ligar().unwrap());
        m.esteira_desligar();
    }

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
