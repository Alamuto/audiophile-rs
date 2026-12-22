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
        Ok(f)
    }

    /// O programa deste computador, relativo à pasta do pacote.
    pub fn programa(&self) -> Option<&str> {
        self.executavel.get(plataforma()).map(String::as_str)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Navegador {
    pub ficha: FichaNavegador,
    pasta: PathBuf,
    programa: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Default)]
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
        let mut m = EM_USO.lock().unwrap();
        while m.get(raiz).is_some_and(|n| *n >= limite.max(1)) {
            if cancelar.load(Ordering::Relaxed) {
                return Err(ErroRodar::Cancelado);
            }
            if Instant::now() >= ate {
                return Err(ErroRodar::Falhou(
                    i18n::tr!("o navegador dos plugins estava ocupado com outro pedido").to_owned(),
                ));
            }
            m = VAGOU.wait_timeout(m, Duration::from_millis(200)).unwrap().0;
        }
        *m.entry(raiz.to_owned()).or_default() += 1;
        Ok(Vez(raiz.to_owned()))
    }
}

impl Drop for Vez {
    fn drop(&mut self) {
        let mut m = EM_USO.lock().unwrap();
        if let Some(n) = m.get_mut(&self.0) {
            *n -= 1;
        }
        VAGOU.notify_all();
    }
}

/// O navegador na mão de um plugin, só nesta execução: ao soltar, o perfil some e a vez passa adiante.
pub(super) struct Emprestado {
    navegador: Navegador,
    // nesta ordem: o próximo só entra depois de o perfil sumir
    perfil: Bancada,
    _vez: Vez,
}

impl Emprestado {
    pub(super) fn pasta(&self) -> &Path {
        &self.navegador.pasta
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

/// Só quem pediu recebe as variáveis; os outros não as veem nem pela ficha, nem pelo ambiente do app.
pub(super) fn ambiente(cmd: &mut Command, n: Option<&Emprestado>) {
    match n {
        Some(n) => {
            cmd.envs(VARIAVEIS.into_iter().zip(n.valores()));
        }
        None => {
            for v in VARIAVEIS {
                cmd.env_remove(v);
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
        Ok(Some(Emprestado {
            navegador,
            perfil: Bancada::em(&perfis).map_err(falha)?,
            _vez: vez,
        }))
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
        if EM_USO.lock().unwrap().get(&self.raiz).is_some_and(|n| *n > 0) {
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
