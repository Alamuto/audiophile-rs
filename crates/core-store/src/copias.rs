//! A cópia do banco antes de cada migração, e a volta a uma delas (R11).
//!
//! Antes de mudar a estrutura, o banco inteiro vai para `copias/` ao lado dele (`VACUUM INTO`, consistente
//! mesmo com o WAL cheio). Sem a cópia, a migração não roda: o banco fica como estava. As [`GUARDAR`] mais
//! novas ficam.
//!
//! A volta é pedida com o app aberto e feita na próxima abertura, antes de qualquer conexão. O banco de agora
//! vira mais uma cópia: voltar também tem volta.

use std::path::{Path, PathBuf};

use core_model::trava::Trava as _;
use rusqlite::{Connection, OpenFlags};

use crate::{Erro, Res, agora_s};

/// Quantas cópias ficam.
pub const GUARDAR: usize = 3;
const PEDIDO: &str = "voltar.txt";

/// Uma cópia guardada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copia {
    pub arquivo: PathBuf,
    /// Versão do banco (a estrutura) dentro dela.
    pub versao: u32,
    /// Quando foi feita (segundos Unix).
    pub quando: i64,
    pub bytes: u64,
}

fn falhou(e: impl std::fmt::Display) -> Erro {
    Erro::SemCopia(e.to_string())
}

/// A pasta das cópias deste banco.
pub fn pasta(banco: &Path) -> PathBuf {
    banco.with_file_name("copias")
}

/// "biblioteca-v12-1734800000.db" → (12, 1734800000)
fn ler_nome(p: &Path) -> Option<(u32, i64)> {
    let n = p.file_name()?.to_str()?.strip_suffix(".db")?;
    let (resto, quando) = n.rsplit_once('-')?;
    let (_, v) = resto.rsplit_once("-v")?;
    Some((v.parse().ok()?, quando.parse().ok()?))
}

/// As cópias, da mais nova para a mais velha.
pub fn listar(banco: &Path) -> Vec<Copia> {
    let mut v: Vec<Copia> = std::fs::read_dir(pasta(banco))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let arquivo = e.path();
            let (versao, quando) = ler_nome(&arquivo)?;
            let bytes = e.metadata().ok()?.len();
            Some(Copia {
                arquivo,
                versao,
                quando,
                bytes,
            })
        })
        .collect();
    v.sort_by(|a, b| b.quando.cmp(&a.quando).then(b.versao.cmp(&a.versao)));
    v
}

