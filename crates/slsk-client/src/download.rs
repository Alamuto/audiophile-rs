//! Downloads: a lista, os nomes de arquivo (incompleto e final), os filtros, o comando ao terminar e
//! a gravação da lista em disco. A conversa com a rede fica em `nucleo/baixar.rs`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::transferencia::{EstadoTransf, Falha, IdTransf, Prioridade, Transferencia, agora};

/// Caracteres que não podem aparecer num nome de arquivo (Windows e o resto).
const PROIBIDOS: &[char] = &['\\', '/', '?', ':', '>', '<', '|', '*', '"'];
/// Teto de bytes de um nome de arquivo (o da maioria dos sistemas).
const MAX_NOME: usize = 255;
/// Nomes que o Windows reserva para dispositivos, com qualquer extensão (`CON`, `nul.flac`).
const RESERVADOS: &[&str] = &["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];

/// `COM1`…`LPT9` (e `COM¹`, que o Windows também reserva), `CON`, `NUL`…
fn reservado(nome: &str) -> bool {
    let raiz = nome
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_uppercase();
    let porta = raiz.strip_prefix("COM").or_else(|| raiz.strip_prefix("LPT"));
    RESERVADOS.contains(&raiz.as_str())
        || porta.is_some_and(|n| {
            let mut c = n.chars();
            matches!(c.next(), Some('1'..='9' | '¹' | '²' | '³')) && c.next().is_none()
        })
}
pub const PREFIXO_INCOMPLETO: &str = "INCOMPLETE";

#[derive(Debug, Default)]
pub struct Lista {
    pub itens: BTreeMap<IdTransf, Transferencia>,
    proximo: IdTransf,
}

impl Lista {
    pub fn novo(primeiro_id: IdTransf) -> Self {
        Self {
            itens: BTreeMap::new(),
            proximo: primeiro_id,
        }
    }

    pub fn achar(&self, usuario: &str, caminho: &str) -> Option<IdTransf> {
        self.itens
            .values()
            .find(|t| t.usuario == usuario && t.caminho == caminho)
            .map(|t| t.id)
    }

    pub fn por_token(&self, usuario: &str, token: u32) -> Option<IdTransf> {
        self.itens
            .values()
            .find(|t| t.usuario == usuario && t.token == Some(token) && t.estado.ativa())
            .map(|t| t.id)
    }

    pub fn adicionar(
        &mut self,
        usuario: &str,
        caminho: &str,
        pasta: PathBuf,
        tamanho: u64,
        atributos: Vec<(u32, u32)>,
    ) -> IdTransf {
        let id = self.proximo;
        self.proximo += 1;
        self.itens.insert(
            id,
            Transferencia {
                id,
                usuario: usuario.to_owned(),
                caminho: caminho.to_owned(),
                local: pasta,
                tamanho,
                feito: 0,
                velocidade: 0,
                estado: EstadoTransf::Pausada,
                adicionada: agora(),
                token: None,
                segundos: 0,
                atributos,
                arquivo: None,
            },
        );
        id
    }

    /// Recoloca os carregados do disco (ids novos; o estado passa pela regra do Nicotine+).
    pub fn carregar(&mut self, lista: Vec<Transferencia>) {
        for mut t in lista {
            t.id = self.proximo;
            self.proximo += 1;
            t.token = None;
            t.velocidade = 0;
            t.estado = match t.estado {
                EstadoTransf::Pausada | EstadoTransf::Concluida => t.estado,
                EstadoTransf::Falhou(Falha::Filtrada) => t.estado,
                // interrompido ao fechar o app: volta para a fila e é pedido de novo ao entrar
                EstadoTransf::NaFila { .. } | EstadoTransf::Pedindo | EstadoTransf::Transferindo => {
                    EstadoTransf::NaFila {
                        prioridade: Prioridade::Normal,
                        lugar: None,
                    }
                }
                // falhas tentam de novo quando o usuário aparecer (como o Nicotine+)
                EstadoTransf::Falhou(_) => EstadoTransf::Falhou(Falha::UsuarioSaiu),
            };
            self.itens.insert(t.id, t);
        }
    }

    pub fn na_fila(&self) -> impl Iterator<Item = &Transferencia> {
        self.itens.values().filter(|t| t.estado.na_fila())
    }

    pub fn ativos(&self) -> usize {
        self.itens
            .values()
            .filter(|t| t.estado == EstadoTransf::Transferindo)
            .count()
    }

    /// Ainda falta algo desta pasta de destino (para o "pasta terminada").
    pub fn pasta_pendente(&self, usuario: &str, pasta: &Path) -> bool {
        self.itens.values().any(|t| {
            t.usuario == usuario
                && t.local == pasta
                && (t.estado.na_fila() || t.estado.ativa() || matches!(t.estado, EstadoTransf::Falhou(_)))
        })
    }

    pub fn enfileirado(t: &mut Transferencia) {
        t.estado = EstadoTransf::NaFila {
            prioridade: Prioridade::Normal,
            lugar: None,
        };
        t.velocidade = 0;
        t.token = None;
    }
}

/// Limpa um pedaço de caminho como o Nicotine+: troca os proibidos por `_`, tira espaços do começo e
/// pontos/espaços do fim; nunca vazio, nunca `.` nem `..`. Um nome reservado do Windows ganha `_` na frente (em
/// todo sistema, para a pasta de downloads poder mudar de um para o outro).
pub fn limpar_nome(parte: &str) -> String {
    let trocado: String = parte
        .chars()
        .map(|c| {
            if PROIBIDOS.contains(&c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let aparado = trocado.trim_start_matches(' ').trim_end_matches(['.', ' ']);
    if aparado.is_empty() {
        return "_".repeat(trocado.chars().count().max(1));
    }
    if reservado(aparado) {
        return format!("_{aparado}");
    }
    aparado.to_owned()
}

/// Corta no limite de bytes sem quebrar um caractere.
fn cortar(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut fim = max;
    while !s.is_char_boundary(fim) {
        fim -= 1;
    }
    &s[..fim]
}

fn separar_extensao(nome: &str) -> (&str, &str) {
    match nome.rfind('.') {
        Some(i) if i > 0 => (&nome[..i], &nome[i..]),
        _ => (nome, ""),
    }
}

/// Nome do arquivo baixado (só o nome, limpo e dentro do limite).
pub fn nome_final(caminho_virtual: &str) -> String {
    let nome = limpar_nome(caminho_virtual.rsplit('\\').next().unwrap_or(""));
    let (base, ext) = separar_extensao(&nome);
    let ext = cortar(ext, MAX_NOME);
    let base = cortar(base, MAX_NOME - ext.len());
    format!("{base}{ext}")
}

/// Onde o arquivo vai parar: o nome livre na pasta (`nome (1).ext` se já existe outro) e se um arquivo
/// do mesmo tamanho já está lá (aí não precisa baixar).
pub fn destino(pasta: &Path, caminho_virtual: &str, tamanho: u64) -> (PathBuf, bool) {
    let nome = nome_final(caminho_virtual);
    let (base, ext) = separar_extensao(&nome);
    let mut p = pasta.join(&nome);
    let mut n = 1;
    while let Ok(m) = std::fs::metadata(&p) {
        if m.is_file() && m.len() == tamanho {
            return (p, true);
        }
        p = pasta.join(format!("{base} ({n}){ext}"));
        n += 1;
    }
    (p, false)
}

/// Nome livre na pasta (para mover o incompleto sem sobrescrever nada).
pub fn nome_livre(pasta: &Path, caminho_virtual: &str) -> PathBuf {
    let nome = nome_final(caminho_virtual);
    let (base, ext) = separar_extensao(&nome);
    let mut p = pasta.join(&nome);
    let mut n = 1;
    while p.exists() {
        p = pasta.join(format!("{base} ({n}){ext}"));
        n += 1;
    }
    p
}

/// Arquivo incompleto: `INCOMPLETE` + md5(caminho + usuário) + nome, como o Nicotine+ (assim os dois
/// clientes reconhecem os incompletos um do outro).
pub fn incompleto(pasta: &Path, usuario: &str, caminho_virtual: &str) -> PathBuf {
    let prefixo = format!(
        "{PREFIXO_INCOMPLETO}{}",
        slsk_net::proto::servidor::md5_hex(&format!("{caminho_virtual}{usuario}"))
    );
    let nome = limpar_nome(caminho_virtual.rsplit('\\').next().unwrap_or(""));
    let (base, ext) = separar_extensao(&nome);
    let resto = MAX_NOME.saturating_sub(prefixo.len());
    let ext = cortar(ext, resto);
    let base = cortar(base, resto - ext.len());
    pasta.join(format!("{prefixo}{base}{ext}"))
}

/// Destino de uma pasta baixada inteira: a pasta pedida (e as de dentro) recriadas debaixo do destino.
pub fn pasta_destino(base: &Path, pasta_virtual: &str, raiz_virtual: &str) -> PathBuf {
    let pai = raiz_virtual.rsplit_once('\\').map_or("", |(p, _)| p);
    let relativo = pasta_virtual.strip_prefix(pai).unwrap_or(pasta_virtual);
    let mut p = base.to_path_buf();
    for parte in relativo.split('\\').filter(|x| !x.is_empty()) {
        p.push(limpar_nome(parte));
    }
    p
}

/// Expressão dos filtros de download: `(padrão, escapar)`; escapado vale `*` como curinga, senão é
/// expressão regular. Casa no fim do caminho virtual. Devolve também quantos eram inválidos.
pub fn filtros(lista: &[(String, bool)]) -> (Option<Regex>, usize) {
    let mut partes = Vec::new();
    let mut invalidos = 0;
    let mut ordenada: Vec<&(String, bool)> = lista.iter().filter(|(p, _)| !p.is_empty()).collect();
    ordenada.sort();
    for (p, escapar) in ordenada {
        if *escapar {
            partes.push(regex::escape(p).replace("\\*", ".*"));
        } else if Regex::new(&format!("({p})")).is_ok() {
            partes.push(p.clone());
        } else {
            invalidos += 1;
        }
    }
    if partes.is_empty() {
        return (None, invalidos);
    }
    let r = RegexBuilder::new(&format!("(\\\\({})$)", partes.join("|")))
        .case_insensitive(true)
        .build()
        .ok();
    (r, invalidos)
}

/// Separa um comando em partes, respeitando aspas duplas, e troca `$` pelo caminho.
pub fn comando(linha: &str, caminho: &str) -> Vec<String> {
    let mut partes = Vec::new();
    let mut atual = String::new();
    let mut aspas = false;
    let mut tem = false;
    for c in linha.trim().chars() {
        match c {
            '"' => {
                aspas = !aspas;
                tem = true;
            }
            c if c.is_whitespace() && !aspas => {
                if tem {
                    partes.push(std::mem::take(&mut atual));
                    tem = false;
                }
            }
            c => {
                atual.push(c);
                tem = true;
            }
        }
    }
    if tem {
        partes.push(atual);
    }
    partes.into_iter().map(|p| p.replace('$', caminho)).collect()
}

/// Roda o comando ao terminar (sem shell, sem janela no Windows). Erros vão para o registro.
pub fn rodar(linha: &str, caminho: &str) -> Result<(), String> {
    let partes = comando(linha, caminho);
    let Some((prog, args)) = partes.split_first() else {
        return Ok(());
    };
    let mut c = std::process::Command::new(prog);
    c.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Apaga incompletos que não pertencem a nenhum download da lista.
pub fn apagar_incompletos_orfaos(pasta: &Path, validos: &[PathBuf]) -> usize {
    let Ok(lista) = std::fs::read_dir(pasta) else { return 0 };
    let mut n = 0;
    for e in lista.filter_map(Result::ok) {
        let p = e.path();
        if !p.is_file() || validos.contains(&p) {
            continue;
        }
        let nome = e.file_name().to_string_lossy().to_string();
        let Some(resto) = nome.strip_prefix(PREFIXO_INCOMPLETO) else {
            continue;
        };
        let md5_ok = resto.len() > 32 && resto.as_bytes()[..32].iter().all(u8::is_ascii_hexdigit);
        if md5_ok && std::fs::remove_file(&p).is_ok() {
            n += 1;
        }
    }
    n
}

/// O que vai para o disco (downloads inteiros; dos envios, só os concluídos, como o Nicotine+).
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Gravado {
    pub versao: u32,
    pub downloads: Vec<Transferencia>,
    pub envios: Vec<Transferencia>,
}

pub fn ler_lista(p: &Path) -> Gravado {
    let Ok(texto) = std::fs::read_to_string(p) else {
        return Gravado::default();
    };
    match serde_json::from_str(&texto) {
        Ok(g) => g,
        Err(e) => {
            warn!("lista de transferências ilegível ({e}); guardada como .ruim");
            let _ = std::fs::copy(p, p.with_extension("json.ruim"));
            Gravado::default()
        }
    }
}

pub fn gravar_lista(p: &Path, g: &Gravado) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = p.with_extension("json.tmp");
    let texto = serde_json::to_string(g).map_err(std::io::Error::other)?;
    std::fs::write(&tmp, texto)?;
    std::fs::rename(&tmp, p)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes_reservados_do_windows() {
        for n in [
            "CON",
            "nul",
            "Aux.flac",
            "com1",
            "LPT9.x.y",
            "COM¹",
            "NUL .flac",
            "conin$",
        ] {
            assert_eq!(limpar_nome(n), format!("_{n}"));
        }
        for n in ["CONTO", "COM", "COM10", "COM0", "Nulo.flac", "a.CON", "LPTé"] {
            assert_eq!(limpar_nome(n), n);
        }
        assert_eq!(limpar_nome("CON. "), "_CON");
        assert_eq!(nome_final("m\\CON.flac"), "_CON.flac");
        assert_eq!(
            pasta_destino(Path::new("base"), "x\\NUL\\AUX", "x\\NUL"),
            Path::new("base").join("_NUL").join("_AUX")
        );
    }

    #[test]
    fn orfao_com_acento_no_corte_nao_derruba() {
        let d = std::env::temp_dir().join(format!("audiophile-orfaos-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let estranho = d.join(format!("{PREFIXO_INCOMPLETO}{}é.flac", "a".repeat(31)));
        let orfao = incompleto(&d, "alguém", "x\\faixa.flac");
        std::fs::write(&estranho, b"").unwrap();
        std::fs::write(&orfao, b"").unwrap();
        assert_eq!(apagar_incompletos_orfaos(&d, &[]), 1);
        assert!(estranho.exists() && !orfao.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nomes_limpos() {
        assert_eq!(limpar_nome("a:b?c"), "a_b_c");
        assert_eq!(limpar_nome("  nome. "), "nome");
        assert_eq!(limpar_nome(".."), "__");
        assert_eq!(nome_final("Música\\Disco\\01 Faixa?.flac"), "01 Faixa_.flac");
        let longo = format!("{}.flac", "á".repeat(200));
        let n = nome_final(&format!("x\\{longo}"));
        assert!(n.len() <= 255 && n.ends_with(".flac"), "{n}");
    }

    #[test]
    fn incompleto_igual_ao_nicotine() {
        // md5("Música\\01.flacbia") calculado à parte
        let p = incompleto(Path::new("inc"), "bia", "Música\\01.flac");
        let nome = p.file_name().unwrap().to_string_lossy().to_string();
        assert!(nome.starts_with("INCOMPLETE"));
        assert!(nome.ends_with("01.flac"));
        assert_eq!(nome.len(), "INCOMPLETE".len() + 32 + "01.flac".len());
        assert_eq!(&nome[10..42], slsk_net::proto::servidor::md5_hex("Música\\01.flacbia"));
    }

    #[test]
    fn destino_e_conflito() {
        let d = std::env::temp_dir().join(format!("slsk-dl-{}", fastrand::u64(..)));
        std::fs::create_dir_all(&d).unwrap();
        let (p, existe) = destino(&d, "x\\a.flac", 3);
        assert_eq!((p.file_name().unwrap().to_str().unwrap(), existe), ("a.flac", false));
        std::fs::write(d.join("a.flac"), b"12345").unwrap();
        let (p, existe) = destino(&d, "x\\a.flac", 3);
        assert_eq!(
            (p.file_name().unwrap().to_str().unwrap(), existe),
            ("a (1).flac", false)
        );
        let (p, existe) = destino(&d, "x\\a.flac", 5);
        assert_eq!((p.file_name().unwrap().to_str().unwrap(), existe), ("a.flac", true));
        assert_eq!(nome_livre(&d, "x\\a.flac").file_name().unwrap(), "a (1).flac");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn pasta_inteira() {
        let b = Path::new("dl");
        assert_eq!(
            pasta_destino(b, "Música\\Artista\\Disco", "Música\\Artista\\Disco"),
            b.join("Disco")
        );
        assert_eq!(
            pasta_destino(b, "Música\\Artista\\Disco\\CD1", "Música\\Artista\\Disco"),
            b.join("Disco").join("CD1")
        );
    }

    #[test]
    fn filtros_e_comando() {
        let (r, inv) = filtros(&[
            ("*.exe".into(), true),
            ("desktop.ini".into(), true),
            ("[unclosed".into(), false),
            // expressão sem escape casa o nome inteiro depois da última barra
            (".*\\.(nfo|sfv)".into(), false),
        ]);
        let r = r.unwrap();
        assert_eq!(inv, 1);
        assert!(r.is_match("Pasta\\setup.EXE"));
        assert!(r.is_match("Pasta\\desktop.ini"));
        assert!(r.is_match("Pasta\\info.nfo"));
        assert!(!r.is_match("Pasta\\01.flac"));
        assert_eq!(
            comando(r#""C:\Program Files\x.exe" --abrir "$" -q"#, "D:\\a b.flac"),
            ["C:\\Program Files\\x.exe", "--abrir", "D:\\a b.flac", "-q"]
        );
        assert!(comando("   ", "x").is_empty());
    }

    #[test]
    fn gravar_e_ler() {
        let d = std::env::temp_dir().join(format!("slsk-lista-{}", fastrand::u64(..)));
        let p = d.join("transferencias.json");
        let mut l = Lista::novo(1);
        let id = l.adicionar("bia", "a\\b.flac", d.clone(), 10, vec![(1, 200)]);
        l.itens.get_mut(&id).unwrap().estado = EstadoTransf::Transferindo;
        let g = Gravado {
            versao: 1,
            downloads: l.itens.values().cloned().collect(),
            envios: Vec::new(),
        };
        gravar_lista(&p, &g).unwrap();
        let lido = ler_lista(&p);
        assert_eq!(lido.downloads.len(), 1);
        let mut l2 = Lista::novo(50);
        l2.carregar(lido.downloads);
        let t = l2.itens.values().next().unwrap();
        assert_eq!(t.id, 50);
        assert!(t.estado.na_fila(), "interrompido volta para a fila: {:?}", t.estado);
        assert_eq!(t.atributos, vec![(1, 200)]);
        // arquivo estragado não derruba nada
        std::fs::write(&p, "{lixo").unwrap();
        assert!(ler_lista(&p).downloads.is_empty());
        assert!(p.with_extension("json.ruim").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn orfaos() {
        let d = std::env::temp_dir().join(format!("slsk-inc-{}", fastrand::u64(..)));
        std::fs::create_dir_all(&d).unwrap();
        let fica = incompleto(&d, "bia", "a\\x.flac");
        let sai = incompleto(&d, "bia", "a\\y.flac");
        std::fs::write(&fica, b"1").unwrap();
        std::fs::write(&sai, b"1").unwrap();
        std::fs::write(d.join("outro.txt"), b"1").unwrap();
        assert_eq!(apagar_incompletos_orfaos(&d, std::slice::from_ref(&fica)), 1);
        assert!(fica.exists() && !sai.exists() && d.join("outro.txt").exists());
        let _ = std::fs::remove_dir_all(d);
    }
}
