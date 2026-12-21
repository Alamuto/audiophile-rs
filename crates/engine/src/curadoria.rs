//! A curadoria dentro do motor (R4.7): a rodada periódica (remoção propagada, `biblioteca.json`,
//! estatísticas do PC, playlists com o celular, limpeza diária das lixeiras), apagar álbum para a lixeira
//! e manter o PC acordado enquanto a esteira trabalha.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use core_pipeline::curadoria::{self, biblioteca, estatisticas, playlists, remocao};
use serde::Serialize;
use tracing::{info, warn};

use crate::{Motor, Res};

/// Faixas por "apagar álbum"; mais que isso, pelo Explorer.
pub const MAX_APAGAR: usize = 300;

/// O que o motor lembra entre as rodadas.
#[derive(Default)]
pub struct Estado {
    propagador: Option<remocao::Propagador>,
    ultima_limpeza: i64,
    /// A última rodada (para o diagnóstico e a tela).
    pub ultima: Option<Rodada>,
    acordado: Acordado,
}

/// Uma rodada da curadoria.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Rodada {
    pub quando: i64,
    pub remocao: Option<remocao::Relatorio>,
    pub biblioteca_gravada: bool,
    pub estatisticas_gravadas: bool,
    pub playlists: Option<playlists::Relatorio>,
    pub limpos: usize,
    pub erros: Vec<String>,
}

fn agora_s() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn primeiro(s: &str) -> Option<String> {
    core_library::delimitado::de_delimitado(s).into_iter().next()
}

impl Motor {
    /// A pasta que vem do celular (a configurada, ou `<pai dos prontos>/do-celular` se existir, ou a
    /// `do-celular` dos dados do app, onde o canal dos aparelhos grava, R5).
    pub fn do_celular(&self) -> Option<PathBuf> {
        let e = self.config().esteira;
        if !e.do_celular.as_os_str().is_empty() {
            return Some(e.do_celular);
        }
        let p = e.prontos.parent().map(|p| p.join("do-celular"));
        if let Some(p) = p.filter(|p| p.is_dir()) {
            return Some(p);
        }
        let p = self.locais().dados.join("do-celular");
        p.is_dir().then_some(p)
    }

    /// Onde gravar o que chega de um aparelho pelo canal: a pasta que vem do celular, se já existe; se
    /// não, a `do-celular` dos dados do app (fora da coleção e dos prontos).
    pub fn do_celular_para_gravar(&self) -> PathBuf {
        self.do_celular()
            .unwrap_or_else(|| self.locais().dados.join("do-celular"))
    }

    /// A lixeira da curadoria.
    pub fn lixeira(&self) -> PathBuf {
        let e = self.config().esteira;
        let prontos = Some(e.prontos.as_path()).filter(|p| !p.as_os_str().is_empty());
        curadoria::raiz_lixeira(prontos, &e.colecao)
    }

