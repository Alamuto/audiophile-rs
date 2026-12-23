//! O lote (porte do `batch.py`): várias conversões em paralelo, o resumo e o pós-processamento (pastas
//! vazias, ganho de álbum, capa de pasta, playlists e órfãos). O pós-processamento é um extra: um erro
//! nele não desfaz nem esconde as conversões que deram certo.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use super::arquivo::{self, Contexto, Opcoes, Resultado, Status};
use super::formatos::Modo;
use super::manifesto::Manifesto;
use super::playlists::{self, RelatorioPlaylists};
use super::{capas, plano};
use crate::arquivos::{chave, dentro_de};
use crate::{nomes, sonoridade};
use core_model::trava::Trava as _;

/// O que fazer com as saídas sem origem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Orfaos {
    #[default]
    Ignorar,
    /// Só listar (a esteira e o "simular").
    Listar,
    /// Apagar (permanente) e tirar as pastas que ficarem vazias.
    Apagar,
}

/// O lote além do que vale para cada arquivo.
#[derive(Debug, Clone)]
pub struct Ajustes {
    pub tarefas: usize,
    pub capa_de_pasta: bool,
    pub playlists: bool,
    pub recursivo: bool,
    pub orfaos: Orfaos,
    /// Só com o processador e o disco que sobrarem (não disputa com a música nem com os downloads).
    pub leve: bool,
    /// O ganho de álbum não toca numa saída que alguém mudou depois de gravada (a pasta é da pessoa).
    pub so_intactas: bool,
}

impl Default for Ajustes {
    fn default() -> Self {
        Ajustes {
            tarefas: 4,
            capa_de_pasta: false,
            playlists: false,
            recursivo: true,
            orfaos: Orfaos::Ignorar,
            leve: false,
            so_intactas: false,
        }
    }
}

/// Avisos durante o lote (para a tela e a linha de comando).
pub enum Aviso<'a> {
    /// Começou o arquivo `indice` de `total`.
    Comecou {
        indice: usize,
        origem: &'a Path,
    },
    Progresso {
        indice: usize,
        fracao: f64,
    },
    Terminou {
        indice: usize,
        resultado: &'a Resultado,
    },
}

#[derive(Debug, Default)]
pub struct Resumo {
    pub ok: usize,
    pub pulados: usize,
    pub falhas: usize,
    pub cancelados: usize,
    /// Na ordem em que terminaram.
    pub resultados: Vec<Resultado>,
    pub segundos: f64,
    pub cancelado: bool,
    pub bytes_origem: u64,
    pub bytes_saida: u64,
    pub substituidos: usize,
    pub normalizados: usize,
    pub capas: usize,
    pub orfaos: Vec<(PathBuf, PathBuf)>,
    pub apagados: usize,
    pub erros_ao_apagar: Vec<String>,
    /// Problemas que não param o lote.
    pub avisos: Vec<String>,
    pub copiados: usize,
    pub mantidos: usize,
    pub avisos_com_perdas: usize,
    pub faixas_replaygain: usize,
    pub albuns_replaygain: usize,
    pub playlists: Option<RelatorioPlaylists>,
}

impl Resumo {
    pub fn falhas(&self) -> impl Iterator<Item = &Resultado> {
        self.resultados.iter().filter(|r| r.status == Status::Falhou)
    }

    /// Os que ganharam tags ou capa pela internet.
    pub fn completados(&self) -> impl Iterator<Item = &Resultado> {
        self.resultados
            .iter()
            .filter(|r| r.status == Status::Ok && r.completar.as_ref().is_some_and(|c| !c.preenchidos.is_empty()))
    }

    /// As correspondências incertas, à espera de revisão (com a revisão ligada).
    pub fn pendentes(&self) -> impl Iterator<Item = &crate::metadados::Pendente> {
        self.resultados
            .iter()
            .filter(|r| r.status == Status::Ok)
            .filter_map(|r| r.completar.as_ref()?.pendente.as_ref())
    }
}

