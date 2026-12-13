//! Observa as pastas da coleção e avisa quais pedaços da árvore mudaram, já agrupados: muitas
//! mudanças seguidas (uma cópia de álbum, um download terminando) viram um aviso só, depois de um
//! intervalo de calma. Quem recebe o aviso chama `varredura::varrer` com o escopo.

use std::path::{Path, PathBuf};
use std::time::Duration;

use notify::RecursiveMode;
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};

pub use notify::Error as ErroObservar;

/// Enquanto existir, as pastas ficam observadas.
pub struct Observador {
    _debouncer: Debouncer<notify::RecommendedWatcher, RecommendedCache>,
}

/// A pasta que precisa ser revista por causa de um caminho que mudou.
fn pasta_afetada(p: &Path) -> PathBuf {
    if p.is_dir() {
        p.to_path_buf()
    } else {
        // arquivo, ou algo que já não existe: revê a pasta de cima
        p.parent().map_or_else(|| p.to_path_buf(), Path::to_path_buf)
    }
}

/// Tira repetidos e pastas que já estão dentro de outra da lista.
pub fn reduzir(mut pastas: Vec<PathBuf>) -> Vec<PathBuf> {
    pastas.sort();
    pastas.dedup();
    let mut res: Vec<PathBuf> = Vec::new();
    for p in pastas {
        // ordenado: um ancestral sempre vem antes dos descendentes
        if !res.iter().any(|r| p.starts_with(r)) {
            res.push(p);
        }
    }
    res
}

/// As pastas a rever por causa de um lote de avisos. Se o sistema perdeu avisos (no Windows, o
/// buffer do `ReadDirectoryChangesW` encheu numa cópia grande), não dá para saber o que mudou: revê
/// as raízes inteiras.
fn pastas_do_lote(eventos: &[notify_debouncer_full::DebouncedEvent], raizes: &[PathBuf]) -> Vec<PathBuf> {
    if eventos.iter().any(|e| e.need_rescan()) {
        return reduzir(raizes.to_vec());
    }
    reduzir(
        eventos
            .iter()
            .filter(|e| !e.kind.is_access())
            .flat_map(|e| e.paths.iter().map(|p| pasta_afetada(p)))
            .collect(),
    )
}

/// Começa a observar `raizes`. `ao_mudar` recebe as pastas a rever, já reduzidas, numa thread do
/// observador; erros do sistema de arquivos vão para `ao_falhar`.
pub fn observar(
    raizes: &[PathBuf],
    calma: Duration,
    mut ao_mudar: impl FnMut(Vec<PathBuf>) + Send + 'static,
    mut ao_falhar: impl FnMut(String) + Send + 'static,
) -> Result<Observador, ErroObservar> {
    let todas = raizes.to_vec();
    let mut debouncer = new_debouncer(calma, None, move |r: DebounceEventResult| match r {
        Ok(eventos) => {
            let pastas = pastas_do_lote(&eventos, &todas);
            if !pastas.is_empty() {
                ao_mudar(pastas);
            }
        }
        Err(erros) => {
            for e in erros {
                ao_falhar(e.to_string());
            }
        }
    })?;
    for r in raizes {
        debouncer.watch(r, RecursiveMode::Recursive)?;
    }
    Ok(Observador { _debouncer: debouncer })
}

#[cfg(test)]
mod testes {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn reduz_para_os_ancestrais() {
        let v = reduzir(vec![
            PathBuf::from("D:/m/a/cd1"),
            PathBuf::from("D:/m/a"),
            PathBuf::from("D:/m/b"),
            PathBuf::from("D:/m/a"),
            PathBuf::from("D:/m/ab"),
        ]);
        assert_eq!(
            v,
            [
                PathBuf::from("D:/m/a"),
                PathBuf::from("D:/m/ab"),
                PathBuf::from("D:/m/b")
            ]
        );
    }

    #[test]
    fn aviso_perdido_reve_as_raizes_inteiras() {
        use notify::event::{EventKind, Flag};
        use notify_debouncer_full::DebouncedEvent;
        let raizes = [PathBuf::from("D:/m"), PathBuf::from("E:/n")];
        let ev = |e: notify::Event| DebouncedEvent::new(e, std::time::Instant::now());
        let normal = ev(notify::Event::new(EventKind::Create(notify::event::CreateKind::File))
            .add_path(PathBuf::from("D:/m/a/1.flac")));
        assert_eq!(
            pastas_do_lote(std::slice::from_ref(&normal), &raizes),
            [PathBuf::from("D:/m/a")]
        );
        let perdido = ev(notify::Event::new(EventKind::Other).set_flag(Flag::Rescan));
        assert_eq!(pastas_do_lote(&[normal, perdido], &raizes), raizes);
    }

    #[test]
    fn avisa_uma_vez_depois_da_calma() {
        let raiz = std::env::temp_dir().join(format!("audiophile-observar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(raiz.join("disco")).unwrap();
        let raiz = raiz.canonicalize().unwrap();
        let (tx, rx) = mpsc::channel();
        let _obs = observar(
            std::slice::from_ref(&raiz),
            Duration::from_millis(300),
            move |p| tx.send(p).unwrap(),
            |_| {},
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(100));
        for i in 0..5 {
            std::fs::write(raiz.join("disco").join(format!("{i}.flac")), b"x").unwrap();
        }
        let pastas = rx.recv_timeout(Duration::from_secs(5)).expect("nenhum aviso");
        assert!(pastas.iter().all(|p| p.starts_with(&raiz)), "{pastas:?}");
        // o aviso cobre a pasta mudada: ela mesma ou uma acima (o FSEvents do macOS às vezes
        // junta as mudanças e avisa a pasta de cima)
        let disco = raiz.join("disco");
        assert!(pastas.iter().any(|p| disco.starts_with(p)), "{pastas:?}");
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
