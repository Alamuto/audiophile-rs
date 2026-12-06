//! Constantes e tipos que aparecem em várias mensagens.

use crate::campo::Campo;
use crate::{DecodeError, Reader, Writer};

/// Tipos de conexão entre pares.
pub mod conexao {
    pub const PAR: &str = "P";
    pub const ARQUIVO: &str = "F";
    pub const DISTRIBUIDA: &str = "D";
}

/// Estado de um usuário.
pub mod status {
    pub const DESCONECTADO: u32 = 0;
    pub const AUSENTE: u32 = 1;
    pub const CONECTADO: u32 = 2;
}

/// Tipo de sala ao entrar (cria se não existe).
pub mod sala {
    pub const PUBLICA: u32 = 0;
    pub const PRIVADA: u32 = 1;
}

/// Quem pode mandar arquivos para um usuário (perfil).
pub mod permissao_upload {
    pub const NINGUEM: u32 = 0;
    pub const TODOS: u32 = 1;
    pub const LISTA: u32 = 2;
    pub const PERMITIDOS: u32 = 3;
}

/// Sentido de uma transferência, do ponto de vista de quem manda o TransferRequest.
pub mod direcao {
    pub const BAIXAR: u32 = 0;
    pub const ENVIAR: u32 = 1;
}

/// Ofuscação da porta (SetWaitPort, ConnectToPeer).
pub mod ofuscacao {
    pub const NENHUMA: u32 = 0;
    pub const ROTACIONADA: u32 = 1;
}

/// Motivos de recusa de transferência em uso (o texto exato vai na rede; alguns terminam em ponto).
pub mod recusa {
    pub const BANIDO: &str = "Banned";
    pub const CANCELADA: &str = "Cancelled";
    pub const COMPLETA: &str = "Complete";
    pub const NAO_COMPARTILHADO: &str = "File not shared.";
    pub const ERRO_DE_LEITURA: &str = "File read error.";
    pub const DESLIGANDO: &str = "Pending shutdown.";
    pub const NA_FILA: &str = "Queued";
    pub const ARQUIVOS_DEMAIS: &str = "Too many files";
    pub const MEGABYTES_DEMAIS: &str = "Too many megabytes";
}

/// Códigos dos atributos de arquivo.
pub mod atributo {
    pub const KBPS: u32 = 0;
    pub const SEGUNDOS: u32 = 1;
    pub const VBR: u32 = 2;
    pub const TAXA: u32 = 4;
    pub const BITS: u32 = 5;
}

/// Estatísticas de um usuário (GetUserStats, WatchUser, salas).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Estatisticas {
    /// velocidade média de envio (bytes/s)
    pub velocidade: u32,
    /// número de uploads (obsoleto, mas vem)
    pub uploads: u32,
    /// sempre 0
    pub desconhecido: u32,
    pub arquivos: u32,
    pub pastas: u32,
}

impl Campo for Estatisticas {
    fn escrever(&self, w: &mut Writer) {
        w.u32(self.velocidade)
            .u32(self.uploads)
            .u32(self.desconhecido)
            .u32(self.arquivos)
            .u32(self.pastas);
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        Ok(Self {
            velocidade: r.u32()?,
            uploads: r.u32()?,
            desconhecido: r.u32()?,
            arquivos: r.u32()?,
            pastas: r.u32()?,
        })
    }
}

/// Um arquivo em resultados de busca e listas de compartilhamento. `caminho` é o caminho inteiro
/// nas buscas e só o nome nas listas de pasta.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Arquivo {
    pub caminho: String,
    pub tamanho: u64,
    /// sempre vazio nos clientes atuais ("mp3" no Soulseek NS)
    pub extensao: String,
    /// pares (código, valor) na ordem em que vieram; ver [`atributo`]
    pub atributos: Vec<(u32, u32)>,
}

impl Arquivo {
    fn atributo(&self, codigo: u32) -> Option<u32> {
        self.atributos.iter().find(|(k, _)| *k == codigo).map(|(_, v)| *v)
    }
    pub fn kbps(&self) -> Option<u32> {
        self.atributo(atributo::KBPS)
    }
    pub fn segundos(&self) -> Option<u32> {
        self.atributo(atributo::SEGUNDOS)
    }
    pub fn vbr(&self) -> Option<bool> {
        self.atributo(atributo::VBR).map(|v| v != 0)
    }
    pub fn taxa(&self) -> Option<u32> {
        self.atributo(atributo::TAXA)
    }
    pub fn bits(&self) -> Option<u32> {
        self.atributo(atributo::BITS)
    }
    /// Extensão tirada do caminho, em minúsculas.
    pub fn extensao_do_nome(&self) -> String {
        let nome = self.caminho.rsplit('\\').next().unwrap_or("");
        match nome.rsplit_once('.') {
            Some((_, e)) => e.to_ascii_lowercase(),
            None => String::new(),
        }
    }
}