/// Roda o lote. `pares` = (origem, destino) já com destinos únicos ([`plano::pares`]).
pub fn rodar(
    pares: &[(PathBuf, PathBuf)],
    op: &Opcoes,
    aj: &Ajustes,
    origem_raiz: &Path,
    saida_raiz: &Path,
    cancelar: &AtomicBool,
    avisar: &(dyn Fn(Aviso<'_>) + Sync),
) -> Resumo {
    let inicio = Instant::now();
    let manifesto = Manifesto::abrir(saida_raiz);
    let mut resumo = Resumo::default();
    if !manifesto.aviso.is_empty() {
        resumo.avisos.push(manifesto.aviso.clone());
    }
    let proximo = AtomicUsize::new(0);
    let feitos: Mutex<Vec<Resultado>> = Mutex::new(Vec::with_capacity(pares.len()));
    let tarefas = aj.tarefas.clamp(1, pares.len().max(1));
    std::thread::scope(|s| {
        for _ in 0..tarefas {
            s.spawn(|| {
                if aj.leve {
                    arquivo::ficar_leve();
                }
                loop {
                    let i = proximo.fetch_add(1, Ordering::Relaxed);
                    let Some((o, d)) = pares.get(i) else { break };
                    avisar(Aviso::Comecou { indice: i, origem: o });
                    let progresso = |f: f64| avisar(Aviso::Progresso { indice: i, fracao: f });
                    let ctx = Contexto {
                        manifesto: Some(&manifesto),
                        raiz_saida: Some(saida_raiz),
                        cancelar,
                        progresso: Some(&progresso),
                    };
                    let r = arquivo::converter(o, d, op, &ctx);
                    avisar(Aviso::Terminou {
                        indice: i,
                        resultado: &r,
                    });
                    feitos.trava().push(r);
                }
            });
        }
    });
    manifesto.gravar();
    resumo.resultados = feitos.destravado();
    for r in &resumo.resultados {
        match r.status {
            Status::Ok => {
                resumo.ok += 1;
                resumo.bytes_origem += r.tamanho_origem;
                resumo.bytes_saida += r.tamanho_saida;
                resumo.substituidos += usize::from(r.substituido);
                resumo.normalizados += usize::from(!r.nota_normalizar.is_empty());
                resumo.copiados += usize::from(r.modo == Modo::Copiar);
                resumo.mantidos += usize::from(r.modo == Modo::Manter);
                resumo.avisos_com_perdas += usize::from(r.nota_modo.starts_with("aviso:"));
                resumo.faixas_replaygain += usize::from(r.sonoridade.is_some());
            }
            Status::Pulado => resumo.pulados += 1,
            Status::Falhou => resumo.falhas += 1,
            Status::Cancelado => resumo.cancelados += 1,
        }
    }
    resumo.cancelado = cancelar.load(Ordering::Relaxed);
    pos_processar(
        pares,
        op,
        aj,
        origem_raiz,
        saida_raiz,
        &manifesto,
        cancelar,
        &mut resumo,
    );
    manifesto.gravar();
    let erro = manifesto.erro.trava().clone();
    if !erro.is_empty() {
        resumo.avisos.push(format!(
            "o registro de conversões não foi gravado ({erro}); a próxima execução pode reconverter arquivos"
        ));
    }
    resumo.segundos = inicio.elapsed().as_secs_f64();
    resumo
}

#[allow(clippy::too_many_arguments)]
fn pos_processar(
    pares: &[(PathBuf, PathBuf)],
    op: &Opcoes,
    aj: &Ajustes,
    origem_raiz: &Path,
    saida_raiz: &Path,
    manifesto: &Manifesto,
    cancelar: &AtomicBool,
    resumo: &mut Resumo,
) {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if nomes::tem_pastas(&op.padrao_nomes) {
            let pastas: BTreeSet<PathBuf> = pares
                .iter()
                .filter_map(|(_, d)| d.parent().map(Path::to_path_buf))
                .collect();
            remover_pastas_vazias(pastas.iter().map(PathBuf::as_path), saida_raiz);
        }
        if cancelar.load(Ordering::Relaxed) {
            return;
        }
        if op.replaygain {
            let novas: Vec<PathBuf> = resumo
                .resultados
                .iter()
                .filter(|r| r.status == Status::Ok && r.sonoridade.is_some())
                .map(|r| r.destino.clone())
                .collect();
            // só nas saídas do registro: a pasta pode ter músicas da pessoa
            let nossas: HashMap<String, PathBuf> =
                manifesto.entradas().into_iter().map(|(o, d)| (chave(&d), o)).collect();
            let nossa = |p: &Path| {
                nossas
                    .get(&chave(p))
                    .is_some_and(|o| !aj.so_intactas || manifesto.saida_intacta(o))
            };
            let regravadas;
            (resumo.albuns_replaygain, regravadas) = sonoridade::aplicar_album_em(&novas, &nossa, cancelar);
            for p in regravadas {
                if let Some(o) = nossas.get(&chave(&p)) {
                    manifesto.assinar_saida(o);
                }
            }
        }
        let prontos: Vec<(PathBuf, PathBuf)> = resumo
            .resultados
            .iter()
            .filter(|r| matches!(r.status, Status::Ok | Status::Pulado))
            .map(|r| (r.origem.clone(), r.destino.clone()))
            .collect();
        if aj.capa_de_pasta {
            resumo.capas = capas::capas_de_pasta(&prontos, cancelar);
        }
        if aj.playlists && !cancelar.load(Ordering::Relaxed) {
            let mut conhecidos = manifesto.entradas();
            conhecidos.extend(prontos.iter().cloned());
            resumo.playlists = Some(playlists::converter_todas(
                origem_raiz,
                saida_raiz,
                &conhecidos,
                aj.recursivo,
            ));
        }
        if aj.orfaos != Orfaos::Ignorar {
            resumo.orfaos = orfaos(manifesto, origem_raiz, saida_raiz);
            if aj.orfaos == Orfaos::Apagar && !resumo.orfaos.is_empty() {
                let (n, erros) = apagar_orfaos(&resumo.orfaos, manifesto, saida_raiz);
                resumo.apagados = n;
                resumo.erros_ao_apagar = erros;
            }
        }
    }));
    if r.is_err() {
        resumo
            .avisos
            .push("erro inesperado no pós-processamento do lote".into());
    }
}

