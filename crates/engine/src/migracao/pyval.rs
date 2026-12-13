//! Os valores do `config` do Nicotine+ são literais do Python (`repr`): textos com aspas simples ou
//! duplas, números, `True`/`False`/`None`, listas, tuplas e dicionários. O Nicotine+ lê com
//! `ast.literal_eval` e, se falhar, guarda o texto cru (pastas como `${NICOTINE_DATA_HOME}\incomplete`).
//! Aqui é o mesmo: [`ler`] devolve o valor em JSON ou o texto cru.

use serde_json::{Map, Number, Value};

/// O valor como o Nicotine+ entenderia.
pub fn ler(s: &str) -> Value {
    let mut p = Leitor {
        c: s.trim().chars().collect(),
        i: 0,
    };
    match p.valor() {
        Some(v) if p.fim() => v,
        _ => Value::String(s.trim().to_string()),
    }
}

struct Leitor {
    c: Vec<char>,
    i: usize,
}

impl Leitor {
    fn espacos(&mut self) {
        while self.c.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }

    fn fim(&mut self) -> bool {
        self.espacos();
        self.i >= self.c.len()
    }

    fn olhar(&mut self) -> Option<char> {
        self.espacos();
        self.c.get(self.i).copied()
    }

    fn palavra(&mut self, w: &str) -> bool {
        let n = w.chars().count();
        if self.c.len() >= self.i + n && self.c[self.i..self.i + n].iter().copied().eq(w.chars()) {
            let depois = self.c.get(self.i + n);
            if depois.is_none_or(|c| !c.is_alphanumeric() && *c != '_') {
                self.i += n;
                return true;
            }
        }
        false
    }

    fn valor(&mut self) -> Option<Value> {
        match self.olhar()? {
            '\'' | '"' => self.texto().map(Value::String),
            '[' => self.sequencia(']'),
            '(' => self.sequencia(')'),
            '{' => self.dicionario(),
            'T' if self.palavra("True") => Some(Value::Bool(true)),
            'F' if self.palavra("False") => Some(Value::Bool(false)),
            'N' if self.palavra("None") => Some(Value::Null),
            c if c == '-' || c == '+' || c.is_ascii_digit() || c == '.' => self.numero(),
            _ => None,
        }
    }

    fn texto(&mut self) -> Option<String> {
        let aspas = self.c[self.i];
        self.i += 1;
        let mut s = String::new();
        while let Some(&c) = self.c.get(self.i) {
            self.i += 1;
            if c == aspas {
                // textos colados ('a' 'b') viram um só, como no Python
                if matches!(self.olhar(), Some('\'' | '"')) {
                    s.push_str(&self.texto()?);
                }
                return Some(s);
            }
            if c != '\\' {
                s.push(c);
                continue;
            }
            let e = *self.c.get(self.i)?;
            self.i += 1;
            match e {
                'n' => s.push('\n'),
                't' => s.push('\t'),
                'r' => s.push('\r'),
                '0' => s.push('\0'),
                '\\' | '\'' | '"' => s.push(e),
                'x' | 'u' | 'U' => {
                    let n = match e {
                        'x' => 2,
                        'u' => 4,
                        _ => 8,
                    };
                    let h: String = self.c.get(self.i..self.i + n)?.iter().collect();
                    self.i += n;
                    s.push(char::from_u32(u32::from_str_radix(&h, 16).ok()?)?);
                }
                outro => {
                    s.push('\\');
                    s.push(outro);
                }
            }
        }
        None
    }

    fn numero(&mut self) -> Option<Value> {
        let ini = self.i;
        while self
            .c
            .get(self.i)
            .is_some_and(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E' | '_'))
        {
            self.i += 1;
        }
        let t: String = self.c[ini..self.i].iter().filter(|c| **c != '_').collect();
        if let Ok(n) = t.parse::<i64>() {
            return Some(Value::Number(n.into()));
        }
        t.parse::<f64>().ok().and_then(Number::from_f64).map(Value::Number)
    }

    fn sequencia(&mut self, fecha: char) -> Option<Value> {
        self.i += 1;
        let mut v = Vec::new();
        loop {
            if self.olhar()? == fecha {
                self.i += 1;
                return Some(Value::Array(v));
            }
            v.push(self.valor()?);
            match self.olhar()? {
                ',' => self.i += 1,
                c if c == fecha => {}
                _ => return None,
            }
        }
    }

    fn dicionario(&mut self) -> Option<Value> {
        self.i += 1;
        let mut m = Map::new();
        loop {
            if self.olhar()? == '}' {
                self.i += 1;
                return Some(Value::Object(m));
            }
            let k = match self.valor()? {
                Value::String(s) => s,
                outro => outro.to_string(),
            };
            if self.olhar()? != ':' {
                return None;
            }
            self.i += 1;
            let v = self.valor()?;
            m.insert(k, v);
            match self.olhar()? {
                ',' => self.i += 1,
                '}' => {}
                _ => return None,
            }
        }
    }
}

/// O `config` do Nicotine+ (INI): seção → chave → valor.
pub fn ler_ini(texto: &str) -> Vec<(String, Vec<(String, Value)>)> {
    let mut v: Vec<(String, Vec<(String, Value)>)> = Vec::new();
    for linha in texto.lines() {
        let l = linha.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') {
            continue;
        }
        if let Some(s) = l.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
            v.push((s.to_string(), Vec::new()));
            continue;
        }
        let Some((k, val)) = l.split_once('=') else { continue };
        if let Some((_, chaves)) = v.last_mut() {
            chaves.push((k.trim().to_string(), ler(val)));
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn literais_do_python() {
        assert_eq!(ler("('server.slsknet.org', 2242)"), json!(["server.slsknet.org", 2242]));
        assert_eq!(
            ler("[('complete', 'D:\\\\music\\\\complete')]"),
            json!([["complete", "D:\\music\\complete"]])
        );
        assert_eq!(
            ler("{'teh ': 'the ', \"youre\": \"you're\"}"),
            json!({"teh ": "the ", "youre": "you're"})
        );
        assert_eq!(
            ler("[['*.exe', True], ['x', False]]"),
            json!([["*.exe", true], ["x", false]])
        );
        assert_eq!(ler("''"), json!(""));
        assert_eq!(ler("None"), json!(null));
        assert_eq!(ler("-1"), json!(-1));
        assert_eq!(ler("6.5"), json!(6.5));
        assert_eq!(ler("{}"), json!({}));
        assert_eq!(ler("'caf\\xe9 \\u2665'"), json!("café ♥"));
        // o que não é literal fica cru
        assert_eq!(
            ler("${NICOTINE_DATA_HOME}\\incomplete"),
            json!("${NICOTINE_DATA_HOME}\\incomplete")
        );
        assert_eq!(ler("D:\\music\\complete\\flacs"), json!("D:\\music\\complete\\flacs"));
        assert_eq!(
            ler("Banned, don't bother retrying"),
            json!("Banned, don't bother retrying")
        );
        assert_eq!(ler("%X"), json!("%X"));
        assert_eq!(ler(""), json!(""));
    }

    #[test]
    fn ini() {
        let v = ler_ini("[server]\nserver = ('a', 1)\nlogin = \n[transfers]\nuploadslots = 3\n");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].1[0], ("server".into(), json!(["a", 1])));
        assert_eq!(v[0].1[1], ("login".into(), json!("")));
        assert_eq!(v[1].1[0], ("uploadslots".into(), json!(3)));
    }
}
