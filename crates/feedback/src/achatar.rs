//! Uma configuração em linhas `parte.opção` → valor, sem nada pessoal: números, sim/não e as opções de lista (que são
//! nomes do programa) saem como são; um texto vira só o tamanho dele e uma chave de mapa vira código. Serve para o
//! "antes → depois" de cada ajuste e para dizer, no relato, o que está diferente do padrão. Uma opção nova entra
//! sozinha, e protegida.

use std::collections::BTreeMap;
use std::fmt::Display;

use serde::ser::{self, Serialize};

use crate::{codigo, limpo};

pub type Plano = BTreeMap<String, String>;

pub fn achatar(v: &impl Serialize) -> Plano {
    let mut p = Plano::new();
    let _ = v.serialize(Em {
        nome: String::new(),
        p: &mut p,
    });
    p
}

/// O que mudou de um para o outro: `(opção, antes, depois)`.
pub fn diferencas(antes: &Plano, depois: &Plano) -> Vec<(String, String, String)> {
    let nada = String::from("-");
    let mut v: Vec<_> = depois
        .iter()
        .filter(|(k, x)| antes.get(*k) != Some(x))
        .map(|(k, x)| (k.clone(), antes.get(k).unwrap_or(&nada).clone(), x.clone()))
        .collect();
    v.extend(
        antes
            .iter()
            .filter(|(k, _)| !depois.contains_key(*k))
            .map(|(k, x)| (k.clone(), x.clone(), nada.clone())),
    );
    v
}

struct Em<'a> {
    nome: String,
    p: &'a mut Plano,
}

/// Partes de um valor composto. `lista`: contada, e aberta só se os itens não são texto.
struct Partes<'a> {
    nome: String,
    p: &'a mut Plano,
    chave: String,
    n: usize,
}

#[derive(Debug)]
pub struct Nunca;
impl Display for Nunca {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("achatar")
    }
}
impl std::error::Error for Nunca {}
impl ser::Error for Nunca {
    fn custom<T: Display>(_: T) -> Self {
        Nunca
    }
}

type R = Result<(), Nunca>;

impl<'a> Em<'a> {
    fn por(self, v: impl Display) -> R {
        let v = if limpo::segredo(&self.nome) {
            "oculto".to_owned()
        } else {
            v.to_string()
        };
        self.p.insert(self.nome, v);
        Ok(())
    }
    fn partes(self) -> Partes<'a> {
        Partes {
            nome: self.nome,
            p: self.p,
            chave: String::new(),
            n: 0,
        }
    }
}

impl Partes<'_> {
    fn dentro(&mut self, nome: &str, v: &(impl Serialize + ?Sized)) -> R {
        let nome = if self.nome.is_empty() {
            nome.to_owned()
        } else {
            format!("{}.{nome}", self.nome)
        };
        v.serialize(Em { nome, p: self.p })
    }
}

macro_rules! simples {
    ($($f:ident $t:ty),*) => {$(fn $f(self, v: $t) -> R { self.por(v) })*};
}

impl<'a> ser::Serializer for Em<'a> {
    type Ok = ();
    type Error = Nunca;
    type SerializeSeq = Partes<'a>;
    type SerializeTuple = Partes<'a>;
    type SerializeTupleStruct = Partes<'a>;
    type SerializeTupleVariant = Partes<'a>;
    type SerializeMap = Partes<'a>;
    type SerializeStruct = Partes<'a>;
    type SerializeStructVariant = Partes<'a>;

    simples!(serialize_i8 i8, serialize_i16 i16, serialize_i32 i32, serialize_i64 i64, serialize_u8 u8,
        serialize_u16 u16, serialize_u32 u32, serialize_u64 u64);

    fn serialize_bool(self, v: bool) -> R {
        self.por(if v { "sim" } else { "nao" })
    }
    fn serialize_f32(self, v: f32) -> R {
        self.por(format_args!("{v:.3}"))
    }
    fn serialize_f64(self, v: f64) -> R {
        self.por(format_args!("{v:.3}"))
    }
    fn serialize_char(self, _: char) -> R {
        self.por("texto(1)")
    }
    fn serialize_str(self, v: &str) -> R {
        if v.is_empty() {
            return self.por("vazio");
        }
        self.por(format_args!("texto({})", v.chars().count()))
    }
    fn serialize_bytes(self, v: &[u8]) -> R {
        self.por(format_args!("bytes({})", v.len()))
    }
    fn serialize_none(self) -> R {
        self.por("nada")
    }
    fn serialize_some<T: Serialize + ?Sized>(self, v: &T) -> R {
        v.serialize(self)
    }
    fn serialize_unit(self) -> R {
        self.por("nada")
    }
    fn serialize_unit_struct(self, n: &'static str) -> R {
        self.por(n)
    }
    fn serialize_unit_variant(self, _: &'static str, _: u32, v: &'static str) -> R {
        self.por(v)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _: &'static str, v: &T) -> R {
        v.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(self, _: &'static str, _: u32, n: &'static str, v: &T) -> R {
        self.partes().dentro(n, v)
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Partes<'a>, Nunca> {
        Ok(self.partes())
    }
    fn serialize_tuple(self, _: usize) -> Result<Partes<'a>, Nunca> {
        Ok(self.partes())
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Partes<'a>, Nunca> {
        Ok(self.partes())
    }
    fn serialize_tuple_variant(self, _: &'static str, _: u32, _: &'static str, _: usize) -> Result<Partes<'a>, Nunca> {
        Ok(self.partes())
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Partes<'a>, Nunca> {
        Ok(self.partes())
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Partes<'a>, Nunca> {
        Ok(self.partes())
    }
    fn serialize_struct_variant(self, _: &'static str, _: u32, _: &'static str, _: usize) -> Result<Partes<'a>, Nunca> {
        Ok(self.partes())
    }
}

