//! O orquestrador: leva cada pedido adiante, um passo por vez, até ele parar (fim, espera ou erro).
//!
//! Síncrono de propósito: quem chama (o motor, numa thread própria) decide quando andar. Cada passo relê o
//! pedido do banco, então fechar o app no meio não perde nada: ao abrir, [`Esteira::retomar`] continua de
//! onde parou. Passos que ainda não existem (busca, R4.6; sincronização, R5) deixam o pedido parado no
//! estado em que chegou, e a retomada o pega quando o passo existir.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::arquivos::{self, audio_em, dentro_de, mesmo_lugar};
use crate::espectro::{self, Veredito};
use crate::estados::Estado;
use crate::importar::{self, Pastas};
use crate::organizar::{self, Ffmpeg};
use crate::pedidos::{ErroPedido, Mudar, Novo, Pedido, Pedidos, Res, Tipo};
use crate::verificar;

mod direta;
mod nomear;
mod pedir;
pub use direta::{Andamento, Direta, Encomenda, Faltou, e_link, espera_soulseek, vem_direto};
pub use pedir::{
    AlbumDaColecao, AlvoMelhoria, Completar as CompletarAlbum, ESPERA_SOULSEEK, FaixaDoAlbum, JANELA_AUTO_S, JANELA_S,
    LimitesBusca, PedidoDeBusca, Progresso, album_da_pasta, alvos_de_melhoria, faixa_do_arquivo, nome_baixado,
    titulo_de_busca,
};

/// O relógio da esteira, em segundos Unix (os testes trocam).
pub type Relogio = Arc<dyn Fn() -> f64 + Send + Sync>;
/// "Já tenho este álbum?" (artista, álbum), respondido por quem conhece a biblioteca.
pub type JaTenhoFn = Box<dyn Fn(&str, &str) -> bool + Send>;

/// Pasta da quarentena dentro da coleção.
pub const QUARENTENA: &str = "_quarentena";

/// Como a esteira trabalha.
#[derive(Debug, Clone)]
pub struct Ajustes {
    /// A coleção (a biblioteca mestre, em FLAC).
    pub colecao: PathBuf,
    /// Onde os downloads chegam, se for fora da coleção.
    pub recebidos: Option<PathBuf>,
    /// Decodificar tudo antes de importar.
    pub verificar: bool,
    /// Arquivos verificados ao mesmo tempo.
    pub tarefas: usize,
    /// Faixas soltas: quanto esperar sem novidade antes de juntar num pedido.
    pub silencio_soltos: Duration,
    /// Espera entre as duas leituras que confirmam que os arquivos pararam de mudar.
    pub espera_estavel: Duration,
    /// Procurar FLAC falso (espectro) depois da verificação.
    pub flac_falso: bool,
    /// FLAC falso com veredito "com perdas" vai para a quarentena; desligado, só avisa.
    pub quarentena_flac_falso: bool,
    /// Importação organizada: cue → faixas e outros sem perdas → FLAC.
    pub organizar_arquivos: bool,
    /// Gêneros pelo mapa compartilhado com o Dopamine.
    pub organizar_generos: bool,
    /// Pastas e nomes do que chega (`{albumartist}/{album}/{track:02d} {title}`); vazio = como veio.
    pub padrao_nomes: String,
    /// Saída em Opus (o que vai para o celular). Sem ela, o pedido espera em "Convertendo".
    pub prontos: Option<PathBuf>,
    /// Taxa do Opus nos prontos.
    pub taxa_opus: String,
    /// Formato dos prontos (`opus` de fábrica; `mp3`, `aac`... também servem ao celular).
    pub formato_prontos: String,
    /// Qualidade dos prontos quando não são Opus (`V0`, `320k`...; vazia = a padrão do formato).
    pub qualidade_prontos: String,
    /// Origem com perdas (um MP3 que era a melhor edição achada) recomprimida no formato das saídas.
    /// Desligado (o de fábrica), ela vai como está: recomprimir só perde qualidade.
    pub recomprimir_com_perdas: bool,
    /// Outras saídas além dos prontos (um arquivo em MP3, por exemplo): cada pedido convertido também
    /// vai para elas. Falha numa delas fica no laudo e não segura o pedido.
    pub saidas_extras: Vec<SaidaExtra>,
    /// Capa embutida reduzida para caber nisto (0 = como está).
    pub capa_max: u32,
    /// Completar pela internet as tags e a capa que faltarem nos prontos (desligado de fábrica, como no
    /// Python). As incertas ficam no laudo `revisao` do pedido.
    pub completar: Option<FabricaCompletar>,
    /// `.lrc` ao lado de cada pronto (copiado, extraído das tags ou buscado).
    pub letras_lrc: bool,
    /// Buscar no LRCLIB as letras que faltam.
    pub letras_online: bool,
    /// Cache das respostas do LRCLIB.
    pub cache_letras: Option<Arc<core_store::consultas::Consultas>>,
    pub buscar_letra: BuscarLetra,
    /// Pedidos na wishlist buscam de novo a cada N horas.
    pub wishlist_horas: f64,
}

/// Uma saída a mais da esteira: a pasta, o formato e a taxa (vazia = a padrão do formato).
#[derive(Debug, Clone, PartialEq)]
pub struct SaidaExtra {
    pub pasta: PathBuf,
    pub formato: String,
    /// `V0`, `320k`...; vazia = a padrão do formato.
    pub qualidade: String,
    /// Lado máximo da capa embutida; 0 = a capa original.
    pub capa_max: u32,
}

/// Monta um [`crate::metadados::Completar`] novo a cada pedido (o cache por álbum guarda capas em
/// memória: numa esteira que roda dias, não pode crescer para sempre; o cache em disco continua valendo).
#[derive(Clone)]
pub struct FabricaCompletar(pub Arc<dyn Fn() -> crate::metadados::Completar + Send + Sync>);

impl std::fmt::Debug for FabricaCompletar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FabricaCompletar")
    }
}

/// Como buscar uma letra online (os testes trocam pela de mentira).
#[derive(Clone)]
pub struct BuscarLetra(pub Arc<FnBuscarLetra>);

/// A busca de uma letra: `None` quando não achou (ou sem rede).
pub type FnBuscarLetra = dyn Fn(&crate::metadados::letras::InfoFaixa) -> Option<String> + Send + Sync;

/// Por revisão aprovada: (índice, campos gravados ou o erro).
pub type Revisadas = Vec<(usize, Result<Vec<String>, String>)>;

impl Default for BuscarLetra {
    fn default() -> Self {
        BuscarLetra(Arc::new(crate::metadados::letras::buscar_no_lrclib))
    }
}

impl std::fmt::Debug for BuscarLetra {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BuscarLetra")
    }
}

impl Ajustes {
    pub fn new(colecao: PathBuf) -> Self {
        Ajustes {
            colecao,
            recebidos: None,
            verificar: true,
            tarefas: 4,
            silencio_soltos: Duration::from_secs(120),
            espera_estavel: Duration::from_secs(1),
            flac_falso: true,
            quarentena_flac_falso: false,
            organizar_arquivos: true,
            organizar_generos: true,
            padrao_nomes: String::new(),
            prontos: None,
            taxa_opus: "160k".into(),
            formato_prontos: "opus".into(),
            qualidade_prontos: String::new(),
            recomprimir_com_perdas: false,
            saidas_extras: Vec::new(),
            capa_max: 600,
            completar: None,
            letras_lrc: true,
            letras_online: true,
            cache_letras: None,
            buscar_letra: BuscarLetra::default(),
            wishlist_horas: 6.0,
        }
    }
}

/// Recusa de uma ação do usuário.
#[derive(Debug, thiserror::Error)]
pub enum ErroAcao {
    #[error(transparent)]
    Pedido(#[from] ErroPedido),
    #[error("{0}")]
    Conflito(String),
}

/// Para cancelar o passo em andamento de outra thread.
#[derive(Clone, Default)]
pub struct Controle {
    cancelar: Arc<AtomicBool>,
    atual: Arc<Mutex<Option<String>>>,
    parar: Arc<AtomicBool>,
}

impl Controle {
    /// Interrompe o passo em andamento se for deste pedido.
    pub fn cancelar(&self, id: &str) {
        if self.atual.lock().unwrap().as_deref() == Some(id) {
            self.cancelar.store(true, Ordering::Relaxed);
        }
    }

    /// Pedido sendo trabalhado agora.
    pub fn atual(&self) -> Option<String> {
        self.atual.lock().unwrap().clone()
    }

    /// Pede para tudo parar (o app está fechando).
    pub fn parar(&self) {
        self.parar.store(true, Ordering::Relaxed);
        self.cancelar.store(true, Ordering::Relaxed);
    }
}

/// O detector de FLAC falso (trocável nos testes): arquivos, tarefas, cancelar.
pub type Analisador = Box<dyn Fn(&[PathBuf], usize, &AtomicBool) -> Result<espectro::Laudo, String> + Send>;

/// Aviso para o usuário: título, texto, tom de atenção.
pub type Aviso = Box<dyn Fn(&str, &str, bool) + Send>;

/// Faixas que saíram da coleção de propósito (versão antiga trocada): quem ouve tira os Opus delas dos
/// prontos sem esperar a carência da remoção propagada.
pub type Aposentadas = Box<dyn Fn(&[PathBuf]) + Send>;

pub struct Esteira {
    pub pedidos: Pedidos,
    /// O Soulseek (busca e download); sem ele, pedidos de busca esperam.
    rede: Option<Box<dyn crate::busca::Rede>>,
    /// Os plugins de baixar: tentados antes da rede.
    direta: Option<Box<dyn Direta>>,
    buscas: pedir::Buscas,
    relogio: Relogio,
    ja_tenho: Option<JaTenhoFn>,
    ultima_conferida: f64,
    ajustes: Ajustes,
    controle: Controle,
    /// Faixas soltas chegando, por pasta: arquivo → quando chegou.
    soltos: HashMap<PathBuf, HashMap<PathBuf, Instant>>,
    /// Mensagens para o registro (a interface mostra).
    pub registro: Vec<String>,
    analisador: Analisador,
    aviso: Option<Aviso>,
    aposentadas: Option<Aposentadas>,
    /// De onde vem o ffmpeg para organizar (trocável nos testes).
    ffmpeg: fn() -> Option<Ffmpeg>,
}

impl Esteira {
    pub fn new(pedidos: Pedidos, ajustes: Ajustes) -> Self {
        Esteira {
            pedidos,
            rede: None,
            direta: None,
            buscas: pedir::Buscas::default(),
            relogio: pedir::relogio_padrao(),
            ja_tenho: None,
            ultima_conferida: 0.0,
            ajustes,
            controle: Controle::default(),
            soltos: HashMap::new(),
            registro: Vec::new(),
            analisador: Box::new(|a, t, c| Ok(espectro::analisar(a, t, c))),
            aviso: None,
            aposentadas: None,
            ffmpeg: organizar::ffmpeg_do_sistema,
        }
    }

