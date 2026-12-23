//! R8: migração dos apps antigos (Dopamine, Nicotine+, o Audiophile em Python) para este.
//!
//! Princípios (ver `docs/R8.md`):
//! - nada dos apps antigos é alterado pela importação;
//! - `simular` roda exatamente o mesmo código de `aplicar`, mas numa cópia temporária do perfil, que é
//!   jogada fora no fim: o que a simulação mostra é o que a aplicação faz;
//! - antes de aplicar, o perfil (configuração, credenciais, banco, sessão) vai para um ponto de volta em
//!   `<dados>/migracao/<data>/`, e `desfazer` devolve tudo como era;
//! - cada coisa de cada origem aparece no relatório (importada, juntada, já tinha, absorvida, descartada
//!   ou falhou), e segredos nunca aparecem nele.

pub mod dopamine;
pub mod hub;
pub mod nicotine;
pub mod pyval;
pub mod relatorio;
pub mod troca;

use std::path::{Path, PathBuf};

use core_store::Banco;
use serde::{Deserialize, Serialize};

use crate::Locais;
use crate::config::Config;
use crate::credenciais::{Cofre, Credenciais, Forma};
pub use relatorio::{Estado, Item, OrigemAchada, Relatorio};

/// Onde cada app antigo guarda as coisas. `None`: não achado.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Origens {
    /// `%APPDATA%\Dopamine` (com `Dopamine.db`)
    pub dopamine: Option<PathBuf>,
    /// `~\Music\Dopamine` (playlists e o backup das notas)
    pub dopamine_musica: Option<PathBuf>,
    /// `%APPDATA%\nicotine` (com `config\config`)
    pub nicotine: Option<PathBuf>,
    /// `%LOCALAPPDATA%\Audiophile\hub` (com `hub.sqlite3`)
    pub hub: Option<PathBuf>,
    /// a pasta pessoal, onde o conversor antigo guarda `.audio_converter_*.json`
    pub conversor: Option<PathBuf>,
}

fn se_tem(dir: PathBuf, arquivo: &str) -> Option<PathBuf> {
    dir.join(arquivo).is_file().then_some(dir)
}

impl Origens {
    /// Os lugares de sempre no Windows.
    pub fn achar() -> Self {
        let roaming = dirs::config_dir().unwrap_or_default();
        let local = dirs::data_local_dir().unwrap_or_default();
        let casa = dirs::home_dir().unwrap_or_default();
        let musica = dirs::audio_dir().unwrap_or_else(|| casa.join("Music"));
        Self {
            dopamine: se_tem(roaming.join("Dopamine"), "Dopamine.db"),
            dopamine_musica: Some(musica.join("Dopamine")).filter(|d| d.is_dir()),
            nicotine: se_tem(roaming.join("nicotine"), "config/config"),
            hub: se_tem(local.join("Audiophile").join("hub"), "hub.sqlite3"),
            conversor: se_tem(casa, ".audio_converter_gui_settings.json"),
        }
    }

    /// Tudo dentro de uma pasta (testes): `Dopamine`, `Musica-Dopamine`, `nicotine`, `hub`, `casa`.
    pub fn em(raiz: &Path) -> Self {
        Self {
            dopamine: se_tem(raiz.join("Dopamine"), "Dopamine.db"),
            dopamine_musica: Some(raiz.join("Musica-Dopamine")).filter(|d| d.is_dir()),
            nicotine: se_tem(raiz.join("nicotine"), "config/config"),
            hub: se_tem(raiz.join("hub"), "hub.sqlite3"),
            conversor: se_tem(raiz.join("casa"), ".audio_converter_gui_settings.json"),
        }
    }

    pub fn alguma(&self) -> bool {
        self.dopamine.is_some() || self.nicotine.is_some() || self.hub.is_some() || self.conversor.is_some()
    }
}

/// O perfil do app novo que recebe a migração.
pub struct Alvo<'a> {
    pub locais: &'a Locais,
    pub config: Config,
    pub cred: Credenciais,
    pub banco: Banco,
    /// segundos Unix
    pub agora: i64,
    pub rel: Relatorio,
}

