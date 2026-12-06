//! Protocolo Soulseek, sem E/S (plano, A7).
//!
//! Toda mensagem é `u32 tamanho (LE) | u32 código (LE) | corpo`. Strings são `u32 tamanho | bytes`.
//! Referência: documentação de protocolo do Nicotine+ (`doc/SLSKPROTOCOL.md`, GPL-3).

use std::fmt;

#[derive(Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// Faltam bytes; leia mais da conexão e tente de novo.
    Incomplete,
    /// Mensagem maior que o limite aceito (proteção contra memória infinita).
    TooLarge(u32),
    /// Texto que não é UTF-8 nem Latin-1 recuperável.
    BadString,
    /// Corpo comprimido (zlib) danificado ou grande demais.
    BadCompression,
    /// Valor que o protocolo proíbe (o motivo diz qual).
    Invalid(&'static str),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::Incomplete => f.write_str("mensagem incompleta"),
            DecodeError::TooLarge(n) => write!(f, "mensagem grande demais ({n} bytes)"),
            DecodeError::BadString => f.write_str("texto inválido"),
            DecodeError::BadCompression => f.write_str("corpo comprimido inválido"),
            DecodeError::Invalid(m) => write!(f, "valor inválido: {m}"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Maior mensagem aceita. As respostas de busca grandes ficam bem abaixo disso.
pub const MAX_MESSAGE: u32 = 64 * 1024 * 1024;

/// Escreve mensagens no formato do protocolo.
#[derive(Default)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.buf.push(v);
        self
    }
    pub fn u16(&mut self, v: u16) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn i32(&mut self, v: i32) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }
    /// Bytes crus, sem tamanho na frente.
    pub fn raw(&mut self, b: &[u8]) -> &mut Self {
        self.buf.extend_from_slice(b);
        self
    }
    pub fn into_vec(self) -> Vec<u8> {
        self.buf
    }
    pub fn u64(&mut self, v: u64) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn bool(&mut self, v: bool) -> &mut Self {
        self.u8(v as u8)
    }
    pub fn string(&mut self, s: &str) -> &mut Self {
        self.u32(s.len() as u32);
        self.buf.extend_from_slice(s.as_bytes());
        self
    }
    /// Fecha uma mensagem de abertura de conexão entre pares: `tamanho | código (1 byte) | corpo`.
    pub fn finish_init(&self, code: u8) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.buf.len() + 5);
        out.extend_from_slice(&((self.buf.len() as u32) + 1).to_le_bytes());
        out.push(code);
        out.extend_from_slice(&self.buf);
        out
    }
    /// Fecha a mensagem com o código: `tamanho | código | corpo`.
    pub fn finish(&self, code: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.buf.len() + 8);
        out.extend_from_slice(&((self.buf.len() as u32) + 4).to_le_bytes());
        out.extend_from_slice(&code.to_le_bytes());
        out.extend_from_slice(&self.buf);
        out
    }
}

/// Lê os campos do corpo de uma mensagem.
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        let end = self.pos.checked_add(n).ok_or(DecodeError::Incomplete)?;
        let s = self.data.get(self.pos..end).ok_or(DecodeError::Incomplete)?;
        self.pos = end;
        Ok(s)
    }
    pub fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> Result<u16, DecodeError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    pub fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn i32(&mut self) -> Result<i32, DecodeError> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    /// Olha o byte `i` à frente sem consumir.
    pub fn espiar(&self, i: usize) -> Option<u8> {
        self.data.get(self.pos + i).copied()
    }
    /// Consome e devolve tudo o que sobrou.
    pub fn resto(&mut self) -> &'a [u8] {
        let s = &self.data[self.pos..];
        self.pos = self.data.len();
        s
    }
    pub fn u64(&mut self) -> Result<u64, DecodeError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn bool(&mut self) -> Result<bool, DecodeError> {
        Ok(self.u8()? != 0)
    }
    /// Strings do Soulseek: UTF-8 na maioria dos clientes, Latin-1 nos antigos.
    pub fn string(&mut self) -> Result<String, DecodeError> {
        let n = self.u32()? as usize;
        let raw = self.take(n)?;
        Ok(match std::str::from_utf8(raw) {
            Ok(s) => s.to_owned(),
            Err(_) => raw.iter().map(|&b| b as char).collect(),
        })
    }
    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }
}

/// Separa a próxima mensagem do fluxo: devolve `(código, corpo, bytes consumidos)`.
pub fn split_frame(stream: &[u8]) -> Result<(u32, &[u8], usize), DecodeError> {
    if stream.len() < 4 {
        return Err(DecodeError::Incomplete);
    }
    let len = u32::from_le_bytes(stream[0..4].try_into().unwrap());
    if len > MAX_MESSAGE {
        return Err(DecodeError::TooLarge(len));
    }
    if len < 4 {
        return Err(DecodeError::Incomplete);
    }
    let total = 4 + len as usize;
    if stream.len() < total {
        return Err(DecodeError::Incomplete);
    }
    let code = u32::from_le_bytes(stream[4..8].try_into().unwrap());
    Ok((code, &stream[8..total], total))
}

/// Separa a próxima mensagem de um canal de código curto (abertura de conexão, rede distribuída):
/// `u32 tamanho | u8 código | corpo`.
pub fn split_frame_curto(stream: &[u8]) -> Result<(u8, &[u8], usize), DecodeError> {
    if stream.len() < 4 {
        return Err(DecodeError::Incomplete);
    }
    let len = u32::from_le_bytes(stream[0..4].try_into().unwrap());
    if len > MAX_MESSAGE {
        return Err(DecodeError::TooLarge(len));
    }
    if len < 1 {
        return Err(DecodeError::Invalid("mensagem sem código"));
    }
    let total = 4 + len as usize;
    if stream.len() < total {
        return Err(DecodeError::Incomplete);
    }
    Ok((stream[4], &stream[5..total], total))
}

