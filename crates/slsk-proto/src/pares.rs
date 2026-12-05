//! Mensagens entre pares e as do servidor usadas para chegar até eles (busca e transferência).
//! Referência: `pynicotine/slskmessages.py`.

use std::io::Read;

use crate::{DecodeError, MAX_MESSAGE, Reader, Writer};

pub mod codigo {
    // servidor
    pub const GET_PEER_ADDRESS: u32 = 3;
    pub const CONNECT_TO_PEER: u32 = 18;
    pub const FILE_SEARCH: u32 = 26;
    // abertura de conexão (1 byte)
    pub const PIERCE_FIREWALL: u8 = 0;
    pub const PEER_INIT: u8 = 1;
    // conexão P
    pub const FILE_SEARCH_RESPONSE: u32 = 9;
    pub const TRANSFER_REQUEST: u32 = 40;
    pub const TRANSFER_RESPONSE: u32 = 41;
    pub const QUEUE_UPLOAD: u32 = 43;
    pub const PLACE_IN_QUEUE_RESPONSE: u32 = 44;
    pub const UPLOAD_FAILED: u32 = 46;
    pub const UPLOAD_DENIED: u32 = 50;
}

/// Pedido de busca ao servidor.
pub fn file_search(token: u32, termo: &str) -> Vec<u8> {
    Writer::new().u32(token).string(termo).finish(codigo::FILE_SEARCH)
}

/// Pedido do endereço de um usuário ao servidor.
pub fn get_peer_address(usuario: &str) -> Vec<u8> {
    Writer::new().string(usuario).finish(codigo::GET_PEER_ADDRESS)
}

/// Primeira mensagem numa conexão que abrimos a pedido do servidor (o par está atrás de NAT).
pub fn pierce_firewall(token: u32) -> Vec<u8> {
    Writer::new().u32(token).finish_init(codigo::PIERCE_FIREWALL)
}

/// Primeira mensagem numa conexão que abrimos direto: quem somos e o tipo ("P" mensagens, "F" arquivo).
pub fn peer_init(nosso_usuario: &str, tipo: &str) -> Vec<u8> {
    Writer::new()
        .string(nosso_usuario)
        .string(tipo)
        .u32(0)
        .finish_init(codigo::PEER_INIT)
}

pub fn queue_upload(caminho: &str) -> Vec<u8> {
    Writer::new().string(caminho).finish(codigo::QUEUE_UPLOAD)
}

pub fn transfer_response_aceita(token: u32) -> Vec<u8> {
    Writer::new().u32(token).bool(true).finish(codigo::TRANSFER_RESPONSE)
}

/// Na conexão F, depois do token do par: de onde começar (0 = arquivo inteiro). Sem moldura.
pub fn file_offset(offset: u64) -> [u8; 8] {
    offset.to_le_bytes()
}

fn ip(r: &mut Reader) -> Result<[u8; 4], DecodeError> {
    let v = r.u32()?.to_le_bytes();
    Ok([v[3], v[2], v[1], v[0]])
}

/// O servidor pede que a gente se conecte a um par (que não consegue chegar até nós).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectToPeer {
    pub usuario: String,
    pub tipo: String,
    pub ip: [u8; 4],
    pub porta: u32,
    pub token: u32,
}

impl ConnectToPeer {
    pub fn ler(corpo: &[u8]) -> Result<Self, DecodeError> {
        let mut r = Reader::new(corpo);
        Ok(Self {
            usuario: r.string()?,
            tipo: r.string()?,
            ip: ip(&mut r)?,
            porta: r.u32()?,
            token: r.u32()?,
        })
    }
}

/// Resposta do servidor a [`get_peer_address`]. Porta 0 = o usuário não aceita conexões diretas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnderecoPar {
    pub usuario: String,
    pub ip: [u8; 4],
    pub porta: u32,
}

