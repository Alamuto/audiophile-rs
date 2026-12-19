//! Pacote de diagnóstico: um `.zip` com o que ajuda a entender um problema, para o usuário mandar.
//! Leva logs, configuração e estatísticas do banco. Não leva o banco nem chaves: a configuração
//! passa por `sem_segredos` antes de entrar.

use std::io::Write;
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;

use crate::Motor;

/// Chaves cujo valor nunca sai da máquina, em qualquer nível do TOML.
const SEGREDOS: &[&str] = &["senha", "password", "token", "chave", "key", "segredo", "secret"];

/// Troca por "***" o valor de qualquer campo com nome de segredo.
pub fn sem_segredos(v: &mut toml::Value) {
    match v {
        toml::Value::Table(t) => {
            for (k, valor) in t.iter_mut() {
                let k = k.to_lowercase();
                if SEGREDOS.iter().any(|s| k.contains(s)) {
                    *valor = toml::Value::String("***".into());
                } else {
                    sem_segredos(valor);
                }
            }
        }
        toml::Value::Array(a) => a.iter_mut().for_each(sem_segredos),
        _ => {}
    }
}

/// Troca qualquer e-mail do texto por `***@***` (o contato do MusicBrainz, nomes em logs): o pacote vai para
/// outra pessoa e o e-mail do usuário não sai da máquina.
pub fn sem_emails(texto: &str) -> String {
    let b = texto.as_bytes();
    let local = |c: u8| c.is_ascii_alphanumeric() || b"._%+-".contains(&c);
    let dominio = |c: u8| c.is_ascii_alphanumeric() || c == b'.' || c == b'-';
    let mut saida = String::with_capacity(texto.len());
    let mut copiado = 0;
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'@' {
            let mut ini = i;
            while ini > copiado && local(b[ini - 1]) {
                ini -= 1;
            }
            let mut fim = i + 1;
            while fim < b.len() && dominio(b[fim]) {
                fim += 1;
            }
            let dom = texto[i + 1..fim].trim_end_matches('.');
            let fim = i + 1 + dom.len();
            let partes: Vec<&str> = dom.split('.').collect();
            if ini < i && partes.len() >= 2 && partes.iter().all(|p| !p.is_empty()) {
                saida.push_str(&texto[copiado..ini]);
                saida.push_str("***@***");
                copiado = fim;
                i = fim;
                continue;
            }
        }
        i += 1;
    }
    saida.push_str(&texto[copiado..]);
    saida
}

/// Troca a pasta pessoal por `<pasta pessoal>`: o caminho dela traz o nome da conta do Windows
/// (`C:\\Users\\Fulano`), muitas vezes o nome da pessoa. Pega as formas com `\\`, `\\\\` (JSON, TOML, Debug) e `/`,
/// sem olhar a caixa, e também as pastas de outras contas.
pub fn sem_pasta_pessoal(texto: &str) -> String {
    const TROCA: &str = "<pasta pessoal>";
    let b = texto.as_bytes();
    let barra = |i: usize| -> usize {
        // quantos bytes de separador há em `i` (uma barra, ou várias: escapadas uma ou mais vezes)
        b[i..].iter().take_while(|c| matches!(c, b'\\' | b'/')).count()
    };
    let mut saida = String::with_capacity(texto.len());
    let mut copiado = 0;
    let mut i = 0;
    while i < b.len() {
        // "C:\Users\" / "/home/" / "/Users/"
        let fim_raiz = if b[i].is_ascii_alphabetic() && b.get(i + 1) == Some(&b':') {
            let s = barra(i + 2);
            let j = i + 2 + s;
            (s > 0 && b.get(j..j + 5).is_some_and(|p| p.eq_ignore_ascii_case(b"users"))).then_some(j + 5)
        } else if b[i] == b'/' && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b"/\\:".contains(&b[i - 1]))) {
            [&b"/home"[..], b"/Users"]
                .iter()
                .find(|r| b[i..].starts_with(r))
                .map(|r| i + r.len())
        } else {
            None
        };
        if let Some(j) = fim_raiz {
            let s = barra(j);
            let ini = j + s;
            // o nome vai até a próxima barra, ou até algo que não cabe num nome de pasta do Windows
            let fim = b[ini..]
                .iter()
                .position(|c| b"\\/\"'<>|:*?\n\r\t,;)]}".contains(c))
                .map_or(b.len(), |n| ini + n);
            let nome = &texto[ini..fim];
            if s > 0 && !nome.is_empty() && !nome.eq_ignore_ascii_case("public") {
                saida.push_str(&texto[copiado..i]);
                saida.push_str(TROCA);
                copiado = fim;
                i = fim;
                continue;
            }
        }
        i += 1;
    }
    saida.push_str(&texto[copiado..]);
    saida
}

