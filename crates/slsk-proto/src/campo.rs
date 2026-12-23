//! Campos do protocolo e as macros que montam as mensagens a partir deles.
//!
//! Cada tipo que aparece numa mensagem sabe se escrever e se ler (`Campo`). Uma mensagem é uma
//! sequência de campos, então a maioria é só uma declaração em [`mensagem!`]; as de formato
//! irregular (listas paralelas, campos condicionais, corpo comprimido) implementam `Campo` à mão.

use std::io::{Read, Write as _};
use std::net::Ipv4Addr;

use crate::{DecodeError, Reader, Writer};

/// Um valor que sabe se escrever e se ler no formato do Soulseek.
pub trait Campo: Sized {
    fn escrever(&self, w: &mut Writer);
    fn ler(r: &mut Reader) -> Result<Self, DecodeError>;
}

impl Campo for u8 {
    fn escrever(&self, w: &mut Writer) {
        w.u8(*self);
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        r.u8()
    }
}

impl Campo for u16 {
    fn escrever(&self, w: &mut Writer) {
        w.u16(*self);
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        r.u16()
    }
}

impl Campo for u32 {
    fn escrever(&self, w: &mut Writer) {
        w.u32(*self);
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        r.u32()
    }
}

impl Campo for i32 {
    fn escrever(&self, w: &mut Writer) {
        w.i32(*self);
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        r.i32()
    }
}

impl Campo for u64 {
    fn escrever(&self, w: &mut Writer) {
        w.u64(*self);
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        r.u64()
    }
}

impl Campo for bool {
    fn escrever(&self, w: &mut Writer) {
        w.bool(*self);
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        r.bool()
    }
}

impl Campo for String {
    fn escrever(&self, w: &mut Writer) {
        w.string(self);
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        r.string()
    }
}

/// IPv4 vem como u32 little-endian com os bytes ao contrário (`inet_aton(ip)[::-1]` no Nicotine+),
/// o que dá exatamente `Ipv4Addr::from(u32)`.
impl Campo for Ipv4Addr {
    fn escrever(&self, w: &mut Writer) {
        w.u32(u32::from(*self));
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        Ok(Ipv4Addr::from(r.u32()?))
    }
}

/// Lista com a contagem (u32) na frente.
impl<T: Campo> Campo for Vec<T> {
    fn escrever(&self, w: &mut Writer) {
        w.u32(self.len() as u32);
        for x in self {
            x.escrever(w);
        }
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        let n = r.u32()? as usize;
        // cada item tem ao menos um byte: a contagem não pode reservar mais que o que sobrou
        let mut v = Vec::with_capacity(n.min(r.remaining()));
        for _ in 0..n {
            v.push(T::ler(r)?);
        }
        Ok(v)
    }
}

/// Campo opcional **no fim** da mensagem: presente se ainda há bytes. Só vale como último campo
/// (ou seguido só de outros opcionais), como os "Optional" da documentação.
impl<T: Campo> Campo for Option<T> {
    fn escrever(&self, w: &mut Writer) {
        if let Some(x) = self {
            x.escrever(w);
        }
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        if r.remaining() == 0 {
            Ok(None)
        } else {
            T::ler(r).map(Some)
        }
    }
}

impl<A: Campo, B: Campo> Campo for (A, B) {
    fn escrever(&self, w: &mut Writer) {
        self.0.escrever(w);
        self.1.escrever(w);
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        Ok((A::ler(r)?, B::ler(r)?))
    }
}

impl<A: Campo, B: Campo, C: Campo> Campo for (A, B, C) {
    fn escrever(&self, w: &mut Writer) {
        self.0.escrever(w);
        self.1.escrever(w);
        self.2.escrever(w);
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        Ok((A::ler(r)?, B::ler(r)?, C::ler(r)?))
    }
}

/// Bytes com o tamanho (u32) na frente: a imagem do perfil.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bytes(pub Vec<u8>);

impl Campo for Bytes {
    fn escrever(&self, w: &mut Writer) {
        w.u32(self.0.len() as u32).raw(&self.0);
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        let n = r.u32()? as usize;
        Ok(Bytes(r.take(n)?.to_vec()))
    }
}

/// O resto da mensagem, cru: a mensagem distribuída embutida.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Resto(pub Vec<u8>);

impl Campo for Resto {
    fn escrever(&self, w: &mut Writer) {
        w.raw(&self.0);
    }
    fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
        Ok(Resto(r.resto().to_vec()))
    }
}

/// Limite do que se aceita descomprimir (128 MiB, o mesmo do Nicotine+).
pub const MAX_DESCOMPRIMIDO: u64 = 128 * 1024 * 1024;

