//! Repetidas: ficar com uma versão da música e mandar as outras para a lixeira do app, de um jeito que
//! volta inteiro ([`Motor::devolver_repetidas`]): os arquivos no lugar, a nota, o "amei", as contagens e as
//! playlists. E os grupos que a pessoa disse que não são repetidas (`repetidas.json`, na pasta de dados).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use core_pipeline::curadoria;
use core_store::retiradas::Retirada;
use tracing::{info, warn};

use crate::{Erro, Motor, Res};

/// O que [`Motor::ficar_com_uma`] fez, com o que é preciso para desfazer.
#[derive(Debug, Clone)]
pub struct Tirada {
    pub fica: PathBuf,
    pub saem: Vec<PathBuf>,
    movidos: curadoria::Movidos,
    banco: Retirada,
    /// a avaliação que a que ficou tinha antes, quando mudou
    nota_antes: Option<u32>,
    amada_nova: bool,
}

fn caminho(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

impl Motor {
    /// Fica com `fica` e manda as outras versões da mesma música para a lixeira. A nota e o "amei" passam
    /// para a que ficou (`nota`: a nova e a de antes, se muda) e as playlists apontam para ela. A que fica é
    /// conferida inteira antes: se não abrir, nada sai. Se algo falhar no meio, tudo volta. Os Opus dos
    /// prontos só saem com [`Motor::confirmar_repetidas`]. Bloqueia; chame de uma thread de trabalho.
    pub fn ficar_com_uma(
        &self,
        fica: &Path,
        saem: &[PathBuf],
        nota: Option<(u32, u32)>,
        amada_nova: bool,
        cancelar: &AtomicBool,
    ) -> Res<Tirada> {
        if saem.iter().any(|s| core_pipeline::arquivos::mesmo_lugar(s, fica)) {
            return Err(Erro::Arquivo("as duas versões são o mesmo arquivo".into()));
        }
        let c = core_pipeline::verificar::conferir(fica, cancelar);
        if !c.ok || !fica.is_file() {
            return Err(Erro::Arquivo(i18n::trf!(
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
                .ok_or_else(|| Erro::Arquivo(i18n::tr!("o arquivo está fora das pastas da coleção").into()))?;
            por_raiz.entry(r.clone()).or_default().push(s.clone());
        }
        // a varredura não pode ver os arquivos no meio do caminho
        let _so_uma = self
            .0
            .varrendo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let nomes: Vec<String> = saem.iter().map(|s| caminho(s)).collect();
        let mut t = Tirada {
            fica: fica.to_path_buf(),
            saem: saem.to_vec(),
            movidos: Vec::new(),
            banco: self.banco().retirar_faixas(&caminho(fica), &nomes)?,
            nota_antes: None,
            amada_nova: false,
        };
        let sem_esteira = cfg.esteira.colecao.as_os_str().is_empty() && cfg.esteira.prontos.as_os_str().is_empty();
        let feito = (|| -> Res<()> {
            for (raiz, v) in &por_raiz {
                // sem a esteira montada, a lixeira fica ao lado da pasta de músicas
                let lixeira = if sem_esteira {
                    curadoria::raiz_lixeira(None, raiz)
                } else {
                    self.lixeira()
                };
                curadoria::mandar_para_lixeira(v, raiz, &lixeira, jiff::Timestamp::now(), &mut t.movidos)?;
            }
            let ficou = [caminho(fica)];
            if let Some((nova, antes)) = nota {
                t.nota_antes = Some(antes);
                self.avaliar(&ficou, nova)?;
            }
            if amada_nova {
                self.amar(&ficou, true)?;
                t.amada_nova = true;
            }
            Ok(())
        })();
        if let Err(e) = feito {
            if let Err(volta) = self.devolver_tirada(&t) {
                warn!(erro = %volta, "repetidas: não deu para voltar atrás");
            }
            return Err(e);
        }
        info!("repetidas: {} arquivo(s) para a lixeira", saem.len());
        Ok(t)
    }

    /// Desfaz [`Motor::ficar_com_uma`]: os arquivos voltam ao lugar, com a nota, o "amei", as contagens e as
    /// playlists de antes. Um arquivo que não puder voltar (há outro no lugar) fica na lixeira, e o erro diz.
    pub fn devolver_repetidas(&self, t: &Tirada) -> Res<()> {
        let _so_uma = self
            .0
            .varrendo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.devolver_tirada(t)?;
        self.devolver_aos_prontos(&t.saem);
        info!("repetidas: {} arquivo(s) de volta da lixeira", t.saem.len());
        Ok(())
    }

    /// Quem chama segura a trava da varredura.
    fn devolver_tirada(&self, t: &Tirada) -> Res<()> {
        let falhas = curadoria::devolver(&t.movidos);
        self.banco().devolver_faixas(&t.banco)?;
        let ficou = [caminho(&t.fica)];
        if let Some(n) = t.nota_antes {
            self.avaliar(&ficou, n)?;
        }
        if t.amada_nova {
            self.amar(&ficou, false)?;
        }
        match falhas.first() {
            None => Ok(()),
            Some((p, e)) => Err(Erro::Arquivo(i18n::trf!(
                "{a0} continua na lixeira do app: {e}",
                a0 = p.display(),
                e = e
            ))),
        }
    }

    /// O prazo do "Desfazer" à vista passou: os Opus das que saíram podem deixar os prontos (e os aparelhos).
    /// Desfazer depois disto ainda os traz de volta.
    pub fn confirmar_repetidas(&self, sairam: &[PathBuf]) {
        if !sairam.is_empty() {
            self.tirar_dos_prontos(sairam);
        }
    }

    // ------------------------------------------------------------------ "não são repetidas"

    fn arquivo_ignoradas(&self) -> PathBuf {
        self.locais().dados.join("repetidas.json")
    }

    /// Os grupos que a pessoa disse que não são repetidas, cada um com os caminhos das faixas.
    pub fn repetidas_ignoradas(&self) -> Vec<BTreeSet<String>> {
        std::fs::read(self.arquivo_ignoradas())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Muda os grupos ignorados; se não der para ler os de antes, nada é gravado.
    pub fn mudar_repetidas_ignoradas(&self, f: impl FnOnce(&mut Vec<BTreeSet<String>>)) -> Res<()> {
        let mut v = core_library::guardado::ler_para_mudar(&self.arquivo_ignoradas())?;
        f(&mut v);
        self.gravar_repetidas_ignoradas(&v)
    }

    fn gravar_repetidas_ignoradas(&self, v: &[BTreeSet<String>]) -> Res<()> {
        let destino = self.arquivo_ignoradas();
        let novo = destino.with_extension("json.novo");
        std::fs::write(&novo, serde_json::to_vec(v).map_err(|e| Erro::Arquivo(e.to_string()))?)?;
        std::fs::rename(&novo, &destino)?;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn wav() -> Vec<u8> {
        let mut v =
            b"RIFF\x24\x04\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x44\xac\0\0\x88\x58\x01\0\x02\0\x10\0data\0\x04\0\0"
                .to_vec();
        v.extend([0u8; 1024]);
        v
    }

    struct Amb {
        dir: PathBuf,
        musica: PathBuf,
        m: Option<Motor>,
    }

    impl Amb {
        fn new(nome: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("motor-rep-{nome}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let m = Motor::abrir(crate::Locais::em(&dir.join("dados"))).unwrap();
            let musica = dir.join("musica");
            m.mudar_config(|c| c.biblioteca.pastas = vec![musica.clone()]).unwrap();
            Amb {
                dir,
                musica,
                m: Some(m),
            }
        }
        fn m(&self) -> &Motor {
            self.m.as_ref().unwrap()
        }
        fn por(&self, rel: &str) -> PathBuf {
            let p = self.musica.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, wav()).unwrap();
            p
        }
    }

    impl Drop for Amb {
        fn drop(&mut self) {
            self.m = None;
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    static NAO: AtomicBool = AtomicBool::new(false);

    #[test]
    fn guarda_as_outras_e_nao_tira_se_a_que_fica_esta_ruim() {
        let a = Amb::new("guarda");
        let (boa, outra, ruim) = (a.por("a.wav"), a.por("b.wav"), a.por("c.flac"));
        std::fs::write(&ruim, b"nada").unwrap();
        let sai = std::slice::from_ref(&outra);
        assert!(a.m().ficar_com_uma(&ruim, sai, None, false, &NAO).is_err());
        assert!(
            a.m()
                .ficar_com_uma(&boa, std::slice::from_ref(&boa), None, false, &NAO)
                .is_err()
        );
        assert!(boa.exists() && outra.exists());
        a.m().ficar_com_uma(&boa, sai, None, false, &NAO).unwrap();
        assert!(boa.exists() && !outra.exists());
        assert!(a.dir.join(curadoria::LIXEIRA).is_dir(), "nada é apagado de vez");
    }

    #[test]
    fn desfazer_devolve_arquivos_nota_amei_e_playlists() {
        let a = Amb::new("desfaz");
        let (fica, b, c) = (a.por("A/1.wav"), a.por("B/1.wav"), a.por("B/2.wav"));
        std::fs::write(a.musica.join("B").join("cover.jpg"), b"x").unwrap();
        let m = a.m();
        m.indexar().unwrap();
        let t = |p: &Path| caminho(p);
        m.avaliar(&[t(&fica)], 1).unwrap();
        m.avaliar(&[t(&b)], 5).unwrap();
        m.amar(&[t(&c)], true).unwrap();
        let lista = vec![t(&c), t(&b)];
        let pl = m
            .com_banco(|x| {
                let id = x.criar_playlist("p", None, "")?;
                x.definir_faixas_da_playlist(id, &lista)?;
                Ok(id)
            })
            .unwrap();
        let avaliacoes = || m.com_banco(|x| x.avaliacoes()).unwrap();
        let antes = avaliacoes();
        let ids = |m: &Motor| {
            let mut v: Vec<(i64, String)> = m
                .colecao()
                .unwrap()
                .faixas
                .iter()
                .map(|f| (f.id, f.caminho.clone()))
                .collect();
            v.sort();
            v
        };
        let ids_antes = ids(m);

        // uma de cada vez, e desfeitas fora de ordem
        let t1 = m
            .ficar_com_uma(&fica, std::slice::from_ref(&b), Some((5, 1)), false, &NAO)
            .unwrap();
        let t2 = m
            .ficar_com_uma(&fica, std::slice::from_ref(&c), None, true, &NAO)
            .unwrap();
        assert!(!a.musica.join("B").exists());
        assert_eq!(ids(m).len(), 1, "a coleção já sabe, sem varrer");
        assert_eq!(avaliacoes()[0].nota, 5);
        assert!(avaliacoes()[0].amada);
        assert_eq!(m.com_banco(|x| x.faixas_da_playlist(pl)).unwrap(), [t(&fica)]);
        m.indexar().unwrap(); // uma varredura no meio não estraga o desfazer

        m.devolver_repetidas(&t1).unwrap();
        m.devolver_repetidas(&t2).unwrap();
        assert!(b.exists() && c.exists() && a.musica.join("B").join("cover.jpg").exists());
        assert_eq!(avaliacoes(), antes);
        assert_eq!(ids(m), ids_antes);
        let mut agora = m.com_banco(|x| x.faixas_da_playlist(pl)).unwrap();
        agora.sort();
        assert_eq!(agora, [t(&b), t(&c)]);
        let r = m.indexar().unwrap();
        assert_eq!((r[0].1.novos, r[0].1.removidos, r[0].1.alterados), (0, 0, 0));
        assert_eq!(ids(m), ids_antes);
    }

    #[test]
    fn as_ignoradas_ficam_guardadas() {
        let a = Amb::new("ignoradas");
        assert!(a.m().repetidas_ignoradas().is_empty());
        let g = BTreeSet::from(["x".to_owned(), "y".to_owned()]);
        a.m().mudar_repetidas_ignoradas(|v| v.push(g.clone())).unwrap();
        assert_eq!(a.m().repetidas_ignoradas(), [g]);
        // o arquivo existe e não abre: nada é gravado por cima
        let arq = a.m().arquivo_ignoradas();
        std::fs::remove_file(&arq).unwrap();
        std::fs::create_dir(&arq).unwrap();
        assert!(a.m().mudar_repetidas_ignoradas(Vec::clear).is_err());
        assert!(a.m().mexer_salvos(|_| ()).is_ok());
        let salvos = a.m().locais().dados.join("salvos.json");
        std::fs::remove_file(&salvos).unwrap();
        std::fs::create_dir(&salvos).unwrap();
        assert!(a.m().mexer_salvos(|_| ()).is_err());
    }
}
