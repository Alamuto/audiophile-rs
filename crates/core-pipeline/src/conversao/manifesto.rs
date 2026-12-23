//! O registro de conversões (porte do `OutputManifest`): para cada origem, qual saída (já renomeada) ela
//! gerou e como a origem estava na hora (data de modificação em ns + tamanho). Permite não reconverter
//! com o padrão de nomes, achar origem alterada (`--update`) e saídas órfãs (`--prune`).
//!
//! Mesmo arquivo e mesmo formato do Audiophile em Python (`.audio_converter_manifest.json`), para que uma
//! pasta convertida por ele não seja convertida de novo. Na gravação, só o que mudou é aplicado sobre o
//! arquivo do disco (com uma trava entre processos): outra instância gravando o mesmo registro não apaga
//! as entradas desta.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Map, Value, json};

pub const NOME: &str = ".audio_converter_manifest.json";
/// Grava no máximo a cada 15 s (e sempre no fim do lote).
const INTERVALO: Duration = Duration::from_secs(15);

/// (mtime em ns desde 1970, tamanho).
pub type Assinatura = (i128, u64);

/// A assinatura de um arquivo, como o `os.stat` do Python (`st_mtime_ns`, `st_size`).
pub fn assinatura(p: &Path) -> Option<Assinatura> {
    let m = std::fs::metadata(p).ok()?;
    let t = m.modified().ok()?;
    let ns = match t.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as i128,
        Err(e) => -(e.duration().as_nanos() as i128),
    };
    Some((ns, m.len()))
}

/// A chave de um caminho como o `str(Path)` do Python no Windows: separador `\` e sem `.`.
pub fn chave(p: &Path) -> String {
    let normal: PathBuf = p
        .components()
        .filter(|c| !matches!(c, std::path::Component::CurDir))
        .collect();
    normal.to_string_lossy().into_owned()
}

struct Estado {
    dados: BTreeMap<String, Value>,
    /// O que mudou desde a última gravação (`None` = esquecido).
    mudancas: HashMap<String, Option<Value>>,
    ultima: Instant,
}

pub struct Manifesto {
    caminho: PathBuf,
    estado: Mutex<Estado>,
    /// Registro ilegível (guardado à parte).
    pub aviso: String,
    /// Última falha ao gravar.
    pub erro: Mutex<String>,
}

fn destino_de(v: &Value) -> Option<&str> {
    match v {
        Value::String(s) if !s.is_empty() => Some(s),
        Value::Object(o) => o.get("dst").and_then(Value::as_str).filter(|s| !s.is_empty()),
        _ => None,
    }
}

fn valido(m: Map<String, Value>) -> BTreeMap<String, Value> {
    m.into_iter().filter(|(_, v)| v.is_string() || v.is_object()).collect()
}

