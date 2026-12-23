//! Assina os pacotes do PC para o atualizador (Ed25519).
//!
//!   assinar <arquivo> <versão>         grava <arquivo>.sig
//!   assinar publica                    mostra a chave pública
//!   assinar gerar                      cria a chave (uma vez), sem senha, e mostra a pública
//!   assinar gerar <saída>              cria outra chave (a de reserva), já cifrada com uma senha, em <saída>
//!   assinar cifrar <saída>             grava em <saída> uma cópia da chave de hoje cifrada com uma senha
//!
//! A chave privada fica em `~/.audiophile-assinatura/atualizacao-ed25519.chave` (ou na pasta de
//! `AUDIOPHILE_ASSINATURA`), junto da chave do APK, e nunca é mostrada. O arquivo pode ser a chave crua (32 bytes) ou a
//! cifrada: com esta, a senha é pedida no terminal a cada assinatura. Nenhum comando apaga nem troca um arquivo que já
//! existe.
//!
//! A mensagem assinada é a de `engine::atualizacoes::mensagem_assinada`: nome do pacote, versão e SHA-256; a versão
//! entra para um pacote antigo assinado não passar por um novo.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

type Res<T> = Result<T, String>;

/// O começo do arquivo cifrado; o número é o do formato, que fixa também os custos do Argon2.
const MARCA: &[u8; 16] = b"audiophile-key-1";
const SAL: usize = 16;
const NONCE: usize = 12;
const SENHA_MINIMA: usize = 12;

fn pasta() -> PathBuf {
    std::env::var_os("AUDIOPHILE_ASSINATURA").map_or_else(
        || {
            let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).expect("sem pasta do usuário");
            PathBuf::from(casa).join(".audiophile-assinatura")
        },
        PathBuf::from,
    )
}

fn arquivo_chave() -> PathBuf {
    pasta().join("atualizacao-ed25519.chave")
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn aleatorio<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("sem gerador aleatório do sistema");
    b
}

/// 256 MiB e 3 passadas: perto de um segundo aqui, e caro para quem tenta senhas em massa.
fn cifra(senha: &str, sal: &[u8]) -> Res<Aes256Gcm> {
    let p = Params::new(256 * 1024, 3, 1, Some(32)).map_err(|e| e.to_string())?;
    let mut k = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, p)
        .hash_password_into(senha.as_bytes(), sal, &mut k)
        .map_err(|e| e.to_string())?;
    Ok(Aes256Gcm::new(&k.into()))
}

fn cifrar(chave: &[u8; 32], senha: &str) -> Res<Vec<u8>> {
    let (sal, nonce) = (aleatorio::<SAL>(), aleatorio::<NONCE>());
    let c = cifra(senha, &sal)?
        .encrypt(Nonce::from_slice(&nonce), Payload { msg: chave, aad: MARCA })
        .map_err(|_| "não deu para cifrar")?;
    Ok([&MARCA[..], &sal, &nonce, &c].concat())
}

/// A chave de um arquivo, cru ou cifrado. A senha só é pedida se precisar.
fn abrir(b: &[u8], senha: impl FnOnce() -> Res<String>) -> Res<SigningKey> {
    let crua: [u8; 32] = if let Some(resto) = b.strip_prefix(MARCA) {
        if resto.len() != SAL + NONCE + 32 + 16 {
            return Err("chave cifrada com tamanho errado".into());
        }
        let (sal, resto) = resto.split_at(SAL);
        let (nonce, c) = resto.split_at(NONCE);
        let v = cifra(&senha()?, sal)?
            .decrypt(Nonce::from_slice(nonce), Payload { msg: c, aad: MARCA })
            .map_err(|_| "senha errada (ou arquivo estragado)")?;
        v.try_into().map_err(|_| "chave com tamanho errado")?
    } else {
        b.try_into().map_err(|_| "chave com tamanho errado")?
    };
    Ok(SigningKey::from_bytes(&crua))
}

fn chave() -> Res<SigningKey> {
    let b = std::fs::read(arquivo_chave()).map_err(|_| "sem chave: rode `assinar gerar` primeiro")?;
    abrir(&b, || rpassword::prompt_password("senha da chave: ").map_err(|e| format!("não li a senha: {e}")))
}

fn senha_nova() -> Res<String> {
    let ler = |t: &str| rpassword::prompt_password(t).map_err(|e| format!("não li a senha: {e}"));
    let s = ler("senha nova: ")?;
    if s.chars().count() < SENHA_MINIMA {
        return Err(format!("use pelo menos {SENHA_MINIMA} caracteres (uma frase serve)"));
    }
    if ler("de novo: ")? != s {
        return Err("as duas não são iguais".into());
    }
    Ok(s)
}