impl Alvo<'_> {
    /// Já trouxe esta parte desta origem? Se sim, anota no relatório e devolve `true`.
    pub fn ja_trouxe(&mut self, origem: &str, area: &str, nome: &str) -> bool {
        match self.banco.migracao_feita(origem, area) {
            Ok(Some(m)) => {
                let quando = jiff::Timestamp::from_second(m.quando)
                    .map(|t| {
                        t.to_zoned_datetime(jiff::tz::TimeZone::system())
                            .strftime("%d/%m/%Y %H:%M")
                            .to_string()
                    })
                    .unwrap_or_default();
                self.rel.item(
                    origem,
                    area,
                    nome,
                    Estado::JaTinha,
                    i18n::trf!("já trazido em {quando} ({resumo})", quando = quando, resumo = m.resumo),
                );
                true
            }
            _ => false,
        }
    }

    pub fn marcar(&mut self, origem: &str, area: &str, resumo: &str) {
        if let Err(e) = self.banco.marcar_migracao(origem, area, self.agora, resumo) {
            self.rel.item(origem, area, area, Estado::Falhou, e.to_string());
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ErroMigracao {
    #[error("nenhum app antigo encontrado")]
    SemOrigens,
    #[error("nenhum ponto de volta em {0}")]
    SemPonto(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Banco(#[from] core_store::Erro),
    #[error(transparent)]
    Config(#[from] crate::config::ErroConfig),
}

type Res<T> = Result<T, ErroMigracao>;

fn agora_s() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// O que cada origem tem, para a primeira tela (sem importar nada).
pub fn descrever(o: &Origens) -> Vec<OrigemAchada> {
    let mut v = Vec::new();
    if let Some(d) = &o.dopamine {
        v.push(OrigemAchada {
            origem: "dopamine".into(),
            onde: d.display().to_string(),
            resumo: dopamine::resumo(d),
        });
    }
    if let Some(d) = &o.nicotine {
        v.push(OrigemAchada {
            origem: "nicotine".into(),
            onde: d.display().to_string(),
            resumo: nicotine::resumo(d),
        });
    }
    if o.hub.is_some() || o.conversor.is_some() {
        let onde = o
            .hub
            .iter()
            .chain(o.conversor.iter())
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(" + ");
        v.push(OrigemAchada {
            origem: "audiophile".into(),
            onde,
            resumo: hub::resumo(o),
        });
    }
    v
}

/// Roda todos os importadores sobre o perfil em `locais` (que é gravado no fim).
fn aplicar_em(locais: &Locais, o: &Origens, simulacao: bool) -> Res<Relatorio> {
    let config = if locais.config.is_file() {
        Config::ler(&locais.config)?
    } else {
        Config::default()
    };
    std::fs::create_dir_all(&locais.dados)?;
    let mut a = Alvo {
        locais,
        config,
        cred: locais.cofre().ler()?,
        banco: Banco::abrir(&locais.banco())?,
        agora: agora_s(),
        rel: Relatorio {
            quando: agora_s(),
            simulacao,
            origens: descrever(o),
            ..Default::default()
        },
    };
    if let Some(d) = &o.dopamine {
        dopamine::importar(d, o.dopamine_musica.as_deref(), &mut a);
    }
    if let Some(d) = &o.nicotine {
        nicotine::importar(d, &mut a);
    }
    if o.hub.is_some() || o.conversor.is_some() {
        hub::importar(o, &mut a);
    }
    a.config.gravar(&locais.config)?;
    locais.cofre().mudar(|c| *c = a.cred)?;
    Ok(a.rel)
}

/// Arquivos do perfil que o ponto de volta guarda (além do banco), relativos à pasta de dados.
const ARQUIVOS_DADOS: &[&str] = &["credenciais.toml", "sessao.json", "playlists.json"];

fn copiar_perfil(locais: &Locais, destino: &Path) -> Res<Vec<ArquivoGuardado>> {
    std::fs::create_dir_all(destino)?;
    let mut v = Vec::new();
    let existia = locais.config.is_file();
    if existia {
        std::fs::copy(&locais.config, destino.join("config.toml"))?;
    }
    v.push(ArquivoGuardado {
        nome: "config.toml".into(),
        original: locais.config.display().to_string(),
        existia,
    });
    for n in ARQUIVOS_DADOS {
        let p = locais.dados.join(n);
        let existia = p.is_file();
        if existia {
            std::fs::copy(&p, destino.join(n))?;
        }
        v.push(ArquivoGuardado {
            nome: (*n).into(),
            original: p.display().to_string(),
            existia,
        });
    }
    let banco = locais.banco();
    let existia = banco.is_file();
    if existia {
        core_store::migracao::copiar_banco(&banco, &destino.join("biblioteca.db"))?;
    }
    v.push(ArquivoGuardado {
        nome: "biblioteca.db".into(),
        original: banco.display().to_string(),
        existia,
    });
    Ok(v)
}

/// Lê tudo, aplica numa cópia temporária do perfil e devolve o relatório. Nada do perfil real muda.
pub fn simular(locais: &Locais, o: &Origens) -> Res<Relatorio> {
    if !o.alguma() {
        return Err(ErroMigracao::SemOrigens);
    }
    let tmp = std::env::temp_dir().join(format!("audiophile-simulacao-{}-{}", std::process::id(), agora_s()));
    let _ = std::fs::remove_dir_all(&tmp);
    let copia = tmp.join("perfil");
    copiar_perfil(locais, &copia)?;
    let locais_copia = Locais::em(&copia);
    let r = aplicar_em(&locais_copia, o, true);
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

/// Um arquivo do perfil guardado no ponto de volta.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArquivoGuardado {
    pub nome: String,
    /// onde ele mora no perfil
    pub original: String,
    /// se existia antes da migração (se não, `desfazer` apaga)
    pub existia: bool,
}

/// O que o ponto de volta sabe para desfazer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Ponto {
    pub quando: i64,
    pub arquivos: Vec<ArquivoGuardado>,
    /// mudanças fora do perfil (troca de conta, início com o Windows), da R8.6
    #[serde(default)]
    pub externos: Vec<serde_json::Value>,
}

pub fn pasta_pontos(locais: &Locais) -> PathBuf {
    locais.dados.join("migracao")
}

/// Os pontos de volta guardam uma cópia das credenciais de quando foram feitos: ela segue o arquivo de verdade, e
/// não fica em texto ao lado dele.
pub(crate) fn cifrar_pontos(locais: &Locais) {
    if !matches!(locais.cofre().forma(), Ok(Some(Forma::Cifrado))) {
        return;
    }
    for p in pontos(locais) {
        if let Err(e) = Cofre::novo(p.join("credenciais.toml"), true).migrar() {
            tracing::warn!("credenciais de um ponto de volta: {e}");
        }
    }
}

/// Pontos de volta, do mais novo ao mais velho.
pub fn pontos(locais: &Locais) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(pasta_pontos(locais))
        .map(|r| {
            r.flatten()
                .map(|e| e.path())
                .filter(|p| p.join("ponto.json").is_file())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v.reverse();
    v
}

/// Uma pasta nova para um ponto de volta (hora local; dois no mesmo segundo não colidem).
fn novo_ponto(locais: &Locais) -> PathBuf {
    let nome = jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .strftime("%Y-%m-%d_%H%M%S")
        .to_string();
    let mut dir = pasta_pontos(locais).join(&nome);
    let mut n = 2;
    while dir.exists() || PathBuf::from(format!("{}-desfeito", dir.display())).exists() {
        dir = pasta_pontos(locais).join(format!("{nome}-{n}"));
        n += 1;
    }
    dir
}

fn gravar_ponto(dir: &Path, p: &Ponto) -> Res<()> {
    std::fs::write(dir.join("ponto.json"), serde_json::to_vec_pretty(p).unwrap_or_default())?;
    Ok(())
}

fn gravar_relatorio(dir: &Path, r: &Relatorio) -> Res<()> {
    std::fs::write(
        dir.join("relatorio.json"),
        serde_json::to_vec_pretty(r).unwrap_or_default(),
    )?;
    std::fs::write(dir.join("relatorio.txt"), r.texto())?;
    Ok(())
}

/// Guarda o perfil num ponto de volta, aplica a migração no perfil real e grava o relatório no ponto.
/// O app precisa estar fechado (ou recarregar tudo depois).
pub fn aplicar(locais: &Locais, o: &Origens) -> Res<Relatorio> {
    if !o.alguma() {
        return Err(ErroMigracao::SemOrigens);
    }
    let dir = novo_ponto(locais);
    let arquivos = copiar_perfil(locais, &dir)?;
    gravar_ponto(
        &dir,
        &Ponto {
            quando: agora_s(),
            arquivos,
            externos: Vec::new(),
        },
    )?;
    let mut r = aplicar_em(locais, o, false)?;
    r.ponto = dir.display().to_string();
    gravar_relatorio(&dir, &r)?;
    Ok(r)
}

/// R8.6: a troca fora do perfil (conta do Soulseek, iniciar com o Windows, "Abrir com"), com ponto de
/// volta próprio. `exe` é o `audiophile-desktop.exe` que fica no lugar dos antigos.
pub fn trocar(
    locais: &Locais,
    o: &Origens,
    exe: &Path,
    reg: &mut dyn troca::Registro,
    simular: bool,
) -> Res<Relatorio> {
    // com o padrão no lugar do que não se leu, o `gravar` do fim apagaria todas as configurações
    let mut cfg = Config::ler(&locais.config)?;
    let cred = locais.cofre().ler()?;
    let tem_usuario = !cfg.soulseek.usuario.is_empty() && !cred.soulseek.senha.is_empty();
    let mut r = Relatorio {
        quando: agora_s(),
        simulacao: simular,
        origens: descrever(o),
        ..Default::default()
    };
    if simular {
        let mut c = cfg.soulseek.conectar_ao_iniciar;
        troca::trocar(o.nicotine.as_deref(), exe, reg, &mut c, tem_usuario, true, &mut r);
        return Ok(r);
    }
    let dir = novo_ponto(locais);
    let arquivos = copiar_perfil(locais, &dir)?;
    let mut ponto = Ponto {
        quando: agora_s(),
        arquivos,
        externos: Vec::new(),
    };
    gravar_ponto(&dir, &ponto)?;
    let antes = cfg.soulseek.conectar_ao_iniciar;
    let ext = troca::trocar(
        o.nicotine.as_deref(),
        exe,
        reg,
        &mut cfg.soulseek.conectar_ao_iniciar,
        tem_usuario,
        false,
        &mut r,
    );
    if cfg.soulseek.conectar_ao_iniciar != antes {
        cfg.gravar(&locais.config)?;
    }
    ponto.externos = ext.iter().filter_map(|e| serde_json::to_value(e).ok()).collect();
    gravar_ponto(&dir, &ponto)?;
    r.ponto = dir.display().to_string();
    gravar_relatorio(&dir, &r)?;
    Ok(r)
}

/// Devolve o perfil ao que era no ponto de volta (o mais novo, se nenhum for dado), e desfaz as mudanças
/// fora do perfil no registro de verdade. O app precisa estar fechado. O ponto fica guardado (renomeado
/// com `-desfeito`), para nada se perder.
pub fn desfazer(locais: &Locais, ponto: Option<&Path>) -> Res<PathBuf> {
    desfazer_com(locais, ponto, &mut troca::RegistroWindows)
}

pub fn desfazer_com(locais: &Locais, ponto: Option<&Path>, reg: &mut dyn troca::Registro) -> Res<PathBuf> {
    let dir = match ponto {
        Some(p) => p.to_path_buf(),
        None => pontos(locais)
            .into_iter()
            .find(|p| !p.to_string_lossy().ends_with("-desfeito"))
            .ok_or_else(|| ErroMigracao::SemPonto(pasta_pontos(locais).display().to_string()))?,
    };
    let p: Ponto = std::fs::read(dir.join("ponto.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or_else(|| ErroMigracao::SemPonto(dir.display().to_string()))?;
    let ext: Vec<troca::Externo> = p
        .externos
        .iter()
        .filter_map(|v| serde_json::from_value(v.clone()).ok())
        .collect();
    let falhas = troca::desfazer_externos(&ext, reg);
    for a in &p.arquivos {
        let original = PathBuf::from(&a.original);
        if a.nome == "biblioteca.db" {
            for ext in ["db-wal", "db-shm"] {
                let _ = std::fs::remove_file(original.with_extension(ext));
            }
        }
        if a.existia {
            std::fs::copy(dir.join(&a.nome), &original)?;
        } else if original.is_file() {
            std::fs::remove_file(&original)?;
        }
    }
    if !falhas.is_empty() {
        std::fs::write(dir.join("desfazer-falhas.txt"), falhas.join("\n"))?;
    }
    let desfeito = PathBuf::from(format!("{}-desfeito", dir.display()));
    std::fs::rename(&dir, &desfeito)?;
    Ok(desfeito)
}

#[cfg(test)]
mod testes;
