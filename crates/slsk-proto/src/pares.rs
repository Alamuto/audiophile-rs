//! Mensagens entre pares: abertura de conexão, conexão P (mensagens), F (arquivo) e D (rede
//! distribuída). Entre pares os dois lados são clientes, então cada mensagem tem um formato só e
//! serve para mandar e para receber.

use crate::campo::{Bytes, Campo, comprimir, descomprimir};
use crate::tipos::{Arquivo, Pasta};
use crate::{DecodeError, Reader, Writer, canal, mensagem};

/// Primeira mensagem de uma conexão entre pares (código de 1 byte).
pub mod abertura {
    use crate::{canal, mensagem};

    mensagem! {
        /// Abrimos a conexão a pedido do servidor (ConnectToPeer): o token diz qual pedido é.
        pub struct PierceFireWall { pub token: u32 }
        /// Abrimos a conexão direto: quem somos e o tipo ("P", "F" ou "D"); o token é sempre 0.
        pub struct PeerInit { pub usuario: String, pub tipo: String, pub token: u32 }
    }

    impl PeerInit {
        pub fn novo(usuario: &str, tipo: &str) -> Self {
            Self {
                usuario: usuario.into(),
                tipo: tipo.into(),
                token: 0,
            }
        }
    }

    canal! {
        pub enum Abertura: u8 {
            PierceFireWall = 0,
            PeerInit = 1,
        }
    }
}

/// Resultados de uma busca (comprimido com zlib na rede).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileSearchResponse {
    pub usuario: String,
    pub token: u32,
    pub arquivos: Vec<Arquivo>,
    pub vaga_livre: bool,
    /// velocidade média de envio (bytes/s)
    pub velocidade: u32,
    /// uploads na fila
    pub fila: u32,
    /// resultados que o usuário só compartilha com amigos (aparecem bloqueados)
    pub privados: Vec<Arquivo>,
}

impl FileSearchResponse {
    /// Só usuário e token, sem descomprimir o resto: para descartar respostas de buscas que já
    /// fechamos sem pagar a descompressão inteira.
    pub fn espiar(corpo: &[u8]) -> Result<(String, u32), DecodeError> {
        use std::io::Read;
        let mut d = flate2::read::ZlibDecoder::new(corpo);
        let mut cab = [0u8; 4];
        d.read_exact(&mut cab).map_err(|_| DecodeError::BadCompression)?;
        let n = u32::from_le_bytes(cab) as usize;
        if n > 4096 {
            return Err(DecodeError::Invalid("nome de usuário grande demais"));
        }
        let mut resto = vec![0u8; n + 4];
        d.read_exact(&mut resto).map_err(|_| DecodeError::BadCompression)?;
        let usuario = String::from_utf8(resto[..n].to_vec())
            .unwrap_or_else(|e| e.as_bytes().iter().map(|&b| b as char).collect());
        let token = u32::from_le_bytes(resto[n..].try_into().unwrap());
        Ok((usuario, token))
    }
}

impl Campo for FileSearchResponse {
    fn escrever(&self, w: &mut Writer) {
        let mut d = Writer::new();
        d.string(&self.usuario).u32(self.token);
        self.arquivos.escrever(&mut d);
        d.bool(self.vaga_livre).u32(self.velocidade).u32(self.fila).u32(0);
        self.privados.escrever(&mut d);
        w.raw(&comprimir(&d.into_vec()));
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        let dados = descomprimir(r.resto())?;
        let mut r = Reader::new(&dados);
        let mut m = Self {
            usuario: r.string()?,
            token: r.u32()?,
            arquivos: Campo::ler(&mut r)?,
            vaga_livre: r.bool()?,
            velocidade: r.u32()?,
            fila: r.u32()?,
            privados: Vec::new(),
        };
        // opcionais: "desconhecido" (Nicotine+ antigo não manda) e os privados (Soulseek NS não manda)
        if r.remaining() >= 4 {
            r.u32()?;
            if r.remaining() > 0 {
                m.privados = Campo::ler(&mut r)?;
            }
        }
        Ok(m)
    }
}

