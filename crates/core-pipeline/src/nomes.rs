//! Padrão de nomes (porte do `build_rename_target` do Audiophile em Python): o padrão
//! `{artist}/{album}/{track:02d} {title}` monta o caminho de saída a partir das tags. A barra (`/` ou
//! `\`) separa pastas no padrão; dentro dos valores ela vira `_` (AC/DC não cria uma pasta "AC").
//! Usado pela conversão (R4.4).
//!
//! Campos: `artist`, `title`, `album`, `date`, `track`, `genre` (os do Python) e, a mais, `albumartist`,
//! `disc` e `year`. Formatos como no `str.format` do Python, no que importa aqui: `{track:02d}`, largura,
//! alinhamento e corte (`{title:.20}`). Campo desconhecido ou formato inválido: o padrão não vale (`None`).

use std::path::{Path, PathBuf};

use crate::arquivos::limpar_nome;

/// Sem caminho maior que isso no Windows (sem o `\\?\`, players e pendrives não abrem).
pub const CAMINHO_MAX: usize = 259;
/// Pasta de um campo vazio no padrão com subpastas.
pub const PASTA_DESCONHECIDA: &str = "Desconhecido";

/// As tags que o padrão usa.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tags {
    pub artista: String,
    pub artista_album: String,
    pub titulo: String,
    pub album: String,
    pub data: String,
    pub faixa: String,
    pub disco: String,
    pub genero: String,
}

/// O padrão tem pastas? (`{artist}/{album}/{title}`): então ele vale a partir da raiz da saída.
pub fn tem_pastas(padrao: &str) -> bool {
    segmentos(padrao).len() > 1
}

fn segmentos(padrao: &str) -> Vec<&str> {
    padrao
        .trim()
        .split(['/', '\\'])
        .filter(|s| !s.trim().is_empty())
        .collect()
}

/// "3/12" → "3".
fn so_o_numero(v: &str) -> String {
    v.split('/').next().unwrap_or("").trim().to_owned()
}

fn valor(campo: &str, t: &Tags, stem: &str) -> Option<String> {
    Some(match campo {
        "artist" => {
            if t.artista.trim().is_empty() {
                "Artista desconhecido".into()
            } else {
                t.artista.clone()
            }
        }
        "albumartist" => {
            let a = if t.artista_album.trim().is_empty() {
                &t.artista
            } else {
                &t.artista_album
            };
            if a.trim().is_empty() {
                "Artista desconhecido".into()
            } else {
                a.clone()
            }
        }
        "title" => {
            if t.titulo.trim().is_empty() {
                stem.into()
            } else {
                t.titulo.clone()
            }
        }
        "album" => t.album.clone(),
        "date" => t.data.clone(),
        "year" => t.data.chars().take_while(char::is_ascii_digit).take(4).collect(),
        "track" => so_o_numero(&t.faixa),
        "disc" => so_o_numero(&t.disco),
        "genre" => t.genero.clone(),
        _ => return None,
    })
}

/// Aplica uma especificação de formato do Python a um texto. Números (só dígitos) aceitam `d`.
fn formatar(v: &str, spec: &str) -> Option<String> {
    if spec.is_empty() {
        return Some(v.to_owned());
    }
    let mut c: Vec<char> = spec.chars().collect();
    let tipo = match c.last() {
        Some('d') => {
            c.pop();
            Some('d')
        }
        Some('s') => {
            c.pop();
            Some('s')
        }
        _ => None,
    };
    // [[preenchimento]alinhamento][0][largura][.precisão]
    let (mut preencher, mut alinhar) = (' ', None);
    if c.len() >= 2 && matches!(c[1], '<' | '>' | '^') {
        preencher = c[0];
        alinhar = Some(c[1]);
        c.drain(..2);
    } else if !c.is_empty() && matches!(c[0], '<' | '>' | '^') {
        alinhar = Some(c[0]);
        c.remove(0);
    }
    let resto: String = c.into_iter().collect();
    let (largura_txt, precisao) = match resto.split_once('.') {
        Some((l, p)) => (l.to_owned(), Some(p.parse::<usize>().ok()?)),
        None => (resto, None),
    };
    let zeros = largura_txt.starts_with('0') && largura_txt.len() > 1;
    let largura: usize = if largura_txt.is_empty() {
        0
    } else {
        largura_txt.parse().ok()?
    };
    let numero = !v.is_empty() && v.chars().all(|ch| ch.is_ascii_digit());
    let mut s = if tipo == Some('d') {
        if v.is_empty() {
            // '{track:02d}' sem faixa: vazio (o Python não quebra)
            return Some(String::new());
        }
        if !numero {
            return Some(v.to_owned());
        }
        if zeros && alinhar.is_none() {
            preencher = '0';
            alinhar = Some('>');
        }
        v.trim_start_matches('0').to_owned().chars().collect::<String>()
    } else {
        v.to_owned()
    };
    if tipo == Some('d') && s.is_empty() {
        s = "0".into();
    }
    if let Some(p) = precisao
        && tipo != Some('d')
    {
        s = s.chars().take(p).collect();
    }
    let n = s.chars().count();
    if n < largura {
        let falta = largura - n;
        let padrao_num = if numero && tipo == Some('d') { '>' } else { '<' };
        let (esq, dir) = match alinhar.unwrap_or(padrao_num) {
            '>' => (falta, 0),
            '^' => (falta / 2, falta - falta / 2),
            _ => (0, falta),
        };
        s = format!(
            "{}{s}{}",
            preencher.to_string().repeat(esq),
            preencher.to_string().repeat(dir)
        );
    }
    Some(s)
}

