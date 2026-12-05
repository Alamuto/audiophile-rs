//! Discord Rich Presence pelo IPC local (o cliente do Discord aberto no mesmo computador). Nada passa
//! pela internet daqui: quem publica é o próprio Discord.
//!
//! Protocolo: quadros `opcode (u32 LE) + tamanho (u32 LE) + JSON`. Aperto de mão (op 0) com o ID do
//! aplicativo; depois comandos (op 1). O ID é de um aplicativo que o usuário cria em
//! discord.com/developers (o nome dele aparece como "Ouvindo <nome>").

use std::io::{Read, Write};

use serde_json::{Value, json};

#[derive(Debug, thiserror::Error)]
pub enum ErroDiscord {
    #[error("o Discord não está aberto")]
    Fechado,
    #[error("conexão com o Discord: {0}")]
    Io(#[from] std::io::Error),
    #[error("o Discord recusou: {0}")]
    Recusou(String),
}

/// O que mostrar no perfil.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Atividade {
    pub titulo: String,
    pub artista: String,
    pub album: String,
    /// Começo e fim da faixa em milissegundos Unix (barra de progresso). `None` quando pausado.
    pub inicio_ms: Option<i64>,
    pub fim_ms: Option<i64>,
    /// Endereço público da capa (Cover Art Archive), se houver.
    pub capa_url: Option<String>,
    pub pausado: bool,
}

trait Canal: Read + Write + Send {}
impl<T: Read + Write + Send> Canal for T {}

pub struct Discord {
    id: String,
    canal: Option<Box<dyn Canal>>,
    nonce: u64,
}

fn cortar(s: &str, max: usize) -> String {
    // o Discord recusa textos com menos de 2 ou mais de 128 caracteres
    let mut t: String = s.chars().take(max).collect();
    while t.chars().count() < 2 {
        t.push(' ');
    }
    t
}

/// O JSON da atividade (tipo 2, "Ouvindo").
pub fn atividade_json(a: &Atividade) -> Value {
    let estado = if a.pausado {
        format!("Pausado · {}", a.artista)
    } else {
        a.artista.clone()
    };
    let mut v = json!({
        "type": 2,
        // "Ouvindo <título>" na lista de membros
        "status_display_type": 2,
        "details": cortar(&a.titulo, 128),
        "state": cortar(&estado, 128),
    });
    if let (Some(i), Some(f), false) = (a.inicio_ms, a.fim_ms, a.pausado) {
        v["timestamps"] = json!({ "start": i, "end": f });
    }
    let mut assets = serde_json::Map::new();
    if let Some(u) = &a.capa_url {
        assets.insert("large_image".into(), json!(u));
    }
    if !a.album.is_empty() {
        assets.insert("large_text".into(), json!(cortar(&a.album, 128)));
    }
    if !assets.is_empty() {
        v["assets"] = Value::Object(assets);
    }
    v
}

fn quadro(op: u32, corpo: &Value) -> Vec<u8> {
    let b = corpo.to_string().into_bytes();
    let mut q = Vec::with_capacity(8 + b.len());
    q.extend_from_slice(&op.to_le_bytes());
    q.extend_from_slice(&(b.len() as u32).to_le_bytes());
    q.extend_from_slice(&b);
    q
}

fn ler_quadro(c: &mut dyn Canal) -> Result<(u32, Value), ErroDiscord> {
    let mut cab = [0u8; 8];
    c.read_exact(&mut cab)?;
    let op = u32::from_le_bytes(cab[..4].try_into().expect("4 bytes"));
    let n = u32::from_le_bytes(cab[4..].try_into().expect("4 bytes")) as usize;
    if n > 1 << 20 {
        return Err(ErroDiscord::Recusou("quadro grande demais".into()));
    }
    let mut b = vec![0u8; n];
    c.read_exact(&mut b)?;
    Ok((op, serde_json::from_slice(&b).unwrap_or(Value::Null)))
}

