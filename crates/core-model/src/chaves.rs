//! As chaves: quando duas coisas são a mesma. Uma função por tipo, e onde o valor fica guardado.
//!
//! | Chave | Onde fica | Pode mudar? |
//! |---|---|---|
//! | [`caminho`] | "nunca sugerir" do Verificador (`verificacoes`); o resto só na memória | não no Windows |
//! | [`caminho_absoluto`] | conferência de qualidade (JSON) | não no Windows |
//! | [`caixa_do_caminho`] | nome da trava de instância única, entre versões abertas ao mesmo tempo | não no Windows |
//! | [`musica`] | escolha do que vai ao celular, trocada entre os dois | não |
//! | [`faixa`] | catálogo do PC (`catalogo.chave`), de onde sai o ID que o celular guarda | não |
//! | [`album`] | manifesto da sincronia, preferências e banco do celular | não |
//! | [`artista`] | fotos e informações de artista (banco e arquivos) | não |
//! | [`album_sem_edicao`], [`titulo`] | só na memória | sim |
//!
//! As de agrupar a coleção (`chave_album`, `chave_artistas`) ficam em `core-library/src/agrupar.rs`: são as do
//! Dopamine e dependem do campo delimitado dele. O PC e o celular podem ter versões diferentes: mudar uma chave
//! "não" pede migração dos dois lados. O teste `chaves_gravadas` compara todas com as da 2.5.1.
//!
//! Outras comparações são de outra coisa e ficam onde são usadas, todas sobre [`crate::texto`]: título parecido
//! (`busca/faltando`, `spotify/casar`, `playlist_io`) e imagens (`core-meta/src/imagens`). O manifesto da conversão e o
//! cache de metadados guardam o texto quase como veio, de propósito: são o formato que o arquivo deles já tem.

use std::path::{Component, Path};

use crate::texto::{dobrar, sem_acento_latino, tokens};

/// O sistema trata `Faixa.flac` e `faixa.flac` como o mesmo arquivo? No Windows e no armazenamento do Android, sim.
/// No Linux não. No macOS depende do disco: na dúvida são dois, porque juntar arquivos diferentes perde um deles.
pub const CAIXA_NAO_CONTA: bool = cfg!(any(windows, target_os = "android"));

/// O texto do caminho sem diferença de maiúsculas, onde o sistema não faz diferença.
pub fn caixa_do_caminho(c: &str) -> String {
    caixa(c, CAIXA_NAO_CONTA)
}

fn caixa(c: &str, nao_conta: bool) -> String {
    if nao_conta { c.to_lowercase() } else { c.to_owned() }
}

/// O mesmo caminho, escrito com `/` ou `\` (o banco e as playlists trazem os dois, até de outro sistema).
pub fn caminho(c: &str) -> String {
    caixa_do_caminho(&c.replace('\\', "/"))
}

/// O caminho completo, sem `.` nem `..`: compara lugares do disco, sem abrir nada.
pub fn caminho_absoluto(p: &Path) -> String {
    let abs = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let mut partes: Vec<String> = Vec::new();
    for c in abs.components() {
        match c {
            Component::ParentDir => {
                partes.pop();
            }
            Component::CurDir | Component::RootDir => {}
            outro => partes.push(outro.as_os_str().to_string_lossy().into_owned()),
        }
    }
    caixa_do_caminho(&partes.join("/"))
}

/// Uma música da escolha do celular: o caminho relativo sem a extensão. A letra (`.lrc`) tem a chave da música dela.
/// Sempre em minúsculas, em todo sistema: é o que os dois lados trocam.
pub fn musica(rel: &str) -> String {
    let (pasta, nome) = rel.rsplit_once('/').map_or(("", rel), |(p, n)| (p, n));
    let nome = nome.rsplit_once('.').map_or(nome, |(n, _)| n);
    if pasta.is_empty() {
        nome.to_lowercase()
    } else {
        format!("{}/{}", pasta.to_lowercase(), nome.to_lowercase())
    }
}

/// Quem é a faixa, sem o arquivo: a mesma quando ela muda de lugar ou de formato. Sem título, vazia.
pub fn faixa(artista: &str, album: &str, disco: u32, numero: u32, titulo: &str) -> String {
    if titulo.is_empty() {
        return String::new();
    }
    [
        dobrar(artista),
        dobrar(album),
        disco.max(1).to_string(),
        numero.to_string(),
        dobrar(titulo),
    ]
    .join("|")
}