    /// Uma rodada da curadoria. `confirmar`: tira as travas da remoção propagada (o usuário confirmou).
    pub fn curar(&self, confirmar: bool) -> Res<Rodada> {
        let c = self.config();
        let e = &c.esteira;
        let mut r = Rodada {
            quando: agora_s(),
            ..Default::default()
        };
        if e.colecao.as_os_str().is_empty() {
            return Ok(r);
        }
        let colecao = e.colecao.clone();
        let lixeira = self.lixeira();
        let prontos = Some(e.prontos.clone()).filter(|p| !p.as_os_str().is_empty());
        if let Some(prontos) = &prontos {
            if e.remocao_propagada || confirmar {
                let rel = {
                    let mut g = self.0.curadoria.lock().unwrap();
                    let p = g.propagador.get_or_insert_with(remocao::Propagador::new);
                    p.rodar(&colecao, prontos, &lixeira, confirmar, r.quando as f64)
                };
                if rel.retidos > 0 {
                    self.avisar(core_model::Event::Notice {
                        title: "Remoção pendente".into(),
                        message: rel.bloqueio.clone(),
                        warn: true,
                    });
                }
                if !rel.removidos.is_empty() {
                    info!(
                        "curadoria: {} arquivo(s) tirados dos prontos (a origem foi apagada)",
                        rel.removidos.len()
                    );
                }
                r.remocao = Some(rel);
            }
            let faixas = self.com_banco(|b| b.faixas_sob(&colecao.to_string_lossy()))?;
            if e.biblioteca_json {
                let entradas: Vec<biblioteca::Entrada> = faixas
                    .iter()
                    .filter_map(|f| {
                        let caminho = Path::new(&f.caminho);
                        Some(biblioteca::Entrada {
                            rel: caminho.strip_prefix(&colecao).ok()?.to_path_buf(),
                            artista: primeiro(&f.artistas_album)
                                .or_else(|| primeiro(&f.artistas))
                                .unwrap_or_default(),
                            album: f.album.clone(),
                            ext: core_pipeline::arquivos::extensao(caminho),
                            bits: Some(f.bits).filter(|b| *b > 0),
                            taxa: Some(f.taxa).filter(|t| *t > 0),
                        })
                    })
                    .collect();
                match biblioteca::gravar(&entradas, prontos, jiff::Timestamp::now()) {
                    Ok(g) => r.biblioteca_gravada = g,
                    Err(err) => r.erros.push(format!("biblioteca.json: {err}")),
                }
            }
            if e.estatisticas_pc {
                let linhas = self.com_banco(|b| b.linhas_colecao())?;
                let tocadas: Vec<estatisticas::Tocada> = linhas
                    .into_iter()
                    .filter(|l| l.tocada_vezes > 0 || l.amada)
                    .map(|l| estatisticas::Tocada {
                        caminho: PathBuf::from(&l.caminho),
                        artista: primeiro(&l.artistas)
                            .or_else(|| primeiro(&l.artistas_album))
                            .unwrap_or_default(),
                        album: l.album,
                        titulo: l.titulo,
                        duracao_ms: l.duracao_ms,
                        vezes: u64::from(l.tocada_vezes),
                        ultima: l.tocada_em,
                        amei: l.amada,
                    })
                    .collect();
                let dados = estatisticas::do_pc(&tocadas, &colecao, prontos);
                match estatisticas::gravar_pc(prontos, &dados, jiff::Timestamp::now()) {
                    Ok(g) => r.estatisticas_gravadas = g,
                    Err(err) => r.erros.push(format!("estatisticas-pc.json: {err}")),
                }
            }
            if e.playlists_celular {
                r.playlists = Some(self.playlists_com_o_celular(&colecao, prontos)?);
            }
        }
        // limpeza das lixeiras, uma vez por dia
        let limpar = {
            let mut g = self.0.curadoria.lock().unwrap();
            let sim = r.quando - g.ultima_limpeza >= 86_400;
            if sim {
                g.ultima_limpeza = r.quando;
            }
            sim
        };
        if limpar {
            let hoje = jiff::Timestamp::now();
            r.limpos = curadoria::limpar_antigos(&lixeira, curadoria::DIAS, hoje)
                + curadoria::limpar_antigos(
                    &colecao.join(core_pipeline::organizar::SUBSTITUIDOS),
                    curadoria::DIAS,
                    hoje,
                );
        }
        for err in r.erros.iter().take(5) {
            warn!("curadoria: {err}");
        }
        self.0.curadoria.lock().unwrap().ultima = Some(r.clone());
        Ok(r)
    }

