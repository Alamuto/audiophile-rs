//! Remoção propagada (porte do `RemovalPropagator`): um álbum apagado da coleção faz o Opus sair dos
//! prontos (e, pelo Syncthing, do celular). Só sai o que está no registro de conversões, e vai para a
//! lixeira, não para o nada.
//!
//! Travas: coleção inacessível (disco desligado) não remove nada; a origem precisa continuar sumida
//! depois de [`CARENCIA_S`]; muita coisa de uma vez espera confirmação.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::mover;
use crate::arquivos::chave;
use crate::conversao::lote::{orfaos, remover_pastas_vazias};
use crate::conversao::manifesto::Manifesto;
use crate::substituir::carimbo;

/// Segundos que a origem precisa continuar sumida (uma pasta sendo movida volta antes disso).
pub const CARENCIA_S: f64 = 120.0;
/// Arquivos por rodada; mais que isso espera confirmação.
pub const MAX_AUTOMATICO: usize = 200;

/// O que uma rodada fez.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Relatorio {
    /// Caminhos relativos aos prontos.
    pub removidos: Vec<PathBuf>,
    /// Órfãos vistos pela primeira vez (esperam a próxima rodada).
    pub esperando: usize,
    /// Muitos de uma vez: esperam confirmação.
    pub retidos: usize,
    /// Por que nada foi feito.
    pub bloqueio: String,
    pub erros: Vec<String>,
}

impl Relatorio {
    /// As pastas (relativas aos prontos) de onde algo saiu.
    pub fn pastas(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = self
            .removidos
            .iter()
            .map(|r| r.parent().map(Path::to_path_buf).unwrap_or_default())
            .collect();
        v.sort();
        v.dedup();
        v
    }
}

fn acessivel(colecao: &Path) -> bool {
    std::fs::read_dir(colecao).is_ok_and(|mut l| l.next().is_some())
}

