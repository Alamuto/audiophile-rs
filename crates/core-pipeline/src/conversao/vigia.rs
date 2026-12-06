//! Pasta vigiada (porte do `watcher.py`): descobre músicas novas ou alteradas na origem e diz quais já
//! podem ser convertidas. É por varredura periódica, que funciona igual em disco local, pendrive e pasta
//! de rede.
//!
//! Um arquivo só é entregue quando está "assentado": visto em duas varreduras seguidas com o mesmo
//! tamanho e a mesma data de modificação, e sem mudanças há `assentar` segundos. Assim uma música ainda
//! sendo copiada ou baixada não é convertida pela metade. Um arquivo que falhou só é tentado de novo
//! quando muda.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::manifesto::{self, Assinatura, Manifesto};
use super::plano::{self, Acao, Item};

/// Entre varreduras.
pub const INTERVALO: Duration = Duration::from_secs(30);
/// Sem mudança por este tempo para o arquivo estar pronto.
pub const ASSENTAR: Duration = Duration::from_secs(10);

/// Lembra a assinatura de cada arquivo entre varreduras.
pub struct Assentamento {
    pub assentar: Duration,
    vistos: HashMap<PathBuf, Assinatura>,
}

impl Assentamento {
    pub fn novo(assentar: Duration) -> Self {
        Assentamento {
            assentar,
            vistos: HashMap::new(),
        }
    }

    /// Os que estão prontos em `agora`. O que sumiu da pasta é esquecido.
    pub fn prontos<'a>(&mut self, caminhos: impl IntoIterator<Item = &'a Path>, agora: SystemTime) -> Vec<PathBuf> {
        let agora_ns = agora
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as i128)
            .unwrap_or(0);
        let mut vistos = HashMap::new();
        let mut fora = Vec::new();
        for p in caminhos {
            let Some(a) = manifesto::assinatura(p) else { continue };
            let igual = self.vistos.get(p) == Some(&a);
            let velho = agora_ns - a.0 >= self.assentar.as_nanos() as i128;
            if igual && velho {
                fora.push(p.to_path_buf());
            }
            vistos.insert(p.to_path_buf(), a);
        }
        self.vistos = vistos;
        fora
    }
}

/// Filtro de origens que a vigia não entrega.
pub type Pular = Box<dyn Fn(&Path) -> bool + Send>;

/// Uma varredura = o mesmo plano da conversão normal, filtrado para o que está pronto.
pub struct Vigia {
    pub origem: PathBuf,
    pub saida: PathBuf,
    pub ext: String,
    pub extensoes: Vec<String>,
    pub recursivo: bool,
    pub atualizar: bool,
    pub assentamento: Assentamento,
    /// Por exemplo o álbum que a esteira está processando agora (ela mesma converte).
    pub pular: Option<Pular>,
    falhas: HashMap<PathBuf, Option<Assinatura>>,
    /// Itens a converter que ainda não assentaram (ou que falharam antes).
    pub pendentes: usize,
    manifesto: Option<(Option<Assinatura>, Manifesto)>,
}

impl Vigia {
    pub fn novo(origem: &Path, saida: &Path, ext: &str, extensoes: &[&str]) -> Self {
        Vigia {
            origem: origem.into(),
            saida: saida.into(),
            ext: ext.into(),
            extensoes: extensoes.iter().map(|e| (*e).to_owned()).collect(),
            recursivo: true,
            atualizar: false,
            assentamento: Assentamento::novo(ASSENTAR),
            pular: None,
            falhas: HashMap::new(),
            pendentes: 0,
            manifesto: None,
        }
    }