    /// Troca a fonte do ffmpeg usada para organizar.
    pub fn com_ffmpeg(mut self, f: fn() -> Option<Ffmpeg>) -> Self {
        self.ffmpeg = f;
        self
    }

    /// Liga a rede (Soulseek) para os pedidos de busca.
    pub fn com_rede(mut self, r: Box<dyn crate::busca::Rede>) -> Self {
        self.rede = Some(r);
        self
    }

    pub fn trocar_rede(&mut self, r: Option<Box<dyn crate::busca::Rede>>) {
        self.rede = r;
    }

    pub fn com_relogio(mut self, r: Relogio) -> Self {
        self.relogio = r;
        self
    }

    /// Quem responde "já tenho" (marca candidatos e pula álbuns da discografia).
    pub fn com_ja_tenho(mut self, f: JaTenhoFn) -> Self {
        self.ja_tenho = Some(f);
        self
    }

    /// Troca o detector de FLAC falso.
    pub fn com_analisador(mut self, a: Analisador) -> Self {
        self.analisador = a;
        self
    }

    /// Quem mostra os avisos ao usuário (notificação).
    pub fn ao_avisar(&mut self, f: Aviso) {
        self.aviso = Some(f);
    }

    /// Quem tira dos prontos os Opus de uma versão trocada.
    pub fn ao_aposentar(&mut self, f: Aposentadas) {
        self.aposentadas = Some(f);
    }

    fn notificar(&self, titulo: &str, texto: &str) {
        if let Some(f) = &self.aviso {
            f(titulo, texto, true);
        }
    }

    /// Um aviso que não é problema (nada a relatar): só conta o que a pessoa precisa saber.
    fn informar(&self, titulo: &str, texto: &str) {
        if let Some(f) = &self.aviso {
            f(titulo, texto, false);
        }
    }

    pub fn controle(&self) -> Controle {
        self.controle.clone()
    }

    pub fn ajustes(&self) -> &Ajustes {
        &self.ajustes
    }

    pub fn trocar_ajustes(&mut self, a: Ajustes) {
        self.ajustes = a;
    }

    fn log(&mut self, s: String) {
        tracing::info!("{s}");
        self.registro.push(s);
        if self.registro.len() > 500 {
            self.registro.drain(..100);
        }
    }

    fn parando(&self) -> bool {
        self.controle.parar.load(Ordering::Relaxed)
    }

    fn cancelado(&self) -> bool {
        self.controle.cancelar.load(Ordering::Relaxed)
    }

    fn aceita(&self, p: &Path) -> bool {
        dentro_de(p, &self.ajustes.colecao) || self.ajustes.recebidos.as_deref().is_some_and(|r| dentro_de(p, r))
    }

    fn raiz(&self, p: &Path) -> bool {
        mesmo_lugar(p, &self.ajustes.colecao) || self.ajustes.recebidos.as_deref().is_some_and(|r| mesmo_lugar(p, r))
    }

    // Entrada ---------------------------------------------------------------------------------

    /// Uma pasta (álbum) ou um arquivo terminou de chegar. Devolve o pedido (novo ou o que já cuidava
    /// dela); `None` se for fora das pastas da esteira, uma pasta de trabalho ou uma raiz.
    pub fn avisar(&mut self, caminho: &Path, origem: &str) -> Res<Option<Pedido>> {
        if !self.aceita(caminho) {
            self.log(format!(
                "ignorado (fora da coleção e dos recebidos): {}",
                caminho.display()
            ));
            return Ok(None);
        }
        if arquivos::parcial_ou_lixo(&caminho.join("x")) {
            return Ok(None);
        }
        if caminho.is_file() || arquivos::e_fonte(caminho) {
            let pasta = caminho.parent().unwrap_or(caminho).to_path_buf();
            return self.criar_soltos(&pasta, &[caminho.to_path_buf()], origem);
        }
        if self.raiz(caminho) {
            self.log(format!("ignorado: a pasta raiz não é um álbum ({})", caminho.display()));
            return Ok(None);
        }
        // pasta que a própria esteira mandou baixar: conclui o pedido dela quando todas as partes chegarem
        if let Some(p) = self.dono_do_download(caminho)? {
            self.conferir_download(&p)?;
            return Ok(Some(self.exigir(&p.id)?));
        }
        if let Some(p) = self.pedidos.ativo_para(caminho)? {
            return Ok(Some(p));
        }
        let titulo = caminho.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let motivo = format!("pasta concluída ({origem})");
        let p = self.pedidos.criar(&Novo {
            motivo: &motivo,
            ..Novo::pasta(origem, &titulo, caminho)
        })?;
        Ok(Some(p))
    }

    fn criar_soltos(&mut self, pasta: &Path, arquivos_: &[PathBuf], origem: &str) -> Res<Option<Pedido>> {
        let audio: Vec<PathBuf> = arquivos_.iter().filter(|f| arquivos::e_fonte(f)).cloned().collect();
        if audio.is_empty() {
            return Ok(None);
        }
        let titulo = if audio.len() == 1 {
            audio[0].file_stem().unwrap_or_default().to_string_lossy().into_owned()
        } else {
            format!("{} faixas avulsas", audio.len())
        };
        let motivo = format!("faixas concluídas ({origem})");
        let p = self.pedidos.criar(&Novo {
            tipo: Tipo::Faixas,
            arquivos: &audio,
            motivo: &motivo,
            ..Novo::pasta(origem, &titulo, pasta)
        })?;
        Ok(Some(p))
    }

    /// Arquivo solto baixado direto numa pasta raiz: junta com os vizinhos e vira pedido quando parar de
    /// chegar ([`Esteira::juntar_soltos`]).
    pub fn anotar_solto(&mut self, arquivo: &Path, agora: Instant) {
        if !self.aceita(arquivo) || !arquivos::e_fonte(arquivo) {
            return;
        }
        let pasta = arquivo.parent().unwrap_or(arquivo).to_path_buf();
        self.soltos
            .entry(pasta)
            .or_default()
            .insert(arquivo.to_path_buf(), agora);
    }

    /// Transforma em pedido cada grupo de soltos que ficou quieto (todos, com `forcar`).
    pub fn juntar_soltos(&mut self, agora: Instant, forcar: bool) -> Res<Vec<Pedido>> {
        let silencio = self.ajustes.silencio_soltos;
        let prontos: Vec<PathBuf> = self
            .soltos
            .iter()
            .filter(|(_, vistos)| {
                forcar
                    || vistos
                        .values()
                        .max()
                        .is_some_and(|&u| agora.saturating_duration_since(u) >= silencio)
            })
            .map(|(p, _)| p.clone())
            .collect();
        let mut criados = Vec::new();
        for pasta in prontos {
            let mut grupo: Vec<PathBuf> = self.soltos.remove(&pasta).unwrap_or_default().into_keys().collect();
            grupo.sort();
            if let Some(p) = self.criar_soltos(&pasta, &grupo, "soulseek")? {
                criados.push(p);
            }
        }
        Ok(criados)
    }

    // Ações do usuário ------------------------------------------------------------------------

    /// Para onde "tentar de novo" leva um pedido parado.
    fn estado_para_tentar(&self, p: &Pedido) -> Res<Option<Estado>> {
        Ok(match p.estado {
            Estado::Quarentena => Some(Estado::Verificando),
            Estado::SemResultado | Estado::NaWishlist => Some(Estado::Buscando),
            // procura de novo em vez de escolher: os plugins e a rede podem ter coisa melhor agora
            Estado::Escolhendo if p.consulta.is_some() => Some(Estado::Buscando),
            Estado::Erro => {
                let antes = self
                    .pedidos
                    .linha_do_tempo(&p.id)?
                    .into_iter()
                    .rev()
                    .find(|e| e.para == Estado::Erro)
                    .and_then(|e| e.de)
                    .unwrap_or(Estado::Verificando);
                let tem_candidato = !p.candidato.is_null() && p.candidato != json!({});
                Some(match antes {
                    Estado::Buscando | Estado::Escolhendo | Estado::Novo if p.consulta.is_some() && !tem_candidato => {
                        Estado::Buscando
                    }
                    Estado::Escolhendo | Estado::NaFila | Estado::Baixando if tem_candidato => Estado::NaFila,
                    e @ (Estado::Verificando | Estado::Importando | Estado::Convertendo | Estado::Sincronizando) => e,
                    _ => Estado::Verificando,
                })
            }
            _ => None,
        })
    }

    pub fn tentar_de_novo(&mut self, id: &str) -> Result<Pedido, ErroAcao> {
        let p = self.exigir(id)?;
        let Some(alvo) = self.estado_para_tentar(&p)? else {
            return Err(ErroAcao::Conflito(format!(
                "não dá para tentar de novo um pedido em \"{}\"",
                p.estado.rotulo()
            )));
        };
        self.pedidos.mover(id, alvo, "tentar de novo (usuário)")?;
        if alvo == Estado::Buscando {
            self.esquecer_direta(id)?;
        }
        Ok(self.pedidos.alterar(
            id,
            &Mudar {
                tentativas: Some(p.tentativas + 1),
                ..Default::default()
            },
        )?)
    }

