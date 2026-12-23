//! O que o Verificador já sabe de cada arquivo: um resultado só por arquivo, no disco, usado pela coleção, pelos
//! arquivos soltos e por quem escolhe entre duas versões. Vale enquanto o arquivo (tamanho e data) e o detector
//! forem os mesmos. O registro só cresce no fim (`dados/conferencia.jsonl`, uma linha por resultado): faltar luz no
//! meio perde no máximo a última linha.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use core_pipeline::espectro::{self, LaudoArquivo, Veredito};
use serde::{Deserialize, Serialize};

/// O que o espectro disse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Espectro {
    /// versão do detector ([`espectro::DETECTOR`])
    pub detector: u32,
    pub veredito: Veredito,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corte_hz: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taxa: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits_usados: Option<u32>,
}

impl Espectro {
    pub(super) fn de(l: &LaudoArquivo) -> Self {
        Espectro {
            detector: espectro::DETECTOR,
            veredito: l.veredito,
            corte_hz: l.corte_hz,
            taxa: l.taxa,
            bits: l.bits,
            bits_usados: l.bits_usados,
        }
    }

    fn vale(&self) -> bool {
        self.detector == espectro::DETECTOR
    }
}

/// O arquivo decodificado inteiro.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Integridade {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub problema: String,
    /// só o ffmpeg lê este formato, e ele não está instalado
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sem_verificar: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Registro {
    pub caminho: PathBuf,
    /// data (ns) e tamanho de quando foi conferido
    pub(super) a: (i64, u64),
    /// o MD5 do som que o FLAC guarda: trocar as etiquetas ou a pasta não muda o som
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) som: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub espectro: Option<Espectro>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub integridade: Option<Integridade>,
    /// a pessoa ouviu e disse que está bom: não avisa de novo
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bom: bool,
}

impl Registro {
    /// O arquivo não está mais lá.
    pub fn que_sumiu(p: &Path) -> Self {
        Registro {
            caminho: p.to_path_buf(),
            integridade: Some(Integridade {
                ok: false,
                problema: i18n::tr!("O arquivo não está mais lá").to_owned(),
                sem_verificar: false,
            }),
            ..Registro::default()
        }
    }

    pub fn veredito(&self) -> Option<Veredito> {
        self.espectro.as_ref().map(|e| e.veredito)
    }

    pub fn falso(&self) -> bool {
        self.veredito() == Some(Veredito::ComPerdas) && espectro::sem_perdas(&self.caminho)
    }

    pub fn suspeito(&self) -> bool {
        self.veredito() == Some(Veredito::Suspeito) && espectro::sem_perdas(&self.caminho)
    }

    pub fn danificado(&self) -> bool {
        self.integridade.as_ref().is_some_and(|i| !i.ok)
    }

    /// Danificado, ou "sem perdas" que não é (ou não parece ser).
    pub fn ruim(&self) -> bool {
        self.danificado() || self.falso() || self.suspeito()
    }

    /// Ruim, e a pessoa não disse que está bom.
    pub fn com_problema(&self) -> bool {
        self.ruim() && !self.bom
    }

    /// FLAC falso: os kbps prováveis do arquivo com perdas de onde veio. 0: não é falso, ou a pessoa disse que
    /// está bom.
    pub fn kbps_da_fonte(&self) -> u32 {
        if self.falso() && !self.bom {
            espectro::kbps_da_fonte(self.espectro.as_ref().and_then(|e| e.corte_hz))
        } else {
            0
        }
    }
}

pub(super) fn assinatura(p: &Path) -> Option<(i64, u64)> {
    let a = core_pipeline::conversao::manifesto::assinatura(p)?;
    Some((i64::try_from(a.0).unwrap_or(i64::MAX), a.1))
}

pub(super) fn chave(p: &Path) -> String {
    core_pipeline::saidas::chave(p)
}