    /// Uma volta em `agora`: o que já pode ser convertido.
    pub fn varrer(&mut self, agora: SystemTime) -> Vec<Item> {
        let ext: Vec<&str> = self.extensoes.iter().map(String::as_str).collect();
        let arquivos = plano::arquivos(&self.origem, &ext, self.recursivo, Some(&self.saida));
        let (pares, _) = plano::pares(&self.origem, &self.saida, &arquivos, &self.ext);
        let atualizar = self.atualizar;
        // "sobrescrever" nunca vale aqui: reconverteria tudo a cada volta
        let plano: Vec<Item> = plano::planejar(&pares, false, Some(self.manifesto()), atualizar)
            .into_iter()
            .filter(|it| it.acao == Acao::Converter && !self.pular.as_ref().is_some_and(|f| f(&it.origem)))
            .collect();
        let prontos: HashSet<PathBuf> = self
            .assentamento
            .prontos(plano.iter().map(|it| it.origem.as_path()), agora)
            .into_iter()
            .collect();
        let total = plano.len();
        let mut fora = Vec::new();
        for it in plano {
            if !prontos.contains(&it.origem) {
                continue;
            }
            if let Some(a) = self.falhas.get(&it.origem) {
                if *a == manifesto::assinatura(&it.origem) {
                    continue; // falhou e não mudou desde então
                }
                self.falhas.remove(&it.origem);
            }
            fora.push(it);
        }
        self.pendentes = total - fora.len();
        fora
    }

    /// O registro de conversões só é relido quando muda.
    fn manifesto(&mut self) -> &Manifesto {
        let chave = manifesto::assinatura(&self.saida.join(manifesto::NOME));
        let vale = matches!(&self.manifesto, Some((k, _)) if k.is_some() && *k == chave);
        if !vale {
            self.manifesto = Some((chave, Manifesto::abrir(&self.saida)));
        }
        &self.manifesto.as_ref().expect("acabou de ser posto").1
    }

    pub fn marcar_falha(&mut self, origem: &Path) {
        self.falhas.insert(origem.into(), manifesto::assinatura(origem));
    }

    pub fn esquecer_falhas(&mut self) {
        self.falhas.clear();
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;

    fn depois(s: u64) -> SystemTime {
        SystemTime::now() + Duration::from_secs(s)
    }

    #[test]
    fn so_entrega_o_assentado() {
        let t = Tmp::new("vigia-assentar");
        let f = t.0.join("a.flac");
        std::fs::write(&f, b"1").unwrap();
        let mut a = Assentamento::novo(ASSENTAR);
        assert!(a.prontos([f.as_path()], depois(60)).is_empty(), "primeira vez: nunca");
        assert_eq!(a.prontos([f.as_path()], depois(60)), vec![f.clone()]);
        assert!(
            a.prontos([f.as_path()], SystemTime::now()).is_empty(),
            "mudou há menos de 10 s"
        );
        std::fs::write(&f, b"12").unwrap();
        assert!(a.prontos([f.as_path()], depois(60)).is_empty(), "mudou: começa de novo");
        assert!(a.prontos([], depois(60)).is_empty());
        assert!(
            a.prontos([f.as_path()], depois(60)).is_empty(),
            "sumiu e voltou: esquecido"
        );
    }

    #[test]
    fn falha_so_volta_quando_muda_e_pular() {
        let t = Tmp::new("vigia");
        let (o, s) = (t.0.join("o"), t.0.join("s"));
        std::fs::create_dir_all(&o).unwrap();
        let (a, b) = (o.join("a.flac"), o.join("b.flac"));
        std::fs::write(&a, b"1").unwrap();
        std::fs::write(&b, b"1").unwrap();
        let mut v = Vigia::novo(&o, &s, "opus", &["flac"]);
        let bb = b.clone();
        v.pular = Some(Box::new(move |p| p == bb));
        assert!(v.varrer(depois(60)).is_empty());
        assert_eq!(v.pendentes, 1);
        let r = v.varrer(depois(60));
        assert_eq!(r.iter().map(|i| i.origem.clone()).collect::<Vec<_>>(), vec![a.clone()]);
        v.marcar_falha(&a);
        assert!(v.varrer(depois(60)).is_empty(), "falhou e não mudou");
        assert_eq!(v.pendentes, 1);
        std::fs::write(&a, b"22").unwrap();
        v.varrer(depois(60));
        assert_eq!(v.varrer(depois(60)).len(), 1, "mudou: tenta de novo");
    }
}