/// Pasta de álbum sem nenhum áudio: tira a capa e as letras que sobraram (cópias feitas pelo conversor),
/// para a pasta poder sumir.
fn tirar_sobras(pasta: &Path) {
    let Ok(lista) = std::fs::read_dir(pasta) else { return };
    let arquivos: Vec<PathBuf> = lista.flatten().map(|e| e.path()).collect();
    let ext = |p: &Path| crate::arquivos::extensao(p);
    if arquivos
        .iter()
        .any(|f| f.is_dir() || ["opus", "mp3", "m4a", "ogg", "flac"].contains(&ext(f).as_str()))
    {
        return;
    }
    for f in arquivos {
        if ["jpg", "jpeg", "png", "lrc"].contains(&ext(&f).as_str()) {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// Guarda entre rodadas quando cada órfão foi visto.
#[derive(Debug, Default)]
pub struct Propagador {
    visto: HashMap<String, f64>,
    /// Origens que o próprio usuário apagou: saem já na próxima rodada, sem carência nem a trava de
    /// quantidade (as outras travas continuam).
    autorizadas: std::collections::HashSet<String>,
    /// O que saiu a pedido do usuário nesta sessão: origem → (lugar nos prontos, lugar na lixeira), para o
    /// desfazer.
    saiu: HashMap<String, Vec<(PathBuf, PathBuf)>>,
    /// Quantos esperam confirmação (0: nada).
    pub pendentes: usize,
    pub max_automatico: usize,
}

impl Propagador {
    pub fn new() -> Self {
        Propagador {
            max_automatico: MAX_AUTOMATICO,
            ..Default::default()
        }
    }

    /// O usuário apagou estas faixas da coleção (pelo app): os Opus delas não esperam a carência.
    pub fn autorizar(&mut self, origens: &[PathBuf]) {
        self.autorizadas.extend(origens.iter().map(|o| chave(o)));
    }

    /// O usuário desfez: as origens voltaram à coleção. Tira a autorização e devolve aos prontos o que já
    /// tinha saído. Devolve quantos arquivos voltaram.
    pub fn devolver(&mut self, prontos: &Path, origens: &[PathBuf]) -> usize {
        let mut n = 0;
        let mut m = None;
        for o in origens {
            let k = chave(o);
            self.autorizadas.remove(&k);
            self.visto.remove(&k);
            for (d, guardado) in self.saiu.remove(&k).unwrap_or_default() {
                if d.exists() || !guardado.is_file() || mover(&guardado, &d).is_err() {
                    continue;
                }
                // só o áudio tem entrada no registro das conversões
                if crate::arquivos::extensao(&d) != "lrc" {
                    m.get_or_insert_with(|| Manifesto::abrir(prontos))
                        .registrar(o, &d, None);
                    n += 1;
                }
            }
        }
        if let Some(m) = m {
            m.gravar();
        }
        n
    }

    /// Uma rodada. `agora` em segundos; `confirmar` tira as travas de tempo e quantidade.
    pub fn rodar(&mut self, colecao: &Path, prontos: &Path, lixeira: &Path, confirmar: bool, agora: f64) -> Relatorio {
        let mut r = Relatorio::default();
        // vazia pode ser um disco desligado (o ponto de montagem fica); mas, se a pasta existe e o próprio
        // usuário apagou o que havia, as faixas dele ainda podem sair
        let so_do_usuario = !acessivel(colecao);
        if so_do_usuario && (self.autorizadas.is_empty() || !colecao.is_dir()) {
            r.bloqueio = "a coleção está inacessível (disco desligado?): nada foi removido".into();
            return r;
        }
        let m = Manifesto::abrir(prontos);
        if !m.aviso.is_empty() {
            r.bloqueio = m.aviso.clone();
            return r;
        }
        let mut achados = orfaos(&m, colecao, prontos);
        if so_do_usuario {
            achados.retain(|(o, _)| self.autorizadas.contains(&chave(o)));
        }
        let atuais: std::collections::HashSet<String> = achados.iter().map(|(o, _)| chave(o)).collect();
        self.visto.retain(|k, _| atuais.contains(k));
        let mut prontos_para = Vec::new();
        let mut do_usuario = 0;
        for (o, d) in achados {
            let primeiro = *self.visto.entry(chave(&o)).or_insert(agora);
            if self.autorizadas.contains(&chave(&o)) {
                do_usuario += 1;
                prontos_para.push((o, d));
            } else if confirmar || agora - primeiro >= CARENCIA_S {
                prontos_para.push((o, d));
            } else {
                r.esperando += 1;
            }
        }
        let total = m.entradas().len();
        let n = prontos_para.len() - do_usuario;
        if !confirmar && (n > self.max_automatico || (n > 20 && n as f64 > total as f64 * 0.25)) {
            r.retidos = n;
            self.pendentes = n;
            r.bloqueio =
                format!("{n} arquivo(s) dos prontos perderam a origem de uma vez; confirme para tirar do celular");
            return r;
        }
        self.pendentes = 0;
        let quando = jiff::Timestamp::from_second(agora as i64).unwrap_or_else(|_| jiff::Timestamp::now());
        let destino = crate::arquivos::livre(&lixeira.join(carimbo(quando)));
        let mut pais = Vec::new();
        for (o, d) in prontos_para {
            let Ok(rel) = d.strip_prefix(prontos).map(Path::to_path_buf) else {
                continue;
            };
            let junto = [d.clone(), d.with_extension("lrc")];
            let mut erro = None;
            let mut guardados = Vec::new();
            for f in junto.iter().filter(|f| f.exists()) {
                let rel_f = f.strip_prefix(prontos).unwrap_or(f);
                if let Err(e) = mover(f, &destino.join(rel_f)) {
                    erro = Some(e);
                    break;
                }
                guardados.push((f.clone(), destino.join(rel_f)));
            }
            if let Some(e) = erro {
                r.erros
                    .push(format!("{}: {e}", d.file_name().unwrap_or_default().to_string_lossy()));
                continue;
            }
            m.esquecer(&o);
            if let Some(p) = d.parent() {
                pais.push(p.to_path_buf());
            }
            self.visto.remove(&chave(&o));
            if self.autorizadas.remove(&chave(&o)) {
                self.saiu.insert(chave(&o), guardados);
            }
            r.removidos.push(rel);
        }
        if !r.removidos.is_empty() {
            pais.sort();
            pais.dedup();
            for p in &pais {
                tirar_sobras(p);
            }
            remover_pastas_vazias(pais.iter().map(PathBuf::as_path), prontos);
            m.gravar();
        }
        r.removidos.sort();
        r
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;

    struct Amb {
        _t: Tmp,
        colecao: PathBuf,
        prontos: PathBuf,
        lixeira: PathBuf,
        p: Propagador,
        agora: f64,
    }

    fn toca(p: &Path) -> PathBuf {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
        p.to_path_buf()
    }

    impl Amb {
        fn new(nome: &str) -> Self {
            let t = Tmp::new(nome);
            let (colecao, prontos) = (t.0.join("flacs"), t.0.join("Prontos"));
            let m = Manifesto::abrir(&prontos);
            for n in 1..=2 {
                let o = toca(&colecao.join("Art").join("Disco").join(format!("0{n}.flac")));
                let d = toca(&prontos.join("Art").join("Disco").join(format!("0{n}.opus")));
                m.registrar(&o, &d, None);
            }
            toca(&prontos.join("Art").join("Disco").join("01.lrc"));
            toca(&prontos.join("Art").join("Disco").join("cover.jpg"));
            let o = toca(&colecao.join("Fica").join("01.flac"));
            m.registrar(&o, &toca(&prontos.join("Fica").join("01.opus")), None);
            m.gravar();
            let lixeira = t.0.join(super::super::LIXEIRA);
            Amb {
                _t: t,
                colecao,
                prontos,
                lixeira,
                p: Propagador::new(),
                agora: 1_000_000.0,
            }
        }
        fn rodar(&mut self, confirmar: bool) -> Relatorio {
            self.p
                .rodar(&self.colecao, &self.prontos, &self.lixeira, confirmar, self.agora)
        }
    }

    #[test]
    fn desfazer_devolve_os_prontos() {
        let mut a = Amb::new("rem-devolver");
        let f = a.colecao.join("Art").join("Disco").join("01.flac");
        let opus = a.prontos.join("Art").join("Disco").join("01.opus");
        let guardado = a.colecao.join("guardado");
        std::fs::rename(&f, &guardado).unwrap();
        a.p.autorizar(std::slice::from_ref(&f));
        assert_eq!(a.rodar(false).removidos.len(), 1);
        assert!(!opus.exists());
        std::fs::rename(&guardado, &f).unwrap();
        assert_eq!(a.p.devolver(&a.prontos, std::slice::from_ref(&f)), 1);
        assert!(opus.exists() && opus.with_extension("lrc").exists());
        a.agora += 1000.0;
        assert_eq!(a.rodar(false), Relatorio::default(), "o registro voltou: nada a tirar");
        // e, se a origem sair outra vez, o Opus sai de novo
        std::fs::remove_file(&f).unwrap();
        a.p.autorizar(std::slice::from_ref(&f));
        assert_eq!(a.rodar(false).removidos.len(), 1);
    }

    #[test]
    fn apagado_pelo_usuario_sai_na_hora_e_o_resto_espera() {
        let mut a = Amb::new("rem-usuario");
        let faixas: Vec<PathBuf> = (1..=2)
            .map(|n| a.colecao.join("Art").join("Disco").join(format!("0{n}.flac")))
            .collect();
        std::fs::remove_dir_all(a.colecao.join("Art")).unwrap();
        std::fs::remove_dir_all(a.colecao.join("Fica")).unwrap();
        std::fs::create_dir_all(a.colecao.join("outra")).unwrap(); // a coleção continua acessível
        std::fs::write(a.colecao.join("outra").join("x.flac"), b"x").unwrap();
        a.p.autorizar(&faixas);
        let r = a.rodar(false);
        assert_eq!(r.removidos.len(), 2, "o que o usuário apagou não espera a carência");
        assert_eq!(r.esperando, 1, "o que sumiu sozinho espera");
        assert!(!a.prontos.join("Art").exists());
        assert!(a.prontos.join("Fica").join("01.opus").exists());
        // a última coisa da coleção apagada pelo usuário: a pasta vazia não trava as faixas dele
        std::fs::remove_dir_all(a.colecao.join("outra")).unwrap();
        assert!(
            a.rodar(false).removidos.is_empty(),
            "vazia e sem autorização: parece disco desligado"
        );
        a.p.autorizar(&[a.colecao.join("Fica").join("01.flac")]);
        assert_eq!(a.rodar(false).removidos.len(), 1);
    }

    #[test]
    fn album_apagado_sai_na_segunda_rodada_para_a_lixeira() {
        let mut a = Amb::new("rem-album");
        std::fs::remove_dir_all(a.colecao.join("Art")).unwrap();
        let r = a.rodar(false);
        assert_eq!((r.removidos.len(), r.esperando), (0, 2), "primeira vez: só anota");
        a.agora += CARENCIA_S + 1.0;
        let r = a.rodar(false);
        let disco = Path::new("Art").join("Disco");
        assert_eq!(r.removidos, [disco.join("01.opus"), disco.join("02.opus")]);
        assert_eq!(r.pastas(), std::slice::from_ref(&disco));
        assert!(!a.prontos.join("Art").exists(), "capa e letra soltas também");
        let lixo: Vec<PathBuf> = std::fs::read_dir(&a.lixeira)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        assert_eq!(lixo.len(), 1);
        assert!(lixo[0].join(&disco).join("01.opus").exists());
        assert!(lixo[0].join(&disco).join("01.lrc").exists());
        let m = Manifesto::abrir(&a.prontos);
        assert_eq!(m.entradas().len(), 1);
        assert!(a.prontos.join("Fica").join("01.opus").exists());
    }

    #[test]
    fn origem_que_volta_nao_sai() {
        let mut a = Amb::new("rem-volta");
        let longe = a.colecao.parent().unwrap().join("tmp-Art");
        std::fs::rename(a.colecao.join("Art"), &longe).unwrap();
        a.rodar(false);
        std::fs::rename(&longe, a.colecao.join("Art")).unwrap();
        a.agora += 500.0;
        assert!(a.rodar(false).removidos.is_empty());
        assert!(a.prontos.join("Art").join("Disco").join("01.opus").exists());
    }

    #[test]
    fn colecao_inacessivel_nao_remove_nada() {
        let mut a = Amb::new("rem-fora");
        std::fs::remove_dir_all(&a.colecao).unwrap();
        a.agora += 500.0;
        let r = a.rodar(false);
        assert!(r.bloqueio.contains("inacessível"));
        assert!(a.prontos.join("Fica").join("01.opus").exists());
    }

    #[test]
    fn muita_coisa_de_uma_vez_espera_confirmacao() {
        let mut a = Amb::new("rem-muito");
        std::fs::remove_dir_all(a.colecao.join("Art")).unwrap();
        std::fs::remove_dir_all(a.colecao.join("Fica")).unwrap();
        toca(&a.colecao.join("outra coisa.txt"));
        a.p.max_automatico = 2;
        a.rodar(false);
        a.agora += 500.0;
        let r = a.rodar(false);
        assert_eq!((r.removidos.len(), r.retidos), (0, 3));
        assert_eq!(a.p.pendentes, 3);
        let r = a.rodar(true);
        assert_eq!(r.removidos.len(), 3);
        assert_eq!(a.p.pendentes, 0);
    }
}
