//! Observa as pastas da coleção e avisa quais pedaços da árvore mudaram, já agrupados: muitas
//! mudanças seguidas (uma cópia de álbum, um download terminando) viram um aviso só, depois de um
//! intervalo de calma. Quem recebe o aviso chama `varredura::varrer` com o escopo.
//!
//! A calma vale para a árvore inteira, não para cada caminho: o `notify-debouncer-full` solta cada
//! caminho que se acalma no tique dele (um quarto do tempo), e uma pasta copiada aos poucos virava uma
//! varredura a cada meio segundo. Aqui os avisos se juntam até nada mudar por `calma`, e saem de uma vez.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use notify::RecursiveMode;
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};

pub use notify::Error as ErroObservar;

/// Passando disto, as pastas de uma raiz viram o ancestral comum delas: uma varredura só.
const MAX_PASTAS: usize = 8;
/// Uma cópia que não acaba nunca não pode segurar o aviso para sempre: no máximo tantas calmas.
const MAX_CALMAS: u32 = 30;

/// Enquanto existir, as pastas ficam observadas.
pub struct Observador {
    _debouncer: Debouncer<notify::RecommendedWatcher, RecommendedCache>,
}

/// Arquivos que não são de música nem de álbum: um programa, um pacote. Mexer neles não muda a coleção (uma
/// pasta de plugins copiada para dentro dela virava uma fila de varreduras).
fn sem_interesse(p: &Path) -> bool {
    const FORA: [&str; 14] = [
        "exe", "dll", "zip", "7z", "rar", "msi", "pdb", "so", "dylib", "bat", "cmd", "ps1", "sh", "tmp",
    ];
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| FORA.iter().any(|f| e.eq_ignore_ascii_case(f)))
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

/// O ancestral comum mais fundo de várias pastas.
fn ancestral_comum(pastas: &[PathBuf]) -> Option<PathBuf> {
    let mut comum = pastas.first()?.clone();
    for p in &pastas[1..] {
        while !p.starts_with(&comum) {
            if !comum.pop() {
                return None;
            }
        }
    }
    Some(comum)
}

/// As pastas a rever, reduzidas; muitas dentro da mesma raiz viram o ancestral comum delas (nunca acima da raiz).
fn juntar(pastas: Vec<PathBuf>, raizes: &[PathBuf]) -> Vec<PathBuf> {
    let pastas = reduzir(pastas);
    if pastas.len() <= MAX_PASTAS {
        return pastas;
    }
    let mut res = Vec::new();
    let mut resto = pastas;
    for r in reduzir(raizes.to_vec()) {
        let (dela, fora): (Vec<_>, Vec<_>) = resto.into_iter().partition(|p| p.starts_with(&r));
        resto = fora;
        if dela.len() > MAX_PASTAS {
            res.push(ancestral_comum(&dela).filter(|c| c.starts_with(&r)).unwrap_or(r));
        } else {
            res.extend(dela);
        }
    }
    res.extend(resto);
    reduzir(res)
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
            .flat_map(|e| e.paths.iter().filter(|p| !sem_interesse(p)).map(|p| pasta_afetada(p)))
            .collect(),
    )
}

/// Junta os avisos até a árvore inteira se acalmar.
#[derive(Debug)]
struct Junta {
    calma: Duration,
    pastas: Vec<PathBuf>,
    /// o último aviso e o primeiro ainda não entregue
    ultimo: Option<Instant>,
    primeiro: Option<Instant>,
}

impl Junta {
    fn new(calma: Duration) -> Self {
        Junta {
            calma,
            pastas: Vec::new(),
            ultimo: None,
            primeiro: None,
        }
    }

    fn anotar(&mut self, pastas: Vec<PathBuf>, agora: Instant) {
        if pastas.is_empty() {
            return;
        }
        self.pastas.extend(pastas);
        self.pastas = reduzir(std::mem::take(&mut self.pastas));
        self.ultimo = Some(agora);
        self.primeiro.get_or_insert(agora);
    }