/// Grava só se não existir nada com esse nome.
fn gravar_novo(p: &Path, b: &[u8]) -> Res<()> {
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(p)
        .map_err(|e| format!("{}: {e}", p.display()))?;
    f.write_all(b).and_then(|()| f.sync_all()).map_err(|e| e.to_string())
}

/// Cifra, grava e confere relendo do disco.
fn guardar_cifrada(k: &SigningKey, saida: &Path, senha: &str) -> Res<()> {
    gravar_novo(saida, &cifrar(&k.to_bytes(), senha)?)?;
    let lida = std::fs::read(saida).map_err(|e| e.to_string())?;
    if abrir(&lida, || Ok(senha.to_owned()))?.to_bytes() != k.to_bytes() {
        return Err("o que foi gravado não abre: não use esse arquivo".into());
    }
    Ok(())
}

fn publica(k: &SigningKey) -> String {
    hex(k.verifying_key().as_bytes())
}

fn assinatura(k: &SigningKey, nome: &str, versao: &str, dados: &[u8]) -> String {
    let sha = hex(&Sha256::digest(dados));
    let msg = format!("audiophile-atualizacao-1\n{nome}\n{versao}\n{sha}\n");
    hex(&k.sign(msg.as_bytes()).to_bytes())
}

fn rodar(args: &[&str]) -> Res<()> {
    match args {
        ["gerar"] => {
            let p = arquivo_chave();
            if p.exists() {
                eprintln!("a chave já existe; não sobrescrevo");
            } else {
                std::fs::create_dir_all(pasta()).map_err(|e| e.to_string())?;
                gravar_novo(&p, &aleatorio::<32>())?;
            }
            println!("{}", publica(&chave()?));
        }
        ["gerar", saida] => {
            let k = SigningKey::from_bytes(&aleatorio());
            guardar_cifrada(&k, Path::new(saida), &senha_nova()?)?;
            println!("{}", publica(&k));
        }
        ["cifrar", saida] => {
            let k = chave()?;
            guardar_cifrada(&k, Path::new(saida), &senha_nova()?)?;
            println!("{}", publica(&k));
        }
        ["publica"] => println!("{}", publica(&chave()?)),
        [arq, versao] => {
            let dados = std::fs::read(arq).map_err(|e| format!("não abri o arquivo: {e}"))?;
            let nome = Path::new(arq).file_name().ok_or("sem nome de arquivo")?.to_string_lossy().into_owned();
            let sig = assinatura(&chave()?, &nome, versao, &dados);
            std::fs::write(format!("{arq}.sig"), format!("{sig}\n")).map_err(|e| e.to_string())?;
            println!("{nome}.sig");
        }
        _ => return Err("uso: assinar <arquivo> <versão> | publica | gerar [<saída>] | cifrar <saída>".into()),
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = rodar(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
        eprintln!("{e}");
        std::process::exit(2)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_cifrada_assina_igual_a_crua_e_so_com_a_senha() {
        // uma chave de mentira, só do teste
        let crua = [7u8; 32];
        let senha = "uma frase de teste";
        let a = abrir(&crua, || panic!("a crua não pede senha")).unwrap();
        let c = cifrar(&crua, senha).unwrap();
        assert!(!c.windows(32).any(|w| w == crua));
        let b = abrir(&c, || Ok(senha.into())).unwrap();
        assert_eq!(assinatura(&a, "a.zip", "1.0.0", b"x"), assinatura(&b, "a.zip", "1.0.0", b"x"));
        assert!(abrir(&c, || Ok("outra frase".into())).is_err());
        let mut ruim = c.clone();
        *ruim.last_mut().unwrap() ^= 1;
        assert!(abrir(&ruim, || Ok(senha.into())).is_err());
        assert!(abrir(&c[..40], || panic!("nem chega a pedir")).is_err());
        assert!(abrir(&[1u8; 31], || panic!("nem chega a pedir")).is_err());
    }

    #[test]
    fn nunca_grava_por_cima() {
        let p = std::env::temp_dir().join(format!("assinar-{}.chave", std::process::id()));
        let _ = std::fs::remove_file(&p);
        let k = SigningKey::from_bytes(&[9u8; 32]);
        guardar_cifrada(&k, &p, "uma frase de teste").unwrap();
        let antes = std::fs::read(&p).unwrap();
        assert!(guardar_cifrada(&k, &p, "uma frase de teste").is_err());
        assert_eq!(std::fs::read(&p).unwrap(), antes);
        let _ = std::fs::remove_file(&p);
    }
}
