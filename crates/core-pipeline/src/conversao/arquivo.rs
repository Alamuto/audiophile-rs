//! Converte um arquivo (porte do `convert_file`). Nunca derruba o lote: qualquer erro vira um resultado
//! "falhou". A conversão é montada em `nome.part.ext` (ou no SSD, se o destino for um HD) e só vira o
//! arquivo final no fim; se cair no meio, nunca sobra um arquivo com o nome definitivo.
//!
//! Opus, FLAC e WAV são gravados por dentro, numa passada só: a mesma leitura alimenta o codificador e o
//! medidor de volume (ReplayGain). MP3, AAC, Ogg Vorbis, ALAC, a cópia de contêiner e as origens que o
//! decodificador interno não abre (para FLAC e WAV) vão pelo ffmpeg, com o comando do Python.

use std::ffi::{OsStr, OsString};
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use core_audio::decodificar::Decodificador;
use core_model::trava::Trava as _;

use super::capas;
use super::discos;
use super::formatos::{self, Estrategia, Formato, Gravador, Modo};
use super::manifesto::{Manifesto, assinatura};
use super::plano;
use crate::arquivos::{extensao, mesmo_lugar};
use crate::flac::{EscritorFlac, Imagem};
use crate::nomes;
use crate::opus::{self, EscritorOpus};
use crate::sonoridade::{self, Medidor, Sonoridade};

pub const LUFS_PADRAO: f64 = -16.0;
pub const PICO_MAXIMO_DB: f64 = -1.5;
const FILTRO_RG: &str = "ebur128=peak=true:framelog=quiet";
const CODECS_SEM_PERDAS: &[&str] = &["flac", "alac", "pcm_s16le", "pcm_s24le", "pcm_s32le", "pcm_f32le"];

/// Mensagem de erro, ou `None` se o volume alvo é razoável.
pub fn validar_lufs(v: f64) -> Option<String> {
    (!(-40.0..=-5.0).contains(&v))
        .then(|| format!("Volume alvo inválido: {v} LUFS. Use um valor entre -40 e -5 (ex: -16)."))
}

/// Como converter.
#[derive(Debug, Clone)]
pub struct Opcoes {
    pub formato: &'static Formato,
    pub taxa: Option<String>,
    pub qualidade: Option<String>,
    pub copiar_tags: bool,
    pub copiar_capa: bool,
    pub sobrescrever: bool,
    pub atualizar: bool,
    /// Refaz só o que o próprio programa gerou (pelo registro) e ninguém mexeu depois; qualquer outro
    /// arquivo no caminho fica como está.
    pub refazer: bool,
    pub padrao_nomes: String,
    pub normalizar: bool,
    pub lufs_alvo: f64,
    pub sempre_recodificar: bool,
    /// Origem com perdas e destino com perdas de outro codec: copia a origem em vez de recomprimir.
    pub manter_com_perdas: bool,
    pub replaygain: bool,
    /// 0 = manter a capa como está.
    pub capa_max: u32,
    pub ffmpeg: Option<PathBuf>,
    /// Linhas de execução de cada ffmpeg (`--ffmpeg-threads`).
    pub fios_ffmpeg: usize,
    /// Completar pela internet as tags e a capa que faltarem (`--fetch-missing-metadata`).
    pub completar: Option<std::sync::Arc<crate::metadados::Completar>>,
}

impl Opcoes {
    pub fn new(formato: &'static Formato) -> Self {
        Opcoes {
            formato,
            taxa: None,
            qualidade: None,
            copiar_tags: true,
            copiar_capa: true,
            sobrescrever: false,
            atualizar: false,
            refazer: false,
            padrao_nomes: String::new(),
            normalizar: false,
            lufs_alvo: LUFS_PADRAO,
            sempre_recodificar: false,
            manter_com_perdas: false,
            replaygain: false,
            capa_max: 0,
            ffmpeg: crate::ffmpeg::achar(),
            fios_ffmpeg: 1,
            completar: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    Pulado,
    Falhou,
    Cancelado,
}

#[derive(Debug, Clone)]
pub struct Resultado {
    pub origem: PathBuf,
    pub destino: PathBuf,
    pub status: Status,
    pub mensagem: String,
    pub tamanho_origem: u64,
    pub tamanho_saida: u64,
    pub nota_capa: String,
    pub renomeado_para: Option<PathBuf>,
    pub nota_normalizar: String,
    /// Reconvertido porque a origem mudou (`--update`).
    pub substituido: bool,
    pub modo: Modo,
    pub nota_modo: String,
    /// Medição do ReplayGain (para o ganho de álbum).
    pub sonoridade: Option<Sonoridade>,
    pub nota_replaygain: String,
    /// O que a busca online fez (com `completar`).
    pub completar: Option<crate::metadados::Resultado>,
}

impl Resultado {
    fn novo(origem: &Path, destino: &Path, status: Status, msg: impl Into<String>) -> Self {
        Resultado {
            origem: origem.to_path_buf(),
            destino: destino.to_path_buf(),
            status,
            mensagem: msg.into(),
            tamanho_origem: 0,
            tamanho_saida: 0,
            nota_capa: String::new(),
            renomeado_para: None,
            nota_normalizar: String::new(),
            substituido: false,
            modo: Modo::Codificar,
            nota_modo: String::new(),
            sonoridade: None,
            nota_replaygain: String::new(),
            completar: None,
        }
    }
}

/// O que o lote compartilha entre as conversões.
pub struct Contexto<'a> {
    pub manifesto: Option<&'a Manifesto>,
    /// A pasta de saída (base do padrão de nomes com pastas).
    pub raiz_saida: Option<&'a Path>,
    pub cancelar: &'a AtomicBool,
    pub progresso: Option<&'a (dyn Fn(f64) + Sync)>,
}

/// Escolher o nome final e colocar o arquivo precisa ser atômico entre as tarefas: senão duas faixas com
/// o mesmo nome renomeado escolheriam o mesmo "(2)".
static FINALIZAR: Mutex<()> = Mutex::new(());

/// Apaga o parcial ao sair (sucesso já o terá movido).
struct Limpar(Vec<PathBuf>);
impl Drop for Limpar {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

pub fn converter(origem: &Path, destino: &Path, op: &Opcoes, ctx: &Contexto<'_>) -> Resultado {
    let mut tmp = discos::parcial(destino);
    let mut limpar = Limpar(vec![tmp.clone()]);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        converter_dentro(origem, destino, &mut tmp, &mut limpar, op, ctx)
    }));
    match r {
        Ok(r) => r,
        Err(p) => {
            let msg = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_default();
            Resultado::novo(origem, destino, Status::Falhou, format!("erro inesperado: {msg}"))
        }
    }
}

fn cancelado(ctx: &Contexto<'_>) -> bool {
    ctx.cancelar.load(Ordering::Relaxed)
}