/// Saídas cuja origem (dentro de `origem_raiz`) não existe mais. Só o que o próprio programa gravou
/// (no registro) e que está dentro de `saida_raiz`. A existência é olhada no disco: rodar sem subpastas
/// não transforma o que ficou de fora em órfão.
pub fn orfaos(m: &Manifesto, origem_raiz: &Path, saida_raiz: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut v: Vec<(PathBuf, PathBuf)> = m
        .entradas()
        .into_iter()
        .filter(|(o, d)| dentro_de(o, origem_raiz) && !o.exists() && d.is_file() && dentro_de(d, saida_raiz))
        .collect();
    v.sort();
    v
}

/// Remove (só se estiverem vazias) as pastas dadas e as de cima, sem nunca sair de `raiz` nem apagá-la.
pub fn remover_pastas_vazias<'a>(pastas: impl Iterator<Item = &'a Path>, raiz: &Path) -> usize {
    let mut tiradas = 0;
    let mut vistas: BTreeSet<PathBuf> = BTreeSet::new();
    for inicio in pastas {
        let mut p = inicio.to_path_buf();
        while !crate::arquivos::mesmo_lugar(&p, raiz) && dentro_de(&p, raiz) && vistas.insert(p.clone()) {
            if std::fs::remove_dir(&p).is_err() {
                break; // não está vazia
            }
            tiradas += 1;
            if !p.pop() {
                break;
            }
        }
    }
    tiradas
}

/// Apaga as saídas órfãs (permanente) e as pastas que ficaram vazias. Devolve (quantas, erros).
pub fn apagar_orfaos(orfaos: &[(PathBuf, PathBuf)], m: &Manifesto, raiz: &Path) -> (usize, Vec<String>) {
    let mut n = 0;
    let mut erros = Vec::new();
    let mut pais = Vec::new();
    for (o, d) in orfaos {
        match std::fs::remove_file(d) {
            Ok(()) => {
                n += 1;
                if let Some(p) = d.parent() {
                    pais.push(p.to_path_buf());
                }
                m.esquecer(o);
            }
            Err(e) => erros.push(format!("{}: {e}", d.display())),
        }
    }
    remover_pastas_vazias(pais.iter().map(PathBuf::as_path), raiz);
    (n, erros)
}

