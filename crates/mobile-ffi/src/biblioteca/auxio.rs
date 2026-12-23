//! R8.5: importar o backup do Auxio Plus (`auxio-plus-backup` v1). Estatísticas e playlists guardam
//! só o UID do Auxio, então cada faixa da coleção tem o UID recalculado (`core_library::auxio`).
//! As configurações voltam cruas para o Kotlin, que sabe o que cada uma vira aqui.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use core_store::migracao::UsoImportado;
use serde_json::Value;

use super::{Biblioteca, ErroBiblioteca, agora_s, falhou};

const ORIGEM: &str = "auxio";

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ItemImportado {
    /// `importado`, `juntado`, `ja_tinha`, `descartado` ou `falhou`.
    pub estado: String,
    pub area: String,
    pub nome: String,
    pub detalhe: String,
}

/// Uma configuração do Auxio, crua: `tipo` como no backup (`boolean`, `int`, `long`, `float`,
/// `string`, `stringSet`) e `valor` em JSON.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ConfigAuxio {
    pub chave: String,
    pub tipo: String,
    pub valor: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportacaoAuxio {
    pub simulacao: bool,
    /// Quando o backup foi feito (ms) e por qual versão do Auxio Plus.
    pub criado_em_ms: i64,
    pub versao: String,
    pub itens: Vec<ItemImportado>,
    pub configuracoes: Vec<ConfigAuxio>,
    /// Faixas com estatística que foram achadas aqui / que não foram.
    pub achadas: u32,
    pub nao_achadas: u32,
    pub playlists_novas: u32,
    /// Já havia uma importação das estatísticas do Auxio (não soma de novo).
    pub ja_importado_em: Option<i64>,
}

fn item(estado: &str, area: &str, nome: impl Into<String>, detalhe: impl Into<String>) -> ItemImportado {
    ItemImportado {
        estado: estado.into(),
        area: area.into(),
        nome: nome.into(),
        detalhe: detalhe.into(),
    }
}

fn ponto(dados: &Path) -> PathBuf {
    dados.join("migracao").join("auxio-antes.db")
}

impl Biblioteca {
    fn dados(&self) -> PathBuf {
        self.capas.parent().map(Path::to_path_buf).unwrap_or_default()
    }

    /// UID do Auxio → caminho, para todas as faixas da coleção.
    fn mapa_uids(&self, separadores: &str) -> Result<HashMap<String, String>, ErroBiblioteca> {
        let c = self.montar()?;
        let mut m = HashMap::new();
        for f in &c.faixas {
            let p = Path::new(&f.caminho);
            if let Some(t) = core_library::auxio::ler_tags(p) {
                for u in core_library::auxio::uids(&t, p, separadores) {
                    m.entry(u).or_insert_with(|| f.caminho.clone());
                }
            }
        }
        Ok(m)
    }
}