/// Lista completa de compartilhamento (navegar), comprimida.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SharedFileListResponse {
    pub pastas: Vec<Pasta>,
    /// pastas só para amigos (aparecem bloqueadas para quem não é)
    pub privadas: Vec<Pasta>,
}

impl Campo for SharedFileListResponse {
    fn escrever(&self, w: &mut Writer) {
        let mut d = Writer::new();
        self.pastas.escrever(&mut d);
        d.u32(0);
        self.privadas.escrever(&mut d);
        w.raw(&comprimir(&d.into_vec()));
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        let dados = descomprimir(r.resto())?;
        let mut r = Reader::new(&dados);
        let mut m = Self {
            pastas: Campo::ler(&mut r)?,
            privadas: Vec::new(),
        };
        if r.remaining() >= 4 {
            r.u32()?;
            if r.remaining() > 0 {
                m.privadas = Campo::ler(&mut r)?;
            }
        }
        Ok(m)
    }
}

/// Conteúdo de uma pasta (pedido com FolderContentsRequest), comprimido.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FolderContentsResponse {
    pub token: u32,
    pub pasta: String,
    pub pastas: Vec<Pasta>,
}

impl Campo for FolderContentsResponse {
    fn escrever(&self, w: &mut Writer) {
        let mut d = Writer::new();
        d.u32(self.token).string(&self.pasta);
        self.pastas.escrever(&mut d);
        w.raw(&comprimir(&d.into_vec()));
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        let dados = descomprimir(r.resto())?;
        let mut r = Reader::new(&dados);
        Ok(Self {
            token: r.u32()?,
            pasta: r.string()?,
            pastas: Campo::ler(&mut r)?,
        })
    }
}

/// Perfil de um usuário.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UserInfoResponse {
    pub descricao: String,
    pub imagem: Option<Vec<u8>>,
    pub vagas: u32,
    pub fila: u32,
    pub vaga_livre: bool,
    /// quem pode mandar arquivos para o usuário (ver `tipos::permissao_upload`); o SoulseekQt não manda
    pub permissao: Option<u32>,
}

impl Campo for UserInfoResponse {
    fn escrever(&self, w: &mut Writer) {
        w.string(&self.descricao);
        match &self.imagem {
            Some(i) => {
                w.bool(true);
                Bytes(i.clone()).escrever(w);
            }
            None => {
                w.bool(false);
            }
        }
        w.u32(self.vagas).u32(self.fila).bool(self.vaga_livre);
        w.u32(self.permissao.unwrap_or(0));
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        let descricao = r.string()?;
        let imagem = if r.bool()? { Some(Bytes::ler(r)?.0) } else { None };
        let vagas = r.u32()?;
        let fila = r.u32()?;
        let vaga_livre = r.bool()?;
        // o Museek+ manda vaga_livre como inteiro: sobram 3 bytes de lixo, que não são permissão
        let permissao = if r.remaining() >= 4 { Some(r.u32()?) } else { None };
        Ok(Self {
            descricao,
            imagem,
            vagas,
            fila,
            vaga_livre,
            permissao,
        })
    }
}

/// O par avisa que quer mandar (direção 1) ou pede (direção 0) um arquivo; o tamanho só vem no envio.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TransferRequest {
    pub direcao: u32,
    pub token: u32,
    pub caminho: String,
    pub tamanho: Option<u64>,
}

impl Campo for TransferRequest {
    fn escrever(&self, w: &mut Writer) {
        w.u32(self.direcao).u32(self.token).string(&self.caminho);
        if self.direcao == crate::tipos::direcao::ENVIAR {
            w.u64(self.tamanho.unwrap_or(0));
        }
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        let direcao = r.u32()?;
        let token = r.u32()?;
        let caminho = r.string()?;
        let tamanho = if direcao == crate::tipos::direcao::ENVIAR {
            Some(r.u64()?)
        } else {
            None
        };
        Ok(Self {
            direcao,
            token,
            caminho,
            tamanho,
        })
    }
}

/// Resposta a um TransferRequest: aceito (com o tamanho, quando respondemos a um pedido de
/// download) ou recusado com o motivo (ver `tipos::recusa`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferResponse {
    Aceita { token: u32, tamanho: Option<u64> },
    Recusada { token: u32, motivo: String },
}