impl Manifesto {
    pub fn abrir(saida: &Path) -> Self {
        let caminho = saida.join(NOME);
        let mut aviso = String::new();
        let dados = match std::fs::read(&caminho) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(e) => {
                aviso = format!("não foi possível ler o registro de conversões ({e})");
                BTreeMap::new()
            }
            Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                Ok(Value::Object(m)) => valido(m),
                outro => {
                    let motivo = match outro {
                        Err(e) => e.to_string(),
                        Ok(_) => "formato inesperado".into(),
                    };
                    let carimbo = crate::substituir::carimbo(jiff::Timestamp::now());
                    let copia = caminho.with_file_name(format!(".audio_converter_manifest.corrompido-{carimbo}.json"));
                    let onde = match std::fs::rename(&caminho, &copia) {
                        Ok(()) => format!("guardado como {}", copia.file_name().unwrap().to_string_lossy()),
                        Err(_) => "não foi possível guardar uma cópia".into(),
                    };
                    aviso = format!("o registro de conversões estava corrompido ({motivo}); {onde}");
                    BTreeMap::new()
                }
            },
        };
        Manifesto {
            caminho,
            estado: Mutex::new(Estado {
                dados,
                mudancas: HashMap::new(),
                ultima: Instant::now(),
            }),
            aviso,
            erro: Mutex::new(String::new()),
        }
    }

    pub fn caminho(&self) -> &Path {
        &self.caminho
    }

    /// A saída registrada para `origem`.
    pub fn saida(&self, origem: &Path) -> Option<PathBuf> {
        let e = self.estado.lock().unwrap();
        e.dados.get(&chave(origem)).and_then(destino_de).map(PathBuf::from)
    }

    pub fn assinatura(&self, origem: &Path) -> Option<Assinatura> {
        let e = self.estado.lock().unwrap();
        let o = e.dados.get(&chave(origem))?.as_object()?;
        let num = |k: &str| -> Option<i128> {
            let v = o.get(k)?;
            v.as_i64()
                .map(i128::from)
                .or_else(|| v.as_u64().map(i128::from))
                .or_else(|| v.as_str()?.parse().ok())
        };
        Some((num("mtime_ns")?, u64::try_from(num("size")?).ok()?))
    }

    fn campo(&self, origem: &Path, k: &str) -> Option<Value> {
        let e = self.estado.lock().unwrap();
        e.dados.get(&chave(origem))?.as_object()?.get(k).cloned()
    }

    /// Como a saída foi feita (formato, qualidade, capa); `None` numa entrada de antes disto existir.
    pub fn receita(&self, origem: &Path) -> Option<String> {
        self.campo(origem, "receita")?.as_str().map(str::to_owned)
    }

    /// A saída registrada ainda é a que o programa gravou? Falso quando sumiu ou quando alguém mexeu nela
    /// depois. Sem a assinatura (entrada antiga), vale o registro.
    pub fn saida_intacta(&self, origem: &Path) -> bool {
        let Some(agora) = self.saida(origem).and_then(|s| assinatura(&s)) else {
            return false;
        };
        match self.campo(origem, "saida").and_then(|v| v.as_array().cloned()) {
            Some(v) => {
                v.first().and_then(Value::as_i64).map(i128::from) == Some(agora.0)
                    && v.get(1).and_then(Value::as_u64) == Some(agora.1)
            }
            None => true,
        }
    }

    /// Guarda como a saída ficou no disco (depois do ganho de álbum, que regrava as etiquetas).
    pub fn assinar_saida(&self, origem: &Path) {
        let Some((ns, tam)) = self.saida(origem).and_then(|s| assinatura(&s)) else {
            return;
        };
        self.mudar(origem, |o| {
            o.insert("saida".into(), json!([i64::try_from(ns).unwrap_or(i64::MAX), tam]));
        });
    }

    pub fn anotar_receita(&self, origem: &Path, receita: &str) {
        self.mudar(origem, |o| {
            o.insert("receita".into(), json!(receita));
        });
    }

    fn mudar(&self, origem: &Path, f: impl FnOnce(&mut Map<String, Value>)) {
        let mut e = self.estado.lock().unwrap();
        let k = chave(origem);
        if let Some(Value::Object(o)) = e.dados.get_mut(&k) {
            f(o);
            let v = Value::Object(o.clone());
            e.mudancas.insert(k, Some(v));
        }
    }

    /// Todos os pares (origem, saída).
    pub fn entradas(&self) -> Vec<(PathBuf, PathBuf)> {
        let e = self.estado.lock().unwrap();
        e.dados
            .iter()
            .filter_map(|(k, v)| Some((PathBuf::from(k), PathBuf::from(destino_de(v)?))))
            .collect()
    }

    pub fn registrar(&self, origem: &Path, saida: &Path, assin: Option<Assinatura>) {
        let assin = assin.or_else(|| assinatura(origem));
        let mut v = json!({ "dst": chave(saida) });
        if let Some((ns, tam)) = assin {
            v["mtime_ns"] = json!(i64::try_from(ns).unwrap_or(i64::MAX));
            v["size"] = json!(tam);
        }
        let devido = {
            let mut e = self.estado.lock().unwrap();
            let k = chave(origem);
            e.dados.insert(k.clone(), v.clone());
            e.mudancas.insert(k, Some(v));
            e.ultima.elapsed() >= INTERVALO
        };
        if devido {
            self.gravar();
        }
    }

    pub fn esquecer(&self, origem: &Path) {
        let mut e = self.estado.lock().unwrap();
        let k = chave(origem);
        if e.dados.remove(&k).is_some() {
            e.mudancas.insert(k, None);
        }
    }

    fn ler_disco(&self) -> Option<BTreeMap<String, Value>> {
        match std::fs::read(&self.caminho) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(BTreeMap::new()),
            Err(_) => None,
            Ok(b) => match serde_json::from_slice::<Value>(&b) {
                Ok(Value::Object(m)) => Some(valido(m)),
                _ => None, // ilegível: grava a visão desta instância
            },
        }
    }

    /// Grava o que mudou, juntando com o que estiver no disco. Nunca derruba a conversão: a falha fica em
    /// [`erro`](Self::erro) e as mudanças são tentadas de novo na próxima gravação.
    pub fn gravar(&self) {
        let (mudancas, foto) = {
            let mut e = self.estado.lock().unwrap();
            e.ultima = Instant::now();
            (std::mem::take(&mut e.mudancas), e.dados.clone())
        };
        if mudancas.is_empty() {
            return;
        }
        let r = (|| -> std::io::Result<BTreeMap<String, Value>> {
            if let Some(p) = self.caminho.parent() {
                std::fs::create_dir_all(p)?;
            }
            let _trava = Trava::pegar(&self.caminho.with_file_name(format!("{NOME}.lock")));
            let junto = match self.ler_disco() {
                None => foto,
                Some(mut disco) => {
                    for (k, v) in &mudancas {
                        match v {
                            None => {
                                disco.remove(k);
                            }
                            Some(v) => {
                                disco.insert(k.clone(), v.clone());
                            }
                        }
                    }
                    disco
                }
            };
            let tmp = self.caminho.with_file_name(format!(
                "{NOME}.{}.{:?}.tmp",
                std::process::id(),
                std::thread::current().id()
            ));
            let texto = serde_json::to_string(&junto).map_err(std::io::Error::other)?;
            std::fs::write(&tmp, texto)?;
            if let Err(e) = std::fs::rename(&tmp, &self.caminho) {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
            Ok(junto)
        })();
        let mut e = self.estado.lock().unwrap();
        match r {
            Ok(junto) => {
                // passa a enxergar o que outras instâncias gravaram, sem desfazer mudanças locais novas
                let locais: Vec<String> = e.mudancas.keys().cloned().collect();
                e.dados.retain(|k, _| junto.contains_key(k) || locais.contains(k));
                for (k, v) in junto {
                    if !e.mudancas.contains_key(&k) {
                        e.dados.insert(k, v);
                    }
                }
                self.erro.lock().unwrap().clear();
            }
            Err(err) => {
                for (k, v) in mudancas {
                    e.mudancas.entry(k).or_insert(v);
                }
                *self.erro.lock().unwrap() = err.to_string();
            }
        }
    }
}

