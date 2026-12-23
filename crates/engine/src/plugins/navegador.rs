//! O navegador que o app entrega aos plugins que pedem um (`"browser": true`).
//!
//! É a pessoa quem escolhe o pacote. O app nunca baixa, instala nem procura um navegador sozinho, e não usa o que
//! estiver no computador como reserva. Quem o abre é o plugin; o contrato está em `docs/NAVEGADOR-DOS-PLUGINS.md`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use core_model::trava::{Espera as _, Trava as _};
use serde::{Deserialize, Serialize};

use super::ficha::{caminho_seguro, id_valido, plataforma};
use super::rodar::ErroRodar;
use super::usar::{Bancada, varrer};
use super::{ErroPlugin, Ficha, NAV_MAX_ARQUIVOS, NAV_MAX_BYTES, Plugins, extrair, pacote};

#[path = "navegador_gerada.rs"]
mod gerada;

const FICHA: &str = "browser.json";
const VARIAVEIS: [&str; 5] = [
    "AUDIOPHILE_BROWSER",
    "AUDIOPHILE_BROWSER_ARGS",
    "AUDIOPHILE_BROWSER_PROTOCOL",
    "AUDIOPHILE_BROWSER_VERSION",
    "AUDIOPHILE_BROWSER_PROFILE",
];

/// O `browser.json` do pacote.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FichaNavegador {
    pub id: String,
    #[serde(rename = "name")]
    pub nome: String,
    #[serde(rename = "version")]
    pub versao: String,
    #[serde(rename = "executable")]
    pub executavel: BTreeMap<String, String>,
    #[serde(default)]
    pub args: Vec<String>,
    /// Texto livre: o app só o repassa ao plugin.
    #[serde(rename = "protocol")]
    pub protocolo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<BTreeMap<String, String>>,
    /// O pacote não trazia ficha e o app montou esta a partir do conteúdo.
    #[serde(rename = "generated", default, skip_serializing_if = "std::ops::Not::not")]
    pub gerada: bool,
    /// Para plugins feitos para outro app (`.fext`): o nome da variável em que eles esperam a pasta do navegador.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub home_env: String,
    /// O nome da subpasta que esses plugins procuram dentro dela; `{version}` vira a `version`. O app monta uma
    /// pasta-ponte com essa subpasta apontando para a pasta do programa, sem copiar nada.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub home_layout: String,
}

/// Os prefixos das variáveis do próprio app: o plugin as recebe por outro caminho.
const PREFIXOS_DO_APP: [&str; 2] = ["AUDIOPHILE_", "FLACORA_"];

/// Confere o nome da variável de `home_env`; vazio vale (não há variável).
pub fn conferir_home_env(k: &str) -> Result<(), String> {
    if k.is_empty() {
        return Ok(());
    }
    if !k
        .bytes()
        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err(i18n::tr!("home_env: use só letras maiúsculas sem acento, números e _").to_owned());
    }
    if PREFIXOS_DO_APP.iter().any(|p| k.starts_with(p)) || super::ficha::variavel_proibida(k) {
        return Err(i18n::trf!("home_env: o app não deixa usar a variável {k}", k = k));
    }
    Ok(())
}

