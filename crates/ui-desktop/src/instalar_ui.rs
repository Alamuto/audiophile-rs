//! R8.8: instalar neste PC, desinstalar e atualizar.
//!
//! - `--instalar [--esperar PID]`: copia os executáveis que estão ao lado deste para
//!   `%LOCALAPPDATA%\Programs\Audiophile` (ou onde já estava instalado), registra o desinstalar, cria o
//!   atalho do Menu Iniciar e abre o app instalado.
//! - `--desinstalar`: pergunta, copia este exe para a pasta temporária e roda a cópia com
//!   `--desinstalar-fim PASTA --esperar PID` (um exe não apaga a si mesmo).
//! - Atualizar: baixa o pacote (conferido pelo SHA-256), extrai e roda o exe novo com `--instalar`.
//!
//! Testes de ponta a ponta sem tocar no Windows de verdade, só no build com a feature `bancada` (nunca no pacote
//! publicado): `--registro-falso ARQ.json`, `--pasta-instalar DIR`, `--atalho ARQ.lnk` (repassados de um passo para o
//! outro) e `--sem-perguntar`. O caminho do pacote até a pasta instalada é testado em `engine::atualizacoes`.

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::path::{Path, PathBuf};

use engine::atualizacoes::{self as at, Estado};
use engine::instalar as inst;
use engine::migracao::troca::{Registro, RegistroWindows};
use gpui_kit::Context;

use crate::app::Casca;

/// Os desvios de teste vindos da linha de comando.
#[cfg(feature = "bancada")]
mod teste {
    use std::path::PathBuf;

    pub const REGISTRO: &str = "--registro-falso";
    pub const PASTA: &str = "--pasta-instalar";
    pub const ATALHO: &str = "--atalho";

    pub fn registro() -> Option<PathBuf> {
        crate::arg(REGISTRO).map(Into::into)
    }

    pub fn pasta() -> Option<PathBuf> {
        crate::arg(PASTA).map(Into::into)
    }

    pub fn atalho() -> Option<PathBuf> {
        crate::arg(ATALHO).map(Into::into)
    }

    /// Sem caixas de mensagem, só com o registro de mentira.
    pub fn sem_perguntar() -> bool {
        registro().is_some() && crate::tem("--sem-perguntar")
    }

    /// Os argumentos para repassar a um passo seguinte.
    pub fn args() -> Vec<String> {
        let mut a: Vec<String> = [(REGISTRO, registro()), (PASTA, pasta()), (ATALHO, atalho())]
            .into_iter()
            .filter_map(|(k, v)| Some([k.to_string(), v?.display().to_string()]))
            .flatten()
            .collect();
        if sem_perguntar() {
            a.push("--sem-perguntar".into());
        }
        a
    }
}

/// O programa publicado não tem desvio nenhum.
#[cfg(not(feature = "bancada"))]
mod teste {
    use std::path::PathBuf;

    pub fn registro() -> Option<PathBuf> {
        None
    }

    pub fn pasta() -> Option<PathBuf> {
        None
    }

    pub fn atalho() -> Option<PathBuf> {
        None
    }

    pub fn sem_perguntar() -> bool {
        false
    }

    pub fn args() -> Vec<String> {
        Vec::new()
    }
}

/// Há desvio de teste (o registro de mentira): instalar vale até no modo portátil.
pub fn em_teste() -> bool {
    teste::registro().is_some()
}

pub fn registro() -> Box<dyn Registro> {
    match teste::registro() {
        Some(r) => Box::new(inst::RegistroArquivo::abrir(&r)),
        None => Box::new(RegistroWindows),
    }
}

/// Para onde instalar: o desvio de teste, onde já está instalado, ou o padrão.
pub fn pasta_alvo(reg: &dyn Registro) -> PathBuf {
    teste::pasta()
        .or_else(|| inst::instalado_em(reg))
        .unwrap_or_else(inst::pasta_padrao)
}

fn atalho_alvo() -> Option<PathBuf> {
    teste::atalho().or_else(inst::atalho_padrao)
}

/// Onde está instalado, se este exe roda de lá.
pub fn rodando_instalado() -> Option<PathBuf> {
    let reg = registro();
    let pasta = inst::instalado_em(reg.as_ref())?;
    let exe = std::env::current_exe().ok()?;
    inst::roda_de(&exe, &pasta).then_some(pasta)
}

/// Uma caixa de mensagem do Windows (antes de haver janela). `pergunta`: Sim/Não, devolve o Sim.
pub fn mensagem(texto: &str, erro: bool, pergunta: bool) -> bool {
    // testes de ponta a ponta: sem caixa (só com o registro de mentira), o texto vai para o registro
    if teste::sem_perguntar() {
        tracing::info!(texto, "mensagem");
        eprintln!("{texto}");
        return true;
    }
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{
            IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO, MessageBoxW,
        };
        use windows::core::HSTRING;
        let estilo = if pergunta {
            MB_YESNO | MB_ICONQUESTION
        } else if erro {
            MB_OK | MB_ICONERROR
        } else {
            MB_OK | MB_ICONINFORMATION
        };
        MessageBoxW(None, &HSTRING::from(texto), &HSTRING::from("Audiophile"), estilo) == IDYES
    }
    #[cfg(not(windows))]
    {
        let _ = erro;
        eprintln!("{texto}");
        !pergunta
    }
}