#[uniffi::export]
impl Biblioteca {
    /// Lê o backup e, se `simular` for falso, junta as estatísticas (uma vez só) e cria as playlists que
    /// ainda não existem. Antes de gravar, guarda uma cópia do banco para `desfazer_importacao_auxio`.
    pub fn importar_backup_auxio(&self, texto: String, simular: bool) -> Result<ImportacaoAuxio, ErroBiblioteca> {
        let raiz: Value =
            serde_json::from_str(&texto).map_err(|_| falhou(i18n::tr!("Não é um backup do Auxio Plus")))?;
        if raiz.get("format").and_then(Value::as_str) != Some("auxio-plus-backup") {
            return Err(falhou(i18n::tr!("Não é um backup do Auxio Plus")));
        }
        let mut itens = Vec::new();
        let versao_backup = raiz.get("version").and_then(Value::as_i64).unwrap_or(0);
        if versao_backup > 1 {
            itens.push(item(
                "falhou",
                "backup",
                format!("v{versao_backup}"),
                i18n::tr!("versão mais nova que a conhecida; o que for reconhecido entra"),
            ));
        }

        let configuracoes: Vec<ConfigAuxio> = raiz
            .get("settings")
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| {
                        Some(ConfigAuxio {
                            chave: k.clone(),
                            tipo: v.get("type")?.as_str()?.to_string(),
                            valor: v.get("value")?.to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let separadores = configuracoes
            .iter()
            .find(|c| c.chave == "auxio_separators")
            .and_then(|c| serde_json::from_str::<String>(&c.valor).ok())
            .unwrap_or_default();

        let uids = self.mapa_uids(&separadores)?;
        let achar = |u: &str| uids.get(u).cloned();

        // Estatísticas
        let ja = self.banco().migracao_feita(ORIGEM, "uso").map_err(falhou)?;
        let mut usos = Vec::new();
        let mut nao_achadas = 0u32;
        for s in raiz.get("stats").and_then(Value::as_array).into_iter().flatten() {
            let Some(uid) = s.get("uid").and_then(Value::as_str) else {
                continue;
            };
            let tocadas = s.get("playCount").and_then(Value::as_u64).unwrap_or(0) as u32;
            let ultima = s.get("lastPlayedMs").and_then(Value::as_i64).unwrap_or(0) / 1000;
            match achar(uid) {
                Some(caminho) => usos.push(UsoImportado {
                    caminho,
                    tocadas,
                    tocada_em: ultima,
                    ..Default::default()
                }),
                None => {
                    nao_achadas += 1;
                    itens.push(item(
                        "descartado",
                        "estatisticas",
                        uid,
                        i18n::trf!("{n} tocadas; a música não está neste celular", n = tocadas),
                    ));
                }
            }
        }
        let achadas = usos.len() as u32;
        let mut ja_importado_em = None;
        if let Some(f) = &ja {
            ja_importado_em = Some(f.quando);
            itens.push(item(
                "ja_tinha",
                "estatisticas",
                i18n::trf!("{n} faixas", n = achadas),
                i18n::tr!("já trazidas antes; não somam de novo"),
            ));
        } else if !usos.is_empty() {
            let nome = i18n::trf!("{n} faixas", n = achadas);
            if simular {
                itens.push(item(
                    "juntado",
                    "estatisticas",
                    nome,
                    i18n::tr!("tocadas somadas às daqui, última vez a mais recente"),
                ));
            } else {
                self.guardar_ponto()?;
                let mut b = self.banco();
                let r = b.juntar_uso(&usos).map_err(falhou)?;
                b.marcar_migracao(ORIGEM, "uso", agora_s(), &format!("{} faixas", r.com_uso))
                    .map_err(falhou)?;
                itens.push(item(
                    "juntado",
                    "estatisticas",
                    nome,
                    i18n::trf!("{n} mudaram", n = r.mudaram),
                ));
            }
        }

        // Playlists
        let existentes: HashSet<String> = self
            .banco()
            .playlists()
            .map_err(falhou)?
            .into_iter()
            .map(|p| p.nome.to_lowercase())
            .collect();
        let mut playlists_novas = 0;
        for p in raiz.get("playlists").and_then(Value::as_array).into_iter().flatten() {
            let nome = p.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
            if nome.is_empty() {
                continue;
            }
            let musicas: Vec<&str> = p
                .get("songs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let caminhos: Vec<String> = musicas.iter().filter_map(|u| achar(u)).collect();
            let faltam = musicas.len() - caminhos.len();
            if existentes.contains(&nome.to_lowercase()) {
                itens.push(item(
                    "ja_tinha",
                    "playlists",
                    &nome,
                    i18n::tr!("já existe uma com esse nome"),
                ));
                continue;
            }
            let detalhe = if faltam > 0 {
                i18n::trf!(
                    "{n} de {total} músicas; {f} não estão neste celular",
                    n = caminhos.len(),
                    total = musicas.len(),
                    f = faltam
                )
            } else {
                i18n::trf!("{n} músicas", n = caminhos.len())
            };
            if !simular {
                self.guardar_ponto()?;
                let mut b = self.banco();
                let id = b.criar_playlist(&nome, None, "").map_err(falhou)?;
                b.definir_faixas_da_playlist(id, &caminhos).map_err(falhou)?;
            }
            playlists_novas += 1;
            itens.push(item("importado", "playlists", &nome, detalhe));
        }
        if !simular {
            self.sujar();
        }

        Ok(ImportacaoAuxio {
            simulacao: simular,
            criado_em_ms: raiz.get("createdAt").and_then(Value::as_i64).unwrap_or(0),
            versao: raiz.get("appVersion").and_then(Value::as_str).unwrap_or("").to_string(),
            itens,
            configuracoes,
            achadas,
            nao_achadas,
            playlists_novas,
            ja_importado_em,
        })
    }

    /// Há uma importação do Auxio que dá para desfazer?
    pub fn pode_desfazer_auxio(&self) -> bool {
        ponto(&self.dados()).exists()
    }

    /// Devolve o banco ao que era antes da importação (estatísticas e playlists).
    pub fn desfazer_importacao_auxio(&self) -> Result<(), ErroBiblioteca> {
        let dados = self.dados();
        let p = ponto(&dados);
        if !p.exists() {
            return Err(falhou(i18n::tr!("Nada para desfazer")));
        }
        let principal = dados.join("biblioteca.db");
        let mut g = self.banco();
        // Solta o arquivo principal abrindo outro no lugar por um instante.
        let temporario = dados.join("migracao").join("temporario.db");
        let velho = std::mem::replace(&mut *g, core_store::Banco::abrir(&temporario).map_err(falhou)?);
        drop(velho);
        for ext in ["-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{ext}", principal.display()));
        }
        std::fs::copy(&p, &principal).map_err(falhou)?;
        *g = core_store::Banco::abrir(&principal).map_err(falhou)?;
        drop(g);
        let _ = std::fs::remove_file(&p);
        for ext in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{ext}", temporario.display()));
        }
        self.sujar();
        Ok(())
    }
}

impl Biblioteca {
    /// Cópia do banco antes da primeira gravação (uma por importação; a mais antiga fica).
    fn guardar_ponto(&self) -> Result<(), ErroBiblioteca> {
        let p = ponto(&self.dados());
        if p.exists() {
            return Ok(());
        }
        std::fs::create_dir_all(p.parent().unwrap()).map_err(falhou)?;
        self.banco().copiar_para(&p).map_err(falhou)
    }
}

#[cfg(test)]
mod testes {
    use std::sync::Arc;