pub mod campo;
pub mod pares;
pub mod servidor;
pub mod tipos;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_e_volta() {
        let mut w = Writer::new();
        w.string("usuário").u32(160).bool(true).u64(1 << 40);
        let frame = w.finish(1);
        let (code, body, used) = split_frame(&frame).unwrap();
        assert_eq!((code, used), (1, frame.len()));
        let mut r = Reader::new(body);
        assert_eq!(r.string().unwrap(), "usuário");
        assert_eq!(r.u32().unwrap(), 160);
        assert!(r.bool().unwrap());
        assert_eq!(r.u64().unwrap(), 1 << 40);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn fluxo_parcial_pede_mais_bytes() {
        let frame = Writer::new().string("abc").finish(26);
        for cut in 0..frame.len() {
            assert_eq!(split_frame(&frame[..cut]), Err(DecodeError::Incomplete));
        }
    }

    #[test]
    fn recusa_mensagem_gigante() {
        let bogus = (MAX_MESSAGE + 1).to_le_bytes();
        assert_eq!(split_frame(&bogus), Err(DecodeError::TooLarge(MAX_MESSAGE + 1)));
    }

    #[test]
    fn latin1_de_cliente_antigo() {
        let mut body = 2u32.to_le_bytes().to_vec();
        body.extend_from_slice(&[0x63, 0xe9]); // "cé" em Latin-1
        assert_eq!(Reader::new(&body).string().unwrap(), "cé");
    }

    #[test]
    fn string_cortada_e_incompleta() {
        let body = 10u32.to_le_bytes();
        assert_eq!(Reader::new(&body).string(), Err(DecodeError::Incomplete));
    }
}

#[cfg(test)]
mod testes_r3 {
    use crate::campo::Campo;
    use crate::pares::Par;
    use crate::servidor::recebe::Recebe;
    use crate::tipos::Arquivo;
    use crate::*;

    #[test]
    fn tamanho_do_soulseek_ns_acima_de_2_gib() {
        // os 4 bytes altos vêm em 0xFFFFFFFF: valem só os 4 baixos (3 GB aqui)
        let mut w = Writer::new();
        w.u8(1)
            .string("a.mp3")
            .u32(3_000_000_000)
            .u32(u32::MAX)
            .string("mp3")
            .u32(0);
        let corpo = w.into_vec();
        let a = Arquivo::ler(&mut Reader::new(&corpo)).unwrap();
        assert_eq!(a.tamanho, 3_000_000_000);
        assert_eq!(a.extensao_do_nome(), "mp3");
    }

    #[test]
    fn arquivo_com_codigo_zero_e_recusado() {
        let mut w = Writer::new();
        w.u8(0).string("a").u64(1).string("").u32(0);
        let corpo = w.into_vec();
        assert!(matches!(
            Arquivo::ler(&mut Reader::new(&corpo)),
            Err(DecodeError::Invalid(_))
        ));
    }

    #[test]
    fn contagem_absurda_nao_reserva_memoria() {
        // PrivilegedUsers dizendo ter 4 bilhões de nomes, com 4 bytes de corpo
        let corpo = u32::MAX.to_le_bytes();
        assert_eq!(Recebe::decodificar(69, &corpo), Err(DecodeError::Incomplete));
    }

    #[test]
    fn codigo_desconhecido_volta_intacto() {
        let m = Recebe::decodificar(9999, &[1, 2, 3]).unwrap();
        assert_eq!(
            m,
            Recebe::Desconhecida {
                codigo: 9999,
                corpo: vec![1, 2, 3]
            }
        );
        assert_eq!(m.corpo(), vec![1, 2, 3]);
        assert_eq!(m.nome(), "?");
        assert_eq!(Recebe::nome_do_codigo(41), "Relogged");
    }

    #[test]
    fn moldura_curta_e_comprida() {
        let q = Par::from(crate::pares::QueueUpload { caminho: "a".into() }).quadro();
        let (cod, corpo, n) = split_frame(&q).unwrap();
        assert_eq!((cod, n), (43, q.len()));
        assert_eq!(Par::decodificar(cod, corpo).unwrap().nome(), "QueueUpload");
        let p = crate::pares::abertura::Abertura::from(crate::pares::abertura::PierceFireWall { token: 5 }).quadro();
        assert_eq!(p, vec![5, 0, 0, 0, 0, 5, 0, 0, 0]);
        let (cod, corpo, n) = split_frame_curto(&p).unwrap();
        assert_eq!((cod, corpo, n), (0, &[5u8, 0, 0, 0][..], 9));
        for corte in 0..p.len() {
            assert_eq!(split_frame_curto(&p[..corte]), Err(DecodeError::Incomplete));
        }
        assert_eq!(
            split_frame_curto(&[0, 0, 0, 0]),
            Err(DecodeError::Invalid("mensagem sem código"))
        );
    }

    #[test]
    fn espiar_a_resposta_de_busca_sem_descomprimir_tudo() {
        let r = crate::pares::FileSearchResponse {
            usuario: "ana".into(),
            token: 7,
            arquivos: vec![Arquivo::default(); 3],
            ..Default::default()
        };
        let corpo = Par::from(r).corpo();
        assert_eq!(
            crate::pares::FileSearchResponse::espiar(&corpo).unwrap(),
            ("ana".into(), 7)
        );
        assert_eq!(
            crate::pares::FileSearchResponse::espiar(&[1, 2]),
            Err(DecodeError::BadCompression)
        );
    }
}