    /// Uma rodada da ponte de playlists; as que voltam do celular sem arquivo de origem entram no app.
    fn playlists_com_o_celular(&self, colecao: &Path, prontos: &Path) -> Res<playlists::Relatorio> {
        let do_app: Vec<(i64, playlists::ListaDoApp)> = self.com_banco(|b| {
            let mut v = Vec::new();
            for p in b.playlists()?.into_iter().filter(|p| p.regras.is_empty()) {
                let faixas = b.faixas_da_playlist(p.id)?.into_iter().map(PathBuf::from).collect();
                v.push((p.id, playlists::ListaDoApp { nome: p.nome, faixas }));
            }
            Ok(v)
        })?;
        let ponte = playlists::Ponte {
            colecao: colecao.to_path_buf(),
            prontos: prontos.to_path_buf(),
            estado: self.locais().dados.join(playlists::ESTADO),
            celular: self.do_celular().map(|d| d.join("playlists")),
        };
        let listas: Vec<playlists::ListaDoApp> = do_app.iter().map(|(_, l)| l.clone()).collect();
        let r = ponte.sincronizar(&listas);
        if !r.para_o_app.is_empty() {
            self.com_banco(|b| {
                for l in &r.para_o_app {
                    let caminhos: Vec<String> = l.faixas.iter().map(|f| f.to_string_lossy().into_owned()).collect();
                    let id = match do_app.iter().find(|(_, a)| a.nome == l.nome) {
                        Some((id, _)) => *id,
                        None => b.criar_playlist(&l.nome, None, "")?,
                    };
                    b.definir_faixas_da_playlist(id, &caminhos)?;
                }
                Ok(())
            })?;
            self.avisar(core_model::Event::Notice {
                title: "Playlists".into(),
                message: format!("{} playlist(s) do celular atualizada(s) no PC", r.para_o_app.len()),
                warn: false,
            });
        }
        if !r.importadas.is_empty() {
            info!(
                "curadoria: playlists do celular aplicadas no PC: {}",
                r.importadas.join(", ")
            );
        }
        Ok(r)
    }

    /// Faixas que saíram da coleção de propósito (apagadas ou trocadas por versão melhor): os Opus delas
    /// saem dos prontos já na próxima rodada, que roda agora, sem a carência de quem só sumiu; na próxima
    /// sincronização saem dos aparelhos.
    pub(crate) fn tirar_dos_prontos(&self, faixas: &[PathBuf]) {
        self.0
            .curadoria
            .lock()
            .unwrap()
            .propagador
            .get_or_insert_with(remocao::Propagador::new)
            .autorizar(faixas);
        self.esteira(crate::esteira::Comando::Curar(false));
    }

    /// Apaga um álbum: as faixas vão para a lixeira (30 dias), nada sai de vez; a remoção propagada tira
    /// os Opus dos prontos logo em seguida. Devolve onde ficou.
    pub fn apagar_album(&self, faixas: &[PathBuf]) -> Res<PathBuf> {
        if faixas.len() > MAX_APAGAR {
            return Err(crate::Erro::Arquivo(
                "muitas faixas de uma vez; apague pelo Explorer".into(),
            ));
        }
        let c = self.config();
        if c.esteira.colecao.as_os_str().is_empty() {
            return Err(crate::Erro::Arquivo("escolha a coleção da esteira primeiro".into()));
        }
        match curadoria::apagar_para_lixeira(faixas, &c.esteira.colecao, &self.lixeira(), jiff::Timestamp::now())? {
            Some(p) => {
                info!("curadoria: álbum apagado ({} faixa(s)) → {}", faixas.len(), p.display());
                // o usuário apagou: os Opus saem dos prontos já nesta rodada (sem a carência de quem só sumiu)
                // e, na próxima sincronização, dos aparelhos, sem esperar os 10 minutos da curadoria
                self.tirar_dos_prontos(faixas);
                Ok(p)
            }
            None => Err(crate::Erro::Arquivo(
                "os arquivos do álbum não existem mais (ou não são da coleção)".into(),
            )),
        }
    }