    /// O usuário decidiu usar mesmo assim: os arquivos voltam para onde estavam e o pedido segue.
    pub fn aceitar_quarentena(&mut self, id: &str) -> Result<Pedido, ErroAcao> {
        let p = self.exigir(id)?;
        if p.estado != Estado::Quarentena {
            return Err(ErroAcao::Conflito("o pedido não está em quarentena".into()));
        }
        let original = p.laudo.get("quarentena_de").and_then(Value::as_str).map(PathBuf::from);
        if let (Some(original), Some(guardado)) = (original, p.pasta_fonte.clone())
            && guardado.exists()
        {
            match p.tipo {
                Tipo::Pasta => {
                    if original.exists() {
                        return Err(ErroAcao::Conflito(format!(
                            "já existe outra pasta em {}; mova-a antes de aceitar",
                            original.display()
                        )));
                    }
                    mover_pasta(&guardado, &original).map_err(|e| ErroAcao::Conflito(e.to_string()))?;
                    self.pedidos.alterar(
                        id,
                        &Mudar {
                            pasta_fonte: Some(original),
                            ..Default::default()
                        },
                    )?;
                }
                Tipo::Faixas => {
                    std::fs::create_dir_all(&original).map_err(|e| ErroAcao::Conflito(e.to_string()))?;
                    let mut novos = Vec::new();
                    for f in &p.arquivos {
                        let mut alvo = original.join(f.file_name().unwrap_or_default());
                        if f.exists() {
                            // outro arquivo com o mesmo nome chegou depois: não sobrescreve
                            alvo = arquivos::livre(&alvo);
                            mover_pasta(f, &alvo).map_err(|e| ErroAcao::Conflito(e.to_string()))?;
                        }
                        novos.push(alvo);
                    }
                    let _ = std::fs::remove_dir(&guardado);
                    self.pedidos.alterar(
                        id,
                        &Mudar {
                            pasta_fonte: Some(original),
                            arquivos: Some(novos),
                            ..Default::default()
                        },
                    )?;
                }
            }
        }
        Ok(self
            .pedidos
            .mover(id, Estado::Importando, "aceito pelo usuário apesar da verificação")?)
    }

    pub fn cancelar(&mut self, id: &str) -> Result<Pedido, ErroAcao> {
        let p = self.exigir(id)?;
        if p.estado.terminal() {
            return Ok(p);
        }
        self.controle.cancelar(id);
        self.soltar_rede(&p)?;
        Ok(self.pedidos.mover(id, Estado::Cancelado, "cancelado pelo usuário")?)
    }

    fn exigir(&self, id: &str) -> Res<Pedido> {
        self.pedidos.obter(id)?.ok_or_else(|| ErroPedido::NaoExiste(id.into()))
    }

    // Trabalho --------------------------------------------------------------------------------

    /// Leva o pedido adiante até parar. Erros inesperados viram o estado Erro, nunca derrubam a esteira.
    pub fn andar(&mut self, id: &str) {
        *self.controle.atual.lock().unwrap() = Some(id.to_owned());
        self.controle.cancelar.store(false, Ordering::Relaxed);
        if let Err(e) = self.andar_dentro(id) {
            match e {
                // o usuário cancelou no meio do passo: nada a fazer
                ErroPedido::Transicao(_) => {}
                outro => {
                    let _ = self.pedidos.falhar(id, &format!("erro inesperado: {outro}"));
                }
            }
        }
        *self.controle.atual.lock().unwrap() = None;
    }

    fn andar_dentro(&mut self, id: &str) -> Res<()> {
        while !self.parando() {
            let Some(p) = self.pedidos.obter(id)? else {
                return Ok(());
            };
            let antes = p.estado;
            match p.estado {
                Estado::Novo => self.passo_novo(&p)?,
                Estado::Buscando => self.passo_buscar(&p)?,
                Estado::NaFila => self.passo_fila(&p)?,
                Estado::Verificando => self.passo_verificar(&p)?,
                Estado::Importando => self.passo_importar(&p)?,
                Estado::Convertendo => self.passo_converter(&p)?,
                // escolha do usuário, download em andamento (o relógio confere), sincronização (R5)
                _ => return Ok(()),
            }
            let depois = self.pedidos.obter(id)?.map(|p| p.estado);
            if depois.is_none_or(|d| d == antes) || self.cancelado() {
                return Ok(());
            }
        }
        Ok(())
    }

    /// Continua todos os que estavam no meio do caminho. Devolve quantos andaram.
    pub fn retomar(&mut self) -> Res<usize> {
        let ids: Vec<String> = self.pedidos.retomaveis()?.into_iter().map(|p| p.id).collect();
        for id in &ids {
            if self.parando() {
                break;
            }
            self.andar(id);
        }
        Ok(ids.len())
    }

    fn passo_novo(&mut self, p: &Pedido) -> Res<()> {
        if p.pasta_fonte.is_none() {
            // pedido de busca: começa a buscar
            if p.consulta.is_some() && p.laudo.get("busca").is_some() {
                self.iniciar_busca(p)?;
            }
            return Ok(());
        }
        self.pedidos.mover(&p.id, Estado::Verificando, "download concluído")?;
        Ok(())
    }

    fn arquivos_do(&self, p: &Pedido) -> Vec<PathBuf> {
        let Some(fonte) = p.pasta_fonte.as_deref().filter(|f| f.exists()) else {
            return Vec::new();
        };
        match p.tipo {
            Tipo::Faixas => p
                .arquivos
                .iter()
                .filter(|f| f.is_file() && arquivos::e_fonte(f))
                .cloned()
                .collect(),
            Tipo::Pasta => audio_em(fonte),
        }
    }

    /// Tamanho e data de cada arquivo iguais em duas leituras separadas pela espera.
    fn estaveis(&self, arquivos_: &[PathBuf]) -> bool {
        let assinatura = || -> Option<Vec<(u64, std::time::SystemTime)>> {
            arquivos_
                .iter()
                .map(|f| {
                    std::fs::metadata(f)
                        .ok()
                        .and_then(|m| Some((m.len(), m.modified().ok()?)))
                })
                .collect()
        };
        let Some(primeira) = assinatura() else { return false };
        std::thread::sleep(self.ajustes.espera_estavel);
        !self.parando() && assinatura().is_some_and(|s| s == primeira)
    }

    fn passo_verificar(&mut self, p: &Pedido) -> Res<()> {
        let arquivos_ = self.arquivos_do(p);
        if arquivos_.is_empty() {
            let onde = p
                .pasta_fonte
                .as_deref()
                .map(|f| f.display().to_string())
                .unwrap_or_default();
            self.pedidos
                .falhar(&p.id, &format!("nenhum arquivo de áudio em {onde}"))?;
            return Ok(());
        }
        if !(0..3).any(|_| self.estaveis(&arquivos_)) {
            if !self.parando() {
                self.pedidos.falhar(
                    &p.id,
                    "os arquivos ainda estão mudando (download ou cópia em andamento)",
                )?;
            }
            return Ok(());
        }
        if !self.ajustes.verificar {
            self.pedidos.mover(&p.id, Estado::Importando, "verificação desligada")?;
            return Ok(());
        }
        let rel = verificar::conferir_todos(&arquivos_, self.ajustes.tarefas, &self.controle.cancelar);
        if self.cancelado() {
            return Ok(());
        }
        let resumo = json!({
            "ok": rel.ok(),
            "conferidos": rel.conferidos.len(),
            "sem_verificar": rel.sem_verificar(),
            "reprovados": rel.reprovados().map(|c| json!({
                "arquivo": c.caminho.to_string_lossy(),
                "problema": c.problema,
            })).collect::<Vec<_>>(),
        });
        self.juntar_laudo(&p.id, "integridade", resumo.clone())?;
        if rel.ok() {
            if self.passo_espectro(p, &arquivos_)? {
                return Ok(());
            }
            let mut motivo = format!("{} arquivo(s) íntegro(s)", arquivos_.len());
            if rel.sem_verificar() > 0 {
                motivo.push_str(&format!(
                    "; {} sem verificar (sem ffmpeg para o formato)",
                    rel.sem_verificar()
                ));
            }
            self.pedidos.mover(&p.id, Estado::Importando, &motivo)?;
            return Ok(());
        }
        let n = rel.reprovados().count();
        let movido = self.quarentena(p)?;
        self.pedidos.mover_com(
            &p.id,
            Estado::Quarentena,
            &format!("{n} de {} arquivo(s) com erro de decodificação", arquivos_.len()),
            &resumo,
            None,
        )?;
        if let Some(m) = movido {
            self.log(format!("{}: movido para {}", p.titulo, m.display()));
        }
        Ok(())
    }

