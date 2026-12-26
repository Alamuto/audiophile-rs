//! Dados pessoais de mentira por todos os caminhos até o registro, sem dizer à segunda barreira quais são os nomes:
//! nada deles no arquivo local, na prévia nem no corpo enviado (docs/REGISTRO.md).

use std::borrow::Cow;
use std::io::{Read as _, Write as _};

use feedback::anonimo::Conhecidos;
use feedback::relato::{Correio, Rascunho, Relato, Tipo};
use feedback::trilha::{self, Valor};
use tracing_subscriber::prelude::*;

/// Curtos, comuns, com acento, com cara de erro e noutros alfabetos.
const NOMES: &[&str] = &[
    "Zé",
    "Vá",
    "U2",
    "Can",
    "Low",
    "Yes",
    "Sade",
    "Amor",
    "Óleo",
    "Björk",
    "Beyoncé",
    "Björk & Zé",
    "Queda Livre",
    "Memória Perdida",
    "Connection Lost",
    "Remote Control Error",
    "Ночь",
    "Кино",
    "夜",
    "宇多田ヒカル",
    "ليل",
    "김광석",
    "Αγάπη",
    "עידן",
    "C:\\Users\\Beltrana\\Music\\Zé\\Amor.flac",
    "/storage/emulated/0/Music/Vá/01 Óleo.mp3",
    "beltrana@exemplo.com",
    "https://exemplo.com/busca?q=Sade&token=abc123",
    "192.168.77.31",
    "fe80::1c2d:3e4f:5a6b:7c8d",
    "Rede da Beltrana 5G",
    "s3nh4-secreta",
    "a letra inteira que alguém canta de madrugada",
];

#[derive(Debug)]
#[allow(dead_code)]
enum Acao {
    Tocar { faixa: String, artista: String },
    Buscar(String),
    Renomear { id: i64, para: String, de: Option<String> },
    Varias(Vec<String>),
}

fn injetar(n: &str) {
    let s = n.to_owned();
    tracing::warn!("não deu para abrir {s}: {}", std::io::Error::other(s.clone()));
    tracing::error!(faixa = %s, artista = ?s, senha = %s, "erro ao gravar");
    tracing::info!(target: "iroh", "peer {s} connected");
    // o nome dentro de mensagens conhecidas: a frase fica, ele não
    for m in [
        "Key \"@\" was already used. If you are using LazyColumn/Row please make sure you provide a unique key for each item.",
        "@: open failed: ENOENT (No such file or directory)",
        "Input dispatching timed out (@ is not responding. Waited 5001ms for @)",
        "não achei @ em @",
        "sem contato com o PC: @",
    ] {
        let m = m.replace('@', &s);
        tracing::warn!(erro = %m, "falhou");
        trilha::aviso("aviso.erro", &[("motivo", Valor::de_fora(&m))]);
    }
    for a in [
        Acao::Tocar {
            faixa: s.clone(),
            artista: s.clone(),
        },
        Acao::Buscar(s.clone()),
        Acao::Renomear {
            id: 7,
            para: s.clone(),
            de: Some(s.clone()),
        },
        Acao::Varias(vec![s.clone(), s.clone()]),
    ] {
        let (nome, dados) = trilha::acao(&a);
        let campos = [
            ("dados", Valor::Limpo(dados)),
            ("alvo", trilha::cod("album", &s).into()),
        ];
        let op = trilha::comecar_acao(&nome, &campos);
        trilha::terminar(op, "falhou", &[("motivo", Valor::de_fora(&s))]);
    }
    trilha::evento("texto.digitou", &[("tamanho", Valor::tamanho(&s))]);
    trilha::aviso(
        "pedido.falhou",
        &[("codigo", Valor::chave(&s)), ("motivo", Valor::debug(&Some(s.clone())))],
    );
    trilha::momento(&[("toca", trilha::cod("faixa", &s).into())]);
}

