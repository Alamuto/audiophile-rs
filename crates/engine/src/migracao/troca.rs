//! R8.6: a troca dos apps antigos pelo novo, fora do perfil, e a volta atrás.
//!
//! - **Soulseek:** o Nicotine+ deixa de entrar sozinho ao abrir (`auto_connect_startup = False`) e o
//!   app novo passa a entrar; a mesma conta nos dois ao mesmo tempo derruba um ao outro.
//! - **Iniciar com o Windows:** se o Audiophile antigo iniciava com o Windows, o novo fica no lugar dele
//!   (valor `Audiophile` da chave Run); o valor provisório `AudiophileDesktop` (R7.14) sai.
//! - **Abrir com:** o app entra no "Abrir com" dos arquivos de música (ProgID `Audiophile.Musica`). Virar
//!   o app padrão é escolha do usuário nas Configurações do Windows (o Windows protege essa escolha).
//!
//! Cada mudança vai para `Ponto.externos` com o valor de antes; `desfazer` devolve na ordem inversa.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Estado, Relatorio};

pub const CHAVE_RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const VALOR_RUN: &str = "Audiophile";
pub const VALOR_RUN_PROVISORIO: &str = "AudiophileDesktop";
pub const PROGID: &str = "Audiophile.Musica";
pub const EXTENSOES: &[&str] = &[
    "flac", "mp3", "opus", "ogg", "oga", "m4a", "aac", "wav", "aif", "aiff", "ape", "wv", "wma", "dsf", "dff", "mka",
];

/// Uma mudança fora do perfil, com o que havia antes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Externo {
    /// Uma linha de um arquivo de texto (só a linha: o config do Nicotine+ guarda a senha).
    Linha {
        arquivo: PathBuf,
        secao: String,
        antes: String,
        depois: String,
    },
    /// Um valor no registro do usuário (HKCU); `antes = None`: não existia.
    Registro {
        chave: String,
        nome: String,
        antes: Option<String>,
    },
    /// Uma chave do registro que não existia e foi criada (desfazer apaga a árvore).
    ChaveCriada { chave: String },
}

/// O registro do usuário (HKCU). `nome` vazio é o valor padrão da chave.
pub trait Registro {
    fn ler(&self, chave: &str, nome: &str) -> Option<String>;
    fn existe(&self, chave: &str) -> bool;
    fn gravar(&mut self, chave: &str, nome: &str, valor: &str) -> std::io::Result<()>;
    fn apagar(&mut self, chave: &str, nome: &str) -> std::io::Result<()>;
    fn apagar_chave(&mut self, chave: &str) -> std::io::Result<()>;
    /// Um número (REG_DWORD); os registros de mentira guardam como `dword:N`.
    fn gravar_dword(&mut self, chave: &str, nome: &str, valor: u32) -> std::io::Result<()> {
        self.gravar(chave, nome, &format!("dword:{valor}"))
    }
}

/// O Run guarda o comando do app antigo (`...\app3\dist\Audiophile.exe --minimized`) ou o nosso.
pub fn e_do_app_novo(comando: &str) -> bool {
    comando.to_lowercase().contains("audiophile-desktop")
}

fn comando_run(exe: &Path) -> String {
    format!("\"{}\" --minimizado", exe.display())
}

/// Troca o `True` de `auto_connect_startup` na seção `[server]` por `False`. Devolve o texto novo e a
/// linha de antes/depois, ou `None` se já está desligado ou não existe.
fn desligar_nicotine(texto: &str) -> Option<(String, String, String)> {
    let mut secao = "";
    let mut saida = Vec::new();
    let mut troca = None;
    for l in texto.split_inclusive('\n') {
        let limpa = l.trim();
        if limpa.starts_with('[') && limpa.ends_with(']') {
            secao = limpa;
        }
        if troca.is_none()
            && secao == "[server]"
            && let Some((k, v)) = limpa.split_once('=')
            && k.trim() == "auto_connect_startup"
            && v.trim() == "True"
        {
            let antes = l.trim_end_matches(['\r', '\n']).to_string();
            let depois = antes.replacen("True", "False", 1);
            saida.push(l.replacen("True", "False", 1));
            troca = Some((antes, depois));
            continue;
        }
        saida.push(l.to_string());
    }
    troca.map(|(a, d)| (saida.concat(), a, d))
}