/// Trava simples entre processos (arquivo criado com exclusividade). Uma trava esquecida há mais de 60 s
/// é descartada; sem conseguir travar em 10 s, segue sem trava (gravar é melhor que perder as conversões).
struct Trava(Option<PathBuf>);

impl Trava {
    fn pegar(p: &Path) -> Trava {
        let limite = Instant::now() + Duration::from_secs(10);
        loop {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(p) {
                Ok(_) => return Trava(Some(p.to_path_buf())),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let velha = std::fs::metadata(p)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|d| d > Duration::from_secs(60));
                    if velha {
                        let _ = std::fs::remove_file(p);
                        continue;
                    }
                    if Instant::now() > limite {
                        return Trava(None);
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(_) => return Trava(None),
            }
        }
    }
}

impl Drop for Trava {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;

    #[test]
    fn le_o_formato_do_python_antigo_e_novo() {
        let t = Tmp::new("manifesto-python");
        let texto = r#"{"D:\\flacs\\a.flac":{"dst":"E:\\prontos\\a.opus","mtime_ns":1733500000123456700,"size":123},"D:\\flacs\\b.flac":"E:\\prontos\\b.opus","lixo":5}"#;
        std::fs::write(t.0.join(NOME), texto).unwrap();
        let m = Manifesto::abrir(&t.0);
        assert!(m.aviso.is_empty());
        assert_eq!(
            m.saida(Path::new(r"D:\flacs\a.flac")),
            Some(PathBuf::from(r"E:\prontos\a.opus"))
        );
        assert_eq!(
            m.assinatura(Path::new(r"D:\flacs\a.flac")),
            Some((1_733_500_000_123_456_700, 123))
        );
        assert_eq!(
            m.saida(Path::new(r"D:\flacs\b.flac")),
            Some(PathBuf::from(r"E:\prontos\b.opus"))
        );
        assert_eq!(
            m.assinatura(Path::new(r"D:\flacs\b.flac")),
            None,
            "formato antigo: sem assinatura"
        );
        assert_eq!(m.entradas().len(), 2, "o que não é texto nem objeto é ignorado");
        #[cfg(windows)]
        assert_eq!(
            m.saida(Path::new("D:/flacs/./a.flac")),
            Some(PathBuf::from(r"E:\prontos\a.opus")),
            "/ e . como no pathlib"
        );
    }

    #[test]
    fn junta_com_outra_instancia_e_esquece() {
        let t = Tmp::new("manifesto-junta");
        let a = Manifesto::abrir(&t.0);
        let b = Manifesto::abrir(&t.0);
        let f = t.0.join("x.flac");
        std::fs::write(&f, b"abc").unwrap();
        a.registrar(&f, &t.0.join("x.opus"), None);
        a.gravar();
        b.registrar(&t.0.join("y.flac"), &t.0.join("y.opus"), Some((1, 2)));
        b.gravar();
        let c = Manifesto::abrir(&t.0);
        assert_eq!(c.entradas().len(), 2, "b não apagou o que a gravou");
        assert_eq!(c.assinatura(&f), assinatura(&f));
        assert_eq!(b.entradas().len(), 2, "b passa a enxergar o de a");
        c.esquecer(&f);
        c.gravar();
        assert_eq!(Manifesto::abrir(&t.0).entradas().len(), 1);
        assert!(!t.0.join(format!("{NOME}.lock")).exists());
    }

    #[test]
    fn corrompido_e_guardado_a_parte() {
        let t = Tmp::new("manifesto-ruim");
        std::fs::write(t.0.join(NOME), b"{nao e json").unwrap();
        let m = Manifesto::abrir(&t.0);
        assert!(m.aviso.contains("corrompido"), "{}", m.aviso);
        assert!(!t.0.join(NOME).exists());
        let copias: Vec<_> = std::fs::read_dir(&t.0).unwrap().filter_map(Result::ok).collect();
        assert_eq!(copias.len(), 1);
        assert!(copias[0].file_name().to_string_lossy().contains("corrompido-"));
    }
}