    use super::super::{FaseVarredura, OuvinteVarredura, abrir_biblioteca};
    use super::*;

    struct Mudo;
    impl OuvinteVarredura for Mudo {
        fn andamento(&self, _: FaseVarredura, _: u32, _: u32) {}
    }

    fn wav() -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36u32 + 1600).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        {
            let x = 16u32;
            v.extend_from_slice(&x.to_le_bytes());
        }
        for x in [1u16, 1] {
            v.extend_from_slice(&x.to_le_bytes());
        }
        for x in [8000u32, 16000] {
            v.extend_from_slice(&x.to_le_bytes());
        }
        for x in [2u16, 16] {
            v.extend_from_slice(&x.to_le_bytes());
        }
        v.extend_from_slice(b"data");
        v.extend_from_slice(&1600u32.to_le_bytes());
        v.resize(v.len() + 1600, 0);
        v
    }

    fn uid(p: &Path) -> String {
        let t = core_library::auxio::ler_tags(p).unwrap();
        core_library::auxio::uids(&t, p, "")[0].clone()
    }

    #[test]
    fn importar_simular_e_desfazer() {
        let base = std::env::temp_dir().join(format!("ffi-auxio-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pasta = base.join("Music").join("Disco");
        std::fs::create_dir_all(&pasta).unwrap();
        let (a, b) = (pasta.join("01 A.wav"), pasta.join("02 B.wav"));
        std::fs::write(&a, wav()).unwrap();
        std::fs::write(&b, wav()).unwrap();
        let bib = abrir_biblioteca(base.join("dados").to_string_lossy().into_owned()).unwrap();
        bib.varrer(
            vec![base.join("Music").to_string_lossy().into_owned()],
            false,
            Arc::new(Mudo),
        )
        .unwrap();
        let ca = a.to_string_lossy().into_owned();
        bib.tocou(ca.clone(), 1000).unwrap();

        let backup = serde_json::json!({
            "format": "auxio-plus-backup", "version": 1, "appVersion": "4.1.5-plus.1", "createdAt": 1_700_000_000_000i64,
            "settings": {"auxio_replay_gain": {"type": "int", "value": 41234}, "auxio_separators": {"type": "string", "value": ";"}},
            "stats": [
                {"uid": uid(&a), "playCount": 5, "lastPlayedMs": 1_600_000_000_000i64, "listenedMs": 1},
                {"uid": "uas00000000-0000-0000-0000-000000000000", "playCount": 2, "lastPlayedMs": 0, "listenedMs": 0}
            ],
            "playlists": [
                {"name": "Viagem", "songs": [uid(&b), uid(&a), "uasffffffff-0000-0000-0000-000000000000"]}
            ]
        })
        .to_string();

        let s = bib.importar_backup_auxio(backup.clone(), true).unwrap();
        assert!(s.simulacao);
        assert_eq!((s.achadas, s.nao_achadas, s.playlists_novas), (1, 1, 1));
        assert_eq!(s.configuracoes.len(), 2);
        assert!(bib.playlists().unwrap().is_empty(), "simular não grava");
        assert!(!bib.pode_desfazer_auxio());

        let r = bib.importar_backup_auxio(backup.clone(), false).unwrap();
        assert!(r.ja_importado_em.is_none());
        let tocadas = |bib: &Biblioteca| {
            bib.colecao()
                .unwrap()
                .faixas
                .iter()
                .find(|f| f.caminho == ca)
                .unwrap()
                .tocadas
        };
        assert_eq!(tocadas(&bib), 6, "1 daqui + 5 do Auxio");
        let pl = bib.playlists().unwrap();
        assert_eq!(pl.len(), 1);
        assert_eq!(pl[0].faixas, [b.to_string_lossy().into_owned(), ca.clone()]);
        assert!(r.itens.iter().any(|i| i.area == "playlists" && i.detalhe.contains('1')));

        // de novo: nada soma, a playlist já existe
        let r2 = bib.importar_backup_auxio(backup, false).unwrap();
        assert!(r2.ja_importado_em.is_some());
        assert_eq!(tocadas(&bib), 6);
        assert_eq!(bib.playlists().unwrap().len(), 1);

        assert!(bib.pode_desfazer_auxio());
        bib.desfazer_importacao_auxio().unwrap();
        assert_eq!(tocadas(&bib), 1);
        assert!(bib.playlists().unwrap().is_empty());
        assert!(!bib.pode_desfazer_auxio());

        assert!(bib.importar_backup_auxio("{}".into(), true).is_err());
        drop(bib);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Desfazer a importação põe um banco de passagem no lugar; uma falha bem aí não pode deixar o app gravando nele.
    #[test]
    fn panico_no_meio_do_desfazer_volta_ao_banco_de_verdade() {
        let base = std::env::temp_dir().join(format!("ffi-trava-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let bib = abrir_biblioteca(base.join("dados").to_string_lossy().into_owned()).unwrap();
        bib.criar_playlist("de antes".into(), vec![]).unwrap();
        let (b2, passagem) = (bib.clone(), base.join("passagem.db"));
        let r = std::thread::spawn(move || {
            let mut g = b2.banco.lock().unwrap();
            *g = core_store::Banco::abrir(&passagem).unwrap();
            let _c = b2.colecao.lock().unwrap();
            let _f = b2.config.lock().unwrap();
            panic!("com o banco trocado");
        });
        assert!(r.join().is_err());
        assert_eq!(bib.playlists().unwrap().len(), 1, "o banco de sempre");
        bib.criar_playlist("de depois".into(), vec![]).unwrap();
        assert!(bib.colecao().unwrap().faixas.is_empty());
        drop(bib);
        let bib = abrir_biblioteca(base.join("dados").to_string_lossy().into_owned()).unwrap();
        assert_eq!(bib.playlists().unwrap().len(), 2, "gravado no lugar certo");
        drop(bib);
        let _ = std::fs::remove_dir_all(&base);
    }
}