/// O disco, em qualquer edição: artista e álbum em minúsculas, sem os acentos latinos, sem o que está entre
/// parênteses ou colchetes ("Remastered", "Deluxe", o ano), sem "the" no começo do artista e só letras e números.
/// Sem título de álbum, vazia.
pub fn album(artista: &str, album: &str) -> String {
    fn limpar(s: &str) -> String {
        let mut fora = 0i32;
        let mut o = String::new();
        for c in s.chars() {
            match c {
                '(' | '[' | '{' => fora += 1,
                ')' | ']' | '}' => fora = (fora - 1).max(0),
                _ if fora > 0 => {}
                _ => o.extend(
                    c.to_lowercase()
                        .map(sem_acento_latino)
                        .map(|b| if b.is_alphanumeric() { b } else { ' ' }),
                ),
            }
        }
        o.split_whitespace().collect::<Vec<_>>().join(" ")
    }
    let al = limpar(album);
    if al.is_empty() {
        return String::new();
    }
    let ar = limpar(artista);
    let ar = ar.strip_prefix("the ").unwrap_or(&ar).replace(' ', "");
    format!("{ar}|{}", al.replace(' ', ""))
}

/// O artista, sem acento, caixa nem espaços ("Sigur Rós" = "sigurros").
pub fn artista(nome: &str) -> String {
    dobrar(nome).replace(' ', "")
}

const EDICAO: &[&str] = &[
    "deluxe",
    "remaster",
    "remastered",
    "expanded",
    "edition",
    "anniversary",
    "bonus",
    "version",
    "ed",
    "edicao",
];

/// O título do álbum para juntar cópias achadas na rede: as palavras, sem ano, sem "Deluxe", "Remaster"…
pub fn album_sem_edicao(album: &str) -> String {
    tokens(album)
        .into_iter()
        .filter(|t| {
            let ano =
                t.len() == 4 && (t.starts_with("19") || t.starts_with("20")) && t.chars().all(|c| c.is_ascii_digit());
            !ano && !EDICAO.contains(&t.as_str())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// O título de uma faixa sem o que vem entre parênteses ou colchetes no fim ("(Remastered 2011)", "[Ao Vivo]").
pub fn titulo(t: &str) -> String {
    let d = dobrar(t);
    let mut s = d.trim();
    while s.ends_with([')', ']']) {
        let Some(i) = s.rfind(['(', '[']) else { break };
        let resto = s[..i].trim_end();
        if resto.is_empty() {
            break;
        }
        s = resto;
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod testes {
    use super::*;

    /// No Linux e no macOS `Faixa.flac` e `faixa.flac` são dois arquivos.
    #[test]
    fn a_caixa_do_caminho_depende_do_sistema() {
        assert_eq!(caixa("/M/Ç/A.flac", true), "/m/ç/a.flac");
        assert_eq!(caixa("/M/Ç/A.flac", false), "/M/Ç/A.flac");
        let iguais = caminho("/m/Faixa.flac") == caminho("/m/faixa.flac");
        assert_eq!(iguais, CAIXA_NAO_CONTA);
        let iguais = caminho_absoluto(Path::new("m/Faixa.flac")) == caminho_absoluto(Path::new("m/faixa.flac"));
        assert_eq!(iguais, CAIXA_NAO_CONTA);
        assert_eq!(caminho("m\\a.flac"), caminho("m/a.flac"));
        assert_eq!(
            caminho_absoluto(Path::new("m/x/../a")),
            caminho_absoluto(Path::new("m/./a"))
        );
        // a do celular é a mesma em todo sistema
        assert_eq!(musica("Ártista/Álbum/01 X.FLAC"), "ártista/álbum/01 x");
    }

    #[test]
    fn o_que_cada_uma_junta() {
        assert_eq!(album("The Beatles", "Abbey Road (Remastered)"), "beatles|abbeyroad");
        assert_eq!(album("Beyoncé", "Ñ & ø"), "beyonce|no");
        assert_eq!(album("Beyonce\u{301}", "X"), album("Beyoncé", "X"));
        assert_eq!(album("x", "(1999)"), "");
        // o que vem depois dos parênteses conta; um que fecha sem abrir não atrapalha
        assert_eq!(album("x", "Um (Ao [Vivo] 2) Dois) (y) Três"), "x|umdoistres");
        assert_eq!(artista("Sigur Rós"), "sigurros");
        assert_eq!(album_sem_edicao("Back To Oakland (Remastered 2004)"), "back to oakland");
        assert_eq!(titulo("Canção [Ao Vivo]"), "cancao");
        assert_eq!(titulo("(Intro)"), "(intro)", "só parênteses: fica tudo");
        assert_eq!(faixa("Björk", "Post", 0, 1, "Army of Me"), "bjork|post|1|1|army of me");
        assert_eq!(faixa("Björk", "Post", 1, 1, ""), "");
    }
}