impl TransferResponse {
    pub fn token(&self) -> u32 {
        match self {
            Self::Aceita { token, .. } | Self::Recusada { token, .. } => *token,
        }
    }
}

impl Campo for TransferResponse {
    fn escrever(&self, w: &mut Writer) {
        match self {
            Self::Aceita { token, tamanho } => {
                w.u32(*token).bool(true);
                tamanho.escrever(w);
            }
            Self::Recusada { token, motivo } => {
                w.u32(*token).bool(false).string(motivo);
            }
        }
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        let token = r.u32()?;
        if r.bool()? {
            Ok(Self::Aceita {
                token,
                tamanho: Campo::ler(r)?,
            })
        } else {
            Ok(Self::Recusada {
                token,
                motivo: r.string()?,
            })
        }
    }
}

mensagem! {
    /// Pede a lista completa de compartilhamento.
    pub struct SharedFileListRequest {}
    /// Busca direta para um usuário (UserSearch chega assim).
    pub struct FileSearchRequest { pub token: u32, pub termo: String }
    pub struct UserInfoRequest {}
    pub struct FolderContentsRequest { pub token: u32, pub pasta: String }
    pub struct PlaceholdUpload { pub caminho: String }
    /// Pede um arquivo (entra na fila de quem tem).
    pub struct QueueUpload { pub caminho: String }
    pub struct PlaceInQueueResponse { pub caminho: String, pub lugar: u32 }
    pub struct UploadFailed { pub caminho: String }
    pub struct UploadDenied { pub caminho: String, pub motivo: String }
    pub struct PlaceInQueueRequest { pub caminho: String }
    pub struct UploadQueueNotification {}
}

canal! {
    /// Mensagens da conexão P.
    pub enum Par: u32 {
        SharedFileListRequest = 4,
        SharedFileListResponse = 5,
        FileSearchRequest = 8,
        FileSearchResponse = 9,
        UserInfoRequest = 15,
        UserInfoResponse = 16,
        FolderContentsRequest = 36,
        FolderContentsResponse = 37,
        TransferRequest = 40,
        TransferResponse = 41,
        PlaceholdUpload = 42,
        QueueUpload = 43,
        PlaceInQueueResponse = 44,
        UploadFailed = 46,
        UploadDenied = 50,
        PlaceInQueueRequest = 51,
        UploadQueueNotification = 52,
    }
}

/// Mensagens da rede distribuída (conexão D, código de 1 byte).
pub mod distribuida {
    use crate::{canal, mensagem};

    mensagem! {
        pub struct DistribPing {}
        /// Uma busca descendo pela árvore. `identificador` é sempre 49 (o caractere "1").
        pub struct DistribSearch {
            pub identificador: u32,
            pub usuario: String,
            pub token: u32,
            pub termo: String,
        }
        /// Nível do nosso pai na árvore (o nosso é esse + 1).
        pub struct DistribBranchLevel { pub nivel: i32 }
        pub struct DistribBranchRoot { pub usuario: String }
        pub struct DistribChildDepth { pub profundidade: u32 }
        /// Mensagem embutida que a raiz do galho recebe do servidor e repassa.
        pub struct DistribEmbeddedMessage { pub codigo: u8, pub mensagem: crate::campo::Resto }
    }

    impl DistribSearch {
        pub fn nova(usuario: &str, token: u32, termo: &str) -> Self {
            Self {
                identificador: 49,
                usuario: usuario.into(),
                token,
                termo: termo.into(),
            }
        }
    }

    canal! {
        pub enum Distribuida: u8 {
            DistribPing = 0,
            DistribSearch = 3,
            DistribBranchLevel = 4,
            DistribBranchRoot = 5,
            DistribChildDepth = 7,
            DistribEmbeddedMessage = 93,
        }
    }
}

/// Conexão F (arquivo): sem moldura nem código.
pub mod arquivo {
    /// Quem envia abre a conexão F mandando o token do TransferRequest.
    pub fn file_transfer_init(token: u32) -> [u8; 4] {
        token.to_le_bytes()
    }
    /// Quem baixa responde de onde começar (0 = arquivo inteiro; o resto serve para retomar).
    pub fn file_offset(offset: u64) -> [u8; 8] {
        offset.to_le_bytes()
    }
}