    /// FLAC falso: grava o laudo "espectro"; com a quarentena de FLAC falso ligada e veredito "com perdas",
    /// segura o álbum (devolve `true`). Senão só avisa (suspeito nunca vai para a quarentena). O detector
    /// nunca derruba a esteira: se falhar, o álbum segue.
    fn passo_espectro(&mut self, p: &Pedido, arquivos_: &[PathBuf]) -> Res<bool> {
        if !self.ajustes.flac_falso {
            return Ok(false);
        }
        let tarefas = self.ajustes.tarefas;
        let cancelar = Arc::clone(&self.controle.cancelar);
        let analisador = &self.analisador;
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            analisador(arquivos_, tarefas, &cancelar)
        }));
        let laudo = match r {
            Ok(Ok(l)) => l,
            Ok(Err(e)) => {
                self.log(format!("{}: análise espectral falhou ({e})", p.titulo));
                return Ok(false);
            }
            Err(_) => {
                self.log(format!("{}: análise espectral falhou (erro interno)", p.titulo));
                return Ok(false);
            }
        };
        if self.cancelado() || laudo.arquivos.is_empty() {
            return Ok(false);
        }
        self.juntar_laudo(&p.id, "espectro", laudo.json(p.pasta_fonte.as_deref()))?;
        let v = laudo.veredito();
        let notas = laudo.notas();
        let alarme = matches!(v, Veredito::ComPerdas | Veredito::Suspeito);
        if !alarme && notas.is_empty() {
            return Ok(false);
        }
        let rotulo = laudo.rotulo();
        let mut texto = format!("{}: {rotulo}", p.titulo);
        if !notas.is_empty() {
            texto.push_str(" — ");
            texto.push_str(&notas[..notas.len().min(2)].join("; "));
        }
        self.log(texto.clone());
        if v == Veredito::ComPerdas && self.ajustes.quarentena_flac_falso {
            let atual = self.exigir(&p.id)?;
            let movido = self.quarentena(&atual)?;
            let resumo = json!({ "veredito": v.chave(), "rotulo": rotulo, "notas": notas });
            self.pedidos.mover_com(
                &p.id,
                Estado::Quarentena,
                &format!("FLAC falso: {rotulo}"),
                &resumo,
                None,
            )?;
            self.notificar("FLAC falso em quarentena", &texto);
            if let Some(m) = movido {
                self.log(format!("{}: movido para {}", p.titulo, m.display()));
            }
            return Ok(true);
        }
        if alarme {
            self.notificar("Possível FLAC falso", &texto);
        }
        Ok(false)
    }

    fn juntar_laudo(&self, id: &str, chave: &str, valor: Value) -> Res<Pedido> {
        let mut laudo = self.exigir(id)?.laudo;
        if !laudo.is_object() {
            laudo = json!({});
        }
        laudo[chave] = valor;
        self.pedidos.alterar(
            id,
            &Mudar {
                laudo: Some(laudo),
                ..Default::default()
            },
        )
    }

    /// Tira da frente: a pasta (ou as faixas) vai para `coleção/_quarentena`.
    fn quarentena(&mut self, p: &Pedido) -> Res<Option<PathBuf>> {
        let qdir = self.ajustes.colecao.join(QUARENTENA);
        let Some(fonte) = p.pasta_fonte.clone() else {
            return Ok(None);
        };
        if dentro_de(&fonte, &qdir) {
            // já está guardado (reprovou de novo depois de "tentar de novo"): fica onde está e a origem
            // de verdade continua a da primeira vez
            return Ok(Some(fonte));
        }
        let r: std::io::Result<PathBuf> = (|| {
            std::fs::create_dir_all(&qdir)?;
            match p.tipo {
                Tipo::Pasta => {
                    let nome = fonte.file_name().unwrap_or_default().to_string_lossy();
                    let alvo = qdir.join(format!("{nome} ({})", p.id));
                    mover_pasta(&fonte, &alvo)?;
                    Ok(alvo)
                }
                Tipo::Faixas => {
                    let alvo = qdir.join(&p.id);
                    std::fs::create_dir_all(&alvo)?;
                    for f in p.arquivos.iter().filter(|f| f.exists()) {
                        mover_pasta(f, &alvo.join(f.file_name().unwrap_or_default()))?;
                    }
                    Ok(alvo)
                }
            }
        })();
        match r {
            Ok(alvo) => {
                let novos: Vec<PathBuf> = p
                    .arquivos
                    .iter()
                    .map(|f| alvo.join(f.file_name().unwrap_or_default()))
                    .collect();
                self.pedidos.alterar(
                    &p.id,
                    &Mudar {
                        pasta_fonte: Some(alvo.clone()),
                        arquivos: (p.tipo == Tipo::Faixas).then_some(novos),
                        ..Default::default()
                    },
                )?;
                self.juntar_laudo(&p.id, "quarentena_de", json!(fonte.to_string_lossy()))?;
                Ok(Some(alvo))
            }
            Err(e) => {
                self.log(format!("{}: não deu para mover para a quarentena ({e})", p.titulo));
                Ok(None)
            }
        }
    }

    fn passo_importar(&mut self, p: &Pedido) -> Res<()> {
        let Some(fonte) = p.pasta_fonte.clone() else {
            self.pedidos.falhar(&p.id, "o pedido não diz de onde veio")?;
            return Ok(());
        };
        let pastas = Pastas {
            colecao: &self.ajustes.colecao,
            recebidos: self.ajustes.recebidos.as_deref(),
        };
        let soltos = if p.tipo == Tipo::Faixas {
            p.arquivos.clone()
        } else {
            Vec::new()
        };
        let pedidos = &self.pedidos;
        let id = p.id.clone();
        let mut decidido = |alvo: &Path| {
            // grava o destino ANTES de renomear: se cair no meio, a retomada sabe onde ficou
            let _ = pedidos.alterar(
                &id,
                &Mudar {
                    destino: Some(Some(alvo.to_path_buf())),
                    ..Default::default()
                },
            );
        };
        let r = importar::importar(&fonte, &pastas, &p.id, &soltos, p.destino.as_deref(), &mut decidido);
        let feito = match r {
            Ok(f) => f,
            Err(e) => {
                self.pedidos.falhar(&p.id, &format!("não deu para importar: {e}"))?;
                return Ok(());
            }
        };
        self.pedidos.alterar(
            &p.id,
            &Mudar {
                pasta_album: Some(Some(feito.pasta_album.clone())),
                arquivos: (p.tipo == Tipo::Faixas).then(|| feito.audio.clone()),
                ..Default::default()
            },
        )?;
        self.juntar_laudo(&p.id, "descartados", json!(feito.descartados))?;
        let mut nota = if feito.movido {
            format!("importado para {}", feito.pasta_album.display())
        } else {
            "já estava na coleção".to_owned()
        };
        let mut feito = feito;
        if p.tipo == Tipo::Faixas && p.laudo.get("no_album").is_some() {
            // completar álbum: a faixa vai para a pasta do álbum
            let Some((album, colocadas)) = self.colocar_no_album(p, &feito.audio)? else {
                return Ok(());
            };
            nota = format!("faixa colocada em {}", album.display());
            feito.pasta_album = album;
            feito.audio = colocadas;
        }
        if self.substituir_antigo(p, &feito.pasta_album)? {
            nota.push_str(&format!("; versão antiga em {}", organizar::SUBSTITUIDOS));
        }
        let soltas = (p.tipo == Tipo::Faixas).then_some(feito.audio.as_slice());
        let resumo = self.organizar(p, &feito.pasta_album, soltas)?;
        if self.cancelado() {
            return Ok(());
        }
        // completar um álbum segue a pasta e os nomes que ele já tem
        if feito.movido && p.laudo.get("no_album").is_none() {
            self.nomear(&p.id, &mut nota)?;
        }
        if !resumo.is_empty() {
            nota.push_str("; ");
            nota.push_str(&resumo);
        }
        // o álbum veio em parte pelos plugins: o resto vira um pedido "completar o álbum"
        if let Err(e) = self.pedir_faltantes(&p.id) {
            self.log(format!("{}: as faixas que faltam não viraram pedido ({e})", p.titulo));
        }
        let dados = json!({ "descartados": feito.descartados.iter().take(50).collect::<Vec<_>>() });
        self.pedidos
            .mover_com(&p.id, Estado::Convertendo, &nota, &dados, None)?;
        Ok(())
    }
}

impl Esteira {
    /// Converte o álbum (ou as faixas do pedido) da coleção para os prontos, em Opus com ReplayGain e a
    /// capa reduzida, como o Audiophile em Python. O caminho dentro dos prontos espelha o da coleção.
    fn passo_converter(&mut self, p: &Pedido) -> Res<()> {
        use crate::conversao::{arquivo, formatos, lote, plano};
        let Some(prontos) = self.ajustes.prontos.clone() else {
            // espera: a retomada converte quando a pasta for escolhida
            self.log(format!("{}: sem pasta de prontos, a conversão espera", p.titulo));
            return Ok(());
        };
        let colecao = self.ajustes.colecao.clone();
        if dentro_de(&prontos, &colecao) || dentro_de(&colecao, &prontos) {
            self.pedidos.falhar(
                &p.id,
                "a pasta de prontos e a coleção não podem ficar uma dentro da outra",
            )?;
            return Ok(());
        }
        let Some(album) = p.pasta_album.clone() else {
            self.pedidos
                .falhar(&p.id, "o pedido não diz onde o álbum ficou na coleção")?;
            return Ok(());
        };
        let fora = |f: &Path| {
            let rel = f.strip_prefix(&colecao).unwrap_or(f);
            rel.starts_with(organizar::SUBSTITUIDOS) || rel.starts_with(QUARENTENA)
        };
        let aceito = |f: &Path| formatos::EXTENSOES_ORIGEM.contains(&arquivos::extensao(f).as_str());
        let mut fontes: Vec<PathBuf> = if p.tipo == Tipo::Faixas {
            p.arquivos
                .iter()
                .filter(|f| f.is_file() && aceito(f))
                .cloned()
                .collect()
        } else {
            plano::arquivos(&album, formatos::EXTENSOES_ORIGEM, true, None)
        };
        fontes.retain(|f| !fora(f) && dentro_de(f, &colecao));
        fontes.sort();
        if fontes.is_empty() {
            self.pedidos
                .falhar(&p.id, &format!("nenhum arquivo de áudio em {}", album.display()))?;
            return Ok(());
        }
        let formato = formatos::resolver(&self.ajustes.formato_prontos)
            .unwrap_or_else(|_| formatos::resolver("opus").expect("o Opus está na tabela"));
        let (pares, _) = plano::pares(&colecao, &prontos, &fontes, formato.ext);
        let mut op = arquivo::Opcoes::new(formato);
        // a taxa do Opus tem campo próprio; os outros formatos usam a qualidade escolhida
        let q = if formato.nome == "opus" {
            &self.ajustes.taxa_opus
        } else {
            &self.ajustes.qualidade_prontos
        };
        (op.taxa, op.qualidade) = formatos::separar_qualidade(q);
        op.manter_com_perdas = !self.ajustes.recomprimir_com_perdas;
        op.capa_max = self.ajustes.capa_max;
        op.replaygain = true;
        op.completar = self.ajustes.completar.as_ref().map(|f| Arc::new((f.0)()));
        let aj = lote::Ajustes {
            tarefas: self.ajustes.tarefas.clamp(1, 8),
            capa_de_pasta: false,
            playlists: false,
            recursivo: true,
            orfaos: lote::Orfaos::Listar,
        };
        let cancelar = Arc::clone(&self.controle.cancelar);
        let r = lote::rodar(&pares, &op, &aj, &colecao, &prontos, &cancelar, &|_| {});
        if self.cancelado() || r.cancelado {
            return Ok(());
        }
        let mut saidas: Vec<PathBuf> = r
            .resultados
            .iter()
            .filter(|x| matches!(x.status, arquivo::Status::Ok | arquivo::Status::Pulado))
            .filter_map(|x| x.destino.strip_prefix(&prontos).ok().map(Path::to_path_buf))
            .collect();
        saidas.sort();
        saidas.dedup();
        let falhas: Vec<Value> = r
            .falhas()
            .take(50)
            .map(|x| {
                let nome = x
                    .origem
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                json!({ "arquivo": nome, "erro": x.mensagem })
            })
            .collect();
        let laudo = json!({
            "ok": r.ok,
            "pulados": r.pulados,
            "falhas": falhas,
            "segundos": (r.segundos * 10.0).round() / 10.0,
            "bytes_origem": r.bytes_origem,
            "bytes_saida": r.bytes_saida,
            "replaygain_faixas": r.faixas_replaygain,
            "replaygain_albuns": r.albuns_replaygain,
            "orfaos": r.orfaos.len(),
            "avisos": r.avisos,
            "completados": r.completados().count(),
            "incertas": r.pendentes().count(),
        });
        self.juntar_laudo(&p.id, "conversao", laudo)?;
        let pendentes: Vec<&crate::metadados::Pendente> = r.pendentes().collect();
        if !pendentes.is_empty() {
            self.juntar_laudo(&p.id, "revisao", json!(pendentes))?;
            self.log(format!(
                "{}: {} correspondência(s) incerta(s) na internet esperando revisão",
                p.titulo,
                pendentes.len()
            ));
        }
        self.pedidos.alterar(
            &p.id,
            &Mudar {
                saidas: Some(saidas.clone()),
                ..Default::default()
            },
        )?;
        for w in &r.avisos {
            self.log(format!("{}: {w}", p.titulo));
        }
        if r.falhas > 0 {
            self.pedidos
                .falhar(&p.id, &format!("{} arquivo(s) não converteram", r.falhas))?;
            return Ok(());
        }
        let pares_ok: Vec<(PathBuf, PathBuf)> = r
            .resultados
            .iter()
            .filter(|x| matches!(x.status, arquivo::Status::Ok | arquivo::Status::Pulado))
            .map(|x| (x.origem.clone(), x.destino.clone()))
            .collect();
        self.colocar_letras(p, &pares_ok)?;
        if self.cancelado() {
            return Ok(());
        }
        self.saidas_extras(p, &colecao, &fontes)?;
        if self.cancelado() {
            return Ok(());
        }
        self.pedidos.mover(
            &p.id,
            Estado::Pronto,
            &format!("{} arquivo(s) em {}", saidas.len(), formato.nome.to_uppercase()),
        )?;
        Ok(())
    }

