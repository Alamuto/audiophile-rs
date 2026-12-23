//! A medida da velocidade das verificações (rodar à mão: `cargo test -p engine --lib medir -- --ignored
//! --nocapture`). Plugins falsos que demoram como os de verdade, numa escala de 1/20 (1 a 5 s viram 50 a 250 ms):
//! dois por verificação, 24 faixas em três álbuns (o terceiro é uma coletânea com as músicas do primeiro).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use core_pipeline::metadados::editor::{self, Campo, Edicao};

use std::collections::HashMap;
use std::sync::Mutex;

use super::fontes::{self, Falha, Fonte, Fontes, Limites, Resposta};
use super::metadados::DadosDePlugin;
use super::*;
use crate::{Locais, Motor};

/// O atraso de uma chamada: 50 a 250 ms, fixo por pergunta.
fn atraso(chave: &str) -> Duration {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    chave.hash(&mut h);
    Duration::from_millis(50 + h.finish() % 201)
}

/// Dois plugins por verificação, cada um com o seu pico de chamadas juntas.
#[derive(Default)]
pub(super) struct Lentas {
    pub chamadas: AtomicUsize,
    pub agora: Mutex<HashMap<String, usize>>,
    pub pico: Mutex<HashMap<String, usize>>,
    /// multiplica o atraso (1 = a escala de 1/20)
    pub escala: u32,
    /// divide o atraso (os testes rápidos)
    pub divide: u32,
    /// a versão dos plugins (mudar invalida a memória)
    pub versao: String,
    /// este plugin sempre estoura o prazo
    pub quebrado: Option<String>,
    /// este plugin pede para esperar na primeira chamada
    pub espere: Option<String>,
    pub ja_pediu: AtomicBool,
    /// chamadas fora da guarda do "só plugins"
    pub sem_guarda: AtomicUsize,
    pub limites: Option<Limites>,
}

impl Lentas {
    fn chamar(&self, plugin: &str, chave: &str, cancelar: &AtomicBool) -> Result<(), Falha> {
        self.chamadas.fetch_add(1, Ordering::Relaxed);
        {
            let mut a = self.agora.lock().unwrap();
            let n = a.entry(plugin.to_owned()).or_default();
            *n += 1;
            let mut p = self.pico.lock().unwrap();
            let m = p.entry(plugin.to_owned()).or_default();
            *m = (*m).max(*n);
        }
        // a guarda vale nesta linha (o que ela recusa está provado em `a_guarda_pega_quem_sai_dos_plugins`)
        if !core_meta::http::sentinela::ativa() || core_meta::http::sentinela::pode("lrclib") {
            self.sem_guarda.fetch_add(1, Ordering::Relaxed);
        }
        let fim = Instant::now() + atraso(chave) * self.escala.max(1) / self.divide.max(1);
        let mut r = Ok(());
        while Instant::now() < fim {
            if cancelar.load(Ordering::Relaxed) {
                r = Err(Falha::Interrompida);
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        *self.agora.lock().unwrap().get_mut(plugin).unwrap() -= 1;
        r
    }
}

impl Fontes for Lentas {
    fn fontes(&self, t: Tipo) -> Vec<Fonte> {
        ["a", "b"]
            .iter()
            .map(|p| Fonte {
                id: format!("{p}{t:?}"),
                nome: format!("{p}{t:?}"),
                versao: if self.versao.is_empty() {
                    "1".into()
                } else {
                    self.versao.clone()
                },
            })
            .collect()
    }

    fn perguntar(&self, t: Tipo, fonte: &Fonte, f: &Faixa, cancelar: &AtomicBool) -> Result<Resposta, Falha> {
        let chave = match t {
            Tipo::Versoes => format!("{}{}", fonte.id, fontes::consulta(f)),
            _ => format!("{}{}", fonte.id, f.caminho),
        };
        if self.espere.as_deref() == Some(fonte.id.as_str()) && !self.ja_pediu.swap(true, Ordering::Relaxed) {
            self.chamadas.fetch_add(1, Ordering::Relaxed);
            return Err(Falha::Limite("HTTP 429".into()));
        }
        self.chamar(&fonte.id, &chave, cancelar)?;
        if self.quebrado.as_deref() == Some(fonte.id.as_str()) {
            return Err(Falha::Demorou);
        }
        Ok(match t {
            Tipo::Versoes => Resposta::Ofertas(Vec::new()),
            Tipo::Metadados => Resposta::Dados(DadosDePlugin {
                plugin: fonte.nome.clone(),
                campos: Default::default(),
                capa: None,
            }),
            Tipo::Letras => Resposta::Letra {
                plugin: fonte.nome.clone(),
                texto: None,
            },
        })
    }

    /// Os limites de verdade, na escala do atraso.
    fn limites(&self) -> Limites {
        self.limites.clone().unwrap_or(Limites {
            intervalo: Duration::from_millis(60),
            mesa: false,
            ..Limites::default()
        })
    }
}

pub(super) fn palco(nome: &str) -> (PathBuf, Motor, Vec<Faixa>) {
    let base = std::env::temp_dir().join(format!("verif-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let musica = base.join("musica");
    for (album, artista) in [("Um", "Banda"), ("Dois", "Banda"), ("Coletanea", "Banda")] {
        for n in 1..=8u32 {
            let c = musica.join(album).join(format!("0{n}.wav"));
            super::testes::wav(&c);
            let titulo = if album == "Dois" {
                format!("outra {n}")
            } else {
                format!("musica {n}")
            };
            let mut ed = Edicao::default();
            ed.campos.insert(Campo::Titulo, titulo);
            ed.campos.insert(Campo::Artista, artista.into());
            ed.campos.insert(Campo::Album, album.into());
            ed.campos.insert(Campo::Faixa, n.to_string());
            editor::aplicar(&c, &ed).unwrap();
        }
    }
    let motor = Motor::abrir(Locais::em(&base.join("dados"))).unwrap();
    motor
        .mudar_config(|c| {
            c.biblioteca.pastas = vec![musica.clone()];
            c.esteira.colecao = musica.clone();
        })
        .unwrap();
    motor.indexar().unwrap();
    let faixas: Vec<Faixa> = motor.colecao().unwrap().faixas.iter().map(Faixa::da_colecao).collect();
    assert_eq!(faixas.len(), 24);
    (base, motor, faixas)
}

#[test]
#[ignore = "medida à mão"]
fn medir() {
    let (base, motor, faixas) = palco("medir");
    let l = Arc::new(Lentas {
        escala: 1,
        ..Default::default()
    });
    motor.verificacoes_usar_fontes(Some(l.clone()));
    let t = Instant::now();
    motor.verificar_faixas(&faixas, &Tipo::TODOS, &Progresso::default());
    let primeira = t.elapsed();
    let c1 = l.chamadas.swap(0, Ordering::Relaxed);
    let t = Instant::now();
    motor.verificar_faixas(&faixas, &Tipo::TODOS, &Progresso::default());
    let segunda = t.elapsed();
    let c2 = l.chamadas.load(Ordering::Relaxed);
    println!(
        "MEDIDA: 24 faixas; 1ª rodada {primeira:?} ({c1} chamadas, picos {:?}); 2ª rodada {segunda:?} ({c2} chamadas)",
        l.pico.lock().unwrap()
    );
    let _ = std::fs::remove_dir_all(base);
}
