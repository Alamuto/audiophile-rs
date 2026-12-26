//! Tira de um texto o que identifica alguém (AFAZERES, 2a): nomes conhecidos, caminhos, IPs, identificadores,
//! e-mails, segredos e textos citados viram códigos. O mesmo nome vira sempre o mesmo código no mesmo envio, para
//! o registro continuar legível.

use std::collections::HashMap;

use aho_corasick::{AhoCorasick, MatchKind};

/// O que se sabe de antemão que não pode sair.
#[derive(Default, Clone)]
pub struct Conhecidos {
    /// Nomes da conta do computador, dos serviços, dos aparelhos e de outras pessoas da rede.
    pub nomes: Vec<String>,
    /// Senhas, chaves e sessões.
    pub segredos: Vec<String>,
    /// Faixas, álbuns e artistas.
    pub musicas: Vec<String>,
}

/// Palavras do próprio registro: como nome de música ou de conta, cobri-las só o tornaria ilegível.
const COMUNS: &[&str] = &[
    "admin",
    "aviso",
    "erro",
    "user",
    "usuario",
    "audiophile",
    "music",
    "album",
    "passo",
    "engine",
    "queda",
    "soulseek",
    "config",
];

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

pub struct Anonimo {
    busca: Option<AhoCorasick>,
    /// Por padrão achado: o tipo do código.
    tipos: Vec<&'static str>,
    codigos: HashMap<(&'static str, String), usize>,
    contagem: HashMap<&'static str, usize>,
    /// Códigos com o segredo daqui ([`crate::codigo`]), os mesmos em todo o registro, em vez de `<ip-1>`.
    chaveado: bool,
    /// A linha de agora nasceu limpa.
    do_programa: bool,
}

/// IPs, identificadores longos e e-mails de uma linha que está nascendo.
pub(crate) fn enderecos_em_codigo(t: &str) -> String {
    let mut a = Anonimo::novo(&Conhecidos::default());
    a.chaveado = true;
    a.numeros(&sem_emails(t))
}

impl Anonimo {
    pub fn novo(c: &Conhecidos) -> Self {
        let mut vistos: HashMap<String, &'static str> = HashMap::new();
        for (lista, tipo, min) in [
            (&c.segredos, "segredo", 4),
            (&c.nomes, "nome", 3),
            (&c.musicas, "música", 4),
        ] {
            for x in lista {
                let x = x.trim().to_lowercase();
                let numero = tipo == "música" && x.chars().all(|c| c.is_ascii_digit());
                if x.chars().count() >= min && !numero && (tipo == "segredo" || !COMUNS.contains(&x.as_str())) {
                    vistos.entry(x).or_insert(tipo);
                }
            }
        }
        let (padroes, tipos): (Vec<String>, Vec<&'static str>) = vistos.into_iter().unzip();
        let busca = (!padroes.is_empty())
            .then(|| {
                AhoCorasick::builder()
                    .match_kind(MatchKind::LeftmostLongest)
                    .build(&padroes)
                    .ok()
            })
            .flatten();
        Self {
            busca,
            tipos,
            codigos: HashMap::new(),
            contagem: HashMap::new(),
            chaveado: false,
            do_programa: false,
        }
    }

    fn codigo(&mut self, tipo: &'static str, valor: &str) -> String {
        if self.chaveado {
            return crate::codigo::de(tipo, &valor.to_lowercase()).to_string();
        }
        let cont = &mut self.contagem;
        let n = *self.codigos.entry((tipo, valor.to_lowercase())).or_insert_with(|| {
            let n = cont.entry(tipo).or_insert(0);
            *n += 1;
            *n
        });
        format!("<{tipo}-{n}>")
    }

    /// Um registro do app: tudo o que pode identificar vira código.
    pub fn registro(&mut self, texto: &str) -> String {
        let mut s = String::with_capacity(texto.len());
        for l in texto.lines() {
            // os caminhos primeiro: um nome trocado no meio deles esconderia onde acabam
            // no formato de agora o texto é do programa: uma palavra comum dele não é o nome de uma música
            self.do_programa = l.starts_with("# ") || l.split(' ').nth(3).is_some_and(crate::limpo::rastro_ok);
            let l = self.caminhos(&sem_emails(l));
            let l = self.citados(&l);
            let l = self.conhecidos(&l, true);
            s.push_str(&self.numeros(&l));
            s.push('\n');
        }
        s
    }

    /// O que a pessoa escreveu: fica como está, menos e-mails, caminhos, IPs, nomes conhecidos e segredos.
    pub fn escrito(&mut self, texto: &str) -> String {
        let mut s = Vec::new();
        for l in texto.lines() {
            let l = self.caminhos(&sem_emails(l));
            let l = self.conhecidos(&l, false);
            s.push(self.numeros(&l));
        }
        s.join("\n")
    }

    fn conhecidos(&mut self, t: &str, com_musicas: bool) -> String {
        let Some(busca) = self.busca.clone() else {
            return t.to_owned();
        };
        // as minúsculas podem mudar o tamanho em bytes (İ): letra a letra, só troca as que cabem no lugar
        let baixo: String = t
            .chars()
            .map(|c| {
                let mut m = c.to_lowercase();
                match (m.next(), m.next()) {
                    (Some(x), None) if x.len_utf8() == c.len_utf8() => x,
                    _ => c,
                }
            })
            .collect();
        let mut s = String::with_capacity(t.len());
        let mut copiado = 0;
        for m in busca.find_iter(&baixo) {
            let tipo = self.tipos[m.pattern().as_usize()];
            if tipo == "música" && !com_musicas {
                continue;
            }
            let antes = t[..m.start()].chars().next_back();
            let depois = t[m.end()..].chars().next();
            let letra = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
            // depois de "<": é o tipo de um código já posto ("<caminho-1>"), não um nome
            if tipo != "segredo" && (letra(antes) || letra(depois) || (antes == Some('<') && depois == Some('-'))) {
                continue;
            }
            if tipo == "música"
                && self.do_programa
                && m_texto(t, &m)
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c == b'_' || c == b'.')
            {
                continue;
            }
            s.push_str(&t[copiado..m.start()]);
            s.push_str(&self.codigo(tipo, m_texto(t, &m)));
            copiado = m.end();
        }
        s.push_str(&t[copiado..]);
        s
    }