    /// Converte o pedido também para cada saída extra (o arquivo em MP3, por exemplo). Cada uma é
    /// independente: a que falhar fica no laudo `saidas_extras` e as outras seguem.
    fn saidas_extras(&mut self, p: &Pedido, colecao: &Path, fontes: &[PathBuf]) -> Res<()> {
        use crate::conversao::{arquivo, formatos, lote, plano};
        let extras = self.ajustes.saidas_extras.clone();
        if extras.is_empty() {
            return Ok(());
        }
        let mut laudo = Vec::new();
        for s in extras {
            if self.cancelado() {
                return Ok(());
            }
            let nome = s.pasta.display().to_string();
            if s.pasta.as_os_str().is_empty() || dentro_de(&s.pasta, colecao) || dentro_de(colecao, &s.pasta) {
                laudo.push(json!({"pasta": nome, "erro": "pasta vazia ou dentro da coleção"}));
                continue;
            }
            let formato = match formatos::resolver(&s.formato) {
                Ok(f) => f,
                Err(e) => {
                    laudo.push(json!({"pasta": nome, "erro": e}));
                    continue;
                }
            };
            let (pares, _) = plano::pares(colecao, &s.pasta, fontes, formato.ext);
            let mut op = arquivo::Opcoes::new(formato);
            (op.taxa, op.qualidade) = formatos::separar_qualidade(&s.qualidade);
            op.manter_com_perdas = !self.ajustes.recomprimir_com_perdas;
            op.capa_max = s.capa_max;
            op.replaygain = true;
            let aj = lote::Ajustes {
                tarefas: self.ajustes.tarefas.clamp(1, 8),
                capa_de_pasta: false,
                playlists: false,
                recursivo: true,
                orfaos: lote::Orfaos::Listar,
            };
            let cancelar = Arc::clone(&self.controle.cancelar);
            let r = lote::rodar(&pares, &op, &aj, colecao, &s.pasta, &cancelar, &|_| {});
            if r.falhas > 0 {
                self.log(format!("{}: {} arquivo(s) não foram para {nome}", p.titulo, r.falhas));
            }
            laudo.push(json!({
                "pasta": nome,
                "formato": formato.nome,
                "ok": r.ok,
                "pulados": r.pulados,
                "falhas": r.falhas,
            }));
        }
        self.juntar_laudo(&p.id, "saidas_extras", json!(laudo))?;
        Ok(())
    }

    /// `.lrc` ao lado de cada Opus (cópia, tag gravada ou LRCLIB). Nunca derruba a esteira.
    fn colocar_letras(&mut self, p: &Pedido, pares: &[(PathBuf, PathBuf)]) -> Res<()> {
        if !self.ajustes.letras_lrc || pares.is_empty() {
            return Ok(());
        }
        let buscar = Arc::clone(&self.ajustes.buscar_letra.0);
        let cancelar = Arc::clone(&self.controle.cancelar);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::metadados::letras::colocar(
                pares,
                self.ajustes.letras_online,
                self.ajustes.cache_letras.as_deref(),
                &cancelar,
                &*buscar,
            )
        }));
        let Ok(r) = r else {
            self.log(format!("{}: letras não colocadas (erro inesperado)", p.titulo));
            return Ok(());
        };
        if r.sem_rede {
            self.log(format!(
                "{}: LRCLIB fora do ar; as letras que faltam ficam para depois",
                p.titulo
            ));
        }
        self.juntar_laudo(&p.id, "letras", json!(r))?;
        Ok(())
    }

    /// As correspondências incertas de um pedido (laudo `revisao`), na ordem.
    pub fn revisoes(&self, id: &str) -> Res<Vec<crate::metadados::Pendente>> {
        let laudo = self.exigir(id)?.laudo;
        Ok(laudo
            .get("revisao")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default())
    }

    /// Aplica as revisões `aprovar` (índices de [`Esteira::revisoes`]) e descarta as outras; com
    /// `descartar_resto` falso, as não citadas continuam esperando. Devolve, por índice aprovado, os campos
    /// gravados (ou o erro).
    pub fn revisar(&mut self, id: &str, aprovar: &[usize], descartar_resto: bool) -> Res<Revisadas> {
        let lista = self.revisoes(id)?;
        let completar = self.ajustes.completar.as_ref().map(|f| (f.0)());
        let fonte = completar.as_ref().map(|c| c.fonte.as_ref());
        let mut feitos = Vec::new();
        let mut ficam = Vec::new();
        for (i, item) in lista.into_iter().enumerate() {
            if aprovar.contains(&i) {
                feitos.push((i, crate::metadados::aplicar(&item, fonte)));
            } else if !descartar_resto {
                ficam.push(item);
            }
        }
        let p = self.exigir(id)?;
        let gravados: usize = feitos
            .iter()
            .filter(|(_, r)| r.as_ref().is_ok_and(|v| !v.is_empty()))
            .count();
        self.juntar_laudo(id, "revisao", json!(ficam))?;
        self.log(format!(
            "{}: revisão: {gravados} gravada(s), {} esperando",
            p.titulo,
            ficam.len()
        ));
        Ok(feitos)
    }

    /// Troca de versão (R4.6 marca o pedido com `substitui`, relativo à coleção, e `substitui_arquivos`):
    /// a versão antiga sai para `_substituidos`. Só as faixas dela, se a pasta tiver outros álbuns.
    /// Devolve se tirou alguma coisa. Falha aqui não impede a importação: vai para o registro.
    fn substituir_antigo(&mut self, p: &Pedido, novo: &Path) -> Res<bool> {
        let laudo = self.exigir(&p.id)?.laudo;
        let Some(rel) = laudo.get("substitui").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
            return Ok(false);
        };
        let colecao = self.ajustes.colecao.clone();
        let antigo = colecao.join(rel);
        if !antigo.is_dir() || mesmo_lugar(&antigo, novo) || dentro_de(novo, &antigo) {
            return Ok(false);
        }
        let faixas: Vec<PathBuf> = laudo
            .get("substitui_arquivos")
            .and_then(Value::as_array)
            .map(|v| v.iter().filter_map(Value::as_str).map(|f| colecao.join(f)).collect())
            .unwrap_or_default();
        let agora = jiff::Timestamp::now();
        let saindo = if faixas.is_empty() {
            audio_em(&antigo)
        } else {
            faixas.clone()
        };
        let r = if !faixas.is_empty() && crate::substituir::outro_audio(&antigo, &faixas) {
            let nome = laudo
                .get("substitui_nome")
                .and_then(Value::as_str)
                .unwrap_or(rel)
                .to_owned();
            crate::substituir::aposentar_arquivos(&faixas, &colecao, &nome, agora)
        } else {
            crate::substituir::aposentar_album(&antigo, &colecao, agora)
        };
        match r {
            Ok(Some(para)) => {
                if let Some(f) = &self.aposentadas {
                    f(&saindo);
                }
                self.juntar_laudo(&p.id, "substituido_em", json!(para.to_string_lossy()))?;
                self.log(format!("{}: versão antiga em {}", p.titulo, para.display()));
                Ok(true)
            }
            Ok(None) => Ok(false),
            Err(e) => {
                self.log(format!("{}: não consegui guardar a versão antiga ({e})", p.titulo));
                Ok(false)
            }
        }
    }

    /// As pastas e os nomes do modelo da pessoa. É melhoria: se não der, o álbum fica como veio.
    fn nomear(&mut self, id: &str, nota: &mut String) -> Res<()> {
        let modelo = self.ajustes.padrao_nomes.trim().to_owned();
        let p = self.exigir(id)?;
        let Some(pasta) = p.pasta_album.clone().filter(|_| !modelo.is_empty()) else {
            return Ok(());
        };
        let soltas = (p.tipo == Tipo::Faixas).then_some(p.arquivos.as_slice());
        match nomear::nomear(&pasta, &self.ajustes.colecao, &modelo, soltas) {
            Ok(r) => {
                let arquivos = soltas.map(|s| {
                    s.iter()
                        .map(|a| r.mudou.get(a).cloned().unwrap_or_else(|| a.clone()))
                        .collect()
                });
                if r.pasta != pasta {
                    nota.push_str(&format!("; agora em {}", r.pasta.display()));
                }
                self.pedidos.alterar(
                    id,
                    &Mudar {
                        destino: Some(Some(r.pasta.clone())),
                        pasta_album: Some(Some(r.pasta)),
                        arquivos,
                        ..Default::default()
                    },
                )?;
            }
            Err(e) => self.log(format!("{}: não consegui dar os nomes do modelo ({e})", p.titulo)),
        }
        Ok(())
    }

    /// Importação organizada. É melhoria: nunca derruba a esteira. Devolve o resumo para a linha do tempo.
    fn organizar(&mut self, p: &Pedido, album: &Path, soltas: Option<&[PathBuf]>) -> Res<String> {
        if !(self.ajustes.organizar_arquivos || self.ajustes.organizar_generos) {
            return Ok(String::new());
        }
        let op = organizar::Opcoes {
            arquivos: self.ajustes.organizar_arquivos,
            generos: self.ajustes.organizar_generos,
            ffmpeg: (self.ffmpeg)(),
        };
        let colecao = self.ajustes.colecao.clone();
        let cancelar = Arc::clone(&self.controle.cancelar);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            organizar::organizar(album, &colecao, &p.id, soltas, &op, &cancelar)
        }));
        let Ok((rel, trocados)) = r else {
            self.log(format!("{}: não consegui organizar (erro interno)", p.titulo));
            return Ok(String::new());
        };
        self.juntar_laudo(&p.id, "importacao", json!(rel))?;
        if let Some(s) = soltas
            && !trocados.is_empty()
        {
            let novos: Vec<PathBuf> = s
                .iter()
                .map(|f| trocados.get(f).cloned().unwrap_or_else(|| f.clone()))
                .collect();
            self.pedidos.alterar(
                &p.id,
                &Mudar {
                    arquivos: Some(novos),
                    ..Default::default()
                },
            )?;
        }
        for problema in &rel.problemas {
            self.log(format!("{}: {problema}", p.titulo));
        }
        Ok(rel.resumo())
    }
}

