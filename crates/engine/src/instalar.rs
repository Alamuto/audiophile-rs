//! R8.8: instalação por usuário, sem pedir administrador.
//!
//! - Os executáveis vão para `%LOCALAPPDATA%\Programs\Audiophile` (trocados com `.novo`/`.velho`: o
//!   Windows deixa renomear um `.exe` em uso, então dá para atualizar com o app aberto).
//! - "Aplicativos instalados" do Windows ganha a entrada `Audiophile` (HKCU), com o desinstalar.
//! - Se "Iniciar com o Windows" ou o "Abrir com" já apontavam para o app em outro lugar, passam a
//!   apontar para a pasta instalada.
//! - Desinstalar tira tudo isso e os executáveis; os dados (coleção, playlists, configurações) ficam.
//!
//! O atalho do Menu Iniciar é criado pelo app da janela (precisa de COM).

use std::path::{Path, PathBuf};

use crate::atualizacoes::{ARQUIVOS, VERSAO};
use crate::migracao::troca::{self, Registro, RegistroMemoria};

pub const CHAVE_DESINSTALAR: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Audiophile";

/// `%LOCALAPPDATA%\Programs\Audiophile`
pub fn pasta_padrao() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Programs")
        .join("Audiophile")
}

/// `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Audiophile.lnk`
pub fn atalho_padrao() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join(r"Microsoft\Windows\Start Menu\Programs\Audiophile.lnk"))
}