/// O nome da subpasta de `home_layout`, com `{version}` trocado; `None` sem `home_layout`.
pub fn subpasta_home(home_layout: &str, versao: &str) -> Result<Option<String>, String> {
    if home_layout.is_empty() {
        return Ok(None);
    }
    let nome = home_layout.replace("{version}", versao);
    let ruim = nome.trim().is_empty()
        || nome == "."
        || nome.contains("..")
        || nome.ends_with(['.', ' '])
        || nome.chars().any(|c| c.is_control() || r#"/\:*?"<>|{}"#.contains(c));
    if ruim {
        return Err(i18n::trf!(
            "home_layout: um nome de pasta só, sem .., / ou \\ (pode ter {marca})",
            marca = "{version}"
        ));
    }
    Ok(Some(nome))
}

impl FichaNavegador {
    pub fn ler(json: &str) -> Result<Self, String> {
        let f: Self = serde_json::from_str(json).map_err(|e| format!("{FICHA}: {e}"))?;
        if !id_valido(&f.id) {
            return Err(format!("{FICHA}: id inválido"));
        }
        for (campo, v) in [("name", &f.nome), ("version", &f.versao), ("protocol", &f.protocolo)] {
            if v.trim().is_empty() || v.contains('\0') {
                return Err(format!("{FICHA}: {campo} vazio ou inválido"));
            }
        }
        if f.executavel.values().any(|p| !caminho_seguro(p)) {
            return Err(format!("{FICHA}: o programa precisa ficar dentro do pacote"));
        }
        conferir_home_env(&f.home_env).map_err(|e| format!("{FICHA}: {e}"))?;
        f.subpasta().map_err(|e| format!("{FICHA}: {e}"))?;
        Ok(f)
    }

    /// O programa deste computador, relativo à pasta do pacote.
    pub fn programa(&self) -> Option<&str> {
        self.executavel.get(plataforma()).map(String::as_str)
    }

    /// A subpasta da pasta-ponte (`home_layout` com a versão), se a ficha pede uma.
    pub fn subpasta(&self) -> Result<Option<String>, String> {
        subpasta_home(&self.home_layout, &self.versao)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Navegador {
    pub ficha: FichaNavegador,
    pasta: PathBuf,
    programa: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[allow(
    clippy::large_enum_variant,
    reason = "lida poucas vezes, na tela e ao abrir um plugin; uma caixa só espalharia desreferências"
)]
pub enum Situacao {
    #[default]
    Nenhum,
    Pronto(Navegador),
    /// Foi escolhido, mas o arquivo sumiu; o nome, se ainda dá para saber.
    Ausente(String),
    /// O nome e a frase do bloqueio.
    Bloqueado(String, String),
}

/// Quantos plugins estão com o navegador, por pasta de plugins.
static EM_USO: Mutex<BTreeMap<PathBuf, usize>> = Mutex::new(BTreeMap::new());
static VAGOU: Condvar = Condvar::new();

struct Vez(PathBuf);

impl Vez {
    fn esperar(raiz: &Path, limite: usize, prazo: Duration, cancelar: &AtomicBool) -> Result<Self, ErroRodar> {
        let ate = Instant::now() + prazo;
        let mut m = EM_USO.trava();
        while m.get(raiz).is_some_and(|n| *n >= limite.max(1)) {
            if cancelar.load(Ordering::Relaxed) {
                return Err(ErroRodar::Cancelado);
            }
            if Instant::now() >= ate {
                return Err(ErroRodar::Falhou(
                    i18n::tr!("o navegador dos plugins estava ocupado com outro pedido").to_owned(),
                ));
            }
            m = VAGOU.esperar_ate(m, Duration::from_millis(200));
        }
        *m.entry(raiz.to_owned()).or_default() += 1;
        Ok(Vez(raiz.to_owned()))
    }
}

impl Drop for Vez {
    fn drop(&mut self) {
        let mut m = EM_USO.trava();
        if let Some(n) = m.get_mut(&self.0) {
            *n -= 1;
        }
        VAGOU.notify_all();
    }
}

/// O navegador na mão de um plugin, só nesta execução: ao soltar, o perfil some e a vez passa adiante.
pub(super) struct Emprestado {
    navegador: Navegador,
    // nesta ordem: o próximo só entra depois de a ponte e o perfil sumirem
    ponte: Option<Ponte>,
    perfil: Bancada,
    _vez: Vez,
}

/// A pasta que um plugin feito para outro app recebe: só uma subpasta com o nome de `home_layout`, que é um link
/// (junção no Windows, link simbólico no resto) para a pasta do programa. Nada é copiado.
struct Ponte {
    link: PathBuf,
    // depois do link: a pasta só se apaga com ele já fora
    pasta: Bancada,
}

impl Ponte {
    fn montar(perfis: &Path, nome: &str, alvo: &Path) -> std::io::Result<Self> {
        let pasta = Bancada::em(perfis)?;
        let link = pasta.0.join(nome);
        ligar(alvo, &link)?;
        Ok(Ponte { link, pasta })
    }
}

impl Drop for Ponte {
    fn drop(&mut self) {
        // só o link sai; o que está do outro lado não é seguido
        soltar(&self.link);
    }
}

/// Apaga um link de pasta sem entrar nele. Um caminho que não é link fica onde está.
fn soltar(link: &Path) {
    let e_link = std::fs::symlink_metadata(link).is_ok_and(|m| m.file_type().is_symlink());
    if !e_link {
        return;
    }
    // no Windows, uma junção sai como pasta vazia; no resto, um link sai como arquivo
    let _ = if cfg!(windows) {
        std::fs::remove_dir(link)
    } else {
        std::fs::remove_file(link)
    };
}

#[cfg(unix)]
fn ligar(alvo: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(alvo, link)
}

/// Uma junção de pasta: no Windows, um link de pasta que qualquer usuário pode criar, sem permissão especial.
#[cfg(windows)]
fn ligar(alvo: &Path, link: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::FSCTL_SET_REPARSE_POINT;
    const MOUNT_POINT: u32 = 0xA000_0003;

    let alvo = std::path::absolute(alvo)?;
    let alvo = alvo.to_string_lossy();
    let alvo = alvo.strip_prefix(r"\\?\").unwrap_or(&alvo).trim_end_matches('\\');
    if alvo.starts_with(r"\\") {
        return Err(std::io::Error::other("uma junção não aponta para a rede"));
    }
    let substituto: Vec<u16> = format!(r"\??\{alvo}").encode_utf16().collect();
    let impresso: Vec<u16> = alvo.encode_utf16().collect();
    let bytes = |v: &[u16]| u16::try_from(v.len() * 2).map_err(|_| std::io::Error::other("caminho longo demais"));
    let (n_sub, n_imp) = (bytes(&substituto)?, bytes(&impresso)?);
    // cabeçalho do REPARSE_DATA_BUFFER de ponto de montagem, em palavras de 16 bits, e os dois nomes com o zero final
    let dados = 8 + n_sub + 2 + n_imp + 2;
    let mut buf: Vec<u16> = vec![
        (MOUNT_POINT & 0xFFFF) as u16,
        (MOUNT_POINT >> 16) as u16,
        dados,
        0,
        0,
        n_sub,
        n_sub + 2,
        n_imp,
    ];
    buf.extend(&substituto);
    buf.push(0);
    buf.extend(&impresso);
    buf.push(0);

    std::fs::create_dir(link)?;
    let nome: Vec<u16> = link.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `nome` termina em zero e vive até o fim; o handle é fechado logo abaixo
    let h = unsafe {
        CreateFileW(
            nome.as_ptr(),
            GENERIC_WRITE,
            0,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        let e = std::io::Error::last_os_error();
        let _ = std::fs::remove_dir(link);
        return Err(e);
    }
    let mut devolvidos = 0u32;
    // SAFETY: `buf` tem o tamanho informado e vive até o fim da chamada
    let ok = unsafe {
        DeviceIoControl(
            h,
            FSCTL_SET_REPARSE_POINT,
            buf.as_ptr().cast(),
            u32::try_from(buf.len() * 2).unwrap_or(u32::MAX),
            std::ptr::null_mut(),
            0,
            &mut devolvidos,
            std::ptr::null_mut(),
        )
    };
    let e = std::io::Error::last_os_error();
    // SAFETY: o handle veio de CreateFileW e não é usado depois
    unsafe { CloseHandle(h) };
    if ok == 0 {
        let _ = std::fs::remove_dir(link);
        return Err(e);
    }
    Ok(())
}

impl Emprestado {
    /// O `{browser}` do plugin: a pasta-ponte, se a ficha pede uma, ou a pasta do pacote.
    pub(super) fn pasta(&self) -> &Path {
        self.ponte.as_ref().map_or(&self.navegador.pasta, |p| &p.pasta.0)
    }

    fn valores(&self) -> [std::ffi::OsString; 5] {
        let f = &self.navegador.ficha;
        [
            self.navegador.programa.clone().into(),
            serde_json::Value::from(f.args.clone()).to_string().into(),
            f.protocolo.clone().into(),
            f.versao.clone().into(),
            self.perfil.0.clone().into(),
        ]
    }
}

/// Só quem pediu recebe as variáveis; os outros não as veem nem pela ficha, nem pelo ambiente do app. `home`: o
/// `home_env` da ficha do navegador instalado, para tirá-lo de quem não pediu.
pub(super) fn ambiente(cmd: &mut Command, n: Option<&Emprestado>, plugin: &Ficha, home: Option<&str>) {
    // como no outro app: o que a ficha do plugin declara vale mais
    let declarada = |k: &str| plugin.ambiente.keys().any(|d| d.eq_ignore_ascii_case(k));
    match n {
        Some(n) => {
            cmd.envs(VARIAVEIS.into_iter().zip(n.valores()));
            let k = &n.navegador.ficha.home_env;
            if !k.is_empty() && !declarada(k) {
                cmd.env(k, n.pasta());
            }
        }
        None => {
            for v in VARIAVEIS {
                cmd.env_remove(v);
            }
            if let Some(k) = home.filter(|k| !k.is_empty() && !declarada(k)) {
                cmd.env_remove(k);
            }
        }
    }
}

impl Plugins {
    fn pasta_do_navegador(&self) -> PathBuf {
        self.raiz.join("navegador")
    }

    pub fn navegador(&self) -> Situacao {
        let pasta = self.pasta_do_navegador();
        if !pasta.exists() {
            return Situacao::Nenhum;
        }
        let lida = std::fs::read_to_string(pasta.join(FICHA))
            .ok()
            .and_then(|t| FichaNavegador::ler(&t).ok());
        let Some(ficha) = lida else {
            return Situacao::Ausente(String::new());
        };
        if let Some(d) = self.bloqueios().navegador(&pasta, &ficha) {
            return Situacao::Bloqueado(ficha.nome, d.frase());
        }
        // o plugin roda noutra pasta: um caminho relativo não serviria
        let achado = ficha.programa().and_then(|p| {
            let pasta = std::path::absolute(&pasta).ok()?;
            // parte por parte: as barras saem as do sistema
            let programa: PathBuf = pasta.components().chain(Path::new(p).components()).collect();
            programa.is_file().then_some((pasta, programa))
        });
        match achado {
            Some((pasta, programa)) => Situacao::Pronto(Navegador { ficha, pasta, programa }),
            None => Situacao::Ausente(ficha.nome),
        }
    }

    /// Se dá para abrir este plugin: quem pede navegador só abre com um.
    pub(super) fn tem_navegador_para(&self, f: &Ficha) -> Result<(), ErroRodar> {
        if !f.navegador || matches!(self.navegador(), Situacao::Pronto(_)) {
            Ok(())
        } else {
            Err(ErroRodar::SemNavegador(f.nome.clone()))
        }
    }

    /// Espera a vez e empresta o navegador, com um perfil vazio. `None`: o plugin não pede navegador.
    pub(super) fn emprestar(
        &self,
        f: &Ficha,
        prazo: Duration,
        cancelar: &AtomicBool,
    ) -> Result<Option<Emprestado>, ErroRodar> {
        if !f.navegador {
            return Ok(None);
        }
        self.tem_navegador_para(f)?;
        let vez = Vez::esperar(&self.raiz, self.estado().navegadores, prazo, cancelar)?;
        // a pessoa pode ter trocado ou tirado enquanto este esperava
        let Situacao::Pronto(navegador) = self.navegador() else {
            return Err(ErroRodar::SemNavegador(f.nome.clone()));
        };
        let falha = |e: std::io::Error| ErroRodar::Falhou(e.to_string());
        let perfis = std::path::absolute(self.raiz.join("tmp/navegador")).map_err(falha)?;
        varrer(&perfis);
        let ponte = match navegador.ficha.subpasta() {
            Ok(Some(nome)) => {
                let alvo = navegador.programa.parent().unwrap_or(&navegador.pasta);
                Some(Ponte::montar(&perfis, &nome, alvo).map_err(falha)?)
            }
            Ok(None) => None,
            Err(e) => return Err(ErroRodar::Falhou(e)),
        };
        Ok(Some(Emprestado {
            navegador,
            ponte,
            perfil: Bancada::em(&perfis).map_err(falha)?,
            _vez: vez,
        }))
    }

    /// O `home_env` da ficha instalada, lido direto do arquivo (barato: vale para todo plugin que roda).
    pub(super) fn home_env_instalado(&self) -> Option<String> {
        let t = std::fs::read_to_string(self.ficha_do_navegador()).ok()?;
        let v: serde_json::Value = serde_json::from_str(&t).ok()?;
        v.get("home_env")?.as_str().map(str::to_owned)
    }

    /// Grava `home_env` e `home_layout` na ficha instalada; vazio tira o campo. O resto da ficha fica como está.
    pub fn gravar_compat_do_navegador(&self, home_env: &str, home_layout: &str) -> Result<FichaNavegador, ErroPlugin> {
        self.navegador_livre()?;
        let (home_env, home_layout) = (home_env.trim(), home_layout.trim());
        let caminho = self.ficha_do_navegador();
        let texto = std::fs::read_to_string(&caminho).map_err(pacote)?;
        let mut v: serde_json::Value = serde_json::from_str(&texto).map_err(pacote)?;
        let Some(o) = v.as_object_mut() else {
            return Err(pacote(i18n::tr!("isto não é um pacote de navegador")));
        };
        for (k, x) in [("home_env", home_env), ("home_layout", home_layout)] {
            if x.is_empty() {
                o.remove(k);
            } else {
                o.insert(k.to_owned(), x.into());
            }
        }
        let novo = serde_json::to_string_pretty(&v).map_err(pacote)?;
        let ficha = FichaNavegador::ler(&novo).map_err(pacote)?;
        if let Some(d) = self.bloqueios().navegador(&self.pasta_do_navegador(), &ficha) {
            return Err(ErroPlugin::Recusado {
                plugin: ficha.nome,
                motivo: d.frase(),
            });
        }
        std::fs::write(&caminho, novo + "\n").map_err(pacote)?;
        Ok(ficha)
    }

    /// Lê a ficha de um pacote de navegador e confere tudo, sem instalar.
    pub fn espiar_navegador(&self, de: &Path) -> Result<FichaNavegador, ErroPlugin> {
        let b = Bancada::em(&self.raiz.join("tmp/pacote")).map_err(pacote)?;
        self.preparar_navegador(de, &b.0)
    }

    fn preparar_navegador(&self, de: &Path, tmp: &Path) -> Result<FichaNavegador, ErroPlugin> {
        let ficha = preparar(de, tmp)?;
        match self.bloqueios().navegador(tmp, &ficha) {
            Some(d) => Err(ErroPlugin::Recusado {
                plugin: ficha.nome,
                motivo: d.frase(),
            }),
            None => Ok(ficha),
        }
    }

    /// Instala o navegador a partir de um `.zip`, de uma pasta ou do `browser.json` dela. Troca o que houver.
    pub fn instalar_navegador(&self, de: &Path) -> Result<FichaNavegador, ErroPlugin> {
        self.navegador_livre()?;
        let b = Bancada::em(&self.raiz.join("tmp/pacote")).map_err(pacote)?;
        let ficha = self.preparar_navegador(de, &b.0)?;
        super::trocar(&b.0, &self.pasta_do_navegador(), &self.raiz.join(".navegador-velho")).map_err(pacote)?;
        Ok(ficha)
    }

    /// O `browser.json` instalado, para a pessoa abrir num editor.
    pub fn ficha_do_navegador(&self) -> PathBuf {
        self.pasta_do_navegador().join(FICHA)
    }

    /// Os programas que podem ser o do navegador instalado, o mais provável primeiro.
    pub fn programas_do_navegador(&self) -> Vec<String> {
        gerada::candidatos(&self.pasta_do_navegador())
    }

    /// Troca o programa de uma ficha gerada pelo app. Uma ficha que veio no pacote não é tocada.
    pub fn trocar_programa_do_navegador(&self, programa: &str) -> Result<FichaNavegador, ErroPlugin> {
        self.navegador_livre()?;
        let pasta = self.pasta_do_navegador();
        let atual = std::fs::read_to_string(pasta.join(FICHA))
            .map_err(pacote)
            .and_then(|t| FichaNavegador::ler(&t).map_err(pacote))?;
        if !atual.gerada {
            return Err(pacote(i18n::tr!("a ficha veio no pacote; edite-a você mesmo")));
        }
        if !gerada::candidatos(&pasta).iter().any(|c| c == programa) {
            return Err(pacote(i18n::tr!("o programa do navegador não está no pacote")));
        }
        let nova = gerada::montar(&pasta, atual.id, atual.nome, programa).map_err(pacote)?;
        if let Some(d) = self.bloqueios().navegador(&pasta, &nova) {
            return Err(ErroPlugin::Recusado {
                plugin: nova.nome,
                motivo: d.frase(),
            });
        }
        gerada::gravar(&pasta, &nova).map_err(pacote)?;
        Ok(nova)
    }

    pub fn remover_navegador(&self) -> Result<(), ErroPlugin> {
        self.navegador_livre()?;
        std::fs::remove_dir_all(self.pasta_do_navegador()).map_err(pacote)
    }

    fn navegador_livre(&self) -> Result<(), ErroPlugin> {
        if EM_USO.trava().get(&self.raiz).is_some_and(|n| *n > 0) {
            return Err(pacote(i18n::tr!(
                "um plugin está usando o navegador agora; tente quando ele terminar"
            )));
        }
        Ok(())
    }
}

fn preparar(de: &Path, tmp: &Path) -> Result<FichaNavegador, ErroPlugin> {
    if de.is_dir() {
        copiar(de, tmp)?;
    } else if de.file_name().is_some_and(|n| n == FICHA) {
        copiar(de.parent().unwrap_or(Path::new(".")), tmp)?;
    } else {
        let f = std::fs::File::open(de).map_err(pacote)?;
        if f.metadata().map_err(pacote)?.len() > NAV_MAX_BYTES {
            return Err(pacote(i18n::tr!("o pacote é grande demais")));
        }
        zip::ZipArchive::new(&f).map_err(|_| pacote(i18n::tr!("isto não é um pacote de navegador")))?;
        extrair(f, tmp, (NAV_MAX_ARQUIVOS, NAV_MAX_BYTES))?;
    }
    // sem ficha, o app monta uma pelo conteúdo e a grava junto, para ela valer igual nas próximas vezes
    if !tmp.join(FICHA).exists() {
        let nome = if de.is_dir() { de.file_name() } else { de.file_stem() };
        let nome = nome.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let programa = gerada::candidatos(tmp).into_iter().next().ok_or_else(|| {
            pacote(i18n::tr!(
                "isto não é um pacote de navegador: não tem browser.json nem um programa para abrir"
            ))
        })?;
        let f = gerada::montar(tmp, gerada::id_de(&nome), gerada::nome_de(&nome), &programa).map_err(pacote)?;
        gerada::gravar(tmp, &f).map_err(pacote)?;
    }
    let json = std::fs::read_to_string(tmp.join(FICHA)).map_err(pacote)?;
    let ficha = FichaNavegador::ler(&json).map_err(pacote)?;
    let Some(programa) = ficha.programa() else {
        return Err(pacote(i18n::trf!(
            "{plugin} não tem versão para este computador",
            plugin = ficha.nome
        )));
    };
    let programa = tmp.join(programa);
    if !programa.is_file() {
        return Err(pacote(i18n::tr!("o programa do navegador não está no pacote")));
    }
    if !super::soma_confere(&programa, ficha.sha256.as_ref()).map_err(pacote)? {
        return Err(pacote(i18n::tr!(
            "o programa do navegador não confere com a ficha (SHA-256)"
        )));
    }
    super::executavel(&programa);
    Ok(ficha)
}

/// Copia uma pasta com os mesmos limites de um pacote; um atalho lá dentro poderia apontar para fora.
fn copiar(de: &Path, para: &Path) -> Result<(), ErroPlugin> {
    let (mut arquivos, mut bytes) = (0, 0);
    let mut faltam = vec![(de.to_owned(), para.to_owned())];
    while let Some((de, para)) = faltam.pop() {
        std::fs::create_dir_all(&para).map_err(pacote)?;
        for e in std::fs::read_dir(&de).map_err(pacote)? {
            let e = e.map_err(pacote)?;
            let tipo = e.file_type().map_err(pacote)?;
            let alvo = para.join(e.file_name());
            arquivos += 1;
            if arquivos > NAV_MAX_ARQUIVOS {
                return Err(pacote(i18n::tr!("o pacote tem arquivos demais")));
            }
            if tipo.is_dir() {
                faltam.push((e.path(), alvo));
            } else if tipo.is_file() {
                bytes += e.metadata().map_err(pacote)?.len();
                if bytes > NAV_MAX_BYTES {
                    return Err(pacote(i18n::tr!("o pacote é grande demais")));
                }
                std::fs::copy(e.path(), &alvo).map_err(pacote)?;
            } else {
                return Err(pacote(i18n::tr!("o pacote tem um caminho que sai da pasta dele")));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "navegador_testes.rs"]
mod testes;