fn converter_dentro(
    origem: &Path,
    destino: &Path,
    tmp: &mut PathBuf,
    limpar: &mut Limpar,
    op: &Opcoes,
    ctx: &Contexto<'_>,
) -> Resultado {
    if cancelado(ctx) {
        return Resultado::novo(origem, destino, Status::Cancelado, "cancelado antes de começar");
    }
    let mut destino = destino.to_path_buf();
    let mut anterior = ctx.manifesto.and_then(|m| m.saida(origem));
    let refazendo = op.refazer && ctx.manifesto.is_some_and(|m| m.saida_intacta(origem));
    if refazendo {
        // o destino é o do registro, só com a extensão nova
        if let Some(a) = &anterior {
            let ext = destino.extension().map(|e| e.to_os_string()).unwrap_or_default();
            destino.clone_from(a);
            destino.set_extension(ext);
        }
    } else if let Some((existente, motivo)) =
        plano::saida_existente(origem, &destino, ctx.manifesto, op.sobrescrever, op.atualizar)
    {
        return Resultado::novo(origem, &existente, Status::Pulado, motivo);
    }
    let mut sobrescrever = op.sobrescrever;
    let vencida = if refazendo {
        anterior.clone()
    } else if sobrescrever {
        None
    } else {
        plano::saida_vencida(origem, &destino, ctx.manifesto, op.atualizar)
    };
    if refazendo {
        // só por cima da própria saída antiga
        sobrescrever = anterior.as_deref().is_some_and(|a| mesmo_lugar(a, &destino));
        *tmp = discos::parcial(&destino);
        limpar.0.push(tmp.clone());
        if !sobrescrever && destino.exists() {
            return Resultado::novo(origem, &destino, Status::Falhou, ALHEIO);
        }
    } else if let Some(v) = &vencida {
        sobrescrever = true;
        anterior = Some(v.clone());
    }
    // foto da origem ANTES de converter (se mudar durante, o --update pega)
    let assin = assinatura(origem);

    let familia = if op.sempre_recodificar {
        None
    } else {
        formatos::familia_origem(origem)
    };
    let est = formatos::escolher(
        origem,
        familia,
        op.formato,
        &formatos::Pedido {
            sempre_recodificar: op.sempre_recodificar,
            manter_com_perdas: op.manter_com_perdas,
            normalizar: op.normalizar,
            taxa: op.taxa.as_deref(),
            qualidade: op.qualidade.as_deref(),
            copiar_tags: op.copiar_tags,
            copiar_capa: op.copiar_capa,
            capa_max: op.capa_max,
        },
    );
    if est.modo == Modo::Manter && extensao(origem) != extensao(&destino) {
        // o arquivo final fica com a extensão da origem; o registro lembra dele nas próximas vezes
        destino.set_extension(extensao(origem));
        if refazendo {
            sobrescrever = anterior.as_deref().is_some_and(|a| mesmo_lugar(a, &destino));
        }
        tmp.set_extension(extensao(origem));
        limpar.0.push(tmp.clone());
        if !sobrescrever && destino.exists() {
            return Resultado::novo(origem, &destino, Status::Pulado, "já existe (use --overwrite)");
        }
    }
    if let Some(p) = destino.parent()
        && let Err(e) = std::fs::create_dir_all(p)
    {
        return Resultado::novo(
            origem,
            &destino,
            Status::Falhou,
            format!("não deu para criar a pasta: {e}"),
        );
    }
    let _ = std::fs::remove_file(&*tmp); // resto de uma execução interrompida
    discos::pre_ler(origem, ctx.cancelar);
    if cancelado(ctx) {
        return Resultado::novo(origem, &destino, Status::Cancelado, "cancelado");
    }

    let mut res = match gerar(origem, tmp, &est, op, ctx) {
        Ok(r) => r,
        Err(Falha::Cancelado) => return Resultado::novo(origem, &destino, Status::Cancelado, "cancelado"),
        Err(Falha::Erro(m)) => return Resultado::novo(origem, &destino, Status::Falhou, m),
    };
    res.origem = origem.to_path_buf();
    res.destino = destino.clone();
    res.substituido = vencida.is_some();
    res.tamanho_origem = std::fs::metadata(origem).map(|m| m.len()).unwrap_or(0);

    // busca online: sempre um extra, nunca derruba uma conversão que já deu certo
    if let Some(c) = &op.completar
        && !cancelado(ctx)
    {
        let dica = destino.file_stem().map(|s| s.to_string_lossy().into_owned());
        let pedido = crate::metadados::Pedido {
            aceita_capa: op.formato.aceita_capa,
            dica_nome: dica.as_deref(),
            origem: Some(origem),
            simular: false,
        };
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::metadados::enriquecer(tmp, pedido, c)
        }))
        .unwrap_or_else(|_| crate::metadados::Resultado {
            tentou: true,
            nota: "erro ao buscar metadados online".into(),
            ..Default::default()
        });
        res.completar = Some(r);
    }

    let mut final_ = destino.clone();
    if !op.padrao_nomes.trim().is_empty() {
        let tags = tags_para_nome(&crate::organizar::tags_da_fonte(tmp).0);
        if let Some(alvo) = nomes::alvo(&destino, &op.padrao_nomes, &tags, ctx.raiz_saida) {
            final_ = alvo;
        }
    }
    {
        let _vez = FINALIZAR.trava();
        // a conversão demora: a pessoa pode ter mexido na saída antiga nesse meio-tempo
        if refazendo && !ctx.manifesto.is_some_and(|m| m.saida_intacta(origem)) {
            return Resultado::novo(origem, &destino, Status::Pulado, ALHEIO);
        }
        if final_ != destino {
            final_ = nomes::sem_colisao(&final_, anterior.as_deref().filter(|_| sobrescrever));
        } else if destino.exists() && !sobrescrever {
            return Resultado::novo(origem, &destino, Status::Pulado, "já existe (use --overwrite)");
        }
        if let Err(e) = discos::colocar(tmp, &final_) {
            if final_ == destino {
                return Resultado::novo(origem, &destino, Status::Falhou, format!("não deu para gravar: {e}"));
            }
            tracing::warn!("conversão: falhou ao renomear ({e}); mantendo o nome original");
            final_ = destino.clone();
            if let Err(e) = discos::colocar(tmp, &final_) {
                return Resultado::novo(origem, &destino, Status::Falhou, format!("não deu para gravar: {e}"));
            }
        }
    }
    if final_ != destino {
        res.renomeado_para = Some(final_.clone());
    }
    res.destino = final_.clone();
    // a revisão grava no arquivo final, não no `.part`
    if let Some(p) = res.completar.as_mut().and_then(|c| c.pendente.as_mut()) {
        p.caminho = final_.clone();
    }
    res.tamanho_saida = std::fs::metadata(&final_).map(|m| m.len()).unwrap_or(0);
    if let Some(v) = vencida
        && !mesmo_lugar(&v, &final_)
    {
        let _ = std::fs::remove_file(v); // a versão antiga desta música foi substituída
    }
    if let Some(m) = ctx.manifesto {
        m.registrar(origem, &final_, assin);
        m.anotar_receita(origem, &receita(op, res.modo));
        m.assinar_saida(origem);
    }
    res
}

/// Há no lugar um arquivo que não foi o programa que fez (ou que alguém mudou depois).
const ALHEIO: &str = "há no lugar um arquivo que não é do app; ele fica como está";

/// Como uma saída foi feita, para saber depois se a configuração mudou. O áudio copiado da origem não
/// depende da qualidade.
pub fn receita(op: &Opcoes, modo: Modo) -> String {
    match modo {
        Modo::Manter => "original".into(),
        Modo::Copiar => format!("{} copia capa={}", op.formato.nome, op.capa_max),
        Modo::Codificar => {
            let q = match (&op.taxa, &op.qualidade) {
                (Some(t), _) => t.to_lowercase(),
                (None, Some(q)) => format!("v{q}"),
                (None, None) => match (op.formato.taxa_padrao, op.formato.qualidade_padrao) {
                    (Some(t), _) => t.to_lowercase(),
                    (None, Some(q)) => format!("v{q}"),
                    (None, None) => "padrao".into(),
                },
            };
            format!("{} {q} capa={}", op.formato.nome, op.capa_max)
        }
    }
}

enum Falha {
    Cancelado,
    Erro(String),
}

impl From<String> for Falha {
    fn from(s: String) -> Self {
        Falha::Erro(s)
    }
}

/// Grava a saída em `tmp`. Devolve o resultado sem os caminhos finais.
fn gerar(origem: &Path, tmp: &Path, est: &Estrategia, op: &Opcoes, ctx: &Contexto<'_>) -> Result<Resultado, Falha> {
    let mut res = Resultado::novo(origem, tmp, Status::Ok, "");
    res.modo = est.modo;
    res.nota_modo = est.nota.clone();
    let quer_rg = op.replaygain && !op.normalizar;
    if est.modo == Modo::Manter {
        std::fs::copy(origem, tmp).map_err(|e| format!("não deu para copiar: {e}"))?;
        if quer_rg {
            medir_e_gravar_rg(origem, tmp, op, ctx, &mut res)?;
        }
        return Ok(res);
    }
    // o decodificador interno abre a origem?
    let interno = Decodificador::abrir(origem).ok();
    let por_dentro = est.modo == Modo::Codificar
        && match op.formato.gravador {
            Gravador::Opus => interno.is_some() || op.ffmpeg.is_some(),
            Gravador::Flac | Gravador::Wav => interno.is_some(),
            Gravador::Ffmpeg => false,
        };
    if por_dentro {
        return gerar_por_dentro(origem, tmp, interno, op, ctx, res);
    }
    let Some(ff) = op.ffmpeg.as_deref() else {
        return Err(Falha::Erro(format!(
            "o formato {} precisa do ffmpeg, que não foi encontrado",
            if op.formato.gravador == Gravador::Ffmpeg {
                op.formato.nome
            } else {
                "da origem"
            }
        )));
    };
    gerar_pelo_ffmpeg(ff, origem, tmp, est, op, ctx, res)
}