/// Sem os códigos: as letras deles são sorteadas.
fn sem_codigos(t: &str) -> String {
    let codigo = |p: &str| {
        let mut p = p.trim_end_matches(|c: char| ",}])".contains(c)).rsplitn(2, ':');
        let (c, tipo) = (p.next().unwrap_or(""), p.next());
        tipo.filter(|_| c.len() == 6 && c.is_ascii()).map(str::to_owned)
    };
    t.split(' ')
        .map(|p| codigo(p).unwrap_or_else(|| p.to_owned()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn limpo(onde: &str, t: &str) {
    let t = t.lines().map(sem_codigos).collect::<Vec<_>>().join("\n");
    for n in NOMES {
        // e cada pedaço que não seja do inglês técnico
        let pedacos = n
            .split(['\\', '/', ' ', '&', '?', '='])
            .filter(|p| p.chars().count() > 2 && !p.is_ascii());
        for p in std::iter::once(*n).chain(pedacos).chain(["eltrana", "s3nh4", "abc123"]) {
            let achou = t.match_indices(p).any(|(i, _)| {
                let antes = t[..i].chars().next_back().is_some_and(char::is_alphanumeric);
                let depois = t[i + p.len()..].chars().next().is_some_and(char::is_alphanumeric);
                !antes && !depois
            });
            let linhas: Vec<_> = t.lines().filter(|l| l.contains(p)).take(5).collect();
            assert!(!achou, "{p:?} em {onde}:\n{}", linhas.join("\n"));
        }
    }
}

/// O receptor de mentira: aceita um relato e devolve o pedido inteiro.
fn receber(l: std::net::TcpListener) -> String {
    let (mut s, _) = l.accept().unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
    let (mut b, mut p) = (Vec::new(), vec![0u8; 65536]);
    loop {
        let n = s.read(&mut p).unwrap();
        b.extend_from_slice(&p[..n]);
        let t = String::from_utf8_lossy(&b).to_string();
        let Some((cab, corpo)) = t.split_once("\r\n\r\n") else {
            continue;
        };
        let falta = cab
            .to_lowercase()
            .lines()
            .find_map(|l| l.strip_prefix("content-length: ")?.trim().parse::<usize>().ok())
            .is_none_or(|n| corpo.len() < n);
        if !falta || n == 0 {
            let r = "HTTP/1.1 201 Created\r\ncontent-type: application/json\r\ncontent-length: 12\r\n\
                     connection: close\r\n\r\n{\"numero\":1}";
            let _ = s.write_all(r.as_bytes());
            return t;
        }
    }
}

#[test]
fn nada_pessoal_no_arquivo_na_previa_nem_no_que_sai() {
    let d = std::env::temp_dir().join(format!("anonimato-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    assert!(trilha::ligar(&d.join("logs")).is_none());
    tracing_subscriber::registry().with(trilha::Camada).init();
    for n in NOMES {
        injetar(n);
    }
    trilha::gravar_ja();
    for a in ["trilha.txt", "passos.txt"] {
        let t = std::fs::read_to_string(d.join("logs").join(a)).unwrap();
        assert!(t.lines().count() > NOMES.len() * 4, "{a} guardou tudo");
        limpo(a, &t);
    }

    // sem dizer quais são os nomes: a segunda barreira não tem o que procurar
    let r = Relato::montar(
        Rascunho {
            tipo: Tipo::Problema,
            gravidade: None,
            nota: None,
            contato: String::new(),
            campos: vec![(Cow::Borrowed("O que aconteceu"), "parou".to_owned())],
            com_dados: true,
            com_musicas: false,
            registro: None,
            retrato: vec![],
            detalhe: vec![],
            legenda: vec![],
            sistema: String::new(),
        },
        &Conhecidos::default(),
        "abc",
        "pt-BR",
    )
    .unwrap();
    limpo("prévia", &r.previa());

    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let c = Correio::novo(&d, &format!("http://{}", l.local_addr().unwrap()));
    let recebe = std::thread::spawn(move || receber(l));
    c.guardar(&r).unwrap();
    c.entregar().unwrap();
    let corpo = recebe.join().unwrap();
    assert!(corpo.len() > 10_000, "o registro foi junto");
    limpo("corpo", &corpo.replace("\\n", "\n").replace("\\\\", "\\"));
    let _ = std::fs::remove_dir_all(&d);
}
