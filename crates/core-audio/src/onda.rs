//! Forma de onda e "clímax" de uma faixa (R7.3/R7.5): a barra do player desenha os picos de verdade, e o
//! Descobrir começa a prévia no trecho mais forte. Análise lenta (decodifica a faixa inteira), por isso
//! fica num cache em disco, chaveado pelo caminho, tamanho e data do arquivo; o arquivo de música nunca é
//! tocado (R-D14).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::decodificar::{Decodificador, ErroDecodificar};

/// Quantas barras a onda tem (a barra do player usa ~120 a 200 px; reamostra se precisar).
pub const BARRAS: usize = 160;
/// Duração do trecho do clímax, em segundos.
pub const TRECHO: f64 = 20.0;
const VERSAO: u8 = 1;

#[derive(Debug, Clone, PartialEq)]
pub struct Onda {
    /// Picos de 0 a 255, já em escala de percepção (raiz), normalizados pelo maior.
    pub picos: Vec<u8>,
    /// Começo, em segundos, dos [`TRECHO`] segundos com mais energia.
    pub climax: f64,
    pub duracao: f64,
}

impl Onda {
    pub fn para_bytes(&self) -> Vec<u8> {
        let mut b = vec![VERSAO];
        b.extend_from_slice(&self.climax.to_le_bytes());
        b.extend_from_slice(&self.duracao.to_le_bytes());
        b.extend_from_slice(&self.picos);
        b
    }

    pub fn de_bytes(b: &[u8]) -> Option<Self> {
        if b.len() < 17 || b[0] != VERSAO {
            return None;
        }
        let climax = f64::from_le_bytes(b[1..9].try_into().ok()?);
        let duracao = f64::from_le_bytes(b[9..17].try_into().ok()?);
        Some(Self {
            picos: b[17..].to_vec(),
            climax,
            duracao,
        })
    }

    /// Os picos reamostrados para `n` barras (pega o maior de cada grupo).
    pub fn em(&self, n: usize) -> Vec<f32> {
        if n == 0 || self.picos.is_empty() {
            return vec![0.0; n];
        }
        let m = self.picos.len();
        (0..n)
            .map(|i| {
                let a = i * m / n;
                let z = ((i + 1) * m / n).max(a + 1).min(m);
                f32::from(*self.picos[a..z].iter().max().unwrap_or(&0)) / 255.0
            })
            .collect()
    }
}

/// Decodifica a faixa inteira e mede picos e energia em blocos de 0,1 s. Um arquivo malformado é só um erro.
pub fn analisar(caminho: &Path, cancelar: &AtomicBool) -> Result<Onda, ErroDecodificar> {
    core_model::protecao::sem_panico(|| medir(caminho, cancelar))
        .unwrap_or_else(|e| Err(ErroDecodificar::Abrir(std::io::Error::other(e))))
}

fn medir(caminho: &Path, cancelar: &AtomicBool) -> Result<Onda, ErroDecodificar> {
    let mut dec = Decodificador::abrir(caminho)?;
    let canais = dec.canais.max(1);
    let bloco = (dec.taxa.max(1) as usize / 10).max(1) * canais;
    let mut buf: Vec<f32> = Vec::with_capacity(bloco * 4);
    let (mut picos, mut energias) = (Vec::<f32>::new(), Vec::<f64>::new());
    let (mut pico, mut soma, mut n) = (0f32, 0f64, 0usize);
    loop {
        if cancelar.load(Ordering::Relaxed) {
            return Err(ErroDecodificar::Abrir(std::io::Error::other("cancelado")));
        }
        buf.clear();
        if dec.ler(&mut buf)? == 0 {
            break;
        }
        for &a in &buf {
            pico = pico.max(a.abs());
            soma += f64::from(a) * f64::from(a);
            n += 1;
            if n == bloco {
                picos.push(pico);
                energias.push(soma / n as f64);
                (pico, soma, n) = (0.0, 0.0, 0);
            }
        }
    }
    if n > 0 {
        picos.push(pico);
        energias.push(soma / n as f64);
    }
    let duracao = picos.len() as f64 / 10.0;
    Ok(Onda {
        picos: resumir(&picos),
        climax: climax(&energias),
        duracao,
    })
}

