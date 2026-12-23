//! Nenhuma chave gravada pode mudar de valor: `chaves-2.5.1.tsv` tem o que as funções da 2.5.1 (uma cópia em cada
//! crate) davam para a amostra, gravado antes de virarem uma só. Uma diferença aqui é uma chave que o banco, um JSON
//! ou o celular de outra versão não reconhece mais: não regrave o arquivo, faça a migração
//! (a tabela de `core_model::chaves` diz onde cada uma está guardada).

use core_model::{chaves, texto};

include!("amostra.inc");

/// Chama `f` com a posição na amostra e o texto, e compara com o que a 2.5.1 dava.
fn conferir(nome: &str, f: impl Fn(usize, &str) -> String) {
    let mut n = 0;
    let mut mudou = Vec::new();
    for l in include_str!("chaves-2.5.1.tsv").lines() {
        let mut p = l.splitn(3, '\t');
        let (Some(k), Some(i), Some(era)) = (p.next(), p.next(), p.next()) else {
            panic!("linha torta: {l}");
        };
        if k != nome {
            continue;
        }
        n += 1;
        let i: usize = i.parse().unwrap();
        let agora = f(i, AMOSTRA[i]).escape_default().to_string();
        if agora != era {
            mudou.push(format!("{:?}: era {era}, agora {agora}", AMOSTRA[i]));
        }
    }
    assert_eq!(n, AMOSTRA.len(), "{nome}: a amostra e o arquivo não combinam");
    assert!(mudou.is_empty(), "{nome} mudou:\n{}", mudou.join("\n"));
}

/// O segundo texto das chaves de dois campos.
fn outro(i: usize) -> &'static str {
    AMOSTRA[(i * 7 + 3) % AMOSTRA.len()]
}

#[test]
fn dobras() {
    conferir("dobrar", |_, s| texto::dobrar(s));
    conferir("dobrar_pipeline", |_, s| texto::dobrar(s));
    conferir("tokens", |_, s| texto::tokens(s).join("\u{1}"));
    conferir("comparavel", |_, s| texto::comparavel(s));
    conferir("religar", |_, s| texto::so_letras_sem_acento(s));
}

#[test]
fn chaves_de_musica_album_e_artista() {
    conferir("artista", |_, s| chaves::artista(s));
    conferir("album_sem_edicao", |_, s| chaves::album_sem_edicao(s));
    conferir("album_aproximado", |i, s| chaves::album(outro(i), s));
    conferir("musica", |_, s| chaves::musica(s));
    // o artista é o primeiro do campo de várias vozes, como o catálogo faz
    let primeiro = |s: &'static str| s.split(';').map(str::trim).find(|x| !x.is_empty()).unwrap_or("");
    conferir("faixa", |i, s| chaves::faixa(primeiro(outro(i)), outro(i), 0, 7, s));
}

/// O arquivo foi gravado no Windows; nos outros sistemas a caixa do caminho pode contar (`CAIXA_NAO_CONTA`).
#[cfg(windows)]
#[test]
fn chaves_de_caminho() {
    // esta só existia na memória, com `\`
    conferir("caminho", |_, s| chaves::caminho(s).replace('/', "\\"));
    conferir("caminho_streaming", |_, s| chaves::caminho(s));
    conferir("caminho_nunca", |_, s| format!("l|{}|x", chaves::caminho(s)));
    conferir("caminho_absoluto", |_, s| {
        if s.contains(':') || s.starts_with("\\\\") {
            chaves::caminho_absoluto(std::path::Path::new(s))
        } else {
            String::new()
        }
    });
}