/// Renomeia; entre discos diferentes, copia e apaga.
fn mover_pasta(de: &Path, para: &Path) -> std::io::Result<()> {
    if let Some(pai) = para.parent() {
        std::fs::create_dir_all(pai)?;
    }
    match std::fs::rename(de, para) {
        Ok(()) => Ok(()),
        Err(_) if de.is_file() => {
            std::fs::copy(de, para)?;
            std::fs::remove_file(de)
        }
        Err(_) => {
            for e in walkdir::WalkDir::new(de).into_iter().filter_map(Result::ok) {
                let rel = e.path().strip_prefix(de).unwrap_or(e.path());
                let alvo = para.join(rel);
                if e.file_type().is_dir() {
                    std::fs::create_dir_all(&alvo)?;
                } else {
                    std::fs::copy(e.path(), &alvo)?;
                }
            }
            std::fs::remove_dir_all(de)
        }
    }
}

#[cfg(test)]
mod testes {
    use core_store::Banco;

    use super::*;
    use crate::testes_comuns::{Tmp, flac};

    struct Amb {
        t: Tmp,
        e: Esteira,
    }

    impl Amb {
        fn new(nome: &str) -> Self {
            let t = Tmp::new(nome);
            let colecao = t.0.join("flacs");
            let recebidos = t.0.join("recebidos");
            std::fs::create_dir_all(&colecao).unwrap();
            std::fs::create_dir_all(&recebidos).unwrap();
            let mut a = Ajustes::new(colecao);
            a.recebidos = Some(recebidos);
            a.espera_estavel = Duration::ZERO;
            a.silencio_soltos = Duration::from_secs(120);
            // nada de rede nos testes
            a.buscar_letra = BuscarLetra(Arc::new(|_| Some(String::new())));
            let e = Esteira::new(Pedidos::new(Banco::abrir(&t.0.join("b.db")).unwrap()), a);
            Amb { t, e }
        }
        fn colecao(&self) -> PathBuf {
            self.e.ajustes.colecao.clone()
        }
        fn recebidos(&self) -> PathBuf {
            self.e.ajustes.recebidos.clone().unwrap()
        }
        fn album(&self, base: &Path, nome: &str, faixas: usize) -> PathBuf {
            let d = base.join(nome);
            for i in 1..=faixas {
                flac(&d.join(format!("{i:02}.flac")), 0.3);
            }
            std::fs::write(d.join("cover.jpg"), b"j").unwrap();
            d
        }
        fn estado(&self, id: &str) -> Estado {
            self.e.pedidos.obter(id).unwrap().unwrap().estado
        }
        fn linha(&self, id: &str) -> Vec<Estado> {
            self.e
                .pedidos
                .linha_do_tempo(id)
                .unwrap()
                .into_iter()
                .map(|e| e.para)
                .collect()
        }
    }

    #[test]
    fn recebidos_ate_a_conversao() {
        let mut a = Amb::new("est-feliz");
        let d = a.album(&a.recebidos(), "(1993) Álbum", 2);
        let p = a.e.avisar(&d, "soulseek").unwrap().unwrap();
        a.e.andar(&p.id);
        // sem pasta de prontos: o pedido espera em Convertendo
        assert_eq!(
            a.linha(&p.id),
            [
                Estado::Novo,
                Estado::Verificando,
                Estado::Importando,
                Estado::Convertendo
            ]
        );
        let p = a.e.pedidos.obter(&p.id).unwrap().unwrap();
        assert_eq!(
            p.pasta_album.as_deref(),
            Some(a.colecao().join("(1993) Álbum").as_path())
        );
        assert_eq!(p.laudo["integridade"]["conferidos"], 2);
        assert!(!d.exists());
        assert!(p.destino.is_some());
        drop(a.t);
    }

    #[test]
    fn converte_para_os_prontos_e_fica_pronto() {
        let mut a = Amb::new("est-converter");
        let d = a.album(&a.recebidos(), "Fulano - Disco", 2);
        let p = a.e.avisar(&d, "soulseek").unwrap().unwrap();
        a.e.andar(&p.id);
        assert_eq!(a.estado(&p.id), Estado::Convertendo, "sem prontos, espera");
        let prontos = a.t.0.join("prontos");
        let mut aj = a.e.ajustes().clone();
        aj.prontos = Some(a.colecao().join("dentro"));
        a.e.trocar_ajustes(aj.clone());
        a.e.andar(&p.id);
        assert_eq!(a.estado(&p.id), Estado::Erro, "prontos dentro da coleção");
        aj.prontos = Some(prontos.clone());
        a.e.trocar_ajustes(aj);
        a.e.tentar_de_novo(&p.id).unwrap();
        a.e.andar(&p.id);
        let q = a.e.pedidos.obter(&p.id).unwrap().unwrap();
        assert_eq!(q.estado, Estado::Pronto, "{:?}", q.erro);
        let rel = PathBuf::from("Fulano - Disco");
        assert_eq!(q.saidas, [rel.join("01.opus"), rel.join("02.opus")]);
        assert!(prontos.join(&q.saidas[0]).is_file());
        assert_eq!(q.laudo["conversao"]["ok"], 2);
        assert!(!prontos.join(QUARENTENA).exists());
        drop(a.t);
    }

    #[test]
    fn saida_extra_recebe_o_album_e_a_que_falha_nao_segura() {
        let mut a = Amb::new("est-extras");
        let d = a.album(&a.recebidos(), "Fulano - Outro", 2);
        let p = a.e.avisar(&d, "soulseek").unwrap().unwrap();
        let (prontos, arquivo) = (a.t.0.join("prontos"), a.t.0.join("arquivo"));
        let mut aj = a.e.ajustes().clone();
        aj.prontos = Some(prontos.clone());
        aj.saidas_extras = vec![
            // FLAC: o codificador interno (o MP3 precisaria do ffmpeg, que o CI não tem)
            SaidaExtra {
                pasta: arquivo.clone(),
                formato: "flac".into(),
                qualidade: String::new(),
                capa_max: 0,
            },
            SaidaExtra {
                pasta: a.colecao().join("dentro"),
                formato: "mp3".into(),
                qualidade: "V2".into(),
                capa_max: 0,
            },
        ];
        a.e.trocar_ajustes(aj);
        a.e.andar(&p.id);
        let q = a.e.pedidos.obter(&p.id).unwrap().unwrap();
        assert_eq!(q.estado, Estado::Pronto, "{:?}", q.erro);
        assert!(prontos.join("Fulano - Outro/01.opus").is_file());
        assert!(arquivo.join("Fulano - Outro/01.flac").is_file());
        assert!(arquivo.join("Fulano - Outro/02.flac").is_file());
        let l = &q.laudo["saidas_extras"];
        assert_eq!(l[0]["ok"], 2);
        assert!(l[1]["erro"].is_string(), "a extra dentro da coleção é recusada: {l}");
        drop(a.t);
    }

    /// Uma busca online que sempre acha um candidato parecido, mas não igual (confiança ~0,79).
    struct Incerta;
    impl crate::metadados::Fonte for Incerta {
        fn buscar_gravacoes(&self, t: Option<&str>, _a: Option<&str>, _al: Option<&str>) -> Result<Value, String> {
            Ok(
                json!({"recordings": [{"title": t, "artist-credit": [{"name": "The Pink Floyd Experience"}],
                "releases": [{"title": "Outro Álbum"}]}]}),
            )
        }
        fn lancamento(&self, _: &str, _: &str) -> Result<Option<Value>, String> {
            Ok(None)
        }
        fn gravacao(&self, _: &str, _: &str) -> Result<Option<Value>, String> {
            Ok(None)
        }
        fn acoustid(&self, _: &str, _: &str, _: u32) -> Result<Value, String> {
            Err("sem rede".into())
        }
        fn capa(&self, _: &str) -> Result<Option<(Vec<u8>, String)>, String> {
            Ok(None)
        }
    }