pub fn descomprimir(dados: &[u8]) -> Result<Vec<u8>, DecodeError> {
    let mut saida = Vec::new();
    let mut d = flate2::read::ZlibDecoder::new(dados);
    (&mut d)
        .take(MAX_DESCOMPRIMIDO + 1)
        .read_to_end(&mut saida)
        .map_err(|_| DecodeError::BadCompression)?;
    if saida.len() as u64 > MAX_DESCOMPRIMIDO {
        return Err(DecodeError::BadCompression);
    }
    Ok(saida)
}

pub fn comprimir(dados: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    // escrever num Vec não falha
    let _ = e.write_all(dados);
    e.finish().unwrap_or_default()
}

/// Como cada canal fecha a moldura: código de 4 bytes (servidor, P) ou de 1 (abertura, D).
pub trait Codigo: Copy {
    fn fechar(self, corpo: &[u8]) -> Vec<u8>;
}

impl Codigo for u32 {
    fn fechar(self, corpo: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(corpo.len() + 8);
        out.extend_from_slice(&((corpo.len() as u32) + 4).to_le_bytes());
        out.extend_from_slice(&self.to_le_bytes());
        out.extend_from_slice(corpo);
        out
    }
}

impl Codigo for u8 {
    fn fechar(self, corpo: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(corpo.len() + 5);
        out.extend_from_slice(&((corpo.len() as u32) + 1).to_le_bytes());
        out.push(self);
        out.extend_from_slice(corpo);
        out
    }
}

/// Declara mensagens como sequências de campos: a struct e o `Campo` dela.
#[macro_export]
macro_rules! mensagem {
    ($($(#[$m:meta])* pub struct $nome:ident { $($(#[$fm:meta])* pub $campo:ident : $tipo:ty),* $(,)? })*) => {
        $(
            $(#[$m])*
            #[derive(Clone, PartialEq, Eq)]
            pub struct $nome { $($(#[$fm])* pub $campo: $tipo,)* }

            // à mão por causa da senha (e do MD5 dela): nenhum `{:?}` pode levá-la para o registro ou para um relato
            impl std::fmt::Debug for $nome {
                fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    #[allow(unused_mut)]
                    let mut s = f.debug_struct(stringify!($nome));
                    $(
                        match stringify!($campo) {
                            "senha" | "checksum" => s.field(stringify!($campo), &"***"),
                            _ => s.field(stringify!($campo), &self.$campo),
                        };
                    )*
                    s.finish()
                }
            }

            impl $crate::campo::Campo for $nome {
                #[allow(unused_variables)]
                fn escrever(&self, w: &mut $crate::Writer) {
                    $( $crate::campo::Campo::escrever(&self.$campo, w); )*
                }
                #[allow(unused_variables)]
                fn ler(r: &mut $crate::Reader) -> Result<Self, $crate::DecodeError> {
                    Ok(Self { $($campo: $crate::campo::Campo::ler(r)?,)* })
                }
            }
        )*
    };
}

/// Junta as mensagens de um canal num enum com código, nome, corpo, moldura e leitura. Um código
/// que não está na lista vira `Desconhecida` (com o corpo cru), nunca erro.
#[macro_export]
macro_rules! canal {
    ($(#[$m:meta])* pub enum $enum:ident : $cod:ty { $($var:ident = $code:literal),* $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub enum $enum {
            $($var($var),)*
            Desconhecida { codigo: $cod, corpo: Vec<u8> },
        }

        impl $enum {
            pub fn codigo(&self) -> $cod {
                match self {
                    $(Self::$var(_) => $code,)*
                    Self::Desconhecida { codigo, .. } => *codigo,
                }
            }

            pub fn nome(&self) -> &'static str {
                Self::nome_do_codigo(self.codigo())
            }

            /// Nome legível de um código (registro e diagnóstico).
            pub fn nome_do_codigo(c: $cod) -> &'static str {
                match c {
                    $($code => stringify!($var),)*
                    _ => "?",
                }
            }

            pub fn corpo(&self) -> Vec<u8> {
                let mut w = $crate::Writer::new();
                match self {
                    $(Self::$var(m) => $crate::campo::Campo::escrever(m, &mut w),)*
                    Self::Desconhecida { corpo, .. } => {
                        w.raw(corpo);
                    }
                }
                w.into_vec()
            }

            /// A mensagem pronta para a conexão: tamanho, código e corpo.
            pub fn quadro(&self) -> Vec<u8> {
                <$cod as $crate::campo::Codigo>::fechar(self.codigo(), &self.corpo())
            }

            pub fn decodificar(codigo: $cod, corpo: &[u8]) -> Result<Self, $crate::DecodeError> {
                let mut r = $crate::Reader::new(corpo);
                Ok(match codigo {
                    $($code => Self::$var($crate::campo::Campo::ler(&mut r)?),)*
                    _ => Self::Desconhecida { codigo, corpo: corpo.to_vec() },
                })
            }
        }

        $(
            impl From<$var> for $enum {
                fn from(m: $var) -> Self {
                    Self::$var(m)
                }
            }
        )*
    };
}