/// Aplica um segmento do padrão. `None`: campo desconhecido, chave sem fechar, acesso a atributo.
fn aplicar(seg: &str, t: &Tags, stem: &str) -> Option<String> {
    let mut out = String::new();
    let mut it = seg.chars().peekable();
    while let Some(ch) = it.next() {
        match ch {
            '{' if it.peek() == Some(&'{') => {
                it.next();
                out.push('{');
            }
            '}' if it.peek() == Some(&'}') => {
                it.next();
                out.push('}');
            }
            '{' => {
                let mut dentro = String::new();
                loop {
                    match it.next()? {
                        '}' => break,
                        c => dentro.push(c),
                    }
                }
                let (campo, spec) = dentro.split_once(':').unwrap_or((&dentro, ""));
                if campo.contains(['.', '[', '!']) {
                    return None;
                }
                let v = valor(campo.trim(), t, stem)?;
                // a barra dentro do valor não vira pasta
                out.push_str(&formatar(&v.replace(['/', '\\'], "_"), spec)?);
            }
            '}' => return None,
            c => out.push(c),
        }
    }
    Some(out)
}

/// O caminho novo de `destino` segundo o padrão. Sem pastas no padrão, só o nome muda (na mesma pasta);
/// com pastas, ele vale a partir de `raiz` (a pasta de saída). A extensão fica a original.
pub fn alvo(destino: &Path, padrao: &str, tags: &Tags, raiz: Option<&Path>) -> Option<PathBuf> {
    let segs = segmentos(padrao);
    if segs.is_empty() {
        return None;
    }
    let stem = destino
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let partes: Vec<String> = segs.iter().map(|s| aplicar(s, tags, &stem)).collect::<Option<_>>()?;
    let (nome, pastas) = partes.split_last()?;
    let ext = destino
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let novo = format!("{}{ext}", limpar_nome(nome));
    if pastas.is_empty() {
        return Some(caber(&destino.with_file_name(novo)));
    }
    let base = raiz
        .map(Path::to_path_buf)
        .or_else(|| destino.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let mut p = base;
    for f in pastas {
        let limpo = f.trim_matches([' ', '.', '_']);
        p.push(if limpo.is_empty() {
            PASTA_DESCONHECIDA.to_owned()
        } else {
            limpar_nome(f)
        });
    }
    Some(caber(&p.join(novo)))
}

/// No Windows, encurta o NOME para o caminho caber em [`CAMINHO_MAX`]; um sufixo curto do nome original
/// (`~` + 6 do SHA-1, como no Python) evita que dois nomes longos parecidos virem o mesmo.
pub fn caber(p: &Path) -> PathBuf {
    caber_em(p, CAMINHO_MAX, cfg!(windows))
}

fn caber_em(p: &Path, limite: usize, windows: bool) -> PathBuf {
    let total = p.to_string_lossy().chars().count();
    if !windows || total <= limite {
        return p.to_path_buf();
    }
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let n = stem.chars().count();
    let sobra = total - limite;
    let Some(manter) = n.checked_sub(sobra + 7).filter(|&m| m >= 12) else {
        return p.to_path_buf(); // pastas fundas demais: encurtar o nome não resolve
    };
    let marca = &sha1_smol::Sha1::from(stem.as_bytes()).digest().to_string()[..6];
    let curto: String = stem.chars().take(manter).collect();
    p.with_file_name(format!("{}~{marca}{ext}", curto.trim_end_matches([' ', '.'])))
}

/// Nome livre: "musica (2).opus", "(3)"…; `reaproveitar` pode ser usado mesmo existindo (a saída anterior
/// da mesma música ao reconverter).
pub fn sem_colisao(alvo: &Path, reaproveitar: Option<&Path>) -> PathBuf {
    let livre = |p: &Path| !p.exists() || reaproveitar.is_some_and(|r| r == p);
    if livre(alvo) {
        return alvo.to_path_buf();
    }
    let stem = alvo
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = alvo
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|n| alvo.with_file_name(format!("{stem} ({n}){ext}")))
        .find(|p| livre(p))
        .expect("sempre acha")
}