    #[test]
    fn prontos_com_letras_e_revisao_das_incertas() {
        use crate::metadados::{Completar, tags};
        use crate::testes_comuns::gravar_flac;
        const LRC: &str = "[00:01.00]um\n[00:02.00]dois\n[00:03.00]tres\n";
        let mut a = Amb::new("est-letras");
        let d = a.recebidos().join("Pink Floyd - DSOTM");
        for (i, t) in ["Time", "Money"].iter().enumerate() {
            gravar_flac(
                &d.join(format!("0{}.flac", i + 1)),
                &vec![0; 44_100],
                &[("TITLE", t), ("ARTIST", "Pink Floyd")],
            );
        }
        std::fs::write(d.join("01.lrc"), LRC).unwrap();
        let prontos = a.t.0.join("prontos");
        let mut aj = a.e.ajustes().clone();
        aj.prontos = Some(prontos.clone());
        aj.buscar_letra = BuscarLetra(Arc::new(|i| {
            Some(if i.titulo == "Money" { LRC.into() } else { String::new() })
        }));
        aj.completar = Some(FabricaCompletar(Arc::new(|| {
            let mut c = Completar::novo(Box::new(Incerta), None);
            c.revisar = true;
            c
        })));
        a.e.trocar_ajustes(aj);
        let p = a.e.avisar(&d, "soulseek").unwrap().unwrap();
        a.e.andar(&p.id);
        let q = a.e.pedidos.obter(&p.id).unwrap().unwrap();
        assert_eq!(q.estado, Estado::Pronto, "{:?}", q.erro);
        let alb = prontos.join("Pink Floyd - DSOTM");
        // letras: a do lado copiada (ela foi junto para a coleção), a outra do LRCLIB
        assert_eq!(std::fs::read_to_string(alb.join("01.lrc")).unwrap(), LRC);
        assert!(alb.join("02.lrc").is_file());
        assert_eq!(q.laudo["letras"]["copiadas"], 1);
        assert_eq!(q.laudo["letras"]["baixadas"], 1);
        // revisão: duas incertas, nada gravado
        assert_eq!(q.laudo["conversao"]["incertas"], 2);
        let r = a.e.revisoes(&p.id).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(tags::ler(&alb.join("01.opus")).album, None);
        // aprova a primeira, a outra continua esperando
        let feitos = a.e.revisar(&p.id, &[0], false).unwrap();
        assert_eq!(feitos[0].1.as_deref().unwrap(), ["album"]);
        assert_eq!(tags::ler(&r[0].caminho).album.as_deref(), Some("Outro Álbum"));
        assert_eq!(a.e.revisoes(&p.id).unwrap().len(), 1);
        // descarta o resto
        a.e.revisar(&p.id, &[], true).unwrap();
        assert!(a.e.revisoes(&p.id).unwrap().is_empty());
        assert_eq!(tags::ler(&r[1].caminho).album, None);
        drop(a.t);
    }

    #[test]
    fn pasta_da_colecao_fica_e_repete_o_pedido_ativo() {
        let mut a = Amb::new("est-colecao");
        let d = a.album(&a.colecao(), "Alb", 1);
        let p = a.e.avisar(&d, "manual").unwrap().unwrap();
        let de_novo = a.e.avisar(&d, "manual").unwrap().unwrap();
        assert_eq!(p.id, de_novo.id, "a mesma pasta não vira dois pedidos");
        a.e.andar(&p.id);
        assert_eq!(a.estado(&p.id), Estado::Convertendo);
        assert!(d.join("01.flac").exists());
        assert!(
            a.e.avisar(&a.colecao(), "manual").unwrap().is_none(),
            "a raiz não é álbum"
        );
        assert!(a.e.avisar(&a.t.0.join("fora"), "manual").unwrap().is_none());
        assert!(
            a.e.avisar(&a.colecao().join("_quarentena").join("x"), "manual")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn album_danificado_vai_para_quarentena_e_volta_ao_aceitar() {
        let mut a = Amb::new("est-quarentena");
        let d = a.album(&a.recebidos(), "Ruim", 2);
        let f = d.join("02.flac");
        let mut b = std::fs::read(&f).unwrap();
        let n = b.len();
        b.truncate(n / 2);
        std::fs::write(&f, b).unwrap();
        let p = a.e.avisar(&d, "soulseek").unwrap().unwrap();
        a.e.andar(&p.id);
        let q = a.e.pedidos.obter(&p.id).unwrap().unwrap();
        assert_eq!(q.estado, Estado::Quarentena);
        assert!(!d.exists());
        let guardado = q.pasta_fonte.clone().unwrap();
        assert!(guardado.starts_with(a.colecao().join(QUARENTENA)));
        assert_eq!(q.laudo["integridade"]["reprovados"].as_array().unwrap().len(), 1);
        // tentar de novo verifica outra vez e volta para a quarentena
        a.e.tentar_de_novo(&p.id).unwrap();
        assert_eq!(a.estado(&p.id), Estado::Verificando);
        a.e.andar(&p.id);
        assert_eq!(a.estado(&p.id), Estado::Quarentena);
        // aceitar mesmo assim: volta para onde estava e importa
        let q = a.e.pedidos.obter(&p.id).unwrap().unwrap();
        assert_eq!(q.tentativas, 1);
        let r = a.e.aceitar_quarentena(&p.id).unwrap();
        assert_eq!(r.estado, Estado::Importando);
        a.e.andar(&p.id);
        assert_eq!(a.estado(&p.id), Estado::Convertendo);
        assert!(a.colecao().join("Ruim").join("01.flac").exists());
    }

    #[test]
    fn aceitar_faixas_soltas_nao_sobrescreve() {
        let mut a = Amb::new("est-soltas-q");
        let f = flac(&a.recebidos().join("Solta.flac"), 0.3);
        let mut b = std::fs::read(&f).unwrap();
        let n = b.len();
        b.truncate(n / 2);
        std::fs::write(&f, b).unwrap();
        let p = a.e.avisar(&f, "soulseek").unwrap().unwrap();
        a.e.andar(&p.id);
        assert_eq!(a.estado(&p.id), Estado::Quarentena);
        assert!(!f.exists());
        // outro arquivo com o mesmo nome chegou depois
        std::fs::write(&f, b"outro").unwrap();
        a.e.aceitar_quarentena(&p.id).unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"outro");
        let r = a.e.pedidos.obter(&p.id).unwrap().unwrap();
        assert_eq!(r.arquivos[0].file_name().unwrap(), "Solta [2].flac");
    }

    #[test]
    fn soltos_juntam_depois_do_silencio() {
        let mut a = Amb::new("est-soltos");
        let r = a.recebidos();
        let t0 = Instant::now();
        let f1 = flac(&r.join("a.flac"), 0.2);
        let f2 = flac(&r.join("b.flac"), 0.2);
        a.e.anotar_solto(&f1, t0);
        a.e.anotar_solto(&f2, t0 + Duration::from_secs(60));
        a.e.anotar_solto(&a.t.0.join("fora.flac"), t0);
        assert!(
            a.e.juntar_soltos(t0 + Duration::from_secs(150), false)
                .unwrap()
                .is_empty()
        );
        let criados = a.e.juntar_soltos(t0 + Duration::from_secs(181), false).unwrap();
        assert_eq!(criados.len(), 1);
        assert_eq!(criados[0].titulo, "2 faixas avulsas");
        assert_eq!(criados[0].arquivos, [f1, f2]);
        a.e.andar(&criados[0].id);
        assert_eq!(a.estado(&criados[0].id), Estado::Convertendo);
        assert!(a.colecao().join("a.flac").exists());
    }

    #[test]
    fn retoma_depois_de_reabrir() {
        let a = Amb::new("est-retomar");
        let d = a.album(&a.recebidos(), "Alb", 1);
        let banco = a.t.0.join("b.db");
        let ajustes = a.e.ajustes.clone();
        let mut e = a.e;
        let p = e.avisar(&d, "soulseek").unwrap().unwrap();
        e.pedidos.mover(&p.id, Estado::Verificando, "começou").unwrap();
        drop(e); // o app fechou no meio
        let mut e = Esteira::new(Pedidos::new(Banco::abrir(&banco).unwrap()), ajustes);
        assert_eq!(e.retomar().unwrap(), 1);
        assert_eq!(e.pedidos.obter(&p.id).unwrap().unwrap().estado, Estado::Convertendo);
        drop(a.t);
    }

    #[test]
    fn cancelar_e_tentar_de_novo_depois_de_erro() {
        let mut a = Amb::new("est-erro");
        let d = a.recebidos().join("Vazia");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("x.txt"), "x").unwrap();
        let p = a.e.avisar(&d, "manual").unwrap().unwrap();
        a.e.andar(&p.id);
        let r = a.e.pedidos.obter(&p.id).unwrap().unwrap();
        assert_eq!(r.estado, Estado::Erro);
        assert!(r.erro.contains("nenhum arquivo de áudio"), "{}", r.erro);
        // chegou o áudio: tentar de novo volta para a verificação
        flac(&d.join("01.flac"), 0.2);
        assert_eq!(a.e.tentar_de_novo(&p.id).unwrap().estado, Estado::Verificando);
        a.e.andar(&p.id);
        assert_eq!(a.estado(&p.id), Estado::Convertendo);
        assert!(matches!(a.e.tentar_de_novo(&p.id), Err(ErroAcao::Conflito(_))));
        assert_eq!(a.e.cancelar(&p.id).unwrap().estado, Estado::Cancelado);
        assert_eq!(a.e.cancelar(&p.id).unwrap().estado, Estado::Cancelado);
    }

    // FLAC falso (`HubSpectralTests` do Python) ----------------------------------------------------

    type Avisos = Arc<Mutex<Vec<(String, String)>>>;

    fn falso(v: Veredito, rotulo: &'static str) -> Analisador {
        Box::new(move |arquivos, _, _| {
            Ok(espectro::Laudo {
                arquivos: arquivos
                    .iter()
                    .map(|a| espectro::LaudoArquivo {
                        veredito: v,
                        rotulo: rotulo.into(),
                        corte_hz: Some(16_000),
                        ..espectro::LaudoArquivo::new(a)
                    })
                    .collect(),
            })
        })
    }

    fn com_detector(nome: &str, d: Analisador, quarentena: bool) -> (Amb, Avisos) {
        let Amb { t, e } = Amb::new(nome);
        let mut e = e.com_analisador(d);
        e.ajustes.quarentena_flac_falso = quarentena;
        let avisos: Avisos = Arc::default();
        let a2 = Arc::clone(&avisos);
        e.ao_avisar(Box::new(move |titulo, texto, _| {
            a2.lock().unwrap().push((titulo.into(), texto.into()))
        }));
        (Amb { t, e }, avisos)
    }

    #[test]
    fn flac_falso_so_avisa_com_a_quarentena_desligada() {
        let (mut a, avisos) = com_detector(
            "esp-avisa",
            falso(Veredito::ComPerdas, "provável MP3 128–256 kbps"),
            false,
        );
        let d = a.album(&a.recebidos(), "Disco", 2);
        let p = a.e.avisar(&d, "soulseek").unwrap().unwrap();
        a.e.andar(&p.id);
        let q = a.e.pedidos.obter(&p.id).unwrap().unwrap();
        assert_eq!(q.estado, Estado::Convertendo, "{:?}", q.erro);
        assert_eq!(q.laudo["espectro"]["veredito"], "com_perdas");
        assert!(q.laudo["espectro"]["rotulo"].as_str().unwrap().contains("128"));
        assert!(avisos.lock().unwrap().iter().any(|(t, _)| t == "Possível FLAC falso"));
    }