fn abrir_canal() -> Result<Box<dyn Canal>, ErroDiscord> {
    #[cfg(windows)]
    {
        for i in 0..10 {
            let nome = format!(r"\\.\pipe\discord-ipc-{i}");
            if let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open(&nome) {
                return Ok(Box::new(f));
            }
        }
        Err(ErroDiscord::Fechado)
    }
    #[cfg(unix)]
    {
        let base = std::env::var("XDG_RUNTIME_DIR")
            .or_else(|_| std::env::var("TMPDIR"))
            .unwrap_or_else(|_| "/tmp".into());
        for i in 0..10 {
            let p = std::path::Path::new(&base).join(format!("discord-ipc-{i}"));
            if let Ok(s) = std::os::unix::net::UnixStream::connect(&p) {
                return Ok(Box::new(s));
            }
        }
        Err(ErroDiscord::Fechado)
    }
    #[cfg(not(any(windows, unix)))]
    {
        Err(ErroDiscord::Fechado)
    }
}

impl Discord {
    pub fn novo(id_aplicativo: &str) -> Self {
        Self {
            id: id_aplicativo.trim().to_owned(),
            canal: None,
            nonce: 0,
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn conectado(&self) -> bool {
        self.canal.is_some()
    }

    fn conectar(&mut self) -> Result<(), ErroDiscord> {
        if self.canal.is_some() {
            return Ok(());
        }
        let mut c = abrir_canal()?;
        c.write_all(&quadro(0, &json!({ "v": 1, "client_id": self.id })))?;
        let (op, v) = ler_quadro(c.as_mut())?;
        // op 2 = fechar (ID errado, por exemplo)
        if op == 2 || v.get("evt").and_then(Value::as_str) == Some("ERROR") {
            return Err(ErroDiscord::Recusou(
                v.get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("ID do aplicativo inválido")
                    .into(),
            ));
        }
        self.canal = Some(c);
        Ok(())
    }

    fn comando(&mut self, atividade: Value) -> Result<(), ErroDiscord> {
        self.conectar()?;
        self.nonce += 1;
        let corpo = json!({
            "cmd": "SET_ACTIVITY",
            "args": { "pid": std::process::id(), "activity": atividade },
            "nonce": format!("{}-{}", std::process::id(), self.nonce),
        });
        let c = self.canal.as_mut().expect("conectado");
        let r = c
            .write_all(&quadro(1, &corpo))
            .map_err(ErroDiscord::from)
            .and_then(|_| ler_quadro(c.as_mut()));
        match r {
            Ok((_, v)) if v.get("evt").and_then(Value::as_str) == Some("ERROR") => Err(ErroDiscord::Recusou(
                v.pointer("/data/message")
                    .and_then(Value::as_str)
                    .unwrap_or("erro")
                    .into(),
            )),
            Ok(_) => Ok(()),
            Err(e) => {
                // o Discord fechou ou reiniciou: reconecta na próxima
                self.canal = None;
                Err(e)
            }
        }
    }

    pub fn mostrar(&mut self, a: &Atividade) -> Result<(), ErroDiscord> {
        self.comando(atividade_json(a))
    }

    pub fn limpar(&mut self) -> Result<(), ErroDiscord> {
        if self.canal.is_none() {
            return Ok(());
        }
        self.comando(Value::Null)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn atividade_ouvindo() {
        let a = Atividade {
            titulo: "X".into(),
            artista: "Artista".into(),
            album: "Álbum".into(),
            inicio_ms: Some(1000),
            fim_ms: Some(2000),
            capa_url: None,
            pausado: false,
        };
        let v = atividade_json(&a);
        assert_eq!(v["type"], 2);
        assert_eq!(v["details"], "X ", "título curto ganha espaço (mínimo de 2)");
        assert_eq!(v["timestamps"]["end"], 2000);
        assert_eq!(v["assets"]["large_text"], "Álbum");
        let p = atividade_json(&Atividade { pausado: true, ..a });
        assert!(p.get("timestamps").is_none());
        assert_eq!(p["state"], "Pausado · Artista");
        let q = quadro(1, &json!({}));
        assert_eq!(&q[..8], &[1, 0, 0, 0, 2, 0, 0, 0]);
    }
}