macro_rules! lista {
    ($($tr:ident $f:ident),*) => {$(impl ser::$tr for Partes<'_> {
        type Ok = ();
        type Error = Nunca;
        fn $f<T: Serialize + ?Sized>(&mut self, v: &T) -> R {
            let i = self.n;
            self.n += 1;
            // os primeiros bastam (as bandas do equalizador); uma lista longa é da pessoa
            if i < 16 { self.dentro(&i.to_string(), v) } else { Ok(()) }
        }
        fn end(self) -> R {
            self.p.insert(format!("{}.quantos", self.nome), self.n.to_string());
            Ok(())
        }
    })*};
}
lista!(SerializeSeq serialize_element, SerializeTuple serialize_element, SerializeTupleStruct serialize_field,
    SerializeTupleVariant serialize_field);

impl ser::SerializeMap for Partes<'_> {
    type Ok = ();
    type Error = Nunca;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, k: &T) -> R {
        // a chave de um mapa é da pessoa (uma pasta, um atalho com nome): só o código
        let t = serde_json::to_string(k).unwrap_or_default();
        self.chave = codigo::de("chave", t.trim_matches('"')).to_string();
        Ok(())
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, v: &T) -> R {
        self.n += 1;
        let k = std::mem::take(&mut self.chave);
        if self.n <= 16 { self.dentro(&k, v) } else { Ok(()) }
    }
    fn end(self) -> R {
        self.p.insert(format!("{}.quantos", self.nome), self.n.to_string());
        Ok(())
    }
}

macro_rules! estrutura {
    ($($tr:ident),*) => {$(impl ser::$tr for Partes<'_> {
        type Ok = ();
        type Error = Nunca;
        fn serialize_field<T: Serialize + ?Sized>(&mut self, k: &'static str, v: &T) -> R {
            self.dentro(k, v)
        }
        fn end(self) -> R { Ok(()) }
    })*};
}
estrutura!(SerializeStruct, SerializeStructVariant);

#[cfg(test)]
mod testes {
    use super::*;

    #[derive(serde::Serialize, Clone)]
    enum Modo {
        Escuro,
        Claro,
    }
    #[derive(serde::Serialize, Clone)]
    struct C {
        modo: Modo,
        nome: String,
        senha: String,
        pastas: Vec<String>,
        bandas: [f32; 2],
        mapa: BTreeMap<String, bool>,
        ligado: Option<bool>,
    }

    #[test]
    fn antes_e_depois_sem_nada_pessoal() {
        let a = C {
            modo: Modo::Escuro,
            nome: "Fulana".into(),
            senha: "s3nh4".into(),
            pastas: vec!["D:\\Fulana".into()],
            bandas: [0.0, 1.5],
            mapa: [("Elis".to_owned(), true)].into(),
            ligado: None,
        };
        let mut b = a.clone();
        b.modo = Modo::Claro;
        b.bandas[1] = -2.0;
        b.nome = "Beltrana".into();
        let (pa, pb) = (achatar(&a), achatar(&b));
        let t = format!("{pa:?}{pb:?}");
        for x in ["Fulana", "Beltrana", "s3nh4", "Elis", "D:"] {
            assert!(!t.contains(x), "{x} em {t}");
        }
        let d = diferencas(&pa, &pb);
        assert!(d.contains(&("modo".into(), "Escuro".into(), "Claro".into())), "{d:?}");
        assert!(
            d.contains(&("bandas.1".into(), "1.500".into(), "-2.000".into())),
            "{d:?}"
        );
        assert!(
            d.contains(&("nome".into(), "texto(6)".into(), "texto(8)".into())),
            "{d:?}"
        );
        assert_eq!(pa["senha"], "oculto");
        assert_eq!(pa["pastas.quantos"], "1");
    }
}