    /// Textos entre aspas (termos, títulos, nomes de playlist).
    fn citados(&mut self, t: &str) -> String {
        let mut s = String::with_capacity(t.len());
        let mut resto = t;
        while let Some((i, abre)) = resto.char_indices().find(|(_, c)| matches!(c, '"' | '“' | '«')) {
            let fecha = match abre {
                '“' => '”',
                '«' => '»',
                _ => '"',
            };
            let ini = i + abre.len_utf8();
            // `\"` é uma aspa dentro do texto (Debug), não o fim dele
            let mut escapado = false;
            let fim = resto[ini..]
                .char_indices()
                .find(|(_, c)| {
                    let e = *c == fecha && !escapado;
                    escapado = *c == '\\' && !escapado;
                    e
                })
                .map(|(j, _)| ini + j);
            s.push_str(&resto[..i]);
            // aspa sem par (a linha foi cortada no limite): o resto inteiro pode ser o texto citado
            let (dentro, depois) = match fim {
                Some(f) => (&resto[ini..f], &resto[f + fecha.len_utf8()..]),
                None => (&resto[ini..], ""),
            };
            if dentro.is_empty() {
                s.push_str("\"\"");
            } else if dentro.starts_with("<caminho-") {
                s.push_str(dentro);
            } else {
                s.push_str(&self.codigo("texto", dentro));
            }
            resto = depois;
        }
        s.push_str(resto);
        s
    }