fn trocar_linha(arquivo: &Path, secao: &str, de: &str, para: &str) -> std::io::Result<bool> {
    let texto = std::fs::read_to_string(arquivo)?;
    let mut atual = "";
    let mut feito = false;
    let mut saida = String::with_capacity(texto.len());
    for l in texto.split_inclusive('\n') {
        let limpa = l.trim();
        if limpa.starts_with('[') && limpa.ends_with(']') {
            atual = limpa;
        }
        if !feito && atual == secao && l.trim_end_matches(['\r', '\n']) == de {
            saida.push_str(&l.replacen(de, para, 1));
            feito = true;
        } else {
            saida.push_str(l);
        }
    }
    if feito {
        std::fs::write(arquivo, saida)?;
    }
    Ok(feito)
}

/// O que a troca faz (ou faria, simulando). `nicotine` é a pasta de dados do Nicotine+; `exe` é o
/// `audiophile-desktop.exe` que fica no lugar dos antigos.
pub fn trocar(
    nicotine: Option<&Path>,
    exe: &Path,
    reg: &mut dyn Registro,
    conectar_ao_iniciar: &mut bool,
    tem_usuario: bool,
    simular: bool,
    r: &mut Relatorio,
) -> Vec<Externo> {
    let mut ext = Vec::new();
    const O: &str = "sistema";

    // Soulseek
    let area = i18n::tr!("Conta do Soulseek");
    match nicotine.map(|d| d.join("config").join("config")) {
        Some(arq) if arq.is_file() => match std::fs::read_to_string(&arq)
            .ok()
            .and_then(|t| desligar_nicotine(&t).map(|x| (t, x)))
        {
            Some((_, (novo, antes, depois))) => {
                if !simular {
                    if let Err(e) = std::fs::write(&arq, novo) {
                        r.item(O, area, "Nicotine+", Estado::Falhou, e.to_string());
                    } else {
                        ext.push(Externo::Linha {
                            arquivo: arq.clone(),
                            secao: "[server]".into(),
                            antes,
                            depois,
                        });
                    }
                }
                if !matches!(r.itens.last(), Some(i) if i.estado == Estado::Falhou) {
                    r.item(
                        O,
                        area,
                        "Nicotine+",
                        Estado::Importado,
                        i18n::tr!("não entra mais sozinho ao abrir; feche-o antes de abrir o app novo"),
                    );
                }
            }
            None => r.item(
                O,
                area,
                "Nicotine+",
                Estado::JaTinha,
                i18n::tr!("já não entrava sozinho"),
            ),
        },
        _ => {}
    }
    if tem_usuario {
        if *conectar_ao_iniciar {
            r.item(
                O,
                area,
                "Audiophile",
                Estado::JaTinha,
                i18n::tr!("já entra sozinho ao abrir"),
            );
        } else {
            *conectar_ao_iniciar = true;
            r.item(
                O,
                area,
                "Audiophile",
                Estado::Importado,
                i18n::tr!("passa a entrar sozinho ao abrir"),
            );
        }
    } else {
        r.item(
            O,
            area,
            "Audiophile",
            Estado::Descartado,
            i18n::tr!("sem conta configurada; entre em Soulseek › Conta"),
        );
    }

    // Iniciar com o Windows
    let area = i18n::tr!("Iniciar com o Windows");
    let atual = reg.ler(CHAVE_RUN, VALOR_RUN);
    let provisorio = reg.ler(CHAVE_RUN, VALOR_RUN_PROVISORIO);
    let antigo_iniciava = atual.as_deref().is_some_and(|c| !e_do_app_novo(c));
    let novo_iniciava = atual.as_deref().is_some_and(e_do_app_novo) || provisorio.is_some();
    let gravar =
        |reg: &mut dyn Registro, nome: &str, valor: Option<&str>, ext: &mut Vec<Externo>| -> std::io::Result<()> {
            let antes = reg.ler(CHAVE_RUN, nome);
            if simular || antes.as_deref() == valor {
                return Ok(());
            }
            match valor {
                Some(v) => reg.gravar(CHAVE_RUN, nome, v)?,
                None => reg.apagar(CHAVE_RUN, nome)?,
            }
            ext.push(Externo::Registro {
                chave: CHAVE_RUN.into(),
                nome: nome.into(),
                antes,
            });
            Ok(())
        };
    if antigo_iniciava || novo_iniciava {
        let cmd = comando_run(exe);
        let res = gravar(reg, VALOR_RUN, Some(&cmd), &mut ext)
            .and_then(|_| gravar(reg, VALOR_RUN_PROVISORIO, None, &mut ext));
        match res {
            Err(e) => r.item(O, area, "Audiophile", Estado::Falhou, e.to_string()),
            Ok(()) if antigo_iniciava => r.item(
                O,
                area,
                "Audiophile",
                Estado::Importado,
                i18n::tr!("o app novo inicia no lugar do antigo"),
            ),
            Ok(()) => r.item(
                O,
                area,
                "Audiophile",
                Estado::JaTinha,
                i18n::tr!("o app novo já iniciava com o Windows"),
            ),
        }
    } else {
        r.item(
            O,
            area,
            "Audiophile",
            Estado::Descartado,
            i18n::tr!("o app antigo não iniciava com o Windows; nada muda"),
        );
    }

    // Abrir com
    let area = i18n::tr!("Abrir com");
    let classe = format!(r"Software\Classes\{PROGID}");
    let comando = format!("\"{}\" \"%1\"", exe.display());
    let ja = reg.ler(&format!(r"{classe}\shell\open\command"), "").as_deref() == Some(comando.as_str());
    if ja {
        r.item(
            O,
            area,
            PROGID,
            Estado::JaTinha,
            i18n::tr!("o app já está no \"Abrir com\" dos arquivos de música"),
        );
    } else if simular {
        r.item(
            O,
            area,
            PROGID,
            Estado::Importado,
            i18n::trf!(
                "entra no \"Abrir com\" de {n} tipos de arquivo; o padrão fica para você escolher no Windows",
                n = EXTENSOES.len()
            ),
        );
    } else {
        let mut feito = || -> std::io::Result<()> {
            if !reg.existe(&classe) {
                ext.push(Externo::ChaveCriada { chave: classe.clone() });
            }
            for (chave, nome, valor) in [
                (classe.clone(), "", i18n::tr!("Música (Audiophile)").to_string()),
                (format!(r"{classe}\DefaultIcon"), "", format!("\"{}\",0", exe.display())),
                (format!(r"{classe}\shell\open\command"), "", comando.clone()),
            ] {
                let antes = reg.ler(&chave, nome);
                reg.gravar(&chave, nome, &valor)?;
                ext.push(Externo::Registro {
                    chave,
                    nome: nome.into(),
                    antes,
                });
            }
            for e in EXTENSOES {
                let chave = format!(r"Software\Classes\.{e}\OpenWithProgids");
                if reg.ler(&chave, PROGID).is_none() {
                    reg.gravar(&chave, PROGID, "")?;
                    ext.push(Externo::Registro {
                        chave,
                        nome: PROGID.into(),
                        antes: None,
                    });
                }
            }
            Ok(())
        };
        match feito() {
            Ok(()) => r.item(
                O,
                area,
                PROGID,
                Estado::Importado,
                i18n::trf!(
                    "entra no \"Abrir com\" de {n} tipos de arquivo; o padrão fica para você escolher no Windows",
                    n = EXTENSOES.len()
                ),
            ),
            Err(e) => r.item(O, area, PROGID, Estado::Falhou, e.to_string()),
        }
    }
    ext
}

