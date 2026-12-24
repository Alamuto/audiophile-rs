//! `--demo` e `--estresse`: o roteiro automático que mede os quadros.

use crate::render::*;

/// A demonstração andando (`--demo`, `--estresse`) e os quadros medidos.
#[derive(Default)]
pub struct DemoUi {
    pub inicio: Option<(Instant, usize)>,
    /// `--estresse`: o roteiro do `--demo` em volta sem fim (R7.15, caça a vazamentos)
    pub estresse: Option<u32>,
    pub quadros: Vec<f32>,
}

/// (n, p50, p99, pior) em ms.
pub fn medir(q: &[f32]) -> Option<(usize, f32, f32, f32)> {
    if q.len() < 10 {
        return None;
    }
    let mut v = q.to_vec();
    v.sort_by(f32::total_cmp);
    let p = |x: f32| v[((v.len() - 1) as f32 * x) as usize];
    Some((v.len(), p(0.5), p(0.99), *v.last().unwrap()))
}

impl Casca {
    pub(crate) fn passo_demo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((inicio, passo)) = self.demo.inicio else {
            return;
        };
        let s = inicio.elapsed().as_secs_f32();
        // (segundo, ação). A grade de álbuns rola em saltos para medir a virtualização e o cache de capas.
        const ROTEIRO: [(f32, u8); 22] = [
            (0.6, 0),
            (1.4, 12),
            (2.0, 13),
            (2.6, 14),
            (3.2, 15),
            (3.8, 16),
            (4.6, 17),
            (5.4, 18),
            (6.0, 19),
            (6.8, 20),
            (7.6, 21),
            (8.4, 1),
            (9.2, 2),
            (10.0, 3),
            (10.9, 4),
            (11.8, 5),
            (12.7, 6),
            (13.5, 7),
            (14.4, 8),
            (15.2, 9),
            (16.0, 10),
            (16.8, 11),
        ];
        if let Some(&(quando, acao)) = ROTEIRO.get(passo)
            && s >= quando
        {
            self.demo.inicio = Some((inicio, passo + 1));
            let n_albuns = self.colecao.as_ref().map_or(0, |c| c.albuns.len());
            match acao {
                0 => self.ir(Tela::Albuns),
                1 => self.ir(Tela::Tocando),
                2 => self.ir(Tela::Config),
                3 => self.mudar_tema(ModoTema::Claro, window),
                4 => self.mudar_tema(ModoTema::Preto, window),
                5 => self.mudar_tema(ModoTema::Escuro, window),
                6 => self.abrir_paleta(window, cx),
                7 => self.mover_sel(3),
                8 => self.fechar_paleta_com(window, cx),
                9 => self.ir(Tela::Inicio),
                10 => self.ir(Tela::Faixas),
                12..=15 => {
                    // linhas de ~5 álbuns: 1/4, 1/2, 3/4 e o fim da coleção
                    let f = f32::from(acao - 11) / 4.0;
                    self.rolar_albuns(((n_albuns as f32 / 5.0) * f) as usize);
                }
                16 => self.rolar_albuns(0),
                17 => {
                    if n_albuns > 0 {
                        self.executar(&Acao::AbrirAlbum(0), window, cx);
                    }
                }
                18 => {
                    self.voltar();
                }
                19 => self.ir(Tela::Artistas),
                20 => self.ir(Tela::Generos),
                21 => self.ir(Tela::Pastas),
                _ if self.demo.estresse.is_some() => {
                    // R7.15: uma volta a mais; troca de faixa, busca na paleta e recomeça
                    let n = self.demo.estresse.unwrap_or(0) + 1;
                    self.demo.estresse = Some(n);
                    self.player.proxima();
                    self.abrir_paleta(window, cx);
                    let q: SharedString = ["a", "jazz", "zz", "the", "ç"][n as usize % 5].into();
                    self.paleta.campo.update(cx, |s, cx| s.set_value(q, window, cx));
                    self.atualizar_paleta(cx);
                    self.fechar_paleta_com(window, cx);
                    self.demo.quadros.clear();
                    println!("volta {n}");
                    self.demo.inicio = Some((Instant::now(), 0));
                }
                _ => {
                    let m = medir(&self.demo.quadros);
                    if let Some((n, p50, p99, pior)) = m {
                        let acima = self.demo.quadros.iter().filter(|q| **q > 8.33).count();
                        let muito = self.demo.quadros.iter().filter(|q| **q > 16.7).count();
                        println!(
                            "quadros animados: {n}  p50 {p50:.2} ms  p99 {p99:.2} ms  pior {pior:.2} ms  >8,3 ms: {acima}  >16,7 ms: {muito}"
                        );
                    }
                    println!(
                        "coleção: {} álbuns montados em {:.0} ms; capas no cache: {}",
                        n_albuns,
                        self.colecao_ms.unwrap_or(-1.0),
                        self.capas_lru.read(cx).len()
                    );
                    cx.quit();
                }
            }
        }
    }
}

/// R7.14: `AUDIOPHILE_QUADROS=1` escreve, a cada 5 s, quantos quadros a janela desenhou e quantos
/// pediram o seguinte (diagnóstico de CPU parado; não custa nada desligado).
pub(crate) fn contar_quadro(animando: bool) {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{LazyLock, Mutex};
    static LIGADO: LazyLock<bool> = LazyLock::new(|| std::env::var_os("AUDIOPHILE_QUADROS").is_some());
    static N: AtomicU32 = AtomicU32::new(0);
    static ANIM: AtomicU32 = AtomicU32::new(0);
    static DESDE: Mutex<Option<Instant>> = Mutex::new(None);
    if !*LIGADO {
        return;
    }
    N.fetch_add(1, Ordering::Relaxed);
    if animando {
        ANIM.fetch_add(1, Ordering::Relaxed);
    }
    let mut d = DESDE.trava();
    let t0 = *d.get_or_insert_with(Instant::now);
    if t0.elapsed().as_secs_f32() >= 5.0 {
        println!(
            "quadros em 5 s: {} (animando: {})",
            N.swap(0, Ordering::Relaxed),
            ANIM.swap(0, Ordering::Relaxed)
        );
        *d = Some(Instant::now());
    }
}