    /// Caminhos do Windows, de rede, do Soulseek (`@@xyz\…`) e do Linux/macOS/Android. A extensão fica.
    fn caminhos(&mut self, t: &str) -> String {
        const RAIZES: &[&str] = &[
            "/home/",
            "/Users/",
            "/mnt/",
            "/media/",
            "/run/",
            "/srv/",
            "/opt/",
            "/tmp/",
            "/storage/",
            "/sdcard/",
            "/data/",
            "/Volumes/",
        ];
        let b = t.as_bytes();
        let mut s = String::with_capacity(t.len());
        let mut copiado = 0;
        let mut i = 0;
        while i < b.len() {
            let solto = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'/');
            let letra = solto
                && b[i].is_ascii_alphabetic()
                && b.get(i + 1) == Some(&b':')
                && matches!(b.get(i + 2), Some(b'\\' | b'/'));
            let outro = b[i..].starts_with(b"@@")
                || b[i..].starts_with(br"\\")
                || (solto && RAIZES.iter().any(|r| b[i..].starts_with(r.as_bytes())));
            if !(letra || outro) {
                i += 1;
                continue;
            }
            // um nome de arquivo do Windows não tem estes; nos outros sistemas é raro
            let ini_nome = if letra { i + 2 } else { i };
            let fim = b[ini_nome..]
                .iter()
                .position(|c| b":\"<>|*?\r\n".contains(c))
                .map_or(b.len(), |n| ini_nome + n);
            let caminho = t[i..fim].trim_end();
            let ext = caminho
                .rsplit_once('.')
                .map(|(_, e)| e)
                .filter(|e| (2..=5).contains(&e.len()) && e.bytes().all(|c| c.is_ascii_alphanumeric()));
            s.push_str(&t[copiado..i]);
            if ext == Some("rs") {
                // código do app ou de uma biblioteca (rastro de uma falha): o fim ajuda e não identifica ninguém
                let partes: Vec<&str> = caminho.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
                s.push_str("…/");
                s.push_str(&partes[partes.len().saturating_sub(3)..].join("/"));
            } else {
                s.push_str(&self.codigo("caminho", caminho));
                if let Some(e) = ext {
                    s.push('.');
                    s.push_str(&e.to_lowercase());
                }
            }
            copiado = i + caminho.len();
            i = fim.max(i + 1);
        }
        s.push_str(&t[copiado..]);
        s
    }

    /// IPs (v4 e v6, com ou sem porta) e identificadores longos (aparelho do iroh, sessões, hashes).
    fn numeros(&mut self, t: &str) -> String {
        let mut s = String::with_capacity(t.len());
        let faz_parte = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '%');
        let mut resto = t;
        while let Some(i) = resto.find(faz_parte) {
            s.push_str(&resto[..i]);
            let r = &resto[i..];
            let fim = r.find(|c| !faz_parte(c)).unwrap_or(r.len());
            let (p, depois) = r.split_at(fim);
            let nu = p.trim_end_matches(['.', ':']);
            s.push_str(&self.pedaco(nu));
            s.push_str(&p[nu.len()..]);
            resto = depois;
        }
        s.push_str(resto);
        s
    }

    fn pedaco(&mut self, p: &str) -> String {
        if let Some((ip, porta)) = ler_ip(p) {
            if ip.is_loopback() || ip.is_unspecified() {
                return p.to_owned();
            }
            let c = self.codigo("ip", &ip.to_string());
            return porta.map_or(c.clone(), |n| format!("{c}:{n}"));
        }
        let longo = |x: &str| {
            x.len() >= 32 && x.bytes().all(|c| c.is_ascii_alphanumeric()) && x.bytes().any(|c| c.is_ascii_digit())
        };
        // um identificador dentro de um endereço (`abc….relay.exemplo`) também conta
        let mut s = String::new();
        for parte in p.split_inclusive(['.', ':', '%']) {
            let nu = parte.trim_end_matches(['.', ':', '%']);
            if longo(nu) {
                s.push_str(&self.codigo("id", nu));
            } else {
                s.push_str(nu);
            }
            s.push_str(&parte[nu.len()..]);
        }
        s
    }
}

fn m_texto<'a>(t: &'a str, m: &aho_corasick::Match) -> &'a str {
    &t[m.start()..m.end()]
}

fn ler_ip(p: &str) -> Option<(std::net::IpAddr, Option<u16>)> {
    if let Ok(ip) = p.split('%').next().unwrap_or(p).parse() {
        return Some((ip, None));
    }
    let (ip, porta) = p.rsplit_once(':')?;
    let ip: std::net::Ipv4Addr = ip.parse().ok()?;
    Some((ip.into(), porta.parse().ok()))
}