fn resumir(blocos: &[f32]) -> Vec<u8> {
    if blocos.is_empty() {
        return Vec::new();
    }
    let n = BARRAS.min(blocos.len());
    let grupos: Vec<f32> = (0..n)
        .map(|i| {
            let a = i * blocos.len() / n;
            let z = ((i + 1) * blocos.len() / n).max(a + 1);
            blocos[a..z].iter().copied().fold(0.0, f32::max)
        })
        .collect();
    let maior = grupos.iter().copied().fold(0.0, f32::max);
    if maior <= 0.0 {
        return vec![0; n];
    }
    grupos
        .iter()
        .map(|&p| ((p / maior).sqrt() * 255.0).round() as u8)
        .collect()
}

/// O começo da janela de [`TRECHO`] s com mais energia; o primeiro décimo da faixa só entra se ela for
/// curta (introduções silenciosas não são o "melhor pedaço").
fn climax(energias: &[f64]) -> f64 {
    let janela = (TRECHO * 10.0) as usize;
    if energias.len() <= janela {
        return 0.0;
    }
    let mut soma: f64 = energias[..janela].iter().sum();
    let inicio = energias.len() / 10;
    let (mut melhor, mut onde) = (f64::MIN, 0usize);
    for i in 0..=energias.len() - janela {
        if i > 0 {
            soma += energias[i + janela - 1] - energias[i - 1];
        }
        if i >= inicio.min(energias.len() - janela) && soma > melhor {
            (melhor, onde) = (soma, i);
        }
    }
    onde as f64 / 10.0
}

/// Onde fica a análise de `caminho` dentro de `cache` (muda quando o arquivo muda).
pub fn arquivo_cache(cache: &Path, caminho: &Path) -> Option<PathBuf> {
    let m = std::fs::metadata(caminho).ok()?;
    let data = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    // FNV-1a: estável entre versões do Rust (o `DefaultHasher` não promete isso)
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let chave = format!("{}|{}|{}", caminho.to_string_lossy(), m.len(), data);
    for b in chave.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    Some(cache.join(format!("{h:016x}.onda")))
}

/// Lê do cache, ou analisa e guarda. Um cache ilegível é refeito.
pub fn obter(cache: &Path, caminho: &Path, cancelar: &AtomicBool) -> Result<Onda, ErroDecodificar> {
    let alvo = arquivo_cache(cache, caminho);
    if let Some(a) = &alvo
        && let Some(o) = std::fs::read(a).ok().as_deref().and_then(Onda::de_bytes)
    {
        return Ok(o);
    }
    let o = analisar(caminho, cancelar)?;
    if let Some(a) = alvo {
        let _ = std::fs::create_dir_all(cache);
        let tmp = a.with_extension("tmp");
        if std::fs::write(&tmp, o.para_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, &a);
        }
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decodificar::testes::dir;

    #[test]
    fn climax_acha_o_trecho_forte_e_cache_guarda() {
        let d = dir("onda");
        // 60 s em silêncio quase total, com 20 s fortes a partir de 30 s
        let taxa = 8000u32;
        let mut amostras = Vec::new();
        for i in 0..taxa * 60 {
            let t = i / taxa;
            let amp = if (30..50).contains(&t) { 20000 } else { 300 };
            amostras.push(if i % 2 == 0 { amp } else { -amp });
        }
        let f = d.join("a.wav");
        std::fs::write(&f, wav_de(&amostras, taxa)).unwrap();
        let nao = AtomicBool::new(false);
        let o = analisar(&f, &nao).unwrap();
        assert!((o.climax - 30.0).abs() < 0.5, "clímax em {}", o.climax);
        assert!((o.duracao - 60.0).abs() < 0.2);
        assert_eq!(o.picos.len(), BARRAS);
        assert_eq!(*o.picos.iter().max().unwrap(), 255);
        assert!(o.picos[0] < 60);
        assert_eq!(o.em(40).len(), 40);
        let cache = d.join("cache");
        let a = obter(&cache, &f, &nao).unwrap();
        assert!(arquivo_cache(&cache, &f).unwrap().exists());
        assert_eq!(obter(&cache, &f, &nao).unwrap(), a);
        assert_eq!(Onda::de_bytes(&a.para_bytes()), Some(a));
        assert!(Onda::de_bytes(&[9, 1, 2]).is_none());
    }

    fn wav_de(amostras: &[i32], taxa: u32) -> Vec<u8> {
        let dados: Vec<u8> = amostras.iter().flat_map(|&a| (a as i16).to_le_bytes()).collect();
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + dados.len() as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&taxa.to_le_bytes());
        b.extend_from_slice(&(taxa * 2).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(dados.len() as u32).to_le_bytes());
        b.extend_from_slice(&dados);
        b
    }
}
