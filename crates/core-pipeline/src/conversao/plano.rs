//! Descoberta de arquivos, pares (origem, destino) e o plano (o que "Simular" mostra e o que a conversão
//! faz: a mesma regra de "pular" nos dois, então a simulação nunca contradiz a execução).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::formatos::{Formato, proporcao};
use super::manifesto::{Manifesto, assinatura};
use crate::arquivos::{dentro_de, extensao, parcial_ou_lixo};
use crate::nomes;

/// Sistemas de arquivos (FAT, rede) arredondam datas.
pub const TOLERANCIA_DATA_S: f64 = 2.0;
pub const MARGEM_ESPACO: f64 = 1.1;

/// Arquivos de áudio na origem, em ordem. `excluir`: pasta ignorada (a de destino, para que uma saída
/// dentro da origem não seja reconvertida na próxima vez).
pub fn arquivos(origem: &Path, extensoes: &[&str], recursivo: bool, excluir: Option<&Path>) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = walkdir::WalkDir::new(origem)
        .max_depth(if recursivo { usize::MAX } else { 1 })
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(walkdir::DirEntry::into_path)
        .filter(|p| {
            extensoes.contains(&extensao(p).as_str())
                && !parcial_ou_lixo(p.strip_prefix(origem).unwrap_or(p))
                && !excluir.is_some_and(|x| dentro_de(p, x))
        })
        .collect();
    v.sort();
    v
}

/// Destino espelhando a estrutura da origem, com a extensão nova (e o nome encurtado se o caminho não
/// couber no Windows).
pub fn destino_de(origem_raiz: &Path, saida_raiz: &Path, origem: &Path, ext: &str) -> PathBuf {
    let rel = origem
        .strip_prefix(origem_raiz)
        .unwrap_or(origem.file_name().map(Path::new).unwrap_or(origem));
    let mut d = saida_raiz.join(rel);
    d.set_extension(ext.trim_start_matches('.'));
    nomes::caber(&d)
}

/// Pares com destinos únicos: `a.flac` e `a.wav` na mesma pasta dariam o mesmo `a.opus`; o segundo vira
/// `a (2).opus`. Devolve também quantos destinos foram ajustados.
pub fn pares(
    origem_raiz: &Path,
    saida_raiz: &Path,
    arquivos: &[PathBuf],
    ext: &str,
) -> (Vec<(PathBuf, PathBuf)>, usize) {
    let mut vistos: HashSet<String> = HashSet::new();
    let mut ajustados = 0;
    let mut v = Vec::with_capacity(arquivos.len());
    for o in arquivos {
        let mut d = destino_de(origem_raiz, saida_raiz, o, ext);
        if vistos.contains(&chave_minuscula(&d)) {
            let stem = d
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let e = d
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default();
            d = (2..)
                .map(|n| d.with_file_name(format!("{stem} ({n}){e}")))
                .find(|c| !vistos.contains(&chave_minuscula(c)))
                .expect("sempre acha");
            ajustados += 1;
        }
        vistos.insert(chave_minuscula(&d));
        v.push((o.clone(), d));
    }
    (v, ajustados)
}