    #[test]
    fn flac_falso_com_quarentena_segura_o_album_com_laudo() {
        let (mut a, avisos) = com_detector(
            "esp-quar",
            falso(Veredito::ComPerdas, "provável MP3 128–256 kbps"),
            true,
        );
        let d = a.album(&a.recebidos(), "Disco", 2);
        let p = a.e.avisar(&d, "soulseek").unwrap().unwrap();
        a.e.andar(&p.id);
        let q = a.e.pedidos.obter(&p.id).unwrap().unwrap();
        assert_eq!(q.estado, Estado::Quarentena);
        let ultimo = a.e.pedidos.linha_do_tempo(&p.id).unwrap().pop().unwrap();
        assert!(ultimo.motivo.contains("FLAC falso"), "{}", ultimo.motivo);
        assert!(q.pasta_fonte.unwrap().starts_with(a.colecao().join(QUARENTENA)));
        assert!(!d.exists());
        assert_eq!(q.laudo["espectro"]["veredito"], "com_perdas");
        assert!(
            avisos
                .lock()
                .unwrap()
                .iter()
                .any(|(t, _)| t == "FLAC falso em quarentena")
        );
        // o usuário decide usar mesmo assim
        a.e.aceitar_quarentena(&p.id).unwrap();
        a.e.andar(&p.id);
        assert_eq!(a.estado(&p.id), Estado::Convertendo);
        assert!(a.colecao().join("Disco").join("01.flac").exists());
    }

    #[test]
    fn suspeito_nunca_vai_para_a_quarentena() {
        let (mut a, avisos) = com_detector("esp-susp", falso(Veredito::Suspeito, "provável MP3 320 kbps"), true);
        let d = a.album(&a.recebidos(), "Disco", 2);
        let p = a.e.avisar(&d, "soulseek").unwrap().unwrap();
        a.e.andar(&p.id);
        assert_eq!(a.estado(&p.id), Estado::Convertendo);
        assert_eq!(avisos.lock().unwrap().len(), 1, "avisa uma vez");
    }

    #[test]
    fn flac_falso_desligado_nao_analisa() {
        let chamado = Arc::new(AtomicBool::new(false));
        let c2 = Arc::clone(&chamado);
        let (mut a, _) = com_detector(
            "esp-desl",
            Box::new(move |_, _, _| {
                c2.store(true, Ordering::Relaxed);
                Ok(espectro::Laudo::default())
            }),
            false,
        );
        a.e.ajustes.flac_falso = false;
        let d = a.album(&a.recebidos(), "Disco", 2);
        let p = a.e.avisar(&d, "soulseek").unwrap().unwrap();
        a.e.andar(&p.id);
        assert_eq!(a.estado(&p.id), Estado::Convertendo);
        assert!(!chamado.load(Ordering::Relaxed));
    }

    #[test]
    fn e2e_11_mp3_128_disfarcado_vai_para_a_quarentena() {
        // roteiro E2E 11 sem a rede, com o detector de verdade: ruído cortado em 16 kHz, como um MP3 128k
        let (mut a, _) = com_detector("esp-e2e", Box::new(|f, t, c| Ok(espectro::analisar(f, t, c))), true);
        let d = a.recebidos().join("Falso");
        crate::testes_comuns::flac_ruido(&d.join("01.flac"), 4.0, Some(16_000.0));
        crate::testes_comuns::flac_ruido(&d.join("02.flac"), 4.0, Some(16_000.0));
        let p = a.e.avisar(&d, "soulseek").unwrap().unwrap();
        a.e.andar(&p.id);
        let q = a.e.pedidos.obter(&p.id).unwrap().unwrap();
        assert_eq!(q.estado, Estado::Quarentena, "{:?}", q.erro);
        assert_eq!(q.laudo["espectro"]["veredito"], "com_perdas");
        assert!(q.laudo["espectro"]["rotulo"].as_str().unwrap().contains("2 de 2"));
        assert_eq!(
            q.laudo["espectro"]["arquivos"][0]["niveis"].as_array().unwrap().len(),
            espectro::LINHAS
        );
        assert_eq!(
            q.laudo["espectro"]["arquivos"][0]["caminho"], "01.flac",
            "relativo à pasta do álbum"
        );
        let ultimo = a.e.pedidos.linha_do_tempo(&p.id).unwrap().pop().unwrap();
        assert!(ultimo.motivo.contains("FLAC falso"));
    }

    #[test]
    fn detector_quebrado_nao_derruba_a_esteira() {
        for (nome, d) in [
            (
                "esp-erro",
                Box::new(|_: &[PathBuf], _: usize, _: &AtomicBool| Err("falhou".to_string())) as Analisador,
            ),
            (
                "esp-panico",
                Box::new(|_: &[PathBuf], _: usize, _: &AtomicBool| panic!("falhou")),
            ),
        ] {
            let (mut a, _) = com_detector(nome, d, true);
            let d = a.album(&a.recebidos(), "Disco", 1);
            let p = a.e.avisar(&d, "soulseek").unwrap().unwrap();
            a.e.andar(&p.id);
            assert_eq!(a.estado(&p.id), Estado::Convertendo, "{nome}");
            assert!(a.e.registro.iter().any(|l| l.contains("análise espectral falhou")));
        }
    }

    // Importação organizada (`HubOrganizeTests` do Python) ------------------------------------------

    fn seno(segundos: f64) -> Vec<i32> {
        (0..(segundos * 44_100.0) as usize)
            .flat_map(|i| {
                let v = ((i as f64 / 44_100.0 * 330.0 * std::f64::consts::TAU).sin() * 9000.0) as i32;
                [v, v / 2]
            })
            .collect()
    }

    #[test]
    fn cue_recebido_chega_em_faixas() {
        // sem ffmpeg: a imagem em WAV é dividida por dentro
        let Amb { t, e } = Amb::new("org-est-cue");
        let mut a = Amb {
            t,
            e: e.com_ffmpeg(|| None),
        };
        let d = a.recebidos().join("Banda - Disco");
        crate::testes_comuns::wav(&d.join("disco.wav"), 44_100, 2, 16, &seno(5.0));
        let cue = "PERFORMER \"Banda\"
TITLE \"Disco\"
FILE \"disco.wav\" WAVE
  TRACK 01 AUDIO
    TITLE \"Um\"
    INDEX 01 00:00:00
  TRACK 02 AUDIO
    TITLE \"Dois\"
    INDEX 01 00:02:00
  TRACK 03 AUDIO
    TITLE \"Três\"
    INDEX 01 00:03:37
";
        std::fs::write(d.join("disco.cue"), cue).unwrap();
        let p = a.e.avisar(&d, "soulseek").unwrap().unwrap();
        a.e.andar(&p.id);
        let q = a.e.pedidos.obter(&p.id).unwrap().unwrap();
        assert_eq!(q.estado, Estado::Convertendo, "{:?}", q.erro);
        assert_eq!(q.laudo["importacao"]["cues"], json!(["disco.cue"]));
        let ultimo = a.e.pedidos.linha_do_tempo(&p.id).unwrap().pop().unwrap();
        assert!(ultimo.motivo.contains("1 cue dividido"), "{}", ultimo.motivo);
        let album = a.colecao().join("Banda - Disco");
        let flacs = crate::arquivos::audio_em(&album);
        assert_eq!(flacs.len(), 3, "{flacs:?}");
        assert!(!album.join("disco.wav").exists(), "a imagem não fica na coleção");
        assert!(a.colecao().join(organizar::SUBSTITUIDOS).is_dir());
    }

    #[test]
    fn versao_nova_aposenta_a_antiga() {
        let mut a = Amb::new("org-est-subst");
        let velho = a.album(&a.colecao(), "Banda - Disco (128k)", 2);
        let d = a.album(&a.recebidos(), "Banda - Disco [FLAC]", 2);
        let p = a.e.avisar(&d, "soulseek").unwrap().unwrap();
        a.e.juntar_laudo(&p.id, "substitui", json!("Banda - Disco (128k)"))
            .unwrap();
        a.e.andar(&p.id);
        let q = a.e.pedidos.obter(&p.id).unwrap().unwrap();
        assert_eq!(q.estado, Estado::Convertendo, "{:?}", q.erro);
        assert!(!velho.exists());
        let guardado = PathBuf::from(q.laudo["substituido_em"].as_str().unwrap());
        assert!(guardado.starts_with(a.colecao().join(organizar::SUBSTITUIDOS)));
        assert!(guardado.join("01.flac").exists());
        let ultimo = a.e.pedidos.linha_do_tempo(&p.id).unwrap().pop().unwrap();
        assert!(ultimo.motivo.contains("versão antiga"), "{}", ultimo.motivo);
        assert!(a.colecao().join("Banda - Disco [FLAC]").join("01.flac").exists());
    }

    #[test]
    fn faixa_solta_em_wav_vira_flac_e_o_pedido_sabe() {
        let mut a = Amb::new("org-est-solta");
        let f = crate::testes_comuns::wav(&a.recebidos().join("Solta.wav"), 44_100, 2, 16, &seno(0.5));
        let p = a.e.avisar(&f, "soulseek").unwrap().unwrap();
        a.e.andar(&p.id);
        let q = a.e.pedidos.obter(&p.id).unwrap().unwrap();
        assert_eq!(q.estado, Estado::Convertendo, "{:?}", q.erro);
        assert_eq!(q.arquivos.len(), 1);
        assert_eq!(q.arquivos[0].extension().unwrap(), "flac", "{:?}", q.arquivos);
        assert!(q.arquivos[0].exists());
        assert_eq!(q.laudo["importacao"]["convertidos"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn organizar_desligado_nao_mexe() {
        let mut a = Amb::new("org-est-desl");
        a.e.ajustes.organizar_arquivos = false;
        a.e.ajustes.organizar_generos = false;
        let f = crate::testes_comuns::wav(&a.recebidos().join("Solta.wav"), 44_100, 2, 16, &seno(0.5));
        let p = a.e.avisar(&f, "soulseek").unwrap().unwrap();
        a.e.andar(&p.id);
        let q = a.e.pedidos.obter(&p.id).unwrap().unwrap();
        assert_eq!(q.arquivos[0].extension().unwrap(), "wav");
        assert!(q.laudo.get("importacao").is_none());
    }
}
