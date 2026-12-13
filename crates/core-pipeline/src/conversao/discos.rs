//! Disco rígido (HD): leitura em fila e montagem no SSD (porte do `converter.py`).
//!
//! Num HD, vários arquivos lidos ao mesmo tempo fazem a cabeça de leitura pular de um para o outro e o
//! disco trava em 100% entregando pouco. Quando a origem está num disco com "atraso de busca", cada
//! arquivo é lido inteiro, um de cada vez, para o cache do Windows logo antes de converter. Quando o
//! destino é um HD e a pasta temporária está num SSD, o arquivo é montado no SSD e vai para o HD pronto,
//! numa gravação sequencial.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::arquivos::MARCA_PARCIAL;

const PEDACO: usize = 8 * 1024 * 1024;
/// Arquivo maior que isto não é pré-lido (não cabe com folga no cache).
const PRE_LEITURA_MAX: u64 = 2 * 1024 * 1024 * 1024;

fn unidade(p: &Path) -> Option<String> {
    match p.components().next()? {
        std::path::Component::Prefix(pre) => match pre.kind() {
            std::path::Prefix::Disk(l) | std::path::Prefix::VerbatimDisk(l) => {
                Some(format!("{}:", char::from(l).to_ascii_uppercase()))
            }
            _ => None, // caminho de rede: não há como saber
        },
        _ => None,
    }
}

fn cache() -> &'static Mutex<HashMap<String, Option<bool>>> {
    static C: OnceLock<Mutex<HashMap<String, Option<bool>>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// `Some(true)` = HD, `Some(false)` = SSD, `None` = não deu para saber. Pergunta ao Windows
/// (`StorageDeviceSeekPenaltyProperty`); não precisa de administrador.
pub fn e_hd(p: &Path) -> Option<bool> {
    let abs = std::path::absolute(p).ok()?;
    let u = unidade(&abs)?;
    if let Some(v) = cache().lock().unwrap().get(&u) {
        return *v;
    }
    let v = consultar(&u);
    cache().lock().unwrap().insert(u, v);
    v
}

#[cfg(windows)]
fn consultar(unidade: &str) -> Option<bool> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::{
        DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_PROPERTY_QUERY,
        StorageDeviceSeekPenaltyProperty,
    };
    let nome: Vec<u16> = format!(r"\\.\{unidade}").encode_utf16().chain([0]).collect();
    // SAFETY: chamadas do Windows com ponteiros válidos durante a chamada; o handle é fechado
    unsafe {
        let h = CreateFileW(
            nome.as_ptr(),
            0, // sem acesso: basta para consultar
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if h == INVALID_HANDLE_VALUE || h.is_null() {
            return None;
        }
        let mut q: STORAGE_PROPERTY_QUERY = std::mem::zeroed();
        q.PropertyId = StorageDeviceSeekPenaltyProperty;
        q.QueryType = PropertyStandardQuery;
        let mut d: DEVICE_SEEK_PENALTY_DESCRIPTOR = std::mem::zeroed();
        let mut veio = 0u32;
        let ok = DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&raw const q).cast(),
            size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            (&raw mut d).cast(),
            size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
            &mut veio,
            std::ptr::null_mut(),
        );
        CloseHandle(h);
        (ok != 0).then_some(d.IncursSeekPenalty)
    }
}

#[cfg(not(windows))]
fn consultar(_unidade: &str) -> Option<bool> {
    None
}

fn fila_de_leitura() -> &'static Mutex<()> {
    static F: OnceLock<Mutex<()>> = OnceLock::new();
    F.get_or_init(Default::default)
}

