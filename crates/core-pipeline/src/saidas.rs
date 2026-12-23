//! As saídas extras da esteira: a mesma conversão para o pedido que terminou (a esteira) e para o que já
//! estava na coleção ("Converter o que falta", no motor). O plano do que falta mora no `engine`, que tem a
//! biblioteca e a comparação de músicas; aqui ficam as opções, a trava de cada pasta e o lote.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};

use crate::arquivos::{self, dentro_de, extensao};
use crate::conversao::arquivo::{Opcoes, receita};
use crate::conversao::formatos::{self, Formato, Gravador};
use crate::conversao::{lote, plano};
use crate::curadoria::LIXEIRA;
use crate::esteira::{QUARENTENA, SaidaExtra};
use crate::organizar::SUBSTITUIDOS;

/// Como converter para uma saída extra.
pub fn opcoes(s: &SaidaExtra, recomprimir_com_perdas: bool) -> Result<Opcoes, String> {
    let mut op = Opcoes::new(formatos::resolver(&s.formato)?);
    (op.taxa, op.qualidade) = formatos::separar_qualidade(&s.qualidade);
    op.manter_com_perdas = !recomprimir_com_perdas;
    op.capa_max = s.capa_max;
    op.replaygain = true;
    Ok(op)
}

/// A pasta não serve: vazia, dentro da coleção ou com a coleção dentro (a saída voltaria como música nova).
pub fn choca(pasta: &Path, colecao: &Path) -> bool {
    pasta.as_os_str().is_empty() || dentro_de(pasta, colecao) || dentro_de(colecao, pasta)
}

/// A pasta como chave: sem diferença de maiúsculas nem de barras.
pub fn chave(pasta: &Path) -> String {
    arquivos::chave(pasta)
}

/// Como a saída de `origem` seria feita hoje (a [`receita`] que a conversão anotaria).
pub fn receita_de_hoje(op: &Opcoes, origem: &Path) -> String {
    let familia = match extensao(origem).as_str() {
        "flac" => Some("flac"),
        "wav" => Some("pcm"),
        "mp3" => Some("mp3"),
        // o resto pode ser mais de uma coisa: abre o arquivo
        _ => formatos::familia_origem(origem),
    };
    let est = formatos::escolher(
        origem,
        familia,
        op.formato,
        &formatos::Pedido {
            sempre_recodificar: op.sempre_recodificar,
            manter_com_perdas: op.manter_com_perdas,
            normalizar: op.normalizar,
            taxa: op.taxa.as_deref(),
            qualidade: op.qualidade.as_deref(),
            copiar_tags: op.copiar_tags,
            copiar_capa: op.copiar_capa,
            capa_max: op.capa_max,
        },
    );
    receita(op, est.modo)
}

/// Uma saída de antes das receitas foi feita com outra qualidade? Só quando dá para ter certeza pela
/// extensão ou pela taxa do MP3 (`kbps`; 0: não se sabe).
pub fn receita_antiga_mudou(op: &Opcoes, origem: &Path, saida: &Path, kbps: u32) -> bool {
    let hoje = receita_de_hoje(op, origem);
    let ext = extensao(saida);
    if hoje == "original" {
        return ext != extensao(origem);
    }
    if format!(".{ext}") != op.formato.ext {
        return true;
    }
    if hoje.contains(" copia ") || op.formato.nome != "mp3" || kbps == 0 {
        return false;
    }
    match op.taxa.as_deref().and_then(formatos::taxa_bits) {
        Some(b) => (f64::from(kbps) * 1000.0 / f64::from(b) - 1.0).abs() > 0.12,
        None => kbps >= 315,
    }
}

/// Uma conversão de cada vez em cada pasta de saída.
fn trava(pasta: &Path) -> Arc<Mutex<()>> {
    static T: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
    let mut m = T
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    m.entry(arquivos::chave(pasta)).or_default().clone()
}