impl EnderecoPar {
    pub fn ler(corpo: &[u8]) -> Result<Self, DecodeError> {
        let mut r = Reader::new(corpo);
        Ok(Self {
            usuario: r.string()?,
            ip: ip(&mut r)?,
            porta: r.u32()?,
        })
    }
}

/// Atributos de áudio de um arquivo compartilhado.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Atributos {
    pub kbps: Option<u32>,
    pub segundos: Option<u32>,
    pub vbr: Option<bool>,
    pub taxa: Option<u32>,
    pub bits: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArquivoCompartilhado {
    pub caminho: String,
    pub tamanho: u64,
    pub atributos: Atributos,
}

impl ArquivoCompartilhado {
    pub fn extensao(&self) -> String {
        self.caminho.rsplit('.').next().unwrap_or("").to_ascii_lowercase()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RespostaBusca {
    pub usuario: String,
    pub token: u32,
    pub arquivos: Vec<ArquivoCompartilhado>,
    pub vaga_livre: bool,
    pub velocidade: u32,
    pub fila: u32,
}

fn ler_arquivos(r: &mut Reader) -> Result<Vec<ArquivoCompartilhado>, DecodeError> {
    let n = r.u32()?;
    let mut v = Vec::with_capacity(n.min(10_000) as usize);
    for _ in 0..n {
        let _codigo = r.u8()?;
        let caminho = r.string()?;
        let tamanho = r.u64()?;
        let _ext = r.string()?;
        let mut a = Atributos::default();
        for _ in 0..r.u32()? {
            let (k, valor) = (r.u32()?, r.u32()?);
            match k {
                0 => a.kbps = Some(valor),
                1 => a.segundos = Some(valor),
                2 => a.vbr = Some(valor != 0),
                4 => a.taxa = Some(valor),
                5 => a.bits = Some(valor),
                _ => {}
            }
        }
        v.push(ArquivoCompartilhado {
            caminho,
            tamanho,
            atributos: a,
        });
    }
    Ok(v)
}

impl RespostaBusca {
    /// O corpo vem comprimido com zlib. Limite de 128 MiB descomprimidos, como no Nicotine+.
    pub fn ler(corpo_comprimido: &[u8]) -> Result<Self, DecodeError> {
        let mut dados = Vec::new();
        flate2::read::ZlibDecoder::new(corpo_comprimido)
            .take(u64::from(MAX_MESSAGE) * 2)
            .read_to_end(&mut dados)
            .map_err(|_| DecodeError::BadCompression)?;
        let mut r = Reader::new(&dados);
        let usuario = r.string()?;
        let token = r.u32()?;
        let arquivos = ler_arquivos(&mut r)?;
        let vaga_livre = r.bool()?;
        let velocidade = r.u32()?;
        let fila = r.u32()?;
        Ok(Self {
            usuario,
            token,
            arquivos,
            vaga_livre,
            velocidade,
            fila,
        })
    }
}

/// O par avisa que vai mandar um arquivo (direção 1 = upload dele para nós).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferRequest {
    pub direcao: u32,
    pub token: u32,
    pub caminho: String,
    pub tamanho: Option<u64>,
}

impl TransferRequest {
    pub fn ler(corpo: &[u8]) -> Result<Self, DecodeError> {
        let mut r = Reader::new(corpo);
        let direcao = r.u32()?;
        let token = r.u32()?;
        let caminho = r.string()?;
        let tamanho = if direcao == 1 { Some(r.u64()?) } else { None };
        Ok(Self {
            direcao,
            token,
            caminho,
            tamanho,
        })
    }
}

/// Caminho + motivo (UploadDenied) ou só caminho (UploadFailed), ou caminho + posição na fila.
pub fn ler_caminho_e_texto(corpo: &[u8]) -> Result<(String, String), DecodeError> {
    let mut r = Reader::new(corpo);
    let caminho = r.string()?;
    let resto = if r.remaining() >= 4 {
        r.string().unwrap_or_default()
    } else {
        String::new()
    };
    Ok((caminho, resto))
}

pub fn ler_lugar_na_fila(corpo: &[u8]) -> Result<(String, u32), DecodeError> {
    let mut r = Reader::new(corpo);
    Ok((r.string()?, r.u32()?))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::split_frame;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    fn corpo(m: &[u8]) -> Vec<u8> {
        split_frame(m).unwrap().1.to_vec()
    }

    // Referências geradas pelo `pack()` do Nicotine+ (pynicotine/slskmessages.py).
    #[test]
    fn mensagens_iguais_ao_nicotine() {
        assert_eq!(
            corpo(&file_search(77, "pink floyd")),
            hex("4d0000000a00000070696e6b20666c6f7964")
        );
        assert_eq!(
            corpo(&queue_upload("Musica\\x.mp3")),
            hex("0c0000004d75736963615c782e6d7033")
        );
        assert_eq!(corpo(&transfer_response_aceita(9)), hex("0900000001"));
        let init = peer_init("ana", "P");
        assert_eq!(&init[4..5], &[codigo::PEER_INIT]);
        assert_eq!(&init[5..], hex("03000000616e61010000005000000000").as_slice());
        assert_eq!(
            u32::from_le_bytes(init[0..4].try_into().unwrap()) as usize,
            init.len() - 4
        );
        assert_eq!(pierce_firewall(5), vec![5, 0, 0, 0, 0, 5, 0, 0, 0]);
    }

    #[test]
    fn transfer_request_do_nicotine() {
        let t = TransferRequest::ler(&hex("01000000090000000c0000004d75736963615c782e6d70339210000000000000")).unwrap();
        assert_eq!(
            t,
            TransferRequest {
                direcao: 1,
                token: 9,
                caminho: "Musica\\x.mp3".into(),
                tamanho: Some(4242)
            }
        );
    }

    #[test]
    fn resposta_de_busca_do_nicotine() {
        let bytes = hex(
            "785e6366606048cc4b64676060606260606094626060f02d2dce4c4e8c71cc492acd8d313054704bccac48d44bcb494c167d93\
             cac80005cc20e50c0c0c5f191818581818185cd63030b03230300880c445318c315270d2cb2d3076f0f68119003601041c18212\
             66d813a020418131e8bc13920110087d7184b",
        );
        let r = RespostaBusca::ler(&bytes).unwrap();
        assert_eq!(
            (r.usuario.as_str(), r.token, r.vaga_livre, r.velocidade, r.fila),
            ("ana", 7, true, 1_500_000, 2)
        );
        assert_eq!(r.arquivos.len(), 2);
        let flac = &r.arquivos[0];
        assert_eq!(flac.caminho, "Musica\\Album\\01 Faixa.flac");
        assert_eq!(flac.tamanho, 23_456_789);
        assert_eq!(
            (flac.atributos.segundos, flac.atributos.taxa, flac.atributos.bits),
            (Some(245), Some(44_100), Some(16))
        );
        assert_eq!(flac.extensao(), "flac");
        assert_eq!(r.arquivos[1].atributos.kbps, Some(320));
    }

    #[test]
    fn connect_to_peer_do_servidor() {
        let mut w = Writer::new();
        w.string("bob")
            .string("P")
            .u32(u32::from_le_bytes([4, 3, 2, 1]))
            .u32(2234)
            .u32(99)
            .bool(false);
        let c = ConnectToPeer::ler(&corpo(&w.finish(codigo::CONNECT_TO_PEER))).unwrap();
        assert_eq!(
            c,
            ConnectToPeer {
                usuario: "bob".into(),
                tipo: "P".into(),
                ip: [1, 2, 3, 4],
                porta: 2234,
                token: 99
            }
        );
    }

    #[test]
    fn busca_corrompida_e_erro_nao_panico() {
        assert_eq!(RespostaBusca::ler(&[1, 2, 3]), Err(DecodeError::BadCompression));
    }
}
