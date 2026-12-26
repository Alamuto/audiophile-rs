//! Abre o programa de um plugin e lê o que ele conta (linhas `@audiophile {…}`, ou a marca
//! antiga do formato `.fext`; o resto é registro).

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::ficha::{Tipo, Valores, preencher};
use super::processo::Processo;
use super::regras::{Efeito, Regras, mesmo_site, site_do_link};
use super::{Plugin, Plugins};

const MAX_LINHA: u64 = 1024 * 1024;
/// O que o programa escreveu antes de sair ainda pode estar chegando.
const ESVAZIAR: Duration = Duration::from_secs(5);
/// Linhas à espera de serem lidas: quem escreve mais depressa que isso espera, em vez de encher a memória.
const LINHAS: usize = 1024;
/// Arquivos que um trabalho pode dizer que salvou. O maior pedido é um disco; o resto é defeito.
const MAX_SALVOS: usize = 10_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Aviso {
    Faixa {
        titulo: String,
        artista: String,
        album: String,
    },
    Etapa(String),
    /// 0 a 1
    Progresso(f32),
    Salvo(PathBuf),
    /// serviço e link
    Links(Vec<(String, String)>),
    /// uma música que a procura achou
    Resultado(super::usar::Resultado),
    /// Como ele descreve a qualidade do que traz ("FLAC 24/96").
    Qualidade(String),
    /// Um marcador opaco para continuar depois de onde parou.
    Ponto(String),
    /// O que funciona agora (resposta ao `status`).
    Servicos(Vec<String>),
    Erro(String),
    Registro(String),
}

