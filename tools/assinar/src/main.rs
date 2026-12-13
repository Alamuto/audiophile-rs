//! Assina os pacotes do PC para o atualizador (Ed25519).
//!
//!   assinar gerar                      cria a chave (uma vez) e mostra a pública
//!   assinar <arquivo> <versão>         grava <arquivo>.sig
//!
//! A chave privada fica em `~/.audiophile-assinatura/atualizacao-ed25519.chave` (32 bytes, ou em
//! `AUDIOPHILE_ASSINATURA`), junto da chave do APK, e nunca é mostrada. A mensagem assinada é a de
//! `engine::atualizacoes::mensagem_assinada`: nome do pacote, versão e SHA-256; a versão entra para
//! um pacote antigo assinado não passar por um novo.

use std::path::PathBuf;

use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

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

fn chave() -> SigningKey {
    let b = std::fs::read(arquivo_chave()).unwrap_or_else(|_| {
        eprintln!("sem chave: rode `assinar gerar` primeiro");
        std::process::exit(2)
    });
    let b: [u8; 32] = b.try_into().unwrap_or_else(|_| {
        eprintln!("chave com tamanho errado");
        std::process::exit(2)
    });
    SigningKey::from_bytes(&b)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [g] if g == "gerar" => {
            let p = arquivo_chave();
            if p.exists() {
                eprintln!("a chave já existe; não sobrescrevo");
            } else {
                let mut b = [0u8; 32];
                getrandom::fill(&mut b).expect("sem gerador aleatório do sistema");
                std::fs::create_dir_all(pasta()).unwrap();
                std::fs::write(&p, b).unwrap();
            }
            println!("{}", hex(chave().verifying_key().as_bytes()));
        }
        [arq, versao] => {
            let dados = std::fs::read(arq).expect("não abri o arquivo");
            let sha = hex(&Sha256::digest(&dados));
            let nome = PathBuf::from(arq).file_name().unwrap().to_string_lossy().into_owned();
            let msg = format!("audiophile-atualizacao-1\n{nome}\n{versao}\n{sha}\n");
            let sig = chave().sign(msg.as_bytes());
            std::fs::write(format!("{arq}.sig"), format!("{}\n", hex(&sig.to_bytes()))).unwrap();
            println!("{nome}.sig");
        }
        _ => {
            eprintln!("uso: assinar gerar | assinar <arquivo> <versão>");
            std::process::exit(1)
        }
    }
}