/// Sempre sem caixa, em todo sistema: a saída costuma ir para cartão ou pendrive (exFAT), onde `A` e `a` são um só.
fn chave_minuscula(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

/// A origem mudou depois de gerar `existente`? Com registro, compara data e tamanho; sem (saída de uma
/// versão antiga), compara a data da origem com a da saída.
pub fn origem_mudou(origem: &Path, existente: &Path, m: Option<&Manifesto>) -> bool {
    let Some(agora) = assinatura(origem) else {
        return false;
    };
    if let Some(gravada) = m.and_then(|m| m.assinatura(origem)) {
        return gravada != agora;
    }
    match assinatura(existente) {
        Some((ns_saida, _)) => (agora.0 - ns_saida) as f64 / 1e9 > TOLERANCIA_DATA_S,
        None => false,
    }
}

fn localizar(origem: &Path, destino: &Path, m: Option<&Manifesto>) -> Option<(PathBuf, &'static str)> {
    if let Some(antes) = m.and_then(|m| m.saida(origem))
        && antes.exists()
    {
        return Some((antes, "já convertido anteriormente (use --overwrite)"));
    }
    destino
        .exists()
        .then(|| (destino.to_path_buf(), "já existe (use --overwrite)"))
}

/// Já existe saída para `origem`? (a regra única de "pular"). Com `atualizar`, uma saída cuja origem
/// mudou não conta.
pub fn saida_existente(
    origem: &Path,
    destino: &Path,
    m: Option<&Manifesto>,
    sobrescrever: bool,
    atualizar: bool,
) -> Option<(PathBuf, &'static str)> {
    if sobrescrever {
        return None;
    }
    let (existente, motivo) = localizar(origem, destino, m)?;
    if atualizar && origem_mudou(origem, &existente, m) {
        return None;
    }
    Some((existente, motivo))
}

/// Saída antiga que o `--update` vai substituir (origem alterada).
pub fn saida_vencida(origem: &Path, destino: &Path, m: Option<&Manifesto>, atualizar: bool) -> Option<PathBuf> {
    if !atualizar {
        return None;
    }
    let (existente, _) = localizar(origem, destino, m)?;
    origem_mudou(origem, &existente, m).then_some(existente)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acao {
    Converter,
    Pular,
}

/// Uma linha do plano.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub origem: PathBuf,
    pub destino: PathBuf,
    pub tamanho: u64,
    pub acao: Acao,
    pub existente: Option<PathBuf>,
    pub nota: String,
}

/// Os pares viram um plano, sem gravar nada.
pub fn planejar(pares: &[(PathBuf, PathBuf)], sobrescrever: bool, m: Option<&Manifesto>, atualizar: bool) -> Vec<Item> {
    pares
        .iter()
        .map(|(o, d)| {
            let tamanho = std::fs::metadata(o).map(|m| m.len()).unwrap_or(0);
            let existente = saida_existente(o, d, m, sobrescrever, atualizar);
            let mut nota = existente.as_ref().map(|(_, n)| (*n).to_owned()).unwrap_or_default();
            if existente.is_none() && !sobrescrever && saida_vencida(o, d, m, atualizar).is_some() {
                nota = "origem alterada — será reconvertido".into();
            }
            Item {
                origem: o.clone(),
                destino: d.clone(),
                tamanho,
                acao: if existente.is_some() {
                    Acao::Pular
                } else {
                    Acao::Converter
                },
                existente: existente.map(|(p, _)| p),
                nota,
            }
        })
        .collect()
}

/// Estimativa (para cima) do espaço que a conversão vai ocupar.
pub fn estimar_bytes(itens: &[(PathBuf, u64)], f: &Formato) -> u64 {
    itens.iter().map(|(o, t)| (*t as f64 * proporcao(f, o)) as u64).sum()
}

/// Espaço livre na unidade de `pasta` (que pode ainda não existir: sobe até um pai existente).
pub fn espaco_livre(pasta: &Path) -> Option<u64> {
    let mut p = pasta.to_path_buf();
    while !p.exists() {
        if !p.pop() {
            return None;
        }
    }
    fs4_livre(&p)
}

#[cfg(windows)]
fn fs4_livre(p: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let largo: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
    let mut livre = 0u64;
    // SAFETY: ponteiros válidos durante a chamada; os opcionais vão nulos
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            largo.as_ptr(),
            &mut livre,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(livre)
}

#[cfg(not(windows))]
fn fs4_livre(_p: &Path) -> Option<u64> {
    None
}

/// Mensagem se a estimativa não couber no espaço livre do destino (é um aviso, não uma trava).
pub fn aviso_de_espaco(itens: &[(PathBuf, u64)], f: &Formato, saida: &Path) -> Option<String> {
    let precisa = (estimar_bytes(itens, f) as f64 * MARGEM_ESPACO) as u64;
    let livre = espaco_livre(saida)?;
    (precisa > livre).then(|| {
        format!(
            "o destino tem {} livres, e a conversão deve ocupar cerca de {}. Libere espaço ou escolha outro destino.",
            tamanho_humano(livre),
            tamanho_humano(precisa)
        )
    })
}

/// "12.3% menor" / "5.0% maior".
pub fn mudanca_de_tamanho(origem: u64, saida: u64) -> String {
    if origem == 0 {
        return String::new();
    }
    let m = (1.0 - saida as f64 / origem as f64) * 100.0;
    if m >= 0.0 {
        format!("{m:.1}% menor")
    } else {
        format!("{:.1}% maior", -m)
    }
}

/// "1.5MB", como o `human_size` do Python.
pub fn tamanho_humano(n: u64) -> String {
    let mut t = n as f64;
    for u in ["B", "KB", "MB", "GB"] {
        if t < 1024.0 {
            return format!("{t:.1}{u}");
        }
        t /= 1024.0;
    }
    format!("{t:.1}TB")
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;

    #[test]
    fn descobre_sem_restos_nem_a_saida() {
        let t = Tmp::new("plano-arquivos");
        let o = &t.0;
        for f in [
            "a.flac",
            "sub/b.wav",
            "._c.flac",
            "d.part.flac",
            "_quarentena/x/e.flac",
            "saida/f.flac",
            "g.txt",
        ] {
            let p = o.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        let ext = super::super::formatos::EXTENSOES_ORIGEM;
        let v = arquivos(o, ext, true, Some(&o.join("saida")));
        assert_eq!(v, [o.join("a.flac"), o.join("sub").join("b.wav")]);
        assert_eq!(arquivos(o, ext, false, None), [o.join("a.flac")]);
    }

    #[test]
    fn destinos_unicos_sem_diferenciar_maiusculas() {
        let o = Path::new("/m");
        let fs = [o.join("A.flac"), o.join("a.wav"), o.join("a.aiff"), o.join("b.flac")];
        let (p, n) = pares(o, Path::new("/s"), &fs, ".opus");
        let nomes: Vec<String> = p
            .iter()
            .map(|(_, d)| d.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(nomes, ["A.opus", "a (2).opus", "a (3).opus", "b.opus"]);
        assert_eq!(n, 2);
    }

    #[test]
    fn pular_atualizar_e_plano() {
        let t = Tmp::new("plano-pular");
        let (o, s) = (t.0.join("o"), t.0.join("s"));
        std::fs::create_dir_all(&o).unwrap();
        std::fs::create_dir_all(&s).unwrap();
        let src = o.join("a.flac");
        std::fs::write(&src, b"1").unwrap();
        let dst = s.join("a.opus");
        let m = Manifesto::abrir(&s);
        assert!(saida_existente(&src, &dst, Some(&m), false, false).is_none());
        // saída renomeada pelo padrão: o registro acha
        let renomeada = s.join("Artista - Título.opus");
        std::fs::write(&renomeada, b"o").unwrap();
        m.registrar(&src, &renomeada, None);
        let (achada, motivo) = saida_existente(&src, &dst, Some(&m), false, false).unwrap();
        assert_eq!(achada, renomeada);
        assert!(motivo.contains("anteriormente"));
        assert!(
            saida_existente(&src, &dst, Some(&m), true, false).is_none(),
            "sobrescrever"
        );
        // origem mudou: com --update reconverte
        std::fs::write(&src, b"12").unwrap();
        assert!(saida_existente(&src, &dst, Some(&m), false, true).is_none());
        assert_eq!(saida_vencida(&src, &dst, Some(&m), true), Some(renomeada.clone()));
        let plano = planejar(&[(src.clone(), dst.clone())], false, Some(&m), true);
        assert_eq!(plano[0].acao, Acao::Converter);
        assert!(plano[0].nota.contains("alterada"));
        let plano = planejar(&[(src, dst)], false, Some(&m), false);
        assert_eq!(plano[0].acao, Acao::Pular);
        assert_eq!(plano[0].existente, Some(renomeada));
    }

    #[test]
    fn tamanhos() {
        assert_eq!(tamanho_humano(1536), "1.5KB");
        assert_eq!(tamanho_humano(10), "10.0B");
        assert_eq!(mudanca_de_tamanho(100, 88), "12.0% menor");
        assert_eq!(mudanca_de_tamanho(100, 105), "5.0% maior");
        assert_eq!(mudanca_de_tamanho(0, 5), "");
        let opus = super::super::formatos::resolver("opus").unwrap();
        assert_eq!(estimar_bytes(&[(PathBuf::from("a.flac"), 1000)], opus), 300);
        let wav = super::super::formatos::resolver("wav").unwrap();
        assert_eq!(estimar_bytes(&[(PathBuf::from("a.mp3"), 1000)], wav), 10_000);
    }
}