pub fn ler_linha(linha: &str) -> Aviso {
    let solta = || Aviso::Registro(linha.to_owned());
    let Some(v) = linha
        .strip_prefix("@audiophile ")
        .or_else(|| linha.strip_prefix("@flacora "))
        .and_then(|j| serde_json::from_str::<Value>(j).ok())
    else {
        return solta();
    };
    let t = |k: &str| v[k].as_str().unwrap_or_default().trim().to_owned();
    match v["event"].as_str().unwrap_or_default() {
        "track" => Aviso::Faixa {
            titulo: t("title"),
            artista: t("artist"),
            album: t("album"),
        },
        "stage" => Aviso::Etapa(t("text")),
        "progress" => v["value"]
            .as_f64()
            .map_or_else(solta, |p| Aviso::Progresso(p.clamp(0.0, 1.0) as f32)),
        "saved" if !t("path").is_empty() => Aviso::Salvo(t("path").into()),
        "links" => Aviso::Links(
            v["links"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(s, l)| Some((s.clone(), l.as_str()?.to_owned())))
                .filter(|(_, l)| l.starts_with("https://"))
                .collect(),
        ),
        "result" if t("url").starts_with("https://") && !t("title").is_empty() => {
            Aviso::Resultado(super::usar::Resultado {
                titulo: t("title"),
                artista: t("artist"),
                album: t("album"),
                qualidade: t("quality"),
                link: t("url"),
                plugin: String::new(),
            })
        }
        "error" => Aviso::Erro(t("message")),
        "quality" if !t("text").is_empty() => Aviso::Qualidade(t("text")),
        "checkpoint" if !t("token").is_empty() && t("token").len() <= 4096 && !t("token").contains('\0') => {
            Aviso::Ponto(t("token"))
        }
        "transfer" => match (v["bytes"].as_u64(), v["total"].as_u64().filter(|n| *n > 0)) {
            (Some(b), Some(n)) => Aviso::Progresso((b as f64 / n as f64).clamp(0.0, 1.0) as f32),
            _ => solta(),
        },
        "services" => v["services"].as_array().map_or_else(solta, |a| {
            Aviso::Servicos(
                a.iter()
                    .filter_map(|s| s.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect(),
            )
        }),
        _ => solta(),
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ErroRodar {
    #[error("{0}")]
    Recusado(String),
    #[error("{}", i18n::tr!("nenhum plugin cuida desse link"))]
    OutroSite,
    #[error("{}", i18n::tr!("cancelado"))]
    Cancelado,
    #[error("{}", i18n::tr!("o plugin demorou demais"))]
    Demorou,
    /// o nome do plugin
    #[error("{}", i18n::trf!("{plugin} precisa do navegador dos plugins. Escolha o arquivo dele em Configurações › Plugins", plugin = .0))]
    SemNavegador(String),
    #[error("{}", i18n::trf!("{plugin} precisa do programa {programa}, que não está instalado", plugin = plugin, programa = programa))]
    FaltaPrograma { plugin: String, programa: String },
    #[error("{0}")]
    Falhou(String),
}

/// O que dar ao plugin.
pub struct Trabalho<'a> {
    pub link: &'a str,
    pub arquivo: &'a Path,
    /// onde ele pode gravar
    pub saida: &'a Path,
    /// (opção, valor escolhido)
    pub opcoes: &'a [(String, String)],
    pub prazo: Duration,
}

/// Se o plugin pode receber este trabalho. Separado de [`rodar`] para a tela dizer antes.
pub fn pode(regras: &Regras, p: &Plugin, link: &str) -> Result<(), ErroRodar> {
    if p.decisao.efeito == Efeito::Recusar {
        return Err(ErroRodar::Recusado(p.decisao.frase()));
    }
    if !matches!(p.ficha.tipo, Tipo::Baixar | Tipo::Links) {
        return Ok(());
    }
    let d = regras.link(p.ficha.tipo, link);
    if d.efeito == Efeito::Recusar {
        return Err(ErroRodar::Recusado(d.frase()));
    }
    let site = site_do_link(link).ok_or(ErroRodar::OutroSite)?;
    if p.ficha.sites.iter().any(|s| mesmo_site(s, &site)) {
        Ok(())
    } else {
        Err(ErroRodar::OutroSite)
    }
}

/// Roda até o fim, contando o que ele diz. Devolve os arquivos salvos, só os que estão mesmo em `saida`.
pub fn rodar(
    casa: &Plugins,
    p: &Plugin,
    t: &Trabalho<'_>,
    cancelar: &AtomicBool,
    contar: impl FnMut(&Aviso),
) -> Result<Vec<PathBuf>, ErroRodar> {
    let r = rodar_ate_o_fim(casa, p, t, cancelar, contar);
    casa.lembrar_execucao(&p.ficha, r.as_ref().err());
    r
}

fn rodar_ate_o_fim(
    casa: &Plugins,
    p: &Plugin,
    t: &Trabalho<'_>,
    cancelar: &AtomicBool,
    mut contar: impl FnMut(&Aviso),
) -> Result<Vec<PathBuf>, ErroRodar> {
    if t.link.is_empty() && matches!(p.ficha.tipo, Tipo::Baixar | Tipo::Links) {
        // só a pergunta de status: não há link para as regras olharem, mas um plugin recusado continua recusado
        if p.decisao.efeito == Efeito::Recusar {
            return Err(ErroRodar::Recusado(p.decisao.frase()));
        }
    } else {
        pode(&casa.regras().0, p, t.link)?;
    }
    if let Some(programa) = casa.falta_programa(&p.ficha) {
        return Err(ErroRodar::FaltaPrograma {
            plugin: p.ficha.nome.clone(),
            programa,
        });
    }
    let falha = |e: std::io::Error| ErroRodar::Falhou(e.to_string());
    let programa = p
        .ficha
        .programa()
        .ok_or_else(|| ErroRodar::Falhou("sem versão para este computador".into()))?;
    // declarado antes do processo, some depois dele: o perfil só se apaga com o navegador fechado
    let navegador = casa.emprestar(&p.ficha, t.prazo, cancelar)?;
    let dados = casa.dados_de(&p.ficha.id);
    std::fs::create_dir_all(&dados).map_err(falha)?;
    std::fs::create_dir_all(t.saida).map_err(falha)?;
    let (arquivo, saida, pasta) = (
        t.arquivo.to_string_lossy(),
        t.saida.to_string_lossy(),
        dados.to_string_lossy(),
    );
    let pasta_nav = navegador.as_ref().map(|n| n.pasta().to_string_lossy());
    let v = Valores {
        link: t.link,
        arquivo: &arquivo,
        saida: &saida,
        dados: &pasta,
        navegador: pasta_nav.as_deref(),
    };
    let mut args: Vec<String> = p.ficha.args.iter().map(|a| preencher(a, &v, None)).collect();
    for o in &p.ficha.opcoes {
        let valor = t
            .opcoes
            .iter()
            .find(|(k, x)| *k == o.chave && o.escolhas.iter().any(|e| e.valor == *x))
            .map_or(o.padrao.as_str(), |(_, x)| x.as_str());
        args.extend(o.args.iter().map(|a| preencher(a, &v, Some(valor))));
    }
    let mut cmd = Command::new(p.pasta.join(programa));
    cmd.args(args)
        .env_clear()
        .envs(super::ambiente::herdado(std::env::vars_os()))
        .envs(p.ficha.ambiente.iter().map(|(k, x)| (k, preencher(x, &v, None))))
        .env("AUDIOPHILE_EVENTS", "1")
        .env("AUDIOPHILE_VERSION", env!("CARGO_PKG_VERSION"))
        .env("FLACORA_EVENTS", "1")
        .current_dir(&dados)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let home = navegador.is_none().then(|| casa.home_env_instalado()).flatten();
    super::navegador::ambiente(&mut cmd, navegador.as_ref(), &p.ficha, home.as_deref());
    casa.bloqueios().limpar(&mut cmd);
    let limite = casa.estado().limite_kbps.saturating_mul(1024);
    if p.ficha.limita_velocidade && p.ficha.tipo == Tipo::Baixar && limite > 0 {
        // o nome antigo vale para os pacotes .fext
        cmd.env("AUDIOPHILE_RATE_LIMIT_BPS", limite.to_string())
            .env("FLACORA_RATE_LIMIT_BPS", limite.to_string());
    }
    let mut proc = Processo::abrir(&mut cmd).map_err(falha)?;
    let (tx, rx) = sync_channel(LINHAS);
    if let Some(s) = proc.filho.stdout.take() {
        ler_saida(s, tx.clone());
    }
    if let Some(s) = proc.filho.stderr.take() {
        ler_saida(s, tx.clone());
    }
    drop(tx);
    let limite = Instant::now() + t.prazo;
    let (mut salvos, mut erro, mut ditos) = (Vec::new(), None, Vec::new());
    let mut fim: Option<(ExitStatus, Instant)> = None;
    let saiu = loop {
        match fim {
            // alguém que escapou ainda segura a saída: não vale a pena esperar
            Some((s, ate)) if Instant::now() >= ate => break s,
            Some(_) => {}
            None => {
                let parar = if cancelar.load(Ordering::Relaxed) {
                    Some(ErroRodar::Cancelado)
                } else if Instant::now() >= limite {
                    Some(ErroRodar::Demorou)
                } else {
                    None
                };
                if let Some(e) = parar {
                    return Err(e);
                }
                if let Some(s) = proc.acabou().map_err(falha)? {
                    // quem ele deixou aberto vai junto; sem isto, a saída nunca fecharia
                    proc.encerrar();
                    fim = Some((s, Instant::now() + ESVAZIAR));
                }
            }
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(l) => {
                let a = ler_linha(&l);
                match &a {
                    Aviso::Salvo(c) if salvos.len() < MAX_SALVOS => salvos.push(c.clone()),
                    Aviso::Erro(e) => erro = Some(e.clone()),
                    // quem não fala o protocolo costuma escrever o motivo e os arquivos assim
                    Aviso::Registro(l) => {
                        if let Some(c) = salvo_escrito(l) {
                            if ditos.len() < MAX_SALVOS {
                                ditos.push(c);
                            }
                        } else if erro.is_none() {
                            let motivo = l.trim().strip_prefix("Error:").map(str::trim);
                            erro = motivo.filter(|m| !m.is_empty()).map(str::to_owned);
                        }
                    }
                    _ => {}
                }
                contar(&a);
            }
            Err(RecvTimeoutError::Timeout) => {}
            // as saídas fecharam: o programa acabou ou está acabando
            Err(RecvTimeoutError::Disconnected) => match fim {
                Some((s, _)) => break s,
                None => std::thread::sleep(Duration::from_millis(20)),
            },
        }
    };
    if !saiu.success() {
        return Err(ErroRodar::Falhou(erro.unwrap_or_else(|| {
            i18n::trf!("o plugin parou com um erro e não disse qual ({e})", e = saiu)
        })));
    }
    if salvos.is_empty() {
        salvos = ditos;
    }
    let raiz = t.saida.canonicalize().map_err(falha)?;
    Ok(salvos
        .into_iter()
        .filter_map(|c| t.saida.join(c).canonicalize().ok())
        .filter(|c| c.starts_with(&raiz) && c.is_file())
        .collect())
}

/// "Saved <caminho> (…)", de quem não manda o evento `saved`.
fn salvo_escrito(l: &str) -> Option<PathBuf> {
    let resto = l.strip_prefix("Saved ")?.trim();
    let c = if resto.ends_with(')') {
        resto.rsplit_once(" (").map_or(resto, |(c, _)| c).trim()
    } else {
        resto
    };
    (!c.is_empty()).then(|| c.into())
}

fn ler_saida(s: impl Read + Send + 'static, tx: SyncSender<String>) {
    let _ = feedback::trilha::em_fundo("plugin-saida", move || {
        let mut r = BufReader::new(s);
        let mut b = Vec::new();
        // \r também termina uma linha: é como as barras de progresso se redesenham
        while let Ok(n) = ler_ate_fim_de_linha(&mut r, &mut b) {
            if n == 0 {
                break;
            }
            let l = String::from_utf8_lossy(&b).trim_end().to_owned();
            b.clear();
            if !l.is_empty() && tx.send(l).is_err() {
                break;
            }
        }
    });
}

/// Lê até `\n` ou `\r`, guardando no máximo [`MAX_LINHA`] bytes; o resto da linha é jogado fora.
pub(super) fn ler_ate_fim_de_linha(r: &mut impl BufRead, saida: &mut Vec<u8>) -> std::io::Result<usize> {
    let mut lidos = 0;
    loop {
        let buf = r.fill_buf()?;
        if buf.is_empty() {
            return Ok(lidos);
        }
        let fim = buf.iter().position(|b| matches!(b, b'\n' | b'\r'));
        let usar = fim.map_or(buf.len(), |i| i + 1);
        let parte = &buf[..fim.unwrap_or(buf.len())];
        let cabe = (MAX_LINHA as usize).saturating_sub(saida.len()).min(parte.len());
        saida.extend_from_slice(&parte[..cabe]);
        r.consume(usar);
        lidos += usar;
        if fim.is_some() {
            return Ok(lidos);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::plugins::Ficha;

    #[test]
    fn as_linhas_viram_avisos() {
        assert_eq!(ler_linha("oi"), Aviso::Registro("oi".into()));
        assert_eq!(
            ler_linha(r#"@flacora {"event":"progress","value":3}"#),
            Aviso::Progresso(1.0)
        );
        assert_eq!(
            ler_linha(r#"@audiophile {"event":"links","links":{"A":"https://a.example","B":"file:///c"}}"#),
            Aviso::Links(vec![("A".into(), "https://a.example".into())])
        );
    }

    fn plugin(d: &Path, script: &str) -> Plugin {
        let pasta = d.join("p");
        std::fs::create_dir_all(&pasta).unwrap();
        let nome = if cfg!(windows) { "p.cmd" } else { "p.sh" };
        std::fs::write(pasta.join(nome), script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(pasta.join(nome), std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let ficha = Ficha {
            sites: vec!["rede.example".into()],
            executavel: [(crate::plugins::ficha::plataforma().to_owned(), nome.to_owned())].into(),
            args: vec!["{output}".into()],
            ..Ficha::de_teste("p")
        };
        let mut f = ficha.clone();
        let decisao = Regras::do_app().ficha(&mut f);
        Plugin { pasta, ficha, decisao }
    }

    fn com(nome: &str, script: &str, link: &str, cancelar: bool) -> Result<Vec<PathBuf>, ErroRodar> {
        let d = std::env::temp_dir().join(format!("rodar-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = plugin(&d, script);
        let t = Trabalho {
            link,
            arquivo: Path::new(""),
            saida: &d.join("saida"),
            opcoes: &[],
            prazo: Duration::from_secs(20),
        };
        let casa = Plugins::em(&d);
        crate::plugins::regras::recusar_loja_de_teste(&casa);
        let r = rodar(&casa, &p, &t, &AtomicBool::new(cancelar), |_| {});
        let _ = std::fs::remove_dir_all(&d);
        r
    }

    #[cfg(windows)]
    const SALVA: &str = "@echo off\r\necho x> \"%~1\\a.flac\"\r\necho @audiophile {\"event\":\"saved\",\"path\":\"a.flac\"}\r\necho @audiophile {\"event\":\"saved\",\"path\":\"C:/Windows/win.ini\"}\r\n";
    #[cfg(unix)]
    const SALVA: &str = "#!/bin/sh\necho x > \"$1/a.flac\"\necho '@audiophile {\"event\":\"saved\",\"path\":\"a.flac\"}'\necho '@audiophile {\"event\":\"saved\",\"path\":\"/etc/hosts\"}'\n";

    #[test]
    fn devolve_so_o_que_esta_na_pasta_de_saida() {
        let v = com("salva", SALVA, "https://rede.example/1", false).unwrap();
        assert_eq!(v.len(), 1);
        assert!(v[0].ends_with("a.flac"));
    }

    #[test]
    fn link_recusado_ou_de_outro_site_nem_abre_o_programa() {
        assert!(matches!(
            com("pago", SALVA, "https://loja.example/1", false),
            Err(ErroRodar::Recusado(_))
        ));
        assert_eq!(
            com("outro", SALVA, "https://x.example/1", false),
            Err(ErroRodar::OutroSite)
        );
        assert_eq!(
            com("cancela", SALVA, "https://rede.example/1", true),
            Err(ErroRodar::Cancelado)
        );
    }

    #[test]
    fn o_motivo_escrito_na_saida_aparece() {
        let script = if cfg!(windows) {
            "@echo Error: only tracks 1>&2\r\n@exit /b 1\r\n"
        } else {
            "#!/bin/sh\necho 'Error: only tracks' >&2\nexit 1\n"
        };
        assert_eq!(
            com("motivo", script, "https://rede.example/1", false),
            Err(ErroRodar::Falhou("only tracks".into()))
        );
        // e o relato lembra que falhou, sem as palavras do plugin
        let casa = Plugins::em(&std::env::temp_dir().join(format!("rodar-motivo-{}", std::process::id())));
        let u = casa.ultima(Some("p")).expect("a execução ficou lembrada");
        assert_eq!(
            (u.erro.as_deref(), u.funcionou),
            (Some("falhou, sem sinal conhecido"), false)
        );
    }
}