impl Campo for Arquivo {
    fn escrever(&self, w: &mut Writer) {
        w.u8(1).string(&self.caminho).u64(self.tamanho).string(&self.extensao);
        self.atributos.escrever(w);
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        if r.u8()? == 0 {
            return Err(DecodeError::Invalid("arquivo com código 0"));
        }
        let caminho = r.string()?;
        // Defeito do Soulseek NS: arquivos acima de 2 GiB vêm com os 4 bytes altos em 0xFFFFFFFF.
        // Como o Nicotine+, só os 4 bytes baixos valem quando o último byte é 255.
        let tamanho = if r.espiar(7) == Some(255) {
            let t = r.u32()?;
            r.u32()?;
            u64::from(t)
        } else {
            r.u64()?
        };
        Ok(Self {
            caminho,
            tamanho,
            extensao: r.string()?,
            atributos: Campo::ler(r)?,
        })
    }
}

/// Uma pasta com seus arquivos (navegar, conteúdo de pasta).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pasta {
    pub caminho: String,
    pub arquivos: Vec<Arquivo>,
}

impl Campo for Pasta {
    fn escrever(&self, w: &mut Writer) {
        w.string(&self.caminho);
        self.arquivos.escrever(w);
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        Ok(Self {
            caminho: r.string()?,
            arquivos: Campo::ler(r)?,
        })
    }
}

/// Um usuário numa sala, com o que o servidor manda dele.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UsuarioSala {
    pub nome: String,
    pub status: u32,
    pub estatisticas: Estatisticas,
    /// obsoleto, 0 ou 1
    pub vagas_cheias: u32,
    /// obsoleto (dados antigos)
    pub pais: String,
}

/// Lista de usuários em listas paralelas (nomes, depois status, depois estatísticas…), como no
/// JoinRoom. Listas mais curtas que a de nomes deixam o resto com o padrão.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UsuariosSala(pub Vec<UsuarioSala>);

impl Campo for UsuariosSala {
    fn escrever(&self, w: &mut Writer) {
        let v = &self.0;
        w.u32(v.len() as u32);
        v.iter().for_each(|u| {
            w.string(&u.nome);
        });
        w.u32(v.len() as u32);
        v.iter().for_each(|u| {
            w.u32(u.status);
        });
        w.u32(v.len() as u32);
        v.iter().for_each(|u| u.estatisticas.escrever(w));
        w.u32(v.len() as u32);
        v.iter().for_each(|u| {
            w.u32(u.vagas_cheias);
        });
        w.u32(v.len() as u32);
        v.iter().for_each(|u| {
            w.string(&u.pais);
        });
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        let nomes: Vec<String> = Campo::ler(r)?;
        let mut v: Vec<UsuarioSala> = nomes
            .into_iter()
            .map(|nome| UsuarioSala {
                nome,
                ..Default::default()
            })
            .collect();
        fn paralela<T>(
            r: &mut Reader,
            v: &mut [UsuarioSala],
            ler: impl Fn(&mut Reader) -> Result<T, DecodeError>,
            por: impl Fn(&mut UsuarioSala, T),
        ) -> Result<(), DecodeError> {
            let n = r.u32()? as usize;
            for i in 0..n {
                let x = ler(r)?;
                if let Some(u) = v.get_mut(i) {
                    por(u, x);
                }
            }
            Ok(())
        }
        paralela(r, &mut v, |r| r.u32(), |u, x| u.status = x)?;
        paralela(r, &mut v, Estatisticas::ler, |u, x| u.estatisticas = x)?;
        paralela(r, &mut v, |r| r.u32(), |u, x| u.vagas_cheias = x)?;
        paralela(r, &mut v, |r| r.string(), |u, x| u.pais = x)?;
        Ok(Self(v))
    }
}

/// Salas com o número de pessoas, em duas listas paralelas (nomes, depois contagens): RoomList.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Salas(pub Vec<(String, u32)>);

impl Campo for Salas {
    fn escrever(&self, w: &mut Writer) {
        w.u32(self.0.len() as u32);
        self.0.iter().for_each(|(n, _)| {
            w.string(n);
        });
        w.u32(self.0.len() as u32);
        self.0.iter().for_each(|(_, c)| {
            w.u32(*c);
        });
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        let nomes: Vec<String> = Campo::ler(r)?;
        let contagens: Vec<u32> = Campo::ler(r)?;
        Ok(Self(
            nomes
                .into_iter()
                .enumerate()
                .map(|(i, n)| (n, contagens.get(i).copied().unwrap_or(0)))
                .collect(),
        ))
    }
}