/// Última conferência antes de sair: o que ainda parece pessoal no texto pronto (vazio = pode ir). Nomes de música
/// não entram: podem ser palavras comuns do que a pessoa escreveu.
pub fn conferir(texto: &str, c: &Conhecidos) -> Vec<&'static str> {
    let mut a = Anonimo::novo(&Conhecidos {
        musicas: Vec::new(),
        ..c.clone()
    });
    let mut achou = Vec::new();
    if sem_emails(texto) != texto {
        achou.push("e-mail");
    }
    if a.conhecidos(texto, false) != texto {
        achou.push("nome ou senha");
    }
    if a.caminhos(texto) != texto {
        achou.push("caminho");
    }
    if a.numeros(texto) != texto {
        achou.push("ip ou identificador");
    }
    achou
}

#[cfg(test)]
mod testes {
    use super::*;

    fn semeados() -> Conhecidos {
        Conhecidos {
            nomes: ["Beltrana", "vinil_e_cafe", "PC-SALA", "Erro"]
                .map(String::from)
                .to_vec(),
            segredos: vec!["s3nh4!".into()],
            musicas: ["Águas de Março", "Elis", "Caminho", "1999"].map(String::from).to_vec(),
        }
    }

    #[test]
    fn nada_pessoal_sobra_num_registro() {
        let c = semeados();
        let mut a = Anonimo::novo(&c);
        let id = "ae58ff8833241ac82d6ff7611046ed67b5072d142c588d0063e942d9a75502b6";
        let t = format!(
            "conta beltrana em pc-sala senha=s3nh4! de ana@exemplo.com\n\
             abrir C:\\Users\\Beltrana\\Música\\Elis Regina - 01.FLAC: não existe\n\
             erro=\"C:\\\\Users\\\\Beltrana\\\\x.db\"\n\
             baixando @@abcde\\Music\\Fulano\\x.mp3\n\
             lendo /storage/emulated/0/Music/y.opus\n\
             tocando Águas de Março por ELIS em 1999\n\
             busca \"disco \\\"raro\\\" 1974\" e “outra coisa”\n\
             de 192.168.0.12:2234 e [2804:14c::1]:443 para 127.0.0.1:80, id {id}\n\
             relay {id}.exemplo.net\n\
             nome cortado \"playlist da fam"
        );
        let r = a.registro(&t);
        for x in [
            "eltrana",
            "sala",
            "s3nh4",
            "ana@",
            "Users",
            "Regina",
            "Fulano",
            "storage",
            "Março",
            "Elis",
            "raro",
            "outra coisa",
            "192.168",
            "2804",
            &id[..8],
            "playlist da",
        ] {
            assert!(!r.to_lowercase().contains(&x.to_lowercase()), "sobrou {x} em:\n{r}");
        }
        assert!(
            r.contains("<caminho-1>.flac: não existe") && r.contains("em 1999"),
            "{r}"
        );
        assert!(r.contains("<ip-1>:2234") && r.contains("127.0.0.1:80"), "{r}");
        assert!(conferir(&r, &c).is_empty(), "{:?}\n{r}", conferir(&r, &c));
        assert_eq!(conferir(&t, &c).len(), 4);
    }

    #[test]
    fn o_mesmo_nome_tem_o_mesmo_codigo_e_o_registro_continua_legivel() {
        let mut a = Anonimo::novo(&semeados());
        assert_eq!(
            a.registro("vinil_e_cafe entrou; Vinil_E_Cafe saiu; Beltranazinha ficou; erro 5 na versão 1.0.10"),
            "<nome-1> entrou; <nome-1> saiu; Beltranazinha ficou; erro 5 na versão 1.0.10\n"
        );
        assert_eq!(
            a.registro(r"em C:\Users\x\.cargo\registry\src\gpui-1\src\app.rs:10"),
            "em …/gpui-1/src/app.rs:10\n"
        );
        for t in [
            "18/12 10:02:11.001 PASSO abriu Soulseek",
            "https://exemplo.com/home/b",
            "engine::relato: 3 de 4",
        ] {
            assert_eq!(a.registro(t).trim_end(), t);
        }
    }

    #[test]
    fn o_que_a_pessoa_escreve_fica() {
        let mut a = Anonimo::novo(&semeados());
        assert_eq!(
            a.escrito("Toquei \"Águas de Março\" e travou.\nUso D:\\Discos\\a.flac\nSou Beltrana, ana@x.io"),
            "Toquei \"Águas de Março\" e travou.\nUso <caminho-1>.flac\nSou <nome-1>, ***@***"
        );
    }
}