/// Copia o banco aberto em `conn` e confere a cópia antes de aceitá-la. Devolve o arquivo.
pub(crate) fn fazer(conn: &Connection, banco: &Path, versao: u32) -> Res<PathBuf> {
    let dir = pasta(banco);
    std::fs::create_dir_all(&dir).map_err(falhou)?;
    let mut quando = agora_s();
    let nome = banco.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut alvo = dir.join(format!("{nome}-v{versao}-{quando}.db"));
    while alvo.exists() {
        quando += 1;
        alvo = dir.join(format!("{nome}-v{versao}-{quando}.db"));
    }
    let tmp = alvo.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    let feita = (|| -> Res<()> {
        conn.execute("VACUUM INTO ?1", [tmp.to_string_lossy()])?;
        let c = Connection::open_with_flags(&tmp, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let ok: String = c.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
        let v: u32 = c.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if ok != "ok" || v != versao {
            return Err(falhou("a cópia não confere"));
        }
        Ok(())
    })();
    if let Err(e) = feita.and_then(|()| std::fs::rename(&tmp, &alvo).map_err(falhou)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(falhou(e));
    }
    for velha in listar(banco).into_iter().skip(GUARDAR) {
        let _ = std::fs::remove_file(velha.arquivo);
    }
    Ok(alvo)
}

/// Os bancos já abertos neste processo.
static ABERTOS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// `true` uma vez por banco em cada processo.
pub(crate) fn primeira_abertura(banco: &Path) -> bool {
    let mut v = ABERTOS.trava();
    if v.iter().any(|p| p == banco) {
        return false;
    }
    v.push(banco.to_path_buf());
    true
}

/// Pede a volta a uma cópia na próxima abertura (`None`: desiste do pedido).
pub fn pedir_volta(banco: &Path, copia: Option<&Copia>) -> std::io::Result<()> {
    let p = pasta(banco).join(PEDIDO);
    match copia {
        Some(c) => std::fs::write(
            p,
            c.arquivo.file_name().unwrap_or_default().to_string_lossy().as_bytes(),
        ),
        None => match std::fs::remove_file(p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

/// O pedido de volta que espera a próxima abertura.
pub fn volta_pedida(banco: &Path) -> Option<Copia> {
    let nome = std::fs::read_to_string(pasta(banco).join(PEDIDO)).ok()?;
    listar(banco)
        .into_iter()
        .find(|c| c.arquivo.file_name().and_then(|n| n.to_str()) == Some(nome.trim()))
}

/// Faz a volta pedida, se houver, com o banco fechado: na abertura, ou ao sair do app (para quem vai instalar a
/// versão anterior, que não abriria o banco novo). Se falhar, o banco de agora continua valendo e o pedido fica.
pub fn atender_volta(banco: &Path) -> Res<bool> {
    let pedido = pasta(banco).join(PEDIDO);
    if !pedido.exists() {
        return Ok(false);
    }
    let Some(copia) = volta_pedida(banco) else {
        let _ = std::fs::remove_file(&pedido);
        return Ok(false);
    };
    // alguém ainda está com o banco aberto (no Windows o arquivo não sairia do lugar): nada foi mexido, tenta depois
    #[cfg(windows)]
    if banco.exists() {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(banco)
            .map_err(falhou)?;
    }
    let novo = banco.with_extension("volta");
    std::fs::copy(&copia.arquivo, &novo).map_err(falhou)?;
    if banco.exists() {
        // o de agora também é guardado, com o que está no WAL. A que vai voltar não pode sair na poda: já foi
        // copiada acima
        let conn = Connection::open(banco)?;
        let v: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let feita = fazer(&conn, banco, v);
        // o WAL entra no arquivo: os dois ao lado não podem sobrar para o banco que volta
        let _ = conn.pragma_update(None, "journal_mode", "DELETE");
        drop(conn);
        if let Err(e) = feita {
            let _ = std::fs::remove_file(&novo);
            return Err(e);
        }
        for ext in ["db-wal", "db-shm"] {
            let _ = std::fs::remove_file(banco.with_extension(ext));
        }
    }
    std::fs::rename(&novo, banco).map_err(falhou)?;
    let _ = std::fs::remove_file(&pedido);
    Ok(true)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{Banco, Faixa, MIGRACOES};

    fn dir(nome: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("copias-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Um banco como o da 1.1.1 (versão 12), com uma faixa amada.
    fn banco_v12(arq: &Path) {
        let c = Connection::open(arq).unwrap();
        c.pragma_update(None, "journal_mode", "WAL").unwrap();
        for sql in &MIGRACOES[..12] {
            c.execute_batch(sql).unwrap();
        }
        c.pragma_update(None, "user_version", 12).unwrap();
        c.execute_batch(
            "INSERT INTO pastas VALUES (1, 'D:\\m', 1, 0);
             INSERT INTO faixas (caminho, pasta_id, nome_arquivo, tamanho, modificado_ns, adicionada_em, amada)
             VALUES ('D:\\m\\a.flac', 1, 'a.flac', 1, 1, 1, 1);
             INSERT INTO aparelhos (id, nome, estado, permissoes, criado) VALUES ('k', 'Pixel', 'permitido', 'pedir,receber', 1);",
        )
        .unwrap();
    }

    #[test]
    fn copia_antes_de_migrar_e_volta() {
        let d = dir("volta");
        let arq = d.join("biblioteca.db");
        banco_v12(&arq);
        let mut b = Banco::abrir(&arq).unwrap();
        assert_eq!(b.versao().unwrap(), MIGRACOES.len() as u32);
        assert_eq!(b.aparelho("k").unwrap().unwrap().permissoes, "pedir,receber,ouvir");
        let v = listar(&arq);
        assert_eq!((v.len(), v[0].versao), (1, 12));
        // abrir de novo não copia mais nada
        drop(Banco::abrir(&arq).unwrap());
        assert_eq!(listar(&arq).len(), 1);
        // uso depois da migração, e a volta à cópia
        b.gravar_faixas(
            1,
            &[Faixa {
                caminho: "D:\\m\\b.flac".into(),
                ..Default::default()
            }],
        )
        .unwrap();
        drop(b);
        pedir_volta(&arq, Some(&v[0])).unwrap();
        assert_eq!(volta_pedida(&arq).unwrap().versao, 12);
        // com o app aberto, mais uma conexão não troca o arquivo por baixo das outras
        assert_eq!(Banco::abrir(&arq).unwrap().linhas_colecao().unwrap().len(), 2);
        assert!(atender_volta(&arq).unwrap());
        let b = Banco::abrir(&arq).unwrap();
        let faixas = b.linhas_colecao().unwrap();
        assert_eq!(faixas.len(), 1, "voltou à cópia");
        assert!(faixas[0].amada);
        assert!(volta_pedida(&arq).is_none());
        // o banco de antes da volta ficou guardado, com a faixa nova
        let com_b = listar(&arq)
            .into_iter()
            .filter(|c| {
                let c = Connection::open_with_flags(&c.arquivo, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
                c.query_row("SELECT count(*) FROM faixas", [], |r| r.get::<_, i64>(0))
                    .unwrap()
                    == 2
            })
            .count();
        assert_eq!(com_b, 1);
        drop(b);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sem_copia_nao_migra() {
        let d = dir("sem");
        let arq = d.join("biblioteca.db");
        banco_v12(&arq);
        // `copias` é um arquivo: não dá para criar a pasta
        std::fs::write(d.join("copias"), b"x").unwrap();
        assert!(matches!(Banco::abrir(&arq), Err(Erro::SemCopia(_))));
        let c = Connection::open(&arq).unwrap();
        let v: u32 = c.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(v, 12, "o banco ficou como estava");
        drop(c);
        std::fs::remove_file(d.join("copias")).unwrap();
        assert!(Banco::abrir(&arq).is_ok());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ficam_as_mais_novas() {
        let d = dir("poda");
        let arq = d.join("biblioteca.db");
        let b = Banco::abrir(&arq).unwrap();
        assert!(listar(&arq).is_empty(), "banco novo não tem o que copiar");
        for _ in 0..5 {
            fazer(&b.conn, &arq, b.versao().unwrap()).unwrap();
        }
        assert_eq!(listar(&arq).len(), GUARDAR);
        drop(b);
        let _ = std::fs::remove_dir_all(&d);
    }
}