/// O MD5 do som, do cabeçalho do FLAC (42 bytes de leitura). Zerado quer dizer "não calculado".
pub(super) fn som_do_flac(p: &Path) -> Option<String> {
    use std::io::Read;
    let mut b = [0u8; 42];
    std::fs::File::open(p).ok()?.read_exact(&mut b).ok()?;
    if &b[..4] != b"fLaC" || b[4] & 0x7f != 0 || b[26..].iter().all(|x| *x == 0) {
        return None;
    }
    Some(b[26..].iter().map(|x| format!("{x:02x}")).collect())
}

pub(super) struct Guarda {
    arquivo: PathBuf,
    por_chave: HashMap<String, Registro>,
    /// som → chave de um registro com o espectro dele
    por_som: HashMap<String, String>,
}

impl Guarda {
    pub fn abrir(arquivo: PathBuf) -> Self {
        let mut g = Guarda {
            arquivo,
            por_chave: HashMap::new(),
            por_som: HashMap::new(),
        };
        let texto = std::fs::read(&g.arquivo).unwrap_or_default();
        let mut linhas = 0;
        for l in texto.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
            linhas += 1;
            // a linha cortada por falta de luz não vale; o resto vale
            if let Ok(r) = serde_json::from_slice::<Registro>(l) {
                g.por_no_lugar(r);
            }
        }
        // muitas linhas velhas: reescreve só com as que valem
        if linhas > g.por_chave.len() * 2 + 500 {
            g.enxugar();
        } else if texto.last().is_some_and(|b| *b != b'\n') {
            let _ = g.acrescentar(b"\n");
        }
        g
    }

    fn por_no_lugar(&mut self, r: Registro) {
        let k = chave(&r.caminho);
        if let (Some(s), true) = (&r.som, r.espectro.as_ref().is_some_and(Espectro::vale)) {
            self.por_som.insert(s.clone(), k.clone());
        }
        self.por_chave.insert(k, r);
    }

    fn acrescentar(&self, b: &[u8]) -> std::io::Result<()> {
        if let Some(d) = self.arquivo.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.arquivo)?
            .write_all(b)
    }

    fn enxugar(&self) {
        let mut b = Vec::new();
        for r in self.por_chave.values() {
            if serde_json::to_writer(&mut b, r).is_ok() {
                b.push(b'\n');
            }
        }
        let tmp = self.arquivo.with_extension("jsonl.tmp");
        if let Err(e) = std::fs::write(&tmp, b).and_then(|()| std::fs::rename(&tmp, &self.arquivo)) {
            tracing::warn!(erro = %e, "verificador: registro não enxugado");
        }
    }

    pub fn guardar(&mut self, r: Registro) {
        if self.por_chave.get(&chave(&r.caminho)) == Some(&r) {
            return;
        }
        let mut b = serde_json::to_vec(&r).unwrap_or_default();
        b.push(b'\n');
        if let Err(e) = self.acrescentar(&b) {
            tracing::warn!(erro = %e, "verificador: resultado não guardado");
        }
        self.por_no_lugar(r);
    }

    /// O que ainda vale deste arquivo, que agora está assim (`a`).
    pub fn ver(&self, k: &str, a: (i64, u64)) -> Option<Registro> {
        let mut r = self.por_chave.get(k).filter(|r| r.a == a)?.clone();
        if !r.espectro.as_ref().is_some_and(Espectro::vale) {
            r.espectro = None;
        }
        Some(r)
    }

    /// O mesmo som já conferido noutro arquivo (antes de ganhar etiquetas, noutra pasta): o espectro e a palavra
    /// da pessoa valem; se está inteiro, só lendo.
    pub fn do_som(&self, som: &str) -> Option<&Registro> {
        self.por_chave.get(self.por_som.get(som)?)
    }

    pub fn falsos(&self) -> impl Iterator<Item = &Registro> {
        self.por_chave.values().filter(|r| r.kbps_da_fonte() > 0)
    }
}