/// O atalho `.lnk` do Menu Iniciar (IShellLinkW).
#[cfg(windows)]
fn criar_atalho(lnk: &Path, alvo: &Path) -> Result<(), String> {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{HSTRING, Interface};
    if let Some(p) = lnk.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        l.SetPath(&HSTRING::from(alvo.as_os_str())).map_err(|e| e.to_string())?;
        if let Some(p) = alvo.parent() {
            l.SetWorkingDirectory(&HSTRING::from(p.as_os_str()))
                .map_err(|e| e.to_string())?;
        }
        l.SetDescription(&HSTRING::from(tr!("Ouvir, organizar e baixar a sua música")))
            .map_err(|e| e.to_string())?;
        l.SetIconLocation(&HSTRING::from(alvo.as_os_str()), 0)
            .map_err(|e| e.to_string())?;
        let f: IPersistFile = l.cast().map_err(|e| e.to_string())?;
        f.Save(&HSTRING::from(lnk.as_os_str()), true)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn criar_atalho(_: &Path, _: &Path) -> Result<(), String> {
    Ok(())
}

fn esperar(pid: Option<u32>) {
    if let Some(pid) = pid {
        crate::sistema::esperar_processo(pid, 30_000);
    }
}

/// `--instalar`: instala os executáveis ao lado deste e abre o instalado. Nunca volta.
pub fn rodar_instalar(pid: Option<u32>, repassar: &[String]) -> ! {
    esperar(pid);
    let origem = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let mut reg = registro();
    let pasta = pasta_alvo(reg.as_ref());
    match inst::instalar(&origem, &pasta, reg.as_mut()) {
        Ok(f) => {
            if let Some(lnk) = atalho_alvo()
                && let Err(e) = criar_atalho(&lnk, &f.exe)
            {
                tracing::warn!(erro = %e, "atalho do Menu Iniciar");
            }
            let mut args: Vec<String> = repassar.to_vec();
            args.extend(teste::args());
            args.push("--instalado".into());
            if let Some(a) = &f.antes {
                args.push("--instalado-de".into());
                args.push(a.clone());
            }
            if let Err(e) = std::process::Command::new(&f.exe).args(&args).spawn() {
                mensagem(
                    &trf!(
                        "Instalado em {pasta}, mas não deu para abrir: {e}",
                        pasta = pasta.display().to_string(),
                        e = e
                    ),
                    true,
                    false,
                );
            }
            std::process::exit(0)
        }
        Err(e) => {
            mensagem(&trf!("Não deu para instalar: {e}", e = e), true, false);
            std::process::exit(1)
        }
    }
}

/// `--desinstalar` (o "Desinstalar" do Windows): pergunta e passa para uma cópia temporária.
pub fn rodar_desinstalar() -> ! {
    let reg = registro();
    let pasta = inst::instalado_em(reg.as_ref())
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(Path::to_path_buf))
        })
        .unwrap_or_default();
    if !mensagem(
        tr!(
            "Desinstalar o Audiophile deste computador?\n\nSua coleção, playlists, histórico e configurações ficam guardados; se instalar de novo, está tudo lá."
        ),
        false,
        true,
    ) {
        std::process::exit(0)
    }
    let temp = std::env::temp_dir().join(format!("audiophile-desinstalar-{}.exe", std::process::id()));
    let ok = std::env::current_exe().and_then(|e| std::fs::copy(e, &temp)).is_ok();
    let mut args = vec![
        "--desinstalar-fim".to_string(),
        pasta.display().to_string(),
        "--esperar".into(),
        std::process::id().to_string(),
    ];
    args.extend(teste::args());
    if !ok || std::process::Command::new(&temp).args(&args).spawn().is_err() {
        mensagem(
            tr!("Não deu para desinstalar (a pasta temporária não aceitou a cópia)."),
            true,
            false,
        );
        std::process::exit(1)
    }
    std::process::exit(0)
}

/// `--desinstalar-fim PASTA`: a cópia temporária tira tudo.
pub fn rodar_desinstalar_fim(pasta: &Path, pid: Option<u32>) -> ! {
    esperar(pid);
    let mut reg = registro();
    let atalho = atalho_alvo();
    let mut falhas = inst::desinstalar(pasta, reg.as_mut(), atalho.as_deref());
    if !em_teste()
        && let Err(e) = reg.apagar_chave(&format!(r"Software\Classes\AppUserModelId\{}", crate::sistema::AUMID))
    {
        falhas.push(e.to_string());
    }
    apagar_a_si_mesmo();
    if falhas.is_empty() {
        mensagem(
            tr!("O Audiophile foi desinstalado. Seus dados continuam guardados."),
            false,
            false,
        );
        std::process::exit(0)
    }
    mensagem(
        &trf!(
            "Desinstalado, com pendências (feche o app e tente de novo):\n{f}",
            f = falhas.join("\n")
        ),
        true,
        false,
    );
    std::process::exit(1)
}