/// Se a origem está num HD, lê o arquivo inteiro (em fila com as outras tarefas) para o cache do sistema.
/// Devolve se leu.
pub fn pre_ler(origem: &Path, cancelar: &AtomicBool) -> bool {
    if e_hd(origem) != Some(true) {
        return false;
    }
    if std::fs::metadata(origem).map(|m| m.len()).unwrap_or(u64::MAX) > PRE_LEITURA_MAX {
        return false;
    }
    let _vez = fila_de_leitura().lock().unwrap_or_else(|e| e.into_inner());
    let Ok(mut f) = std::fs::File::open(origem) else {
        return false;
    };
    let mut buf = vec![0u8; PEDACO];
    loop {
        if cancelar.load(Ordering::Relaxed) {
            return false;
        }
        match f.read(&mut buf) {
            Ok(0) => return true,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
}

/// Pasta de trabalho num SSD (`%TEMP%\Audiophile`), ou `None` se a temporária também estiver num HD. Na
/// primeira chamada, apaga sobras com mais de um dia.
pub fn pasta_de_trabalho() -> Option<PathBuf> {
    static P: OnceLock<Option<PathBuf>> = OnceLock::new();
    P.get_or_init(|| {
        let pasta = std::env::temp_dir().join("Audiophile");
        if e_hd(&pasta) != Some(false) {
            return None;
        }
        std::fs::create_dir_all(&pasta).ok()?;
        let dia = std::time::Duration::from_secs(86_400);
        if let Ok(ler) = std::fs::read_dir(&pasta) {
            for e in ler.filter_map(Result::ok) {
                let velho = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|d| d > dia);
                if velho && e.file_name().to_string_lossy().contains(MARCA_PARCIAL) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        Some(pasta)
    })
    .clone()
}

/// Onde o arquivo é montado antes de ir para o lugar: ao lado do destino (`nome.part.ext`), ou no SSD
/// quando o destino é um HD.
pub fn parcial(destino: &Path) -> PathBuf {
    let ext = destino
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    if e_hd(destino.parent().unwrap_or(destino)) == Some(true)
        && let Some(p) = pasta_de_trabalho()
    {
        return p.join(format!("{}{MARCA_PARCIAL}.{ext}", aleatorio()));
    }
    let stem = destino
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    destino.with_file_name(format!("{stem}{MARCA_PARCIAL}.{ext}"))
}

fn aleatorio() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    );
    h.write_u64(std::process::id().into());
    format!("{:016x}", h.finish())
}

/// Move o arquivo montado para o lugar. Entre unidades diferentes: copia para `final.part.ext` ao lado e
/// renomeia (o nome definitivo só aparece com o arquivo completo).
pub fn colocar(tmp: &Path, final_: &Path) -> std::io::Result<()> {
    if let Some(p) = final_.parent() {
        std::fs::create_dir_all(p)?;
    }
    match std::fs::rename(tmp, final_) {
        Ok(()) => return Ok(()),
        Err(e) if unidade(tmp).is_some() && unidade(tmp) == unidade(final_) => return Err(e),
        Err(_) => {}
    }
    let stem = final_
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = final_
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    let lado = final_.with_file_name(format!("{stem}{MARCA_PARCIAL}.{ext}"));
    let r = std::fs::copy(tmp, &lado).and_then(|_| std::fs::rename(&lado, final_));
    if r.is_err() {
        let _ = std::fs::remove_file(&lado);
    }
    r?;
    let _ = std::fs::remove_file(tmp);
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;

    #[test]
    fn unidades() {
        #[cfg(windows)]
        {
            assert_eq!(unidade(Path::new(r"d:\x\y")), Some("D:".into()));
            assert_eq!(unidade(Path::new(r"\\servidor\pasta\x")), None);
            // o disco do sistema responde sem administrador (HD ou SSD); disco virtual (CI) pode não
            // dizer, então só não pode travar nem quebrar
            let _ = e_hd(Path::new(r"C:\"));
        }
    }

    #[test]
    fn colocar_na_mesma_unidade_e_parcial_ao_lado() {
        let t = Tmp::new("discos-colocar");
        let tmp = t.0.join("a.part.opus");
        std::fs::write(&tmp, b"x").unwrap();
        let fim = t.0.join("sub").join("a.opus");
        colocar(&tmp, &fim).unwrap();
        assert!(fim.exists() && !tmp.exists());
        if e_hd(&t.0) != Some(true) {
            assert_eq!(parcial(&fim), t.0.join("sub").join("a.part.opus"));
        }
    }
}