/// Onde está instalado (pela entrada do desinstalar), se estiver.
pub fn instalado_em(reg: &dyn Registro) -> Option<PathBuf> {
    reg.ler(CHAVE_DESINSTALAR, "InstallLocation")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

/// Versão instalada, segundo a entrada do desinstalar.
pub fn versao_instalada(reg: &dyn Registro) -> Option<String> {
    reg.ler(CHAVE_DESINSTALAR, "DisplayVersion")
}

fn mesmo(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    n(a) == n(b)
}

/// O `exe` roda de dentro de `pasta`?
pub fn roda_de(exe: &Path, pasta: &Path) -> bool {
    exe.parent().is_some_and(|p| mesmo(p, pasta))
}

/// Copia `origem/ARQUIVOS` para `pasta`, trocando com cuidado. Só o `audiophile-desktop.exe` é obrigatório.
fn copiar(origem: &Path, pasta: &Path) -> Result<(), String> {
    std::fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
    if mesmo(origem, pasta) {
        return Ok(());
    }
    for (i, nome) in ARQUIVOS.iter().enumerate() {
        let de = origem.join(nome);
        if !de.is_file() {
            if i == 0 {
                return Err(i18n::trf!(
                    "não achei {nome} em {pasta}",
                    nome = *nome,
                    pasta = origem.display().to_string()
                )
                .to_string());
            }
            continue;
        }
        let para = pasta.join(nome);
        let novo = pasta.join(format!("{nome}.novo"));
        let velho = pasta.join(format!("{nome}.velho"));
        std::fs::copy(&de, &novo).map_err(|e| format!("{nome}: {e}"))?;
        if para.exists() {
            let _ = std::fs::remove_file(&velho);
            std::fs::rename(&para, &velho).map_err(|e| format!("{nome}: {e}"))?;
        }
        if let Err(e) = std::fs::rename(&novo, &para) {
            let _ = std::fs::rename(&velho, &para);
            return Err(format!("{nome}: {e}"));
        }
        // em uso (o app aberto): fica para a próxima vez
        let _ = std::fs::remove_file(&velho);
    }
    Ok(())
}

fn tamanho_kb(pasta: &Path) -> u32 {
    ARQUIVOS
        .iter()
        .filter_map(|n| std::fs::metadata(pasta.join(n)).ok())
        .map(|m| m.len())
        .sum::<u64>()
        .div_ceil(1024)
        .min(u32::MAX as u64) as u32
}

/// O que a instalação fez.
#[derive(Debug, Clone, PartialEq)]
pub struct Feito {
    pub exe: PathBuf,
    /// versão que estava instalada antes (`None`: instalação nova)
    pub antes: Option<String>,
    /// "Iniciar com o Windows" e "Abrir com" que passaram a apontar para cá
    pub repontados: Vec<String>,
}

/// Instala (ou atualiza) os executáveis que estão em `origem` em `pasta`.
pub fn instalar(origem: &Path, pasta: &Path, reg: &mut dyn Registro) -> Result<Feito, String> {
    let antes = versao_instalada(reg);
    copiar(origem, pasta)?;
    let exe = pasta.join(ARQUIVOS[0]);
    let e = |x: std::io::Error| x.to_string();
    let k = CHAVE_DESINSTALAR;
    reg.gravar(k, "DisplayName", "Audiophile").map_err(e)?;
    reg.gravar(k, "DisplayVersion", VERSAO).map_err(e)?;
    reg.gravar(k, "Publisher", "Audiophile").map_err(e)?;
    reg.gravar(k, "InstallLocation", &pasta.display().to_string())
        .map_err(e)?;
    reg.gravar(k, "DisplayIcon", &format!("\"{}\",0", exe.display()))
        .map_err(e)?;
    reg.gravar(k, "UninstallString", &format!("\"{}\" --desinstalar", exe.display()))
        .map_err(e)?;
    reg.gravar_dword(k, "NoModify", 1).map_err(e)?;
    reg.gravar_dword(k, "NoRepair", 1).map_err(e)?;
    reg.gravar_dword(k, "EstimatedSize", tamanho_kb(pasta)).map_err(e)?;

    // o que já apontava para o app em outro lugar passa a apontar para cá
    let mut repontados = Vec::new();
    for nome in [troca::VALOR_RUN, troca::VALOR_RUN_PROVISORIO] {
        if let Some(cmd) = reg.ler(troca::CHAVE_RUN, nome)
            && troca::e_do_app_novo(&cmd)
            && !cmd.contains(&exe.display().to_string())
        {
            reg.gravar(troca::CHAVE_RUN, nome, &format!("\"{}\" --minimizado", exe.display()))
                .map_err(e)?;
            repontados.push(i18n::tr!("Iniciar com o Windows").to_string());
        }
    }
    let classe = format!(r"Software\Classes\{}", troca::PROGID);
    let cmd_abrir = format!(r"{classe}\shell\open\command");
    if let Some(cmd) = reg.ler(&cmd_abrir, "")
        && troca::e_do_app_novo(&cmd)
        && !cmd.contains(&exe.display().to_string())
    {
        reg.gravar(&cmd_abrir, "", &format!("\"{}\" \"%1\"", exe.display()))
            .map_err(e)?;
        reg.gravar(
            &format!(r"{classe}\DefaultIcon"),
            "",
            &format!("\"{}\",0", exe.display()),
        )
        .map_err(e)?;
        repontados.push(i18n::tr!("Abrir com").to_string());
    }
    Ok(Feito { exe, antes, repontados })
}

/// Tira a entrada do Windows, o "Iniciar com o Windows" e o "Abrir com" deste app, o atalho e os
/// executáveis de `pasta`. Os dados ficam. Devolve o que não deu (sem parar no primeiro erro).
pub fn desinstalar(pasta: &Path, reg: &mut dyn Registro, atalho: Option<&Path>) -> Vec<String> {
    let mut falhas = Vec::new();
    let mut f = |r: std::io::Result<()>, o: &str| {
        if let Err(e) = r {
            falhas.push(format!("{o}: {e}"));
        }
    };
    for nome in [troca::VALOR_RUN, troca::VALOR_RUN_PROVISORIO] {
        if reg
            .ler(troca::CHAVE_RUN, nome)
            .as_deref()
            .is_some_and(troca::e_do_app_novo)
        {
            f(reg.apagar(troca::CHAVE_RUN, nome), "Run");
        }
    }
    let classe = format!(r"Software\Classes\{}", troca::PROGID);
    if reg.existe(&classe) {
        f(reg.apagar_chave(&classe), troca::PROGID);
        for x in troca::EXTENSOES {
            let k = format!(r"Software\Classes\.{x}\OpenWithProgids");
            if reg.ler(&k, troca::PROGID).is_some() {
                f(reg.apagar(&k, troca::PROGID), &k);
            }
        }
    }
    f(reg.apagar_chave(CHAVE_DESINSTALAR), CHAVE_DESINSTALAR);
    if let Some(a) = atalho.filter(|a| a.exists()) {
        f(std::fs::remove_file(a), &a.display().to_string());
    }
    // o app pode estar fechando: tenta por alguns segundos
    let nomes: Vec<String> = ARQUIVOS
        .iter()
        .flat_map(|n| [n.to_string(), format!("{n}.novo"), format!("{n}.velho")])
        .collect();
    for nome in nomes {
        let p = pasta.join(&nome);
        let mut ultimo = Ok(());
        for _ in 0..20 {
            ultimo = if p.exists() { std::fs::remove_file(&p) } else { Ok(()) };
            if ultimo.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        f(ultimo, &nome);
    }
    // a pasta só sai se ficou vazia (nada do usuário é apagado)
    let _ = std::fs::remove_dir(pasta);
    falhas
}

/// Um registro de mentira guardado num arquivo JSON, para testar a instalação de ponta a ponta
/// (`--registro-falso ARQ`) sem tocar no registro de verdade.
pub struct RegistroArquivo {
    arq: PathBuf,
    mem: RegistroMemoria,
}

impl RegistroArquivo {
    pub fn abrir(arq: &Path) -> Self {
        let mut mem = RegistroMemoria::default();
        if let Ok(t) = std::fs::read_to_string(arq)
            && let Ok(v) = serde_json::from_str::<Vec<(String, String, String)>>(&t)
        {
            for (k, n, x) in v {
                mem.0.insert((k, n), x);
            }
        }
        Self {
            arq: arq.to_path_buf(),
            mem,
        }
    }

    fn salvar(&self) -> std::io::Result<()> {
        let v: Vec<(&String, &String, &String)> = self.mem.0.iter().map(|((k, n), x)| (k, n, x)).collect();
        std::fs::write(&self.arq, serde_json::to_string_pretty(&v).unwrap_or_default())
    }
}

impl Registro for RegistroArquivo {
    fn ler(&self, chave: &str, nome: &str) -> Option<String> {
        self.mem.ler(chave, nome)
    }
    fn existe(&self, chave: &str) -> bool {
        self.mem.existe(chave)
    }
    fn gravar(&mut self, chave: &str, nome: &str, valor: &str) -> std::io::Result<()> {
        self.mem.gravar(chave, nome, valor)?;
        self.salvar()
    }
    fn apagar(&mut self, chave: &str, nome: &str) -> std::io::Result<()> {
        self.mem.apagar(chave, nome)?;
        self.salvar()
    }
    fn apagar_chave(&mut self, chave: &str) -> std::io::Result<()> {
        self.mem.apagar_chave(chave)?;
        self.salvar()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn instala_atualiza_e_desinstala() {
        let raiz = std::env::temp_dir().join(format!("audiophile-instalar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        let baixado = raiz.join("Downloads");
        let pasta = raiz.join("Programs").join("Audiophile");
        std::fs::create_dir_all(&baixado).unwrap();
        std::fs::write(baixado.join(ARQUIVOS[0]), "app v1").unwrap();
        std::fs::write(baixado.join(ARQUIVOS[1]), "cli v1").unwrap();
        let mut reg = RegistroMemoria::default();
        // o app rodava de outro lugar e já iniciava com o Windows
        reg.gravar(
            troca::CHAVE_RUN,
            troca::VALOR_RUN,
            r#""D:\x\audiophile-desktop.exe" --minimizado"#,
        )
        .unwrap();
        reg.gravar(troca::CHAVE_RUN, "OutroApp", "outro.exe").unwrap();

        let f = instalar(&baixado, &pasta, &mut reg).unwrap();
        assert_eq!(f.antes, None);
        assert_eq!(std::fs::read_to_string(&f.exe).unwrap(), "app v1");
        assert_eq!(instalado_em(&reg).as_deref(), Some(pasta.as_path()));
        assert!(
            reg.ler(CHAVE_DESINSTALAR, "UninstallString")
                .unwrap()
                .ends_with("--desinstalar")
        );
        assert_eq!(reg.ler(CHAVE_DESINSTALAR, "NoModify").as_deref(), Some("dword:1"));
        assert!(
            reg.ler(troca::CHAVE_RUN, troca::VALOR_RUN)
                .unwrap()
                .contains(&pasta.display().to_string())
        );
        assert_eq!(f.repontados.len(), 1);

        // atualizar por cima (o exe instalado "em uso" vira .velho e sai)
        std::fs::write(baixado.join(ARQUIVOS[0]), "app v2").unwrap();
        let f2 = instalar(&baixado, &pasta, &mut reg).unwrap();
        assert_eq!(f2.antes.as_deref(), Some(VERSAO));
        assert_eq!(std::fs::read_to_string(&f2.exe).unwrap(), "app v2");
        assert!(f2.repontados.is_empty());
        assert!(!pasta.join(format!("{}.velho", ARQUIVOS[0])).exists());
        // instalar de dentro da própria pasta não copia nada
        assert!(instalar(&pasta, &pasta, &mut reg).is_ok());

        // um arquivo do usuário na pasta não é apagado
        std::fs::write(pasta.join("meu.txt"), "x").unwrap();
        let atalho = raiz.join("Audiophile.lnk");
        std::fs::write(&atalho, "lnk").unwrap();
        let falhas = desinstalar(&pasta, &mut reg, Some(&atalho));
        assert!(falhas.is_empty(), "{falhas:?}");
        assert!(instalado_em(&reg).is_none());
        assert!(reg.ler(troca::CHAVE_RUN, troca::VALOR_RUN).is_none());
        assert_eq!(reg.ler(troca::CHAVE_RUN, "OutroApp").as_deref(), Some("outro.exe"));
        assert!(!atalho.exists() && !pasta.join(ARQUIVOS[0]).exists() && pasta.join("meu.txt").exists());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn falta_o_exe() {
        let raiz = std::env::temp_dir().join(format!("audiophile-instalar-vazio-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(&raiz).unwrap();
        let mut reg = RegistroMemoria::default();
        assert!(instalar(&raiz, &raiz.join("p"), &mut reg).is_err());
        assert!(instalado_em(&reg).is_none());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn registro_em_arquivo() {
        let arq = std::env::temp_dir().join(format!("audiophile-reg-{}.json", std::process::id()));
        let mut r = RegistroArquivo::abrir(&arq);
        r.gravar("A\\B", "x", "1").unwrap();
        assert_eq!(RegistroArquivo::abrir(&arq).ler("a\\b", "X").as_deref(), Some("1"));
        let _ = std::fs::remove_file(arq);
    }
}