/// O lote de uma saída extra. Espera a vez da pasta: a esteira e o "Converter o que falta" podem querer a
/// mesma faixa ao mesmo tempo.
#[allow(clippy::too_many_arguments)]
pub fn rodar(
    pares: &[(PathBuf, PathBuf)],
    op: &Opcoes,
    colecao: &Path,
    pasta: &Path,
    tarefas: usize,
    leve: bool,
    cancelar: &AtomicBool,
    avisar: &(dyn Fn(lote::Aviso<'_>) + Sync),
) -> lote::Resumo {
    let t = trava(pasta);
    let _vez = t.lock().unwrap_or_else(|e| e.into_inner());
    let aj = lote::Ajustes {
        tarefas,
        orfaos: lote::Orfaos::Ignorar,
        leve,
        so_intactas: true,
        ..Default::default()
    };
    lote::rodar(pares, op, &aj, colecao, pasta, cancelar, avisar)
}

/// O áudio da coleção que vai para as saídas: sem a quarentena, os substituídos e a lixeira.
pub fn fontes(colecao: &Path) -> Vec<PathBuf> {
    let fora = [QUARENTENA, SUBSTITUIDOS, LIXEIRA];
    let mut v: Vec<PathBuf> = walkdir::WalkDir::new(colecao)
        .into_iter()
        .filter_entry(|e| {
            !(e.depth() > 0 && e.file_type().is_dir() && e.file_name().to_str().is_some_and(|n| fora.contains(&n)))
        })
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(walkdir::DirEntry::into_path)
        .filter(|p| {
            formatos::EXTENSOES_ORIGEM.contains(&extensao(p).as_str())
                && !arquivos::parcial_ou_lixo(p.strip_prefix(colecao).unwrap_or(p))
        })
        .collect();
    v.sort();
    v
}

/// A origem tem perdas, pela extensão (o `.m4a` pode ser ALAC: conta como sem perdas até abrir).
fn com_perdas(p: &Path) -> bool {
    matches!(extensao(p).as_str(), "mp3" | "aac" | "ogg" | "oga" | "opus" | "wma")
}

/// Bits por segundo que a saída deve ter, quando a qualidade diz.
fn bits_por_segundo(op: &Opcoes) -> Option<u64> {
    let f: &Formato = op.formato;
    if let Some(t) = op
        .taxa
        .as_deref()
        .or(if op.qualidade.is_none() { f.taxa_padrao } else { None })
    {
        return formatos::taxa_bits(t).and_then(|b| u64::try_from(b).ok());
    }
    if f.nome == "mp3" {
        // as médias do LAME para V0 a V6
        let v: f32 = op.qualidade.as_deref().or(f.qualidade_padrao)?.parse().ok()?;
        let medias = [245_000, 225_000, 190_000, 175_000, 165_000, 130_000, 115_000];
        return medias.get(v.max(0.0) as usize).copied();
    }
    None
}

/// Quanto a saída de `origem` deve ocupar: pela duração e a taxa quando dá, senão pela proporção do formato.
pub fn estimar(op: &Opcoes, origem: &Path, tamanho: u64, duracao_ms: u64) -> u64 {
    if com_perdas(origem) && (op.manter_com_perdas || matches!(op.formato.gravador, Gravador::Flac)) {
        return tamanho;
    }
    match bits_por_segundo(op).filter(|_| duracao_ms > 0) {
        // a capa vai junto: uma média de 300 KB
        Some(b) => duracao_ms * b / 8000 + 300_000,
        None => plano::estimar_bytes(&[(origem.to_path_buf(), tamanho)], op.formato),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::conversao::manifesto::{Manifesto, assinatura};
    use crate::testes_comuns::{Tmp, flac, gravar_flac};

    fn saida(pasta: &Path, formato: &str, qualidade: &str) -> SaidaExtra {
        SaidaExtra {
            pasta: pasta.into(),
            formato: formato.into(),
            qualidade: qualidade.into(),
            capa_max: 0,
        }
    }

    fn lote_(col: &Path, s: &SaidaExtra, refazer: bool) -> lote::Resumo {
        let mut op = opcoes(s, false).unwrap();
        op.refazer = refazer;
        let (pares, _) = plano::pares(col, &s.pasta, &fontes(col), op.formato.ext);
        rodar(&pares, &op, col, &s.pasta, 2, false, &AtomicBool::new(false), &|_| {})
    }

    #[test]
    fn as_fontes_deixam_de_fora_o_que_saiu_da_colecao() {
        let t = Tmp::new("sai-fontes");
        for r in [
            "A/1.flac",
            "_quarentena/X/1.flac",
            "_substituidos/2020/1.flac",
            ".audiophile-lixeira/9/1.flac",
        ] {
            flac(&t.0.join(r), 0.2);
        }
        assert_eq!(fontes(&t.0), [t.0.join("A").join("1.flac")]);
    }

    #[test]
    fn refaz_so_o_que_o_app_gerou_e_ninguem_mexeu() {
        let t = Tmp::new("sai-refazer");
        let (col, dst) = (t.0.join("c"), t.0.join("s"));
        for n in ["1", "2", "3"] {
            flac(&col.join("A").join(format!("{n}.flac")), 0.5);
        }
        // a 3 já existia na saída, da pessoa
        std::fs::create_dir_all(dst.join("A")).unwrap();
        std::fs::write(dst.join("A/3.opus"), b"da pessoa").unwrap();
        let s = saida(&dst, "opus", "160k");
        let r = lote_(&col, &s, false);
        assert_eq!((r.ok, r.pulados, r.falhas), (2, 1, 0));
        let m = Manifesto::abrir(&dst);
        assert_eq!(m.receita(&col.join("A/1.flac")).as_deref(), Some("opus 160k capa=0"));
        assert!(m.saida_intacta(&col.join("A/1.flac")) && m.receita(&col.join("A/3.flac")).is_none());
        // a pessoa troca a 2 por um arquivo dela
        std::fs::write(dst.join("A/2.opus"), b"mexida").unwrap();
        let antes = assinatura(&dst.join("A/1.opus")).unwrap();
        let r = lote_(&col, &saida(&dst, "opus", "96k"), true);
        assert_eq!((r.ok, r.falhas), (1, 0), "só a 1");
        assert_ne!(assinatura(&dst.join("A/1.opus")).unwrap(), antes);
        assert_eq!(std::fs::read(dst.join("A/2.opus")).unwrap(), b"mexida");
        assert_eq!(std::fs::read(dst.join("A/3.opus")).unwrap(), b"da pessoa");
        let m = Manifesto::abrir(&dst);
        assert_eq!(m.receita(&col.join("A/1.flac")).as_deref(), Some("opus 96k capa=0"));
    }

    #[test]
    fn outro_formato_troca_a_saida_antiga_sem_passar_por_cima_de_ninguem() {
        let t = Tmp::new("sai-formato");
        let (col, dst) = (t.0.join("c"), t.0.join("s"));
        flac(&col.join("A/1.flac"), 0.5);
        flac(&col.join("A/2.flac"), 0.5);
        lote_(&col, &saida(&dst, "opus", ""), false);
        std::fs::write(dst.join("A/2.flac"), b"da pessoa").unwrap();
        let r = lote_(&col, &saida(&dst, "flac", ""), true);
        assert_eq!((r.ok, r.falhas), (1, 1));
        assert!(dst.join("A/1.flac").is_file() && !dst.join("A/1.opus").exists());
        assert_eq!(std::fs::read(dst.join("A/2.flac")).unwrap(), b"da pessoa");
        assert!(
            dst.join("A/2.opus").is_file(),
            "a que não coube no lugar fica como estava"
        );
    }

    #[test]
    fn o_ganho_de_album_nao_regrava_a_musica_da_pessoa() {
        let t = Tmp::new("sai-rg");
        let (col, dst) = (t.0.join("c"), t.0.join("s"));
        let amostras: Vec<i32> = (0..44_100).map(|i| if i % 80 < 40 { 6000 } else { -6000 }).collect();
        let tags = |n: &'static str| [("TITLE", n), ("ARTIST", "F"), ("ALBUM", "D")];
        gravar_flac(&col.join("D/1.flac"), &amostras, &tags("Um"));
        // na mesma pasta e do mesmo álbum, com o volume já medido por outro programa
        let dela = dst.join("D/9.flac");
        let mut com_rg = tags("Nove").to_vec();
        com_rg.extend([
            ("REPLAYGAIN_TRACK_GAIN", "-3.00 dB"),
            ("REPLAYGAIN_TRACK_PEAK", "0.500000"),
        ]);
        gravar_flac(&dela, &amostras, &com_rg);
        let antes = std::fs::read(&dela).unwrap();
        let r = lote_(&col, &saida(&dst, "flac", ""), false);
        assert_eq!((r.ok, r.falhas), (1, 0));
        assert_eq!(std::fs::read(&dela).unwrap(), antes);
        assert!(
            Manifesto::abrir(&dst).saida_intacta(&col.join("D/1.flac")),
            "assinada depois do ganho de álbum"
        );
    }

    #[test]
    fn estimativas() {
        let s = |f: &str, q: &str| opcoes(&saida(Path::new("x"), f, q), false).unwrap();
        // 4 minutos a 320k: 9,6 MB e a capa
        assert_eq!(
            estimar(&s("mp3", "320k"), Path::new("a.flac"), 30_000_000, 240_000),
            9_900_000
        );
        assert_eq!(
            estimar(&s("mp3", "320k"), Path::new("a.ogg"), 5_000_000, 240_000),
            5_000_000
        );
        assert!(estimar(&s("mp3", "V0"), Path::new("a.flac"), 30_000_000, 240_000) < 8_000_000);
        assert_eq!(estimar(&s("flac", ""), Path::new("a.flac"), 30_000_000, 0), 30_000_000);
    }
}