    /// Fica com `fica` e manda as outras versões da mesma música para a lixeira. A nota e o "amei" delas
    /// passam para a que ficou; as playlists são religadas na próxima varredura. A que fica é conferida
    /// inteira antes: se não abrir, nada sai. Bloqueia; chame de uma thread de trabalho.
    pub fn ficar_com_uma(
        &self,
        fica: &Path,
        saem: &[PathBuf],
        nota: u32,
        amada: bool,
        cancelar: &std::sync::atomic::AtomicBool,
    ) -> Res<usize> {
        if saem.iter().any(|s| core_pipeline::arquivos::mesmo_lugar(s, fica)) {
            return Err(crate::Erro::Arquivo("as duas versões são o mesmo arquivo".into()));
        }
        let c = core_pipeline::verificar::conferir(fica, cancelar);
        if !c.ok || !fica.is_file() {
            return Err(crate::Erro::Arquivo(i18n::trf!(
                "a versão que ficaria está danificada: {a0}",
                a0 = c.problema
            )));
        }
        let cfg = self.config();
        let mut raizes = cfg.biblioteca.pastas.clone();
        if !cfg.esteira.colecao.as_os_str().is_empty() {
            raizes.push(cfg.esteira.colecao.clone());
        }
        // a raiz mais funda que contém cada arquivo
        raizes.sort_by_key(|r| std::cmp::Reverse(r.as_os_str().len()));
        let mut por_raiz: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
        for s in saem.iter().filter(|s| s.is_file()) {
            let r = raizes
                .iter()
                .find(|r| core_pipeline::arquivos::dentro_de(s, r))
                .ok_or_else(|| crate::Erro::Arquivo(i18n::tr!("o arquivo está fora das pastas da coleção").into()))?;
            por_raiz.entry(r.clone()).or_default().push(s.clone());
        }
        // antes de tirar: se algo falhar no meio, a avaliação já está salva
        let ficou = [fica.to_string_lossy().into_owned()];
        if nota > 0 {
            self.avaliar(&ficou, nota)?;
        }
        if amada {
            self.amar(&ficou, true)?;
        }
        let mut n = 0;
        let sem_esteira = cfg.esteira.colecao.as_os_str().is_empty() && cfg.esteira.prontos.as_os_str().is_empty();
        for (raiz, v) in por_raiz {
            // sem a esteira montada, a lixeira fica ao lado da pasta de músicas
            let lixeira = if sem_esteira {
                curadoria::raiz_lixeira(None, &raiz)
            } else {
                self.lixeira()
            };
            if curadoria::apagar_para_lixeira(&v, &raiz, &lixeira, jiff::Timestamp::now())?.is_some() {
                n += v.len();
                self.tirar_dos_prontos(&v);
            }
        }
        info!("repetidas: {n} arquivo(s) para a lixeira");
        Ok(n)
    }

    /// Liga ou desliga o "PC acordado" conforme haja trabalho. Chamar sempre da mesma linha de execução
    /// (o Windows guarda o pedido por linha).
    pub(crate) fn manter_acordado(&self, ocupado: bool) -> bool {
        let ligado = ocupado && self.config().esteira.manter_acordado;
        let mut g = self.0.curadoria.lock().unwrap();
        g.acordado.atualizar(ligado)
    }

    /// O "PC acordado" está pedido agora.
    pub fn acordado(&self) -> bool {
        self.0.curadoria.lock().unwrap().acordado.ativo
    }

    /// A última rodada da curadoria.
    pub fn curadoria_ultima(&self) -> Option<Rodada> {
        self.0.curadoria.lock().unwrap().ultima.clone()
    }
}

/// O pedido ao Windows para não suspender (`SetThreadExecutionState`). A tela pode apagar; só o sono do
/// sistema é adiado. Em outros sistemas não faz nada.
#[derive(Default)]
pub(crate) struct Acordado {
    ativo: bool,
}

impl Acordado {
    pub(crate) fn atualizar(&mut self, ocupado: bool) -> bool {
        if ocupado == self.ativo {
            return self.ativo;
        }
        if pedir_ao_sistema(ocupado) {
            self.ativo = ocupado;
        }
        self.ativo
    }
}