/// Plano de um lote sem converter nada (o "Simular").
pub fn simular(pares: &[(PathBuf, PathBuf)], op: &Opcoes, saida_raiz: &Path) -> Vec<plano::Item> {
    let m = Manifesto::abrir(saida_raiz);
    plano::planejar(pares, op.sobrescrever, Some(&m), op.atualizar)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::conversao::arquivo::testes::{flac_com, jpeg};
    use crate::conversao::formatos;
    use crate::testes_comuns::Tmp;

    #[test]
    fn lote_com_album_capa_playlist_e_orfaos() {
        let t = Tmp::new("lote");
        let (o, s) = (t.0.join("o"), t.0.join("s"));
        let tags = |n: &'static str, titulo: &'static str| {
            vec![
                ("TITLE", titulo),
                ("ARTIST", "Fulano"),
                ("ALBUM", "Disco"),
                ("TRACKNUMBER", n),
            ]
        };
        flac_com(&o.join("Disco").join("01.flac"), 1.0, &tags("1", "Um"), None);
        flac_com(&o.join("Disco").join("02.flac"), 1.5, &tags("2", "Dois"), None);
        flac_com(
            &o.join("Outro").join("x.flac"),
            0.5,
            &[("TITLE", "X")],
            Some(jpeg(200, 200)),
        );
        std::fs::write(o.join("Disco").join("folder.jpg"), jpeg(150, 150)).unwrap();
        std::fs::write(o.join("Disco").join("lista.m3u8"), "01.flac\n02.flac\n").unwrap();
        let mut op = Opcoes::new(formatos::resolver("opus").unwrap());
        op.replaygain = true;
        let aj = Ajustes {
            tarefas: 3,
            capa_de_pasta: true,
            playlists: true,
            orfaos: Orfaos::Listar,
            ..Ajustes::default()
        };
        let arquivos = plano::arquivos(&o, formatos::EXTENSOES_ORIGEM, true, Some(&s));
        assert_eq!(arquivos.len(), 3);
        let (pares, _) = plano::pares(&o, &s, &arquivos, "opus");
        let avisos = AtomicUsize::new(0);
        let avisar = |a: Aviso<'_>| {
            if matches!(a, Aviso::Terminou { .. }) {
                avisos.fetch_add(1, Ordering::Relaxed);
            }
        };
        let c = AtomicBool::new(false);
        let r = rodar(&pares, &op, &aj, &o, &s, &c, &avisar);
        assert_eq!(
            (r.ok, r.falhas, r.pulados),
            (3, 0, 0),
            "{:?}",
            r.resultados.iter().map(|x| &x.mensagem).collect::<Vec<_>>()
        );
        assert_eq!(avisos.load(Ordering::Relaxed), 3);
        assert_eq!(
            (r.faixas_replaygain, r.albuns_replaygain),
            (3, 1),
            "Outro não tem álbum"
        );
        assert_eq!(r.capas, 2);
        assert!(s.join("Disco").join("cover.jpg").exists() && s.join("Outro").join("cover.jpg").exists());
        let pl = r.playlists.clone().unwrap();
        assert_eq!((pl.gravadas, pl.entradas), (1, 2));
        assert_eq!(
            std::fs::read_to_string(s.join("Disco").join("lista.m3u8")).unwrap(),
            "01.opus\n02.opus\n"
        );
        let g1 = sonoridade::ler_gravada(&s.join("Disco").join("01.opus")).unwrap();
        let g2 = sonoridade::ler_gravada(&s.join("Disco").join("02.opus")).unwrap();
        assert!(
            g1.valor_album.is_some() && g1.valor_album == g2.valor_album,
            "mesmo ganho de álbum"
        );
        assert!(r.orfaos.is_empty());

        // a origem de uma faixa some: órfã listada, depois apagada com a pasta vazia
        std::fs::remove_dir_all(o.join("Outro")).unwrap();
        let arquivos = plano::arquivos(&o, formatos::EXTENSOES_ORIGEM, true, Some(&s));
        let (pares, _) = plano::pares(&o, &s, &arquivos, "opus");
        let r = rodar(&pares, &op, &aj, &o, &s, &c, &|_| {});
        assert_eq!((r.ok, r.pulados), (0, 2));
        assert_eq!(
            r.orfaos,
            vec![(o.join("Outro").join("x.flac"), s.join("Outro").join("x.opus"))]
        );
        let simulado = simular(&pares, &op, &s);
        assert!(simulado.iter().all(|i| i.acao == plano::Acao::Pular));
        let aj = Ajustes {
            orfaos: Orfaos::Apagar,
            ..aj
        };
        let r = rodar(&pares, &op, &aj, &o, &s, &c, &|_| {});
        assert_eq!(r.apagados, 1);
        assert!(!s.join("Outro").join("x.opus").exists());
        assert!(
            s.join("Outro").join("cover.jpg").exists(),
            "a capa não é do registro: a pasta fica"
        );
        let r = rodar(&pares, &op, &aj, &o, &s, &c, &|_| {});
        assert!(r.orfaos.is_empty(), "esquecido no registro");
    }

    #[test]
    fn cancelado_no_inicio_nao_converte_nada() {
        let t = Tmp::new("lote-cancelar");
        let (o, s) = (t.0.join("o"), t.0.join("s"));
        flac_com(&o.join("a.flac"), 0.5, &[], None);
        let pares = vec![(o.join("a.flac"), s.join("a.opus"))];
        let c = AtomicBool::new(true);
        let op = Opcoes::new(formatos::resolver("opus").unwrap());
        let r = rodar(&pares, &op, &Ajustes::default(), &o, &s, &c, &|_| {});
        assert!(r.cancelado && r.cancelados == 1 && !s.join("a.opus").exists());
    }

    #[test]
    fn pastas_vazias_sem_sair_da_raiz() {
        let t = Tmp::new("lote-vazias");
        let p = t.0.join("a").join("b").join("c");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(t.0.join("a").join("fica.txt"), b"x").unwrap();
        assert_eq!(remover_pastas_vazias([p.as_path()].into_iter(), &t.0), 2);
        assert!(t.0.join("a").exists() && !t.0.join("a").join("b").exists());
        let q = t.0.join("vazia");
        std::fs::create_dir_all(&q).unwrap();
        assert_eq!(
            remover_pastas_vazias([t.0.as_path()].into_iter(), &t.0),
            0,
            "a raiz nunca"
        );
    }
}