/// A cópia temporária do desinstalador sai sozinha: um `cmd` escondido espera ela fechar e apaga.
fn apagar_a_si_mesmo() {
    let Ok(exe) = std::env::current_exe() else { return };
    if !exe
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with("audiophile-desinstalar-"))
    {
        return;
    }
    let mut c = std::process::Command::new("cmd");
    c.args(["/c", "ping", "-n", "4", "127.0.0.1", ">nul", "&", "del", "/f", "/q"])
        .arg(&exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let _ = c.spawn();
}

/// O estado das atualizações na tela.
#[derive(Debug, Clone, Default)]
pub enum Atualizacao {
    #[default]
    Nada,
    Procurando,
    Achou(Result<Estado, String>),
    Baixando,
    Falhou(String),
}

impl Casca {
    /// Procura numa thread de trabalho. `ao_abrir`: só avisa se houver versão nova.
    /// `baixar`: achando versão nova, já baixa (capturas e testes).
    pub fn atualizacoes_procurar(&mut self, ao_abrir: bool, baixar: bool, cx: &mut Context<Self>) {
        if matches!(self.atualizacao, Atualizacao::Procurando | Atualizacao::Baixando) {
            return;
        }
        let cfg = self.motor.config().atualizacoes.clone();
        if ao_abrir && (!cfg.verificar || cfg.endereco.trim().is_empty()) {
            return;
        }
        self.atualizacao = Atualizacao::Procurando;
        cx.notify();
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move { at::verificar(&cfg.endereco, cfg.pre_lancamentos) })
                .await;
            let _ = this.update(cx, |me, cx| {
                if let Ok(Estado::Nova(l)) = &r {
                    if ao_abrir {
                        me.notificar_versao(&l.versao.to_string());
                    }
                    me.avisar(
                        trf!("Versão {v} disponível: Configurações › Sistema", v = l.versao),
                        false,
                    );
                } else if ao_abrir {
                    // ao abrir, só a versão nova interessa; erro de rede fica no registro
                    if let Err(e) = &r {
                        tracing::info!(erro = %e, "atualizações");
                    }
                }
                let nova = matches!(r, Ok(Estado::Nova(_)));
                me.atualizacao = Atualizacao::Achou(r);
                if baixar && nova {
                    me.atualizacoes_baixar(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Baixa, confere, extrai e passa para o exe novo instalar (este fecha).
    pub fn atualizacoes_baixar(&mut self, cx: &mut Context<Self>) {
        let Atualizacao::Achou(Ok(Estado::Nova(l))) = &self.atualizacao else {
            return;
        };
        let Some(p) = l.pacote.clone() else {
            self.recusar(tr!("Esse lançamento não tem pacote para Windows; veja a página"));
            return;
        };
        if crate::sistema::PORTATIL.load(std::sync::atomic::Ordering::Relaxed) && !em_teste() {
            self.recusar(tr!("Não vale no modo portátil"));
            return;
        }
        let dados = self.motor.locais().dados.clone();
        self.atualizacao = Atualizacao::Baixando;
        cx.notify();
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move { at::trazer(&p, &dados) })
                .await;
            let _ = this.update(cx, |me, cx| match r {
                Ok(exe) => me.passar_para(&exe, cx),
                Err(e) => {
                    me.atualizacao = Atualizacao::Falhou(e);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// "Instalar neste PC": o próprio exe com `--instalar` (este fecha).
    pub fn instalar_aqui(&mut self, cx: &mut Context<Self>) {
        if crate::sistema::PORTATIL.load(std::sync::atomic::Ordering::Relaxed) && !em_teste() {
            self.recusar(tr!("Não vale no modo portátil"));
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            self.passar_para(&exe, cx);
        }
    }

    fn passar_para(&mut self, exe: &Path, cx: &mut Context<Self>) {
        if crate::sistema::bancada_bloqueia(&format!("passar para {}", exe.display())) {
            return;
        }
        let mut args = vec![
            "--instalar".to_string(),
            "--esperar".into(),
            std::process::id().to_string(),
        ];
        if let Some(p) = crate::sistema::PASTA_PORTATIL.get() {
            args.push("--portatil".into());
            args.push(p.display().to_string());
        }
        args.extend(teste::args());
        match std::process::Command::new(exe).args(&args).spawn() {
            Ok(_) => cx.quit(),
            Err(e) => {
                self.atualizacao = Atualizacao::Falhou(e.to_string());
                cx.notify();
            }
        }
    }
}