// Fonte ----------------------------------------------------------------------------------------------

/// Áudio da origem em `f32`: o decodificador interno, ou o ffmpeg num cano (WAV `f32` no stdout).
enum Fonte {
    Interna(Decodificador),
    Cano(Cano),
}

impl Fonte {
    fn abrir(origem: &Path, interno: Option<Decodificador>, ffmpeg: Option<&Path>) -> Result<Fonte, String> {
        match interno {
            Some(d) => Ok(Fonte::Interna(d)),
            None => match ffmpeg {
                Some(ff) => Cano::abrir(ff, origem).map(Fonte::Cano),
                None => Err("o decodificador interno não abre este arquivo e o ffmpeg não foi encontrado".into()),
            },
        }
    }

    fn taxa(&self) -> u32 {
        match self {
            Fonte::Interna(d) => d.taxa,
            Fonte::Cano(c) => c.taxa,
        }
    }

    fn canais(&self) -> usize {
        match self {
            Fonte::Interna(d) => d.canais,
            Fonte::Cano(c) => c.canais,
        }
    }

    fn total(&self) -> Option<u64> {
        match self {
            Fonte::Interna(d) => d.quadros_total,
            Fonte::Cano(_) => None,
        }
    }

    fn ler(&mut self, v: &mut Vec<f32>) -> Result<usize, String> {
        match self {
            Fonte::Interna(d) => d.ler(v).map_err(|e| e.to_string()),
            Fonte::Cano(c) => c.ler(v),
        }
    }

    fn fechar(self) -> Result<(), String> {
        match self {
            Fonte::Interna(_) => Ok(()),
            Fonte::Cano(c) => c.fechar(),
        }
    }
}

struct Cano {
    filho: Child,
    saida: BufReader<std::process::ChildStdout>,
    erro: Option<std::thread::JoinHandle<String>>,
    taxa: u32,
    canais: usize,
    buf: Vec<u8>,
}

fn sem_janela(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW e, na linha de execução leve, IDLE_PRIORITY_CLASS
        cmd.creation_flags(0x0800_0000 | if LEVE.get() { 0x40 } else { 0 });
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

thread_local! {
    static LEVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Esta linha de execução (e os ffmpeg que ela abrir) só usa o processador e o disco que sobrarem.
pub fn ficar_leve() {
    LEVE.set(true);
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
        };
        // SAFETY: o identificador da própria linha vale sempre; a falha só deixa a prioridade normal
        unsafe {
            SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
        }
    }
}

/// Esta linha de execução dá a vez a quem precisar do processador, sem parar quando o PC está ocupado: para o que
/// a pessoa pediu e está esperando.
pub fn ficar_atras() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
        };
        // SAFETY: o identificador da própria linha vale sempre; a falha só deixa a prioridade normal
        unsafe {
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
    }
}

impl Cano {
    fn abrir(ffmpeg: &Path, origem: &Path) -> Result<Cano, String> {
        let mut cmd = Command::new(ffmpeg);
        cmd.args(["-nostdin", "-hide_banner", "-v", "error", "-threads", "1", "-i"])
            .arg(origem)
            .args(["-map", "0:a:0", "-c:a", "pcm_f32le", "-f", "wav", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        sem_janela(&mut cmd);
        let mut filho = cmd.spawn().map_err(|e| format!("não deu para abrir o ffmpeg: {e}"))?;
        let mut err = filho.stderr.take();
        let erro = std::thread::spawn(move || {
            let mut s = String::new();
            if let Some(e) = err.as_mut() {
                let _ = e.read_to_string(&mut s);
            }
            s
        });
        let mut saida = BufReader::with_capacity(1 << 16, filho.stdout.take().expect("piped"));
        let cab = ler_cabecalho_wav(&mut saida);
        let mut c = Cano {
            filho,
            saida,
            erro: Some(erro),
            taxa: 0,
            canais: 0,
            buf: Vec::new(),
        };
        match cab {
            Ok((taxa, canais)) => {
                c.taxa = taxa;
                c.canais = canais;
                Ok(c)
            }
            Err(e) => {
                let detalhe = c.fechar().err().unwrap_or(e);
                Err(detalhe)
            }
        }
    }

    fn ler(&mut self, v: &mut Vec<f32>) -> Result<usize, String> {
        self.buf.resize(4 * self.canais * 4096, 0);
        let mut n = 0;
        while n < self.buf.len() {
            match self.saida.read(&mut self.buf[n..]) {
                Ok(0) => break,
                Ok(k) => n += k,
                Err(e) => return Err(format!("leitura do ffmpeg: {e}")),
            }
        }
        let quadro = 4 * self.canais;
        let inteiros = n / quadro * quadro;
        v.extend(
            self.buf[..inteiros]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b)),
        );
        Ok(inteiros / quadro)
    }

    fn fechar(mut self) -> Result<(), String> {
        let _ = std::io::copy(&mut self.saida, &mut std::io::sink());
        let st = self.filho.wait().map_err(|e| e.to_string())?;
        let err = self.erro.take().and_then(|h| h.join().ok()).unwrap_or_default();
        if st.success() {
            Ok(())
        } else {
            Err(ffmpeg_linha_de_erro(&err, st.code().unwrap_or(-1)))
        }
    }
}

impl Drop for Cano {
    fn drop(&mut self) {
        if self.erro.is_some() {
            let _ = self.filho.kill();
            let _ = self.filho.wait();
        }
    }
}

/// Lê o cabeçalho de um WAV `f32` em fluxo (o ffmpeg no cano não sabe o tamanho: os campos vêm cheios).
fn ler_cabecalho_wav(r: &mut impl Read) -> Result<(u32, usize), String> {
    let mut riff = [0u8; 12];
    r.read_exact(&mut riff)
        .map_err(|_| "o ffmpeg não devolveu áudio".to_string())?;
    if &riff[..4] != b"RIFF" || &riff[8..] != b"WAVE" {
        return Err("o ffmpeg devolveu algo que não é WAV".into());
    }
    let mut fmt: Option<(u32, usize, u16)> = None;
    loop {
        let mut cab = [0u8; 8];
        r.read_exact(&mut cab)
            .map_err(|_| "WAV do ffmpeg sem dados".to_string())?;
        let tam = u32::from_le_bytes(cab[4..].try_into().unwrap()) as usize;
        match &cab[..4] {
            b"fmt " => {
                let mut f = vec![0u8; tam];
                r.read_exact(&mut f).map_err(|e| e.to_string())?;
                if f.len() < 16 {
                    return Err("WAV do ffmpeg com fmt curto".into());
                }
                let canais = u16::from_le_bytes([f[2], f[3]]) as usize;
                let taxa = u32::from_le_bytes(f[4..8].try_into().unwrap());
                let bits = u16::from_le_bytes([f[14], f[15]]);
                fmt = Some((taxa, canais, bits));
            }
            b"data" => {
                let (taxa, canais, bits) = fmt.ok_or("WAV do ffmpeg sem fmt")?;
                if bits != 32 || canais == 0 || taxa == 0 {
                    return Err(format!("WAV do ffmpeg inesperado ({bits} bits, {canais} canais)"));
                }
                return Ok((taxa, canais));
            }
            _ => {
                let mut pular = vec![0u8; tam + (tam & 1)];
                r.read_exact(&mut pular).map_err(|e| e.to_string())?;
            }
        }
    }
}

fn ffmpeg_linha_de_erro(stderr: &str, codigo: i32) -> String {
    let linhas: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let marcada = linhas
        .iter()
        .rev()
        .find(|l| l.contains("[error]") || l.contains("[fatal]"));
    let l = marcada.or(linhas.last()).copied().unwrap_or("");
    let l = l.replace("[error] ", "").replace("[fatal] ", "");
    if l.is_empty() {
        format!("ffmpeg saiu com código {codigo}")
    } else {
        l.chars().take(300).collect()
    }
}

