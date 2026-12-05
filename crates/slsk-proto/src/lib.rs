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
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::Incomplete => f.write_str("mensagem incompleta"),
            DecodeError::TooLarge(n) => write!(f, "mensagem grande demais ({n} bytes)"),
            DecodeError::BadString => f.write_str("texto inválido"),
            DecodeError::BadCompression => f.write_str("corpo comprimido inválido"),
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
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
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
    fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        let end = self.pos.checked_add(n).ok_or(DecodeError::Incomplete)?;
        let s = self.data.get(self.pos..end).ok_or(DecodeError::Incomplete)?;
        self.pos = end;
        Ok(s)
    }
    pub fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }
    pub fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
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

pub mod pares;
pub mod servidor;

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