/// Desfaz, do último ao primeiro. Devolve o que não deu para desfazer (sem parar no primeiro erro).
pub fn desfazer_externos(ext: &[Externo], reg: &mut dyn Registro) -> Vec<String> {
    let mut falhas = Vec::new();
    for e in ext.iter().rev() {
        let r = match e {
            Externo::Linha {
                arquivo,
                secao,
                antes,
                depois,
            } => trocar_linha(arquivo, secao, depois, antes).map(|_| ()),
            Externo::Registro {
                chave,
                nome,
                antes: Some(v),
            } => reg.gravar(chave, nome, v),
            Externo::Registro {
                chave,
                nome,
                antes: None,
            } => reg.apagar(chave, nome),
            Externo::ChaveCriada { chave } => reg.apagar_chave(chave),
        };
        if let Err(x) = r {
            falhas.push(format!("{e:?}: {x}"));
        }
    }
    falhas
}

/// O registro de verdade do usuário (HKCU).
pub struct RegistroWindows;

#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegDeleteKeyValueW, RegDeleteTreeW,
        RegGetValueW, RegOpenKeyExW, RegSetKeyValueW,
    };

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn io(r: u32) -> std::io::Result<()> {
        if r == ERROR_SUCCESS || r == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(std::io::Error::from_raw_os_error(r as i32))
        }
    }

    impl super::Registro for super::RegistroWindows {
        fn ler(&self, chave: &str, nome: &str) -> Option<String> {
            let (k, n) = (w(chave), w(nome));
            let mut tam: u32 = 0;
            unsafe {
                if RegGetValueW(
                    HKEY_CURRENT_USER,
                    k.as_ptr(),
                    n.as_ptr(),
                    RRF_RT_REG_SZ,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    &mut tam,
                ) != ERROR_SUCCESS
                {
                    return None;
                }
                let mut buf = vec![0u16; (tam as usize).div_ceil(2) + 1];
                let mut tam2 = (buf.len() * 2) as u32;
                if RegGetValueW(
                    HKEY_CURRENT_USER,
                    k.as_ptr(),
                    n.as_ptr(),
                    RRF_RT_REG_SZ,
                    std::ptr::null_mut(),
                    buf.as_mut_ptr().cast(),
                    &mut tam2,
                ) != ERROR_SUCCESS
                {
                    return None;
                }
                let fim = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                Some(String::from_utf16_lossy(&buf[..fim]))
            }
        }

        fn existe(&self, chave: &str) -> bool {
            let k = w(chave);
            let mut h: HKEY = std::ptr::null_mut();
            unsafe {
                let ok = RegOpenKeyExW(HKEY_CURRENT_USER, k.as_ptr(), 0, KEY_READ, &mut h) == ERROR_SUCCESS;
                if ok {
                    RegCloseKey(h);
                }
                ok
            }
        }

        fn gravar(&mut self, chave: &str, nome: &str, valor: &str) -> std::io::Result<()> {
            let (k, n, v) = (w(chave), w(nome), w(valor));
            let r = unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    k.as_ptr(),
                    n.as_ptr(),
                    REG_SZ,
                    v.as_ptr().cast(),
                    (v.len() * 2) as u32,
                )
            };
            if r == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(std::io::Error::from_raw_os_error(r as i32))
            }
        }

        fn gravar_dword(&mut self, chave: &str, nome: &str, valor: u32) -> std::io::Result<()> {
            use windows_sys::Win32::System::Registry::REG_DWORD;
            let (k, n) = (w(chave), w(nome));
            let r = unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    k.as_ptr(),
                    n.as_ptr(),
                    REG_DWORD,
                    (&valor as *const u32).cast(),
                    4,
                )
            };
            if r == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(std::io::Error::from_raw_os_error(r as i32))
            }
        }

        fn apagar(&mut self, chave: &str, nome: &str) -> std::io::Result<()> {
            let (k, n) = (w(chave), w(nome));
            io(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr()) })
        }

        fn apagar_chave(&mut self, chave: &str) -> std::io::Result<()> {
            let k = w(chave);
            io(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, k.as_ptr()) })?;
            // RegDeleteTreeW apaga o conteúdo; a chave em si sai pelo pai
            let (pai, filho) = chave.rsplit_once('\\').unwrap_or(("", chave));
            let mut h: HKEY = std::ptr::null_mut();
            let p = w(pai);
            unsafe {
                use windows_sys::Win32::System::Registry::{KEY_WRITE, RegDeleteKeyW};
                if RegOpenKeyExW(HKEY_CURRENT_USER, p.as_ptr(), 0, KEY_WRITE, &mut h) == ERROR_SUCCESS {
                    let f = w(filho);
                    let r = RegDeleteKeyW(h, f.as_ptr());
                    RegCloseKey(h);
                    return io(r);
                }
            }
            Ok(())
        }
    }
}

