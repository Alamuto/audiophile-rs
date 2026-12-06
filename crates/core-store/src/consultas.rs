//! Cache em disco das respostas de serviços lentos ou com cota (MusicBrainz, LRCLIB, AcoustID), porte
//! do `lookup_cache.py`.
//!
//! O MusicBrainz aceita uma requisição por segundo: numa coleção grande a busca online domina o tempo, e
//! uma segunda execução (ou uma simulação seguida da conversão de verdade) não deve repetir nada. Guarda
//! também "não achou" (continua não achando amanhã); erros de rede nunca são guardados (quem chama só
//! grava resposta de verdade). As entradas vencem depois de `validade`.
//!
//! Fica num arquivo próprio, fora do banco da biblioteca: é descartável, e apagá-lo só custa tempo.
//! Qualquer falha do SQLite é engolida: o cache é otimização e nunca derruba a busca.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

/// Cache de consultas: `(tipo, chave) -> valor` (texto, normalmente JSON).
pub struct Consultas {
    caminho: PathBuf,
    validade: Duration,
    conexao: Mutex<Option<Connection>>,
    pub acertos: AtomicUsize,
    pub faltas: AtomicUsize,
}

impl std::fmt::Debug for Consultas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Consultas")
            .field("caminho", &self.caminho)
            .field("ligado", &self.ligado())
            .finish_non_exhaustive()
    }
}

fn agora() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

impl Consultas {
    /// Abre (ou cria) o cache em `caminho`. Sem disco (somente leitura, arquivo estragado), segue sem
    /// cache: `get` devolve sempre `None` e `put` não faz nada.
    pub fn abrir(caminho: &Path, validade: Duration) -> Self {
        let conexao = (|| -> rusqlite::Result<Connection> {
            if let Some(p) = caminho.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            let c = Connection::open(caminho)?;
            c.busy_timeout(Duration::from_secs(5))?;
            c.pragma_update(None, "journal_mode", "WAL")?;
            c.execute_batch(
                "CREATE TABLE IF NOT EXISTS consulta (
                    tipo TEXT NOT NULL, chave TEXT NOT NULL, valor TEXT NOT NULL, quando REAL NOT NULL,
                    PRIMARY KEY (tipo, chave))",
            )?;
            Ok(c)
        })()
        .ok();
        Consultas {
            caminho: caminho.to_path_buf(),
            validade,
            conexao: Mutex::new(conexao),
            acertos: AtomicUsize::new(0),
            faltas: AtomicUsize::new(0),
        }
    }

    /// Um cache que não guarda nada (testes, `--no-lookup-cache`).
    pub fn desligado() -> Self {
        Consultas {
            caminho: PathBuf::new(),
            validade: Duration::ZERO,
            conexao: Mutex::new(None),
            acertos: AtomicUsize::new(0),
            faltas: AtomicUsize::new(0),
        }
    }

    pub fn caminho(&self) -> &Path {
        &self.caminho
    }

    pub fn ligado(&self) -> bool {
        self.conexao.lock().map(|c| c.is_some()).unwrap_or(false)
    }

    /// O valor guardado, ou `None` se não houver ou estiver vencido.
    pub fn get(&self, tipo: &str, chave: &str) -> Option<String> {
        let g = self.conexao.lock().ok()?;
        let c = g.as_ref()?;
        let linha: Option<(String, f64)> = c
            .query_row(
                "SELECT valor, quando FROM consulta WHERE tipo = ?1 AND chave = ?2",
                params![tipo, chave],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .ok()
            .flatten();
        match linha {
            Some((v, quando)) if agora() - quando <= self.validade.as_secs_f64() => {
                self.acertos.fetch_add(1, Ordering::Relaxed);
                Some(v)
            }
            _ => {
                self.faltas.fetch_add(1, Ordering::Relaxed);
                None
            }
        }
    }

    pub fn put(&self, tipo: &str, chave: &str, valor: &str) {
        let Ok(g) = self.conexao.lock() else { return };
        if let Some(c) = g.as_ref() {
            let _ = c.execute(
                "INSERT OR REPLACE INTO consulta (tipo, chave, valor, quando) VALUES (?1, ?2, ?3, ?4)",
                params![tipo, chave, valor, agora()],
            );
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn guarda_le_e_vence() {
        let pasta = std::env::temp_dir().join(format!("consultas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        let arq = pasta.join("c.db");
        let c = Consultas::abrir(&arq, Duration::from_secs(3600));
        assert!(c.ligado());
        assert_eq!(c.get("mb", "x"), None);
        c.put("mb", "x", "{\"a\":1}");
        assert_eq!(c.get("mb", "x").as_deref(), Some("{\"a\":1}"));
        assert_eq!(c.get("outro", "x"), None);
        assert_eq!(c.acertos.load(Ordering::Relaxed), 1);
        drop(c);
        // reaberto: continua lá; com validade zero, venceu
        assert!(
            Consultas::abrir(&arq, Duration::from_secs(3600))
                .get("mb", "x")
                .is_some()
        );
        assert!(Consultas::abrir(&arq, Duration::ZERO).get("mb", "x").is_none());
        let d = Consultas::desligado();
        d.put("mb", "x", "1");
        assert_eq!(d.get("mb", "x"), None);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn arquivo_estragado_segue_sem_cache() {
        let pasta = std::env::temp_dir().join(format!("consultas-ruim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let arq = pasta.join("c.db");
        std::fs::write(&arq, b"isto nao e um banco sqlite, de jeito nenhum, nem perto").unwrap();
        let c = Consultas::abrir(&arq, Duration::from_secs(60));
        c.put("a", "b", "c");
        assert_eq!(c.get("a", "b"), None);
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