/// O nome da conta do Windows fora de um caminho ("de ana na máquina"): só quando é inconfundível.
fn sem_conta(texto: &str, conta: &str) -> String {
    if conta.chars().count() < 4
        || ["user", "admin", "usuario", "music", "audiophile"].contains(&conta.to_lowercase().as_str())
    {
        return texto.to_owned();
    }
    let mut saida = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(i) = resto.find(conta) {
        let letra = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
        let fim = i + conta.len();
        saida.push_str(&resto[..i]);
        if letra(saida.chars().next_back()) || letra(resto[fim..].chars().next()) {
            saida.push_str(conta);
        } else {
            saida.push_str("<conta>");
        }
        resto = &resto[fim..];
    }
    saida.push_str(resto);
    saida
}

/// O texto como vai no pacote: sem e-mail, sem a pasta pessoal e sem o nome da conta do computador.
fn limpo(texto: &str) -> String {
    let t = sem_pasta_pessoal(&sem_emails(texto));
    match std::env::var("USERNAME").or_else(|_| std::env::var("USER")) {
        Ok(c) => sem_conta(&t, c.trim()),
        Err(_) => t,
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ErroDiagnostico {
    #[error("disco: {0}")]
    Disco(#[from] std::io::Error),
    #[error("zip: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error(transparent)]
    Motor(#[from] crate::Erro),
}

/// Pedidos da esteira que entram no pacote.
const LIMITE_PEDIDOS: usize = 200;

/// Monta o pacote em `saida` e devolve o caminho.
pub fn gerar(motor: &Motor, saida: &Path) -> Result<PathBuf, ErroDiagnostico> {
    if let Some(pai) = saida.parent() {
        std::fs::create_dir_all(pai)?;
    }
    let mut z = zip::ZipWriter::new(std::fs::File::create(saida)?);
    let op = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let mut cfg = toml::Value::try_from(motor.config()).expect("config sempre serializa");
    sem_segredos(&mut cfg);
    z.start_file("config.toml", op)?;
    z.write_all(limpo(&toml::to_string_pretty(&cfg).unwrap_or_default()).as_bytes())?;

    let (contagens, versao, erros) = motor.com_banco(|b| Ok((b.contagens()?, b.versao()?, b.erros(200)?)))?;
    let resumo = serde_json::json!({
        "programa": env!("CARGO_PKG_VERSION"),
        "sistema": std::env::consts::OS,
        "arquitetura": std::env::consts::ARCH,
        "versao_do_banco": versao,
        "pastas": contagens.pastas,
        "faixas": contagens.faixas,
        "albuns": contagens.albuns,
        "artistas": contagens.artistas,
        "capas": contagens.capas,
        "faixas_sem_capa": contagens.sem_capa,
        "faixas_com_erro": contagens.com_erro,
        "bytes": contagens.bytes,
        "duracao_ms": contagens.duracao_ms,
        "erros_de_leitura": erros.iter().map(|(c, e)| serde_json::json!({"arquivo": c, "erro": e})).collect::<Vec<_>>(),
    });
    z.start_file("resumo.json", op)?;
    z.write_all(limpo(&serde_json::to_string_pretty(&resumo).unwrap_or_default()).as_bytes())?;

    // a esteira (R4.7): os últimos pedidos, a última rodada da curadoria e o "PC acordado"
    let pedidos: Vec<serde_json::Value> = motor
        .pedidos(LIMITE_PEDIDOS)
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            let mut laudo = p.laudo.clone();
            // os níveis do espectro (512 números por faixa) só servem para a tela desenhar
            if let Some(arqs) = laudo.pointer_mut("/espectro/arquivos").and_then(|v| v.as_array_mut()) {
                for a in arqs {
                    if let Some(o) = a.as_object_mut() {
                        o.remove("niveis");
                    }
                }
            }
            serde_json::json!({
                "id": p.id, "tipo": format!("{:?}", p.tipo), "origem": p.origem, "estado": p.estado.chave(),
                "titulo": p.titulo, "pasta_fonte": p.pasta_fonte, "pasta_album": p.pasta_album,
                "erro": p.erro, "tentativas": p.tentativas, "consulta": p.consulta,
                "criado": p.criado, "atualizado": p.atualizado, "laudo": laudo,
            })
        })
        .collect();
    z.start_file("esteira/pedidos.json", op)?;
    z.write_all(limpo(&serde_json::to_string_pretty(&pedidos).unwrap_or_default()).as_bytes())?;
    z.start_file("esteira/curadoria.json", op)?;
    z.write_all(limpo(&serde_json::to_string_pretty(&motor.curadoria_ultima()).unwrap_or_default()).as_bytes())?;
    z.start_file("esteira/pc-acordado.json", op)?;
    let acordado = serde_json::json!({
        "manter_acordado": motor.config().esteira.manter_acordado,
        "ativo": motor.acordado(),
    });
    z.write_all(acordado.to_string().as_bytes())?;

    let dir_logs = motor.locais().logs();
    if let Ok(entradas) = std::fs::read_dir(&dir_logs) {
        let mut logs: Vec<PathBuf> = entradas
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with(crate::logs::PREFIXO))
            })
            .collect();
        logs.sort();
        for p in logs {
            if let (Some(nome), Ok(bytes)) = (p.file_name(), std::fs::read(&p)) {
                z.start_file(format!("logs/{}", nome.to_string_lossy()), op)?;
                z.write_all(limpo(&String::from_utf8_lossy(&bytes)).as_bytes())?;
            }
        }
    }
    z.finish()?;
    Ok(saida.to_path_buf())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn segredos_nao_saem() {
        let mut v: toml::Value = toml::from_str(
            "nome = 'x'\n[conta]\nsenha = 'abc'\napi_key = 'k'\n[[aparelhos]]\ntoken = 't'\nnome = 'cel'\n",
        )
        .unwrap();
        sem_segredos(&mut v);
        let s = toml::to_string(&v).unwrap();
        assert!(!s.contains("abc") && !s.contains("'k'") && !s.contains("\"k\"") && !s.contains("\"t\""));
        assert!(s.contains("cel"));
    }

    #[test]
    fn emails_nao_saem() {
        assert_eq!(
            sem_emails(
                "contato_musicbrainz = \"ana.b+x@exemplo.com.br\"
fim."
            ),
            "contato_musicbrainz = \"***@***\"
fim."
        );
        assert_eq!(sem_emails("de ana@x.io, bia@y.org."), "de ***@***, ***@***.");
        // não é e-mail: fica
        for t in ["@usuario", "a@b", "x@.com", "foo@bar.", "preço: 3 @ 4", "já"] {
            assert_eq!(sem_emails(t), t);
        }
    }

    #[test]
    fn pasta_pessoal_nao_sai() {
        for (de, para) in [
            (
                r"abrindo C:\Users\Ana Maria\Music\a.flac",
                r"abrindo <pasta pessoal>\Music\a.flac",
            ),
            (r#"{"p":"C:\\Users\\Ana\\x"}"#, r#"{"p":"<pasta pessoal>\\x"}"#),
            (r#"pasta = "c:/users/Ana""#, r#"pasta = "<pasta pessoal>""#),
            ("em /home/ana/Música, fim", "em <pasta pessoal>/Música, fim"),
            (r"C:\Users\Public\Music", r"C:\Users\Public\Music"),
            (r"D:\music\Usher\a.flac", r"D:\music\Usher\a.flac"),
            ("https://x.io/home/pagina", "https://x.io/home/pagina"),
        ] {
            assert_eq!(sem_pasta_pessoal(de), para);
        }
        assert_eq!(
            sem_conta("de Beltrana em PC-Beltrana, Beltranazinha", "Beltrana"),
            "de <conta> em PC-<conta>, Beltranazinha"
        );
        assert_eq!(
            sem_conta("Ana canta", "Ana"),
            "Ana canta",
            "nome curto: pode ser um artista"
        );
    }
}