#[cfg(not(windows))]
impl Registro for RegistroWindows {
    fn ler(&self, _: &str, _: &str) -> Option<String> {
        None
    }
    fn existe(&self, _: &str) -> bool {
        false
    }
    fn gravar(&mut self, _: &str, _: &str, _: &str) -> std::io::Result<()> {
        Err(std::io::Error::other("só no Windows"))
    }
    fn apagar(&mut self, _: &str, _: &str) -> std::io::Result<()> {
        Ok(())
    }
    fn apagar_chave(&mut self, _: &str) -> std::io::Result<()> {
        Ok(())
    }
}

/// Registro de mentira, para os testes (nunca mexer no registro de verdade em teste).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct RegistroMemoria(pub std::collections::BTreeMap<(String, String), String>);

impl Registro for RegistroMemoria {
    fn ler(&self, chave: &str, nome: &str) -> Option<String> {
        self.0.get(&(chave.to_lowercase(), nome.to_lowercase())).cloned()
    }
    fn existe(&self, chave: &str) -> bool {
        let c = chave.to_lowercase();
        self.0.keys().any(|(k, _)| *k == c || k.starts_with(&format!("{c}\\")))
    }
    fn gravar(&mut self, chave: &str, nome: &str, valor: &str) -> std::io::Result<()> {
        self.0.insert((chave.to_lowercase(), nome.to_lowercase()), valor.into());
        Ok(())
    }
    fn apagar(&mut self, chave: &str, nome: &str) -> std::io::Result<()> {
        self.0.remove(&(chave.to_lowercase(), nome.to_lowercase()));
        Ok(())
    }
    fn apagar_chave(&mut self, chave: &str) -> std::io::Result<()> {
        let c = chave.to_lowercase();
        self.0.retain(|(k, _), _| *k != c && !k.starts_with(&format!("{c}\\")));
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nicotine_so_a_linha() {
        let t = "[server]\r\nlogin = x\r\nauto_connect_startup = True\r\n[ui]\r\nauto_connect_startup = True\r\n";
        let (novo, antes, depois) = desligar_nicotine(t).unwrap();
        assert_eq!(
            novo,
            "[server]\r\nlogin = x\r\nauto_connect_startup = False\r\n[ui]\r\nauto_connect_startup = True\r\n"
        );
        assert_eq!(
            (antes.as_str(), depois.as_str()),
            ("auto_connect_startup = True", "auto_connect_startup = False")
        );
        assert!(desligar_nicotine(&novo).is_none());
    }

    #[test]
    fn troca_e_volta() {
        let raiz = std::env::temp_dir().join(format!("audiophile-troca-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        let nic = raiz.join("nicotine");
        std::fs::create_dir_all(nic.join("config")).unwrap();
        let original = "[server]\nlogin = x\npassw = segredo\nauto_connect_startup = True\n";
        std::fs::write(nic.join("config").join("config"), original).unwrap();
        let mut reg = RegistroMemoria::default();
        reg.gravar(
            CHAVE_RUN,
            VALOR_RUN,
            r#""D:\music\app3\dist\Audiophile.exe" --minimized"#,
        )
        .unwrap();
        reg.gravar(CHAVE_RUN, VALOR_RUN_PROVISORIO, "x").unwrap();
        reg.gravar(r"Software\Classes\.mp3\OpenWithProgids", "Outro.App", "")
            .unwrap();
        let antes = reg.clone();
        let exe = Path::new(r"C:\Apps\Audiophile\audiophile-desktop.exe");

        // simular: nada muda
        let mut conectar = false;
        let mut r = Relatorio::default();
        let e = trocar(Some(&nic), exe, &mut reg, &mut conectar, true, true, &mut r);
        assert!(e.is_empty());
        assert_eq!(reg, antes);
        assert_eq!(
            std::fs::read_to_string(nic.join("config").join("config")).unwrap(),
            original
        );
        assert!(r.texto().contains("Nicotine+"));

        let mut conectar = false;
        let mut r = Relatorio::default();
        let e = trocar(Some(&nic), exe, &mut reg, &mut conectar, true, false, &mut r);
        assert_eq!(r.falhas(), 0, "{}", r.texto());
        assert!(conectar);
        let cfg = std::fs::read_to_string(nic.join("config").join("config")).unwrap();
        assert!(cfg.contains("auto_connect_startup = False") && cfg.contains("passw = segredo"));
        assert!(e_do_app_novo(&reg.ler(CHAVE_RUN, VALOR_RUN).unwrap()));
        assert!(reg.ler(CHAVE_RUN, VALOR_RUN_PROVISORIO).is_none());
        assert_eq!(
            reg.ler(r"Software\Classes\.flac\OpenWithProgids", PROGID).as_deref(),
            Some("")
        );
        assert!(
            reg.ler(&format!(r"Software\Classes\{PROGID}\shell\open\command"), "")
                .unwrap()
                .contains("%1")
        );
        let json = serde_json::to_string(&e).unwrap();
        assert!(!json.contains("segredo"), "a senha do Nicotine+ não vai para o ponto");

        // de novo: nada a fazer
        let mut r2 = Relatorio::default();
        assert!(trocar(Some(&nic), exe, &mut reg, &mut conectar, true, false, &mut r2).is_empty());

        let falhas = desfazer_externos(&serde_json::from_str::<Vec<Externo>>(&json).unwrap(), &mut reg);
        assert!(falhas.is_empty(), "{falhas:?}");
        assert_eq!(reg, antes);
        assert_eq!(
            std::fs::read_to_string(nic.join("config").join("config")).unwrap(),
            original
        );
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn sem_app_antigo_no_run_nada_muda() {
        let mut reg = RegistroMemoria::default();
        let mut c = true;
        let mut r = Relatorio::default();
        let e = trocar(
            None,
            Path::new("audiophile-desktop.exe"),
            &mut reg,
            &mut c,
            true,
            false,
            &mut r,
        );
        assert!(reg.ler(CHAVE_RUN, VALOR_RUN).is_none());
        assert!(
            e.iter()
                .all(|x| !matches!(x, Externo::Registro { chave, .. } if chave == CHAVE_RUN))
        );
    }
}