// Por dentro (Opus, FLAC, WAV) ------------------------------------------------------------------------

/// Comentários e capas a gravar na saída.
fn tags_e_capas(origem: &Path, op: &Opcoes, tirar_volume: bool) -> (Vec<(String, String)>, Vec<Imagem>, String) {
    let (com, ims) = crate::organizar::tags_da_fonte(origem);
    let comentarios: Vec<(String, String)> = if op.copiar_tags {
        com.into_iter()
            .filter(|(k, _)| {
                !(tirar_volume && sonoridade::e_etiqueta_de_volume(k)) && !k.eq_ignore_ascii_case("ENCODER")
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut nota = String::new();
    let mut capas_saida = Vec::new();
    if op.copiar_capa && op.formato.aceita_capa {
        let escolhidas: Vec<Imagem> = if op.formato.gravador == Gravador::Opus {
            // uma capa só: a da frente embutida, senão a imagem da pasta (comum no Soulseek)
            capas::principal(&ims)
                .cloned()
                .or_else(|| origem.parent().and_then(capas::imagem_da_pasta))
                .into_iter()
                .collect()
        } else {
            ims
        };
        for im in &escolhidas {
            match capas::reduzir(im, op.capa_max) {
                Some(r) => capas_saida.push(r),
                None => {
                    capas_saida.push(im.clone());
                    nota = "a capa da origem não pôde ser lida para reduzir; foi mantida como está".into();
                }
            }
        }
    }
    (comentarios, capas_saida, nota)
}

#[allow(clippy::large_enum_variant)] // um por conversão, vive pouco
enum Saida {
    Opus(Box<EscritorOpus>),
    Flac(EscritorFlac, u32),
    Wav(Wav),
}

fn amostra_inteira(x: f32, bits: u32) -> i32 {
    let max = ((1i64 << (bits - 1)) - 1) as f32;
    (x * (max + 1.0)).round().clamp(-max - 1.0, max) as i32
}

fn gerar_por_dentro(
    origem: &Path,
    tmp: &Path,
    interno: Option<Decodificador>,
    op: &Opcoes,
    ctx: &Contexto<'_>,
    mut res: Resultado,
) -> Result<Resultado, Falha> {
    let quer_rg = op.replaygain && !op.normalizar;
    // normalizar: primeira passada só mede
    let mut ganho: Option<f32> = None;
    let interno = if op.normalizar {
        let mut f = Fonte::abrir(origem, interno, op.ffmpeg.as_deref())?;
        let mut m = Medidor::novo(f.taxa(), f.canais())?;
        let mut v = Vec::with_capacity(1 << 16);
        loop {
            if cancelado(ctx) {
                return Err(Falha::Cancelado);
            }
            v.clear();
            if f.ler(&mut v)? == 0 {
                break;
            }
            m.somar(&v)?;
        }
        f.fechar()?;
        match m.resultado()? {
            None => res.nota_normalizar = "áudio silencioso: volume não ajustado".into(),
            Some(s) => {
                let pico_db = 20.0 * s.pico.log10();
                let desejado = op.lufs_alvo - s.lufs;
                let possivel = PICO_MAXIMO_DB - pico_db;
                let g = desejado.min(possivel);
                ganho = Some(10f64.powf(g / 20.0) as f32);
                res.nota_normalizar = if g < desejado - 0.05 {
                    format!(
                        "volume {:.1} -> {:.1} LUFS (limitado pelo pico; alvo {} LUFS)",
                        s.lufs,
                        s.lufs + g,
                        op.lufs_alvo
                    )
                } else {
                    format!("volume {:.1} -> {} LUFS", s.lufs, op.lufs_alvo)
                };
            }
        }
        Decodificador::abrir(origem).ok()
    } else {
        interno
    };

    let tirar_volume = op.replaygain || op.normalizar;
    let (comentarios, capas_saida, nota_capa) = tags_e_capas(origem, op, tirar_volume);
    res.nota_capa = nota_capa;
    let mut fonte = Fonte::abrir(origem, interno, op.ffmpeg.as_deref())?;
    let (taxa, canais) = (fonte.taxa(), fonte.canais());
    // FLAC sem ganho de origem sem perdas: as amostras inteiras exatas
    let exato = match (&fonte, op.formato.gravador, ganho) {
        (Fonte::Interna(d), Gravador::Flac, None) => d.bits.filter(|b| (4..=24).contains(b)),
        _ => None,
    };
    let bits_saida = match op.formato.gravador {
        Gravador::Wav => 16,
        _ => match &fonte {
            Fonte::Interna(d) => exato.unwrap_or(if d.bits.is_some_and(|b| b > 16) { 24 } else { 16 }),
            Fonte::Cano(_) => 24,
        },
    };
    let mut saida = match op.formato.gravador {
        Gravador::Opus => {
            let taxa_bits = op.taxa.as_deref().and_then(formatos::taxa_bits).unwrap_or(160_000);
            Saida::Opus(Box::new(
                EscritorOpus::novo(
                    tmp,
                    taxa,
                    canais,
                    opus::Ajustes { taxa_bits },
                    &comentarios,
                    &capas_saida,
                )
                .map_err(|e| format!("não deu para começar o Opus: {e}"))?,
            ))
        }
        Gravador::Flac => Saida::Flac(
            EscritorFlac::novo(tmp, taxa, canais, bits_saida, &comentarios, &capas_saida)
                .map_err(|e| format!("não deu para começar o FLAC: {e}"))?,
            bits_saida,
        ),
        Gravador::Wav => Saida::Wav(Wav::novo(tmp, taxa, canais as u16).map_err(|e| format!("WAV: {e}"))?),
        Gravador::Ffmpeg => unreachable!("tratado pelo ffmpeg"),
    };
    let mut medidor = if quer_rg {
        Some(Medidor::novo(taxa, canais)?)
    } else {
        None
    };
    let total = fonte.total().filter(|&t| t > 0);
    let mut lidos = 0u64;
    let mut ultimo = 0f64;
    let mut v: Vec<f32> = Vec::with_capacity(1 << 16);
    let mut vi: Vec<i32> = Vec::with_capacity(1 << 16);
    loop {
        if cancelado(ctx) {
            return Err(Falha::Cancelado);
        }
        let n = if let (Some(b), Fonte::Interna(d)) = (exato, &mut fonte) {
            vi.clear();
            let n = d.ler_inteiro(&mut vi).map_err(|e| e.to_string())?;
            if medidor.is_some() {
                let esc = 1.0 / (1u64 << (b - 1)) as f32;
                v.clear();
                v.extend(vi.iter().map(|&x| x as f32 * esc));
            }
            n
        } else {
            v.clear();
            let n = fonte.ler(&mut v)?;
            if let Some(g) = ganho {
                v.iter_mut().for_each(|x| *x *= g);
            }
            n
        };
        if n == 0 {
            break;
        }
        if let Some(m) = medidor.as_mut() {
            m.somar(&v)?;
        }
        match &mut saida {
            Saida::Opus(e) => e.escrever(&v).map_err(|e| format!("Opus: {e}"))?,
            Saida::Flac(e, b) => {
                if exato.is_none() {
                    vi.clear();
                    vi.extend(v.iter().map(|&x| amostra_inteira(x, *b)));
                }
                e.escrever(&vi).map_err(|e| format!("FLAC: {e}"))?;
            }
            Saida::Wav(w) => w.escrever(&v).map_err(|e| format!("WAV: {e}"))?,
        }
        lidos += n as u64;
        if let (Some(t), Some(p)) = (total, ctx.progresso) {
            let f = (lidos as f64 / t as f64).min(1.0);
            if f - ultimo >= 0.02 {
                ultimo = f;
                p(f);
            }
        }
    }
    fonte.fechar()?;
    match saida {
        Saida::Opus(e) => {
            e.terminar().map_err(|e| format!("Opus: {e}"))?;
        }
        Saida::Flac(e, _) => {
            e.terminar().map_err(|e| format!("FLAC: {e}"))?;
            conferir_flac_gravado(tmp, ctx.cancelar)?;
        }
        Saida::Wav(w) => w.terminar().map_err(|e| format!("WAV: {e}"))?,
    }
    if let Some(m) = medidor {
        aplicar_rg(tmp, m.resultado(), &mut res);
    }
    Ok(res)
}

/// O FLAC que o gravador (`flacenc`, em Rust puro) acabou de escrever é lido de volta inteiro e o
/// MD5 dele conferido com o do áudio que entrou: um erro do gravador vira falha da conversão, e não
/// um arquivo estragado na coleção. FLAC decodifica a centenas de vezes o tempo real.
fn conferir_flac_gravado(tmp: &Path, cancelar: &AtomicBool) -> Result<(), String> {
    let c = core_audio::decodificar::conferir(tmp, cancelar).map_err(|e| format!("FLAC gravado não abre: {e}"))?;
    if cancelar.load(Ordering::Relaxed) {
        return Ok(());
    }
    if !c.integro() || c.md5_ok != Some(true) {
        let p = c.problema();
        return Err(format!(
            "FLAC gravado não confere: {}",
            if p.is_empty() { "sem MD5".to_owned() } else { p }
        ));
    }
    Ok(())
}

fn aplicar_rg(tmp: &Path, medida: Result<Option<Sonoridade>, String>, res: &mut Resultado) {
    match medida {
        Ok(Some(s)) => {
            let ext = extensao(tmp);
            match sonoridade::gravar_etiquetas(tmp, &sonoridade::etiquetas(&ext, Some(&s), None)) {
                Ok(true) => res.sonoridade = Some(s),
                Ok(false) => res.nota_replaygain = format!("ReplayGain não gravado (.{ext} não aceita a etiqueta)"),
                Err(e) => res.nota_replaygain = format!("ReplayGain não gravado: {e}"),
            }
        }
        Ok(None) => res.nota_replaygain = "ReplayGain: áudio silencioso".into(),
        Err(e) => res.nota_replaygain = format!("ReplayGain não medido: {e}"),
    }
}

/// Medição à parte (cópia do arquivo, cópia de contêiner, sem perdas pelo ffmpeg): pelo decodificador
/// interno, senão pelo ffmpeg.
fn medir(origem: &Path, op: &Opcoes, ctx: &Contexto<'_>) -> Result<Option<Sonoridade>, Falha> {
    if let Ok(d) = Decodificador::abrir(origem) {
        let mut f = Fonte::Interna(d);
        let mut m = Medidor::novo(f.taxa(), f.canais())?;
        let mut v = Vec::with_capacity(1 << 16);
        loop {
            if cancelado(ctx) {
                return Err(Falha::Cancelado);
            }
            v.clear();
            if f.ler(&mut v)? == 0 {
                break;
            }
            m.somar(&v)?;
        }
        return Ok(m.resultado()?);
    }
    let Some(ff) = op.ffmpeg.as_deref() else {
        return Err(Falha::Erro("sem ffmpeg para medir o volume".into()));
    };
    let args: Vec<OsString> = [
        OsStr::new("-nostdin"),
        OsStr::new("-hide_banner"),
        OsStr::new("-nostats"),
        OsStr::new("-loglevel"),
        OsStr::new("info"),
        OsStr::new("-threads"),
        OsStr::new("1"),
        OsStr::new("-i"),
        origem.as_os_str(),
        OsStr::new("-map"),
        OsStr::new("0:a:0"),
        OsStr::new("-af"),
        OsStr::new(FILTRO_RG),
        OsStr::new("-f"),
        OsStr::new("null"),
        OsStr::new("-"),
    ]
    .iter()
    .map(|s| s.to_os_string())
    .collect();
    let refs: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
    match crate::ffmpeg::rodar_cru(ff, &refs, ctx.cancelar) {
        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => Err(Falha::Cancelado),
        Err(e) => Err(Falha::Erro(e.to_string())),
        Ok((0, err)) => ler_ebur128(&err, duracao_de(origem)).map_err(Falha::Erro),
        Ok((c, err)) => Err(Falha::Erro(ffmpeg_linha_de_erro(&err, c))),
    }
}

fn medir_e_gravar_rg(
    origem: &Path,
    tmp: &Path,
    op: &Opcoes,
    ctx: &Contexto<'_>,
    res: &mut Resultado,
) -> Result<(), Falha> {
    let m = match medir(origem, op, ctx) {
        Err(Falha::Cancelado) => return Err(Falha::Cancelado),
        Err(Falha::Erro(e)) => Err(e),
        Ok(s) => Ok(s),
    };
    aplicar_rg(tmp, m, res);
    Ok(())
}

fn duracao_de(p: &Path) -> f64 {
    use lofty::file::AudioFile;
    lofty::read_from_path(p)
        .map(|f| f.properties().duration().as_secs_f64())
        .unwrap_or(0.0)
}

/// Lê o resumo do filtro `ebur128` ("I: -16.3 LUFS", "Peak: -0.5 dBFS"). `Ok(None)` = silêncio.
pub fn ler_ebur128(stderr: &str, duracao: f64) -> Result<Option<Sonoridade>, String> {
    let numero = |l: &str, prefixo: &str, sufixo: &str| -> Option<f64> {
        let s = l.trim().strip_prefix(prefixo)?.trim().strip_suffix(sufixo)?.trim();
        match s {
            "-inf" => Some(f64::NEG_INFINITY),
            "inf" => Some(f64::INFINITY),
            _ => s.parse().ok(),
        }
    };
    let mut i = None;
    let mut pico = None;
    for l in stderr.lines() {
        // com "level+info" as linhas vêm marcadas: "[Parsed_ebur128_0 @ ...] [info]     I: ..."
        let l = l.rsplit("] ").next().unwrap_or(l);
        if let Some(v) = numero(l, "I:", "LUFS") {
            i = Some(v);
        }
        if let Some(v) = numero(l, "Peak:", "dBFS") {
            pico = Some(v);
        }
    }
    let (Some(i), Some(p)) = (i, pico) else {
        return Err("o ffmpeg não devolveu a medição de volume".into());
    };
    if !i.is_finite() || i <= sonoridade::SILENCIO || p == f64::NEG_INFINITY {
        return Ok(None);
    }
    Ok(Some(Sonoridade::de_db(i, p, duracao)))
}

// Pelo ffmpeg ----------------------------------------------------------------------------------------

/// O ffmpeg embute a capa neste formato? (No Ogg, Vorbis e Opus, ela é gravada depois.)
fn capa_pelo_ffmpeg(f: &Formato) -> bool {
    f.aceita_capa && f.codec != "libvorbis" && f.codec != "libopus"
}

/// O comando do Python (`build_ffmpeg_command`). `codec = "copy"` só troca o contêiner.
#[allow(clippy::too_many_arguments)]
pub fn comando_ffmpeg(
    origem: &Path,
    destino: &Path,
    f: &Formato,
    taxa: Option<&str>,
    qualidade: Option<&str>,
    fios: usize,
    copiar_tags: bool,
    copiar_capa: bool,
    filtro: Option<&str>,
    codec: &str,
    capa_max: u32,
    log_info: bool,
) -> Vec<OsString> {
    let copia = codec == "copy";
    let mut c: Vec<OsString> = Vec::new();
    let mut a = |s: &str| c.push(s.into());
    a("-y");
    a("-nostdin");
    a("-hide_banner");
    a("-loglevel");
    a(if log_info { "level+info" } else { "error" });
    if log_info {
        a("-nostats");
    }
    let fios_s = fios.to_string();
    if fios > 0 {
        a("-threads");
        a(&fios_s);
    }
    a("-i");
    c.push(origem.as_os_str().to_os_string());
    let mut a = |s: &str| c.push(s.into());
    a("-map");
    a("0:a:0");
    // o Ogg não embute bem a capa pelo ffmpeg: ela é gravada depois
    let capa_pelo_ffmpeg = copiar_capa && capa_pelo_ffmpeg(f);
    if capa_pelo_ffmpeg {
        a("-map");
        a("0:v?");
        if capa_max > 0 {
            for s in ["-c:v", "mjpeg", "-q:v", "3", "-pix_fmt", "yuvj420p", "-filter:v"] {
                a(s);
            }
            a(&format!(
                "scale=w='min(iw,{capa_max})':h='min(ih,{capa_max})':force_original_aspect_ratio=decrease,scale=trunc(iw/2)*2:trunc(ih/2)*2"
            ));
        } else {
            a("-c:v");
            a("copy");
        }
        a("-disposition:v");
        a("attached_pic");
    }
    if let Some(fl) = filtro.filter(|_| !copia) {
        a("-af");
        a(fl);
    }
    a("-c:a");
    a(codec);
    if !copia {
        if let Some(t) = taxa {
            a("-b:a");
            a(t);
        } else if let Some(q) = qualidade {
            a("-q:a");
            a(q);
        } else if let Some(t) = f.taxa_padrao {
            a("-b:a");
            a(t);
        } else if let Some(q) = f.qualidade_padrao {
            a("-q:a");
            a(q);
        }
        for s in f.extras {
            a(s);
        }
    } else if let Some(i) = f.extras.iter().position(|s| *s == "-movflags") {
        // numa cópia só as opções do contêiner valem
        a(f.extras[i]);
        a(f.extras[i + 1]);
    }
    a("-map_metadata");
    a(if copiar_tags { "0" } else { "-1" });
    if fios > 0 {
        a("-threads");
        a(&fios_s);
    }
    c.push(destino.as_os_str().to_os_string());
    c
}

#[allow(clippy::too_many_arguments)]
fn gerar_pelo_ffmpeg(
    ff: &Path,
    origem: &Path,
    tmp: &Path,
    est: &Estrategia,
    op: &Opcoes,
    ctx: &Contexto<'_>,
    mut res: Resultado,
) -> Result<Resultado, Falha> {
    let quer_rg = op.replaygain && !op.normalizar;
    let mut codec = if est.modo == Modo::Copiar {
        "copy"
    } else {
        op.formato.codec
    };
    // com perdas e recodificando: o ebur128 vai no próprio comando (uma leitura só)
    let rg_junto = quer_rg && codec != "copy" && !CODECS_SEM_PERDAS.contains(&op.formato.codec);
    let mut filtro: Option<String> = None;
    if op.normalizar && codec != "copy" {
        match medir(origem, op, ctx)? {
            None => res.nota_normalizar = "áudio silencioso: volume não ajustado".into(),
            Some(s) => {
                let desejado = op.lufs_alvo - s.lufs;
                let g = desejado.min(PICO_MAXIMO_DB - 20.0 * s.pico.log10());
                filtro = Some(format!("volume={g:.2}dB"));
                res.nota_normalizar = format!("volume {:.1} -> {:.1} LUFS", s.lufs, s.lufs + g);
            }
        }
    }
    if rg_junto {
        filtro = Some(FILTRO_RG.into());
    }
    // a taxa só vale para Opus no gravador interno; aqui, o Opus só chega como cópia
    let taxa = op.taxa.as_deref();
    let qualidade = op.qualidade.as_deref();
    let rodar = |codec: &str, capa: bool| -> Result<(i32, String), Falha> {
        let _ = std::fs::remove_file(tmp);
        let args = comando_ffmpeg(
            origem,
            tmp,
            op.formato,
            taxa,
            qualidade,
            op.fios_ffmpeg,
            op.copiar_tags,
            capa,
            filtro.as_deref(),
            codec,
            op.capa_max,
            rg_junto && codec != "copy",
        );
        let refs: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
        match crate::ffmpeg::rodar_cru(ff, &refs, ctx.cancelar) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => Err(Falha::Cancelado),
            Err(e) => Err(Falha::Erro(format!("não deu para rodar o ffmpeg: {e}"))),
            Ok(r) => Ok(r),
        }
    };
    let capa = op.copiar_capa && capa_pelo_ffmpeg(op.formato);
    let (mut cod, mut err) = rodar(codec, capa)?;
    if cod != 0 && capa {
        // tentativa 2: sem mapear a capa (fonte comum de falha)
        tracing::warn!("ffmpeg: primeira tentativa falhou, tentando de novo sem mapear a capa");
        (cod, err) = rodar(codec, false)?;
    }
    if cod != 0 && codec == "copy" {
        // cópia recusada (contêiner exigente): recodifica
        res.modo = Modo::Codificar;
        res.nota_modo = "a cópia direta falhou; recodificado".into();
        codec = op.formato.codec;
        if op.formato.gravador != Gravador::Ffmpeg {
            // Opus: recodifica pelo gravador interno
            return gerar_por_dentro(origem, tmp, Decodificador::abrir(origem).ok(), op, ctx, res);
        }
        (cod, err) = rodar(codec, false)?;
    }
    if cod != 0 {
        return Err(Falha::Erro(ffmpeg_linha_de_erro(&err, cod)));
    }
    if op.copiar_capa && op.formato.aceita_capa && !capa_pelo_ffmpeg(op.formato) {
        embutir_capa_ogg(origem, tmp, op, &mut res);
    }
    if rg_junto {
        aplicar_rg(tmp, ler_ebur128(&err, duracao_de(origem)), &mut res);
    } else if quer_rg {
        medir_e_gravar_rg(origem, tmp, op, ctx, &mut res)?;
    }
    Ok(res)
}

/// Ogg (Vorbis, ou Opus copiado): a capa vai depois, como `METADATA_BLOCK_PICTURE` (o ffmpeg não embute
/// bem).
fn embutir_capa_ogg(origem: &Path, tmp: &Path, op: &Opcoes, res: &mut Resultado) {
    use lofty::config::WriteOptions;
    use lofty::file::TaggedFileExt;
    use lofty::tag::TagExt;
    let (_, ims) = crate::organizar::tags_da_fonte(origem);
    let capa = capas::principal(&ims)
        .cloned()
        .or_else(|| origem.parent().and_then(capas::imagem_da_pasta));
    let Some(capa) = capa else { return };
    let capa = capas::reduzir(&capa, op.capa_max).unwrap_or(capa);
    if extensao(tmp) == "opus" {
        let linha = opus::linhas_tags(&[], std::slice::from_ref(&capa)).remove(0);
        let r = crate::ogg::editar_tags(tmp, |l| {
            l.retain(|x| !core_library::flac_comentario::chave(x).eq_ignore_ascii_case("METADATA_BLOCK_PICTURE"));
            l.push(linha);
            true
        });
        if let Err(e) = r {
            res.nota_capa =
                format!("capa encontrada na origem, mas não foi possível gravá-la no arquivo convertido: {e}");
        }
        return;
    }
    let r = (|| -> Result<(), String> {
        let mut f = lofty::read_from_path(tmp).map_err(|e| e.to_string())?;
        let tipo = f.primary_tag_type();
        if f.tag(tipo).is_none() {
            f.insert_tag(lofty::tag::Tag::new(tipo));
        }
        let tag = f.tag_mut(tipo).expect("acabou de criar");
        let mime = if capa.mime.contains("png") {
            lofty::picture::MimeType::Png
        } else {
            lofty::picture::MimeType::Jpeg
        };
        let pic = lofty::picture::Picture::unchecked(capa.dados.clone())
            .pic_type(lofty::picture::PictureType::CoverFront)
            .mime_type(mime)
            .build();
        tag.push_picture(pic);
        tag.save_to_path(tmp, WriteOptions::default())
            .map_err(|e| e.to_string())
    })();
    if let Err(e) = r {
        res.nota_capa = format!("capa encontrada na origem, mas não foi possível gravá-la no arquivo convertido: {e}");
    }
}

/// As tags para o padrão de nomes, a partir dos comentários do arquivo pronto.
pub fn tags_para_nome(com: &[(String, String)]) -> nomes::Tags {
    let pega = |k: &str| {
        com.iter()
            .find(|(c, _)| c.eq_ignore_ascii_case(k))
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    let faixa = pega("TRACKNUMBER");
    nomes::Tags {
        artista: pega("ARTIST"),
        artista_album: pega("ALBUMARTIST"),
        titulo: pega("TITLE"),
        album: pega("ALBUM"),
        data: pega("DATE"),
        faixa: faixa.split('/').next().unwrap_or("").trim().to_owned(),
        disco: pega("DISCNUMBER").split('/').next().unwrap_or("").trim().to_owned(),
        genero: pega("GENRE"),
    }
}

// WAV de 16 bits -------------------------------------------------------------------------------------

struct Wav {
    f: std::io::BufWriter<std::fs::File>,
    dados: u64,
}

impl Wav {
    fn novo(p: &Path, taxa: u32, canais: u16) -> std::io::Result<Wav> {
        let mut f = std::io::BufWriter::new(std::fs::File::create(p)?);
        let bloco = canais * 2;
        f.write_all(b"RIFF\0\0\0\0WAVEfmt ")?;
        f.write_all(&16u32.to_le_bytes())?;
        f.write_all(&1u16.to_le_bytes())?;
        f.write_all(&canais.to_le_bytes())?;
        f.write_all(&taxa.to_le_bytes())?;
        f.write_all(&(taxa * u32::from(bloco)).to_le_bytes())?;
        f.write_all(&bloco.to_le_bytes())?;
        f.write_all(&16u16.to_le_bytes())?;
        f.write_all(b"data\0\0\0\0")?;
        Ok(Wav { f, dados: 0 })
    }

    fn escrever(&mut self, v: &[f32]) -> std::io::Result<()> {
        let mut b = Vec::with_capacity(v.len() * 2);
        for &x in v {
            b.extend_from_slice(&(amostra_inteira(x, 16) as i16).to_le_bytes());
        }
        self.dados += b.len() as u64;
        self.f.write_all(&b)
    }

    fn terminar(self) -> std::io::Result<()> {
        if self.dados > u64::from(u32::MAX - 36) {
            return Err(std::io::Error::other("áudio grande demais para WAV (4 GB)"));
        }
        let mut f = self.f.into_inner().map_err(|e| e.into_error())?;
        f.seek(SeekFrom::Start(4))?;
        f.write_all(&(36 + self.dados as u32).to_le_bytes())?;
        f.seek(SeekFrom::Start(40))?;
        f.write_all(&(self.dados as u32).to_le_bytes())?;
        f.sync_all()
    }
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;
    use std::time::SystemTime;

    pub(crate) fn jpeg(l: u32, a: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(l, a, image::Rgb([200, 30, 60]));
        let mut v = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, 90)
            .encode_image(&img)
            .unwrap();
        v
    }

    /// FLAC com tom, tags e (opcional) capa.
    pub(crate) fn flac_com(p: &Path, segundos: f64, tags: &[(&str, &str)], capa: Option<Vec<u8>>) -> Vec<i32> {
        let quadros = (segundos * 44_100.0) as usize;
        let mut am = Vec::with_capacity(quadros * 2);
        for i in 0..quadros {
            let v = ((i as f64 / 44_100.0 * 440.0 * std::f64::consts::TAU).sin() * 9_000.0) as i32;
            am.push(v);
            am.push(-v / 3);
        }
        let c: Vec<(String, String)> = tags.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
        let im: Vec<Imagem> = capa
            .into_iter()
            .map(|d| Imagem {
                tipo: 3,
                mime: "image/jpeg".into(),
                descricao: String::new(),
                dados: d,
            })
            .collect();
        if let Some(pai) = p.parent() {
            std::fs::create_dir_all(pai).unwrap();
        }
        let mut w = EscritorFlac::novo(p, 44_100, 2, 16, &c, &im).unwrap();
        w.escrever(&am).unwrap();
        w.terminar().unwrap();
        am
    }

    fn op(fmt: &str) -> Opcoes {
        Opcoes::new(formatos::resolver(fmt).unwrap())
    }

    fn rodar(o: &Path, d: &Path, op: &Opcoes, m: Option<&Manifesto>, raiz: Option<&Path>) -> Resultado {
        let c = AtomicBool::new(false);
        converter(
            o,
            d,
            op,
            &Contexto {
                manifesto: m,
                raiz_saida: raiz,
                cancelar: &c,
                progresso: None,
            },
        )
    }

    fn decodificar(p: &Path) -> (u32, usize, Vec<f32>) {
        let mut d = Decodificador::abrir(p).unwrap();
        let mut v = Vec::new();
        while d.ler(&mut v).unwrap() > 0 {}
        (d.taxa, d.canais, v)
    }

    fn sobras(pasta: &Path) -> Vec<PathBuf> {
        walkdir::WalkDir::new(pasta)
            .into_iter()
            .filter_map(Result::ok)
            .map(walkdir::DirEntry::into_path)
            .filter(|p| p.to_string_lossy().contains(crate::arquivos::MARCA_PARCIAL))
            .collect()
    }

    #[test]
    fn flac_para_opus_com_tags_capa_reduzida_e_r128() {
        let t = Tmp::new("conv-opus");
        let o = t.0.join("o").join("01.flac");
        let tags = [
            ("TITLE", "Tempo"),
            ("ARTIST", "Fulano"),
            ("ALBUM", "Disco"),
            ("TRACKNUMBER", "1"),
            ("MOOD", "calmo"),
        ];
        flac_com(&o, 2.0, &tags, Some(jpeg(1200, 800)));
        let d = t.0.join("s").join("01.opus");
        let mut op = op("opus");
        op.replaygain = true;
        op.capa_max = 600;
        let m = Manifesto::abrir(&t.0.join("s"));
        let r = rodar(&o, &d, &op, Some(&m), None);
        assert_eq!(r.status, Status::Ok, "{}", r.mensagem);
        assert_eq!(r.destino, d);
        assert!(r.sonoridade.is_some());
        let (com, imgs) = crate::organizar::tags_da_fonte(&d);
        let pega = |k: &str| com.iter().find(|(c, _)| c == k).map(|(_, v)| v.clone());
        assert_eq!(pega("TITLE").as_deref(), Some("Tempo"));
        assert_eq!(pega("MOOD").as_deref(), Some("calmo"), "chave desconhecida não some");
        assert!(pega("R128_TRACK_GAIN").is_some());
        let capa = image::load_from_memory(&imgs[0].dados).unwrap();
        assert_eq!((capa.width(), capa.height()), (600, 400));
        let (taxa, canais, am) = decodificar(&d);
        assert_eq!((taxa, canais), (48_000, 2));
        assert_eq!(am.len(), 2 * 96_000, "duração exata");
        assert_eq!(m.saida(&o), Some(d.clone()));
        assert!(sobras(&t.0).is_empty());
        // de novo: pula
        assert_eq!(rodar(&o, &d, &op, Some(&m), None).status, Status::Pulado);
    }

    #[test]
    fn flac_gravado_estragado_reprova() {
        let t = Tmp::new("conv-flac-ruim");
        let p = t.0.join("a.flac");
        flac_com(&p, 3.0, &[("TITLE", "x")], None);
        let nao = AtomicBool::new(false);
        assert_eq!(conferir_flac_gravado(&p, &nao), Ok(()));
        // um byte trocado no meio do áudio: o MD5 (ou o CRC do quadro) acusa
        let mut b = std::fs::read(&p).unwrap();
        let meio = b.len() / 2;
        b[meio] ^= 0x5a;
        std::fs::write(&p, &b).unwrap();
        let e = conferir_flac_gravado(&p, &nao).unwrap_err();
        assert!(e.starts_with("FLAC gravado não confere"), "{e}");
    }

    #[test]
    fn flac_para_flac_exato_e_wav() {
        let t = Tmp::new("conv-flac");
        let o = t.0.join("a.flac");
        flac_com(&o, 1.0, &[("TITLE", "A")], None);
        let d = t.0.join("s").join("a.flac");
        let mut op = op("flac");
        op.sempre_recodificar = true;
        let r = rodar(&o, &d, &op, None, None);
        assert_eq!((r.status, r.modo), (Status::Ok, Modo::Codificar), "{}", r.mensagem);
        assert_eq!(decodificar(&o).2, decodificar(&d).2, "amostras idênticas");
        let w = t.0.join("s").join("a.wav");
        let r = rodar(&o, &w, &self::op("wav"), None, None);
        assert_eq!(r.status, Status::Ok, "{}", r.mensagem);
        assert_eq!(decodificar(&o).2, decodificar(&w).2, "16 bits: idêntico também");
    }

    #[test]
    fn padrao_de_nomes_idempotente_e_sobrescrever_reaproveita() {
        let t = Tmp::new("conv-nomes");
        let o = t.0.join("o").join("01.flac");
        flac_com(&o, 0.5, &[("TITLE", "Tempo"), ("ARTIST", "Fulano")], None);
        let s = t.0.join("s");
        let d = s.join("01.opus");
        let mut op = op("opus");
        op.padrao_nomes = "{artist} - {title}".into();
        let m = Manifesto::abrir(&s);
        let r = rodar(&o, &d, &op, Some(&m), Some(&s));
        assert_eq!(r.status, Status::Ok, "{}", r.mensagem);
        let final_ = s.join("Fulano - Tempo.opus");
        assert_eq!(r.renomeado_para.as_deref(), Some(final_.as_path()));
        assert!(!d.exists());
        let r = rodar(&o, &d, &op, Some(&m), Some(&s));
        assert_eq!(
            (r.status, r.destino.clone()),
            (Status::Pulado, final_.clone()),
            "{}",
            r.mensagem
        );
        op.sobrescrever = true;
        let r = rodar(&o, &d, &op, Some(&m), Some(&s));
        assert_eq!(
            (r.status, r.destino.clone()),
            (Status::Ok, final_.clone()),
            "sem \" (2)\""
        );
        assert!(!s.join("Fulano - Tempo (2).opus").exists());
        // outra música com as mesmas tags ganha um nome distinto
        let o2 = t.0.join("o").join("02.flac");
        flac_com(&o2, 0.5, &[("TITLE", "Tempo"), ("ARTIST", "Fulano")], None);
        op.sobrescrever = false;
        let r = rodar(&o2, &s.join("02.opus"), &op, Some(&m), Some(&s));
        assert_eq!(r.destino, s.join("Fulano - Tempo (2).opus"));
    }

    #[test]
    fn atualizar_reconverte_a_origem_que_mudou() {
        let t = Tmp::new("conv-update");
        let o = t.0.join("a.flac");
        flac_com(&o, 0.5, &[], None);
        let s = t.0.join("s");
        let d = s.join("a.opus");
        let mut op = op("opus");
        op.atualizar = true;
        let m = Manifesto::abrir(&s);
        assert_eq!(rodar(&o, &d, &op, Some(&m), None).status, Status::Ok);
        assert_eq!(rodar(&o, &d, &op, Some(&m), None).status, Status::Pulado);
        flac_com(&o, 0.7, &[], None);
        let f = std::fs::File::options().write(true).open(&o).unwrap();
        f.set_modified(SystemTime::now() + std::time::Duration::from_secs(5))
            .unwrap();
        drop(f);
        let r = rodar(&o, &d, &op, Some(&m), None);
        assert!(r.status == Status::Ok && r.substituido, "{:?} {}", r.status, r.mensagem);
    }

    #[test]
    fn cancelar_antes_e_durante_nao_deixa_nada() {
        let t = Tmp::new("conv-cancelar");
        let o = t.0.join("a.flac");
        flac_com(&o, 3.0, &[], None);
        let s = t.0.join("s");
        let d = s.join("a.opus");
        let c = AtomicBool::new(true);
        let ctx = Contexto {
            manifesto: None,
            raiz_saida: None,
            cancelar: &c,
            progresso: None,
        };
        assert_eq!(converter(&o, &d, &op("opus"), &ctx).status, Status::Cancelado);
        let c = AtomicBool::new(false);
        let parar = |f: f64| {
            if f > 0.1 {
                c.store(true, Ordering::Relaxed);
            }
        };
        let ctx = Contexto {
            manifesto: None,
            raiz_saida: None,
            cancelar: &c,
            progresso: Some(&parar),
        };
        let r = converter(&o, &d, &op("opus"), &ctx);
        assert_eq!(r.status, Status::Cancelado, "{}", r.mensagem);
        assert!(!d.exists() && sobras(&t.0).is_empty());
    }

    #[test]
    fn origem_ilegivel_falha_sem_resto() {
        let t = Tmp::new("conv-ruim");
        let o = t.0.join("a.flac");
        std::fs::write(&o, b"fLaC isto nao e audio").unwrap();
        let d = t.0.join("s").join("a.opus");
        let r = rodar(&o, &d, &op("opus"), None, None);
        assert_eq!(r.status, Status::Falhou);
        assert!(!d.exists() && sobras(&t.0).is_empty());
    }

    /// MP3 de teste pelo ffmpeg (o sistema não grava MP3 por dentro).
    pub(crate) fn mp3(ff: &Path, p: &Path) -> bool {
        let wav = p.with_extension("src.flac");
        flac_com(&wav, 1.0, &[("TITLE", "M")], None);
        let ok = Command::new(ff)
            .args(["-v", "error", "-y", "-i"])
            .arg(&wav)
            .args(["-c:a", "libmp3lame", "-b:a", "128k"])
            .arg(p)
            .status()
            .is_ok_and(|s| s.success());
        let _ = std::fs::remove_file(wav);
        ok
    }

    #[test]
    fn mp3_mantido_para_mp3_e_para_flac() {
        let Some(ff) = crate::ffmpeg::achar() else { return };
        let t = Tmp::new("conv-mp3");
        let o = t.0.join("a.mp3");
        if !mp3(&ff, &o) {
            return;
        }
        let s = t.0.join("s");
        let m = Manifesto::abrir(&s);
        let r = rodar(&o, &s.join("a.mp3"), &op("mp3"), Some(&m), None);
        assert_eq!((r.status, r.modo), (Status::Ok, Modo::Manter), "{}", r.mensagem);
        assert_eq!(std::fs::read(&o).unwrap(), std::fs::read(s.join("a.mp3")).unwrap());
        let s2 = t.0.join("s2");
        let m2 = Manifesto::abrir(&s2);
        let r = rodar(&o, &s2.join("a.flac"), &op("flac"), Some(&m2), None);
        assert_eq!(
            (r.status, r.destino.clone()),
            (Status::Ok, s2.join("a.mp3")),
            "{}",
            r.mensagem
        );
        assert!(r.nota_modo.contains("perdas") || !r.nota_modo.is_empty());
        let r = rodar(&o, &s2.join("a.flac"), &op("flac"), Some(&m2), None);
        assert_eq!(r.status, Status::Pulado, "lembra pelo registro: {}", r.mensagem);
        let mut sempre = op("flac");
        sempre.sempre_recodificar = true;
        let r = rodar(&o, &t.0.join("s3").join("a.flac"), &sempre, None, None);
        assert_eq!(
            (r.status, r.destino.extension().unwrap().to_str().unwrap()),
            (Status::Ok, "flac"),
            "{}",
            r.mensagem
        );
    }

    #[test]
    fn mp3_com_replaygain_pelo_ffmpeg_e_aac() {
        let Some(ff) = crate::ffmpeg::achar() else { return };
        let t = Tmp::new("conv-ff");
        let o = t.0.join("a.flac");
        flac_com(
            &o,
            1.0,
            &[("TITLE", "Tempo"), ("ARTIST", "Fulano"), ("ALBUM", "Disco")],
            Some(jpeg(300, 300)),
        );
        let mut op = op("mp3");
        op.replaygain = true;
        op.ffmpeg = Some(ff);
        let d = t.0.join("s").join("a.mp3");
        let r = rodar(&o, &d, &op, None, None);
        assert_eq!(r.status, Status::Ok, "{}", r.mensagem);
        assert!(r.sonoridade.is_some(), "medido no mesmo ffmpeg");
        let (com, imgs) = crate::organizar::tags_da_fonte(&d);
        assert!(
            com.iter().any(|(k, v)| k.eq_ignore_ascii_case("title") && v == "Tempo"),
            "{com:?}"
        );
        assert!(!imgs.is_empty(), "capa no mp3");
        assert!(sonoridade::ler_gravada(&d).is_some());
        let m4a = t.0.join("s").join("a.m4a");
        let mut op2 = self::op("aac");
        op2.ffmpeg = op.ffmpeg.clone();
        let r = rodar(&o, &m4a, &op2, None, None);
        assert_eq!(r.status, Status::Ok, "{}", r.mensagem);
        assert!(sobras(&t.0).is_empty());
    }
}