#[cfg(test)]
mod testes {
    use super::*;

    fn tags() -> Tags {
        Tags {
            titulo: "Time".into(),
            artista: "Pink Floyd".into(),
            album: "DSOTM".into(),
            data: "1973-03-01".into(),
            ..Default::default()
        }
    }

    fn a(destino: &str, padrao: &str, t: &Tags) -> Option<PathBuf> {
        alvo(Path::new(destino), padrao, t, None)
    }

    #[test]
    fn basico_e_extensao() {
        assert_eq!(
            a("/x/musica.opus", "{artist} - {title}", &tags()),
            Some(PathBuf::from("/x/Pink Floyd - Time.opus"))
        );
        assert_eq!(
            a("/x/musica.flac", "{title}", &tags()).unwrap().extension().unwrap(),
            "flac"
        );
        assert_eq!(
            a("/x/m.opus", "{year} {title}", &tags()),
            Some(PathBuf::from("/x/1973 Time.opus"))
        );
    }

    #[test]
    fn campo_invalido_nao_vale() {
        assert_eq!(a("/x/m.opus", "{artist} - {campo_inexistente}", &tags()), None);
        assert_eq!(a("/x/m.opus", "{title.foo}", &tags()), None);
        assert_eq!(a("/x/m.opus", "{title", &tags()), None);
        assert_eq!(a("/x/m.opus", "", &tags()), None);
    }

    #[test]
    fn tag_vazia_usa_recheio() {
        let p = a("/x/musica.opus", "{artist} - {title}", &Tags::default()).unwrap();
        assert_eq!(p, PathBuf::from("/x/Artista desconhecido - musica.opus"));
    }

    #[test]
    fn numeros_e_formatos() {
        let mut t = tags();
        t.faixa = "3".into();
        assert_eq!(
            a("/x/m.opus", "{track:02d} - {title}", &t),
            Some(PathBuf::from("/x/03 - Time.opus"))
        );
        t.faixa = "3/12".into();
        assert_eq!(
            a("/x/m.opus", "{track} - {title}", &t),
            Some(PathBuf::from("/x/3 - Time.opus"))
        );
        t.faixa = String::new();
        assert_eq!(
            a("/x/m.opus", "{track:02d}{title}", &t),
            Some(PathBuf::from("/x/Time.opus"))
        );
        assert_eq!(formatar("Time", ">6"), Some("  Time".into()));
        assert_eq!(formatar("Time", ".2"), Some("Ti".into()));
        assert_eq!(formatar("7", "03d"), Some("007".into()));
        assert_eq!(
            formatar("Lado A", "02d"),
            Some("Lado A".into()),
            "texto com d fica como está"
        );
        assert_eq!(aplicar("{{literal}}", &t, ""), Some("{literal}".into()));
    }

    #[test]
    fn pastas_e_barra_nos_valores() {
        let mut t = tags();
        t.artista = "AC/DC".into();
        t.album = String::new();
        let p = alvo(
            Path::new("/x/sub/m.opus"),
            "{artist}/{album}/{title}",
            &t,
            Some(Path::new("/saida")),
        )
        .unwrap();
        assert_eq!(p, PathBuf::from("/saida/AC_DC/Desconhecido/Time.opus"));
        assert!(tem_pastas("{artist}\\{title}") && !tem_pastas("{artist} - {title}"));
    }

    #[test]
    fn caminho_longo_no_windows() {
        let nome = "n".repeat(300);
        let p = PathBuf::from(format!("C:/m/{nome}.opus"));
        let c = caber_em(&p, CAMINHO_MAX, true);
        assert!(c.to_string_lossy().chars().count() <= CAMINHO_MAX, "{}", c.display());
        assert!(c.file_stem().unwrap().to_string_lossy().contains('~'));
        assert_eq!(caber_em(&p, CAMINHO_MAX, false), p);
        assert_eq!(
            caber_em(Path::new("C:/curto.opus"), CAMINHO_MAX, true),
            PathBuf::from("C:/curto.opus")
        );
    }

    #[test]
    fn colisoes() {
        let t = crate::testes_comuns::Tmp::new("nomes-col");
        let alvo = t.0.join("musica.mp3");
        assert_eq!(sem_colisao(&alvo, None), alvo);
        std::fs::write(&alvo, b"x").unwrap();
        assert_eq!(sem_colisao(&alvo, None), t.0.join("musica (2).mp3"));
        assert_eq!(
            sem_colisao(&alvo, Some(&alvo)),
            alvo,
            "a saída anterior da mesma música"
        );
        std::fs::write(t.0.join("musica (2).mp3"), b"x").unwrap();
        assert_eq!(sem_colisao(&alvo, None), t.0.join("musica (3).mp3"));
    }
}