    /// Quanto falta para entregar (`None`: nada guardado).
    fn falta(&self, agora: Instant) -> Option<Duration> {
        let (ultimo, primeiro) = (self.ultimo?, self.primeiro?);
        let pela_calma = (ultimo + self.calma).saturating_duration_since(agora);
        let pelo_teto = (primeiro + self.calma * MAX_CALMAS).saturating_duration_since(agora);
        Some(pela_calma.min(pelo_teto))
    }

    /// O que já se acalmou, de uma vez.
    fn entregar(&mut self, agora: Instant, raizes: &[PathBuf]) -> Option<Vec<PathBuf>> {
        if self.falta(agora)? > Duration::ZERO {
            return None;
        }
        self.ultimo = None;
        self.primeiro = None;
        Some(juntar(std::mem::take(&mut self.pastas), raizes))
    }
}

/// Começa a observar `raizes`. `ao_mudar` recebe as pastas a rever, já reduzidas, numa thread do
/// observador, só depois de `calma` sem mudança nenhuma; erros do sistema de arquivos vão para `ao_falhar`.
pub fn observar(
    raizes: &[PathBuf],
    calma: Duration,
    mut ao_mudar: impl FnMut(Vec<PathBuf>) + Send + 'static,
    mut ao_falhar: impl FnMut(String) + Send + 'static,
) -> Result<Observador, ErroObservar> {
    let todas = raizes.to_vec();
    let (tx, rx) = mpsc::channel::<Vec<PathBuf>>();
    // cada caminho ainda espera um pouco (um arquivo grande sendo copiado avisa sem parar); a calma de
    // verdade é a da árvore, na linha de baixo
    let mut debouncer = new_debouncer(calma / 2, None, move |r: DebounceEventResult| match r {
        Ok(eventos) => {
            let pastas = pastas_do_lote(&eventos, &todas);
            if !pastas.is_empty() {
                let _ = tx.send(pastas);
            }
        }
        Err(erros) => {
            for e in erros {
                ao_falhar(e.to_string());
            }
        }
    })?;
    let todas = raizes.to_vec();
    std::thread::Builder::new()
        .name("observar-calma".into())
        .spawn(move || {
            let mut j = Junta::new(calma);
            loop {
                let espera = j.falta(Instant::now()).unwrap_or(Duration::from_secs(3600));
                match rx.recv_timeout(espera) {
                    Ok(p) => j.anotar(p, Instant::now()),
                    Err(RecvTimeoutError::Timeout) => {}
                    // o observador acabou
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                if let Some(p) = j.entregar(Instant::now(), &todas)
                    && !p.is_empty()
                {
                    ao_mudar(p);
                }
            }
        })
        .map_err(|e| ErroObservar::generic(&e.to_string()))?;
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

    #[test]
    fn avisos_a_cada_meio_segundo_viram_uma_varredura_so() {
        // o caso do diagnóstico: uma pasta de plugins copiada aos poucos, um aviso a cada ~500 ms, calma de 2 s
        let raizes = [PathBuf::from("D:/m")];
        let mut j = Junta::new(Duration::from_millis(2000));
        let t0 = Instant::now();
        let mut entregas = Vec::new();
        for i in 0..8u64 {
            let agora = t0 + Duration::from_millis(i * 503);
            j.anotar(vec![PathBuf::from(format!("D:/m/plugins/p{i}"))], agora);
            j.anotar(vec![PathBuf::from("D:/m/plugins")], agora);
            entregas.extend(j.entregar(agora + Duration::from_millis(400), &raizes));
        }
        assert!(entregas.is_empty(), "entregou antes da calma: {entregas:?}");
        let fim = t0 + Duration::from_millis(7 * 503 + 2000);
        assert_eq!(j.entregar(fim, &raizes), Some(vec![PathBuf::from("D:/m/plugins")]));
        assert_eq!(j.entregar(fim + Duration::from_secs(10), &raizes), None);
    }

    #[test]
    fn copia_sem_fim_entrega_pelo_teto() {
        let mut j = Junta::new(Duration::from_millis(100));
        let t0 = Instant::now();
        let mut n = 0;
        for i in 0..400u64 {
            let agora = t0 + Duration::from_millis(i * 50);
            j.anotar(vec![PathBuf::from("D:/m/a")], agora);
            n += usize::from(j.entregar(agora, &[PathBuf::from("D:/m")]).is_some());
        }
        // 20 s de cópia, teto de 3 s: entrega de vez em quando, nunca a cada aviso
        assert!((5..=8).contains(&n), "{n}");
    }

    #[test]
    fn muitas_pastas_viram_o_ancestral_comum_sem_passar_da_raiz() {
        let raizes = [PathBuf::from("D:/m"), PathBuf::from("E:/n")];
        let muitas: Vec<PathBuf> = (0..12).map(|i| PathBuf::from(format!("D:/m/a/cd{i}"))).collect();
        let mut v = muitas.clone();
        v.push(PathBuf::from("E:/n/x"));
        assert_eq!(juntar(v, &raizes), [PathBuf::from("D:/m/a"), PathBuf::from("E:/n/x")]);
        let espalhadas: Vec<PathBuf> = (0..12).map(|i| PathBuf::from(format!("D:/m/{i}"))).collect();
        assert_eq!(juntar(espalhadas, &raizes), [PathBuf::from("D:/m")]);
        // poucas ficam como estão
        let poucas = vec![PathBuf::from("D:/m/a"), PathBuf::from("D:/m/b")];
        assert_eq!(juntar(poucas.clone(), &raizes), poucas);
    }

    #[test]
    fn programas_e_pacotes_nao_contam() {
        use notify::event::{CreateKind, EventKind};
        use notify_debouncer_full::DebouncedEvent;
        let raizes = [PathBuf::from("D:/m")];
        let ev = |p: &str| {
            DebouncedEvent::new(
                notify::Event::new(EventKind::Create(CreateKind::File)).add_path(PathBuf::from(p)),
                Instant::now(),
            )
        };
        let so_programas = [
            ev("D:/m/plugins/x/tool.exe"),
            ev("D:/m/plugins/x/lib.DLL"),
            ev("D:/m/plugins/x.zip"),
        ];
        assert!(pastas_do_lote(&so_programas, &raizes).is_empty());
        assert_eq!(
            pastas_do_lote(&[ev("D:/m/plugins/x/tool.exe"), ev("D:/m/a/1.flac")], &raizes),
            [PathBuf::from("D:/m/a")]
        );
    }

    #[test]
    fn rajada_de_verdade_avisa_uma_vez() {
        // com a máquina parada por quase uma calma entre dois arquivos, dois avisos são o certo: vale outra tentativa
        assert!(
            (0..5).any(rajada_sem_pausa),
            "a máquina parou no meio das cinco tentativas"
        );
    }

    /// `false`: a máquina parou no meio e a tentativa não prova nada.
    fn rajada_sem_pausa(vez: u32) -> bool {
        let calma = Duration::from_millis(600);
        let raiz = std::env::temp_dir().join(format!("audiophile-rajada-{}-{vez}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(&raiz).unwrap();
        let raiz = raiz.canonicalize().unwrap();
        let (tx, rx) = mpsc::channel();
        let _obs = observar(std::slice::from_ref(&raiz), calma, move |p| tx.send(p).unwrap(), |_| {}).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        // um arquivo a cada ~150 ms (o tique do debouncer é calma/4): antes, cada um virava um aviso
        let (mut ultimo, mut pausa) = (Instant::now(), Duration::ZERO);
        for i in 0..8 {
            let d = raiz.join("plugins").join(format!("p{i}"));
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("leia.txt"), b"x").unwrap();
            pausa = pausa.max(ultimo.elapsed());
            ultimo = Instant::now();
            std::thread::sleep(Duration::from_millis(150));
        }
        let primeiro = rx.recv_timeout(Duration::from_secs(10)).expect("nenhum aviso");
        assert!(primeiro.iter().all(|p| p.starts_with(&raiz)), "{primeiro:?}");
        let mais: Vec<_> = rx
            .try_iter()
            .chain(rx.recv_timeout(Duration::from_millis(1500)).ok())
            .collect();
        let _ = std::fs::remove_dir_all(&raiz);
        if !mais.is_empty() && pausa > calma / 2 {
            return false;
        }
        assert!(
            mais.is_empty(),
            "avisou de novo (maior pausa {pausa:?}): {primeiro:?} e {mais:?}"
        );
        true
    }
}