#[cfg(windows)]
fn pedir_ao_sistema(ocupado: bool) -> bool {
    use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
    let f = if ocupado {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    // SAFETY: só muda o estado de energia pedido por esta linha de execução.
    unsafe { SetThreadExecutionState(f) != 0 }
}

#[cfg(not(windows))]
fn pedir_ao_sistema(_: bool) -> bool {
    false
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acordado_so_chama_o_sistema_quando_muda() {
        let mut a = Acordado::default();
        let esperado = cfg!(windows);
        assert_eq!(a.atualizar(true), esperado);
        assert_eq!(a.atualizar(true), esperado);
        assert!(!a.atualizar(false));
    }

    #[test]
    fn ficar_com_uma_guarda_as_outras_e_nao_tira_se_a_que_fica_esta_ruim() {
        let dir = std::env::temp_dir().join(format!("motor-rep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let m = Motor::abrir(crate::Locais::em(&dir.join("dados"))).unwrap();
        let musica = dir.join("musica");
        std::fs::create_dir_all(&musica).unwrap();
        let (boa, outra, ruim) = (musica.join("a.wav"), musica.join("b.wav"), musica.join("c.flac"));
        let mut wav =
            b"RIFF\x24\x04\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x44\xac\0\0\x88\x58\x01\0\x02\0\x10\0data\0\x04\0\0"
                .to_vec();
        wav.extend([0u8; 1024]);
        std::fs::write(&boa, &wav).unwrap();
        std::fs::write(&outra, &wav).unwrap();
        std::fs::write(&ruim, b"nada").unwrap();
        m.mudar_config(|c| c.biblioteca.pastas = vec![musica.clone()]).unwrap();
        let nao = std::sync::atomic::AtomicBool::new(false);
        assert!(
            m.ficar_com_uma(&ruim, std::slice::from_ref(&outra), 0, false, &nao)
                .is_err()
        );
        assert!(
            m.ficar_com_uma(&boa, std::slice::from_ref(&boa), 0, false, &nao)
                .is_err()
        );
        assert!(boa.exists() && outra.exists());
        assert_eq!(
            m.ficar_com_uma(&boa, std::slice::from_ref(&outra), 0, false, &nao)
                .unwrap(),
            1
        );
        assert!(boa.exists() && !outra.exists());
        assert!(dir.join(curadoria::LIXEIRA).is_dir(), "nada é apagado de vez");
        drop(m);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rodada_grava_biblioteca_e_apaga_para_a_lixeira() {
        let dir = std::env::temp_dir().join(format!("motor-cur-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let m = Motor::abrir(crate::Locais::em(&dir.join("dados"))).unwrap();
        let (colecao, prontos) = (dir.join("flacs"), dir.join("Prontos"));
        let faixa = colecao.join("Banda").join("Disco").join("01.flac");
        std::fs::create_dir_all(faixa.parent().unwrap()).unwrap();
        std::fs::write(&faixa, b"x").unwrap();
        std::fs::create_dir_all(&prontos).unwrap();
        m.mudar_config(|c| {
            c.esteira.colecao = colecao.clone();
            c.esteira.prontos = prontos.clone();
        })
        .unwrap();
        let r = m.curar(false).unwrap();
        assert!(r.biblioteca_gravada, "{r:?}");
        assert!(prontos.join(curadoria::AUDIOFILO).join(biblioteca::NOME).exists());
        assert!(r.remocao.is_some_and(|x| x.removidos.is_empty()));
        assert!(m.curadoria_ultima().is_some());
        let para = m.apagar_album(std::slice::from_ref(&faixa)).unwrap();
        assert!(para.starts_with(dir.join(curadoria::LIXEIRA)) && !faixa.exists());
        assert!(m.apagar_album(&[faixa]).is_err());
        drop(m);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
