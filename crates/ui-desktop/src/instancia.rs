//! Instância única por perfil (R9, questionário R8 item 8a): abrir um arquivo com o app já aberto manda o
//! arquivo para a janela aberta, em vez de abrir uma segunda janela; abrir o app de novo só traz a janela
//! para a frente.
//!
//! A primeira cópia escuta em 127.0.0.1 (porta livre qualquer) e grava a porta e um código secreto em
//! `instancia.json`, no perfil (só o usuário lê). A segunda lê o arquivo, manda o código e o pedido numa
//! linha de JSON e fecha. No Windows um mutex nomeado por perfil põe em fila as cópias que abrem juntas
//! (vários arquivos selecionados no Explorer abrem várias cópias ao mesmo tempo), e outro, que a primeira
//! segura enquanto viver, garante que só exista uma mesmo quando ela demora a responder.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use core_model::trava::Trava as _;
use serde::{Deserialize, Serialize};

use crate::sistema::ComandoSistema;

const ARQUIVO: &str = "instancia.json";

/// Quanto a segunda cópia espera a primeira responder (abrindo) ou terminar de sair (fechando).
const ESPERA: Duration = Duration::from_secs(20);

/// O que a segunda cópia pede à primeira.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pedido {
    /// Traz a janela para a frente.
    Mostrar,
    /// Toca o arquivo (com a pasta dele na fila) e traz a janela.
    Abrir(PathBuf),
}

#[derive(Serialize, Deserialize)]
struct Endereco {
    porta: u16,
    codigo: String,
}

#[derive(Serialize, Deserialize)]
struct Mensagem {
    codigo: String,
    pedido: Pedido,
}

/// A escuta da primeira cópia, até a interface pedir os pedidos.
static ESCUTA: Mutex<Option<(TcpListener, String)>> = Mutex::new(None);

/// FNV-1a de 64 bits: estável entre versões (o nome do mutex não pode mudar de uma compilação para outra).
fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
    })
}

fn chave_do_perfil(dados: &Path) -> String {
    let p = std::fs::canonicalize(dados).unwrap_or_else(|_| dados.to_path_buf());
    format!(
        "{:016x}",
        fnv(&core_model::chaves::caixa_do_caminho(&p.to_string_lossy()))
    )
}

/// 128 bits imprevisíveis para quem não lê o perfil (o `RandomState` do std é semeado pelo sistema).
fn codigo_novo() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut s = String::new();
    for i in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
        );
        h.write_u32(std::process::id());
        s.push_str(&format!("{:016x}", h.finish()));
    }
    s
}

/// Tenta entregar o pedido a uma cópia já aberta. `true`: entregue (esta cópia fecha).
fn entregar(dados: &Path, pedido: &Pedido) -> bool {
    let Ok(texto) = std::fs::read_to_string(dados.join(ARQUIVO)) else {
        return false;
    };
    let Ok(end) = serde_json::from_str::<Endereco>(&texto) else {
        return false;
    };
    let alvo = SocketAddr::from(([127, 0, 0, 1], end.porta));
    let Ok(mut s) = TcpStream::connect_timeout(&alvo, Duration::from_millis(800)) else {
        return false;
    };
    // a primeira só responde com a janela pronta: uma biblioteca grande pode demorar a abrir
    let _ = s.set_read_timeout(Some(ESPERA));
    let Ok(mut linha) = serde_json::to_string(&Mensagem {
        codigo: end.codigo,
        pedido: pedido.clone(),
    }) else {
        return false;
    };
    linha.push('\n');
    if s.write_all(linha.as_bytes()).is_err() {
        return false;
    }
    let mut resposta = String::new();
    BufReader::new(s).read_line(&mut resposta).is_ok() && resposta.trim() == "ok"
}

/// Vira a primeira cópia: escuta e grava o endereço no perfil.
fn assumir(dados: &Path) -> std::io::Result<()> {
    let l = TcpListener::bind(("127.0.0.1", 0))?;
    let codigo = codigo_novo();
    let end = Endereco {
        porta: l.local_addr()?.port(),
        codigo: codigo.clone(),
    };
    std::fs::create_dir_all(dados)?;
    let tmp = dados.join(format!("{ARQUIVO}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec(&end).map_err(std::io::Error::other)?)?;
    std::fs::rename(&tmp, dados.join(ARQUIVO))?;
    *ESCUTA.trava() = Some((l, codigo));
    Ok(())
}

#[cfg(windows)]
struct Fila(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Fila {
    /// Espera a vez (até 5 s) no mutex do perfil.
    fn entrar(chave: &str) -> Option<Self> {
        use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
        use windows::core::HSTRING;
        let nome = HSTRING::from(format!("Local\\audiophile-{chave}"));
        // SAFETY: nome válido; o handle fica com a Fila e é fechado no drop
        unsafe {
            let h = CreateMutexW(None, false, &nome).ok()?;
            let _ = WaitForSingleObject(h, 5_000);
            Some(Fila(h))
        }
    }
}

#[cfg(windows)]
impl Drop for Fila {
    fn drop(&mut self) {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::ReleaseMutex;
        // SAFETY: o handle é nosso
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

/// Marca esta cópia como a aberta do perfil: um mutex que o Windows solta sozinho quando o processo acaba
/// (mesmo numa queda). `false`: outra cópia viva já o tem.
#[cfg(windows)]
fn marcar_viva(chave: &str) -> bool {
    use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::core::HSTRING;
    let nome = HSTRING::from(format!("Local\\audiophile-aberta-{chave}"));
    // SAFETY: nome válido; com sucesso o handle fica aberto até o fim do processo, de propósito
    unsafe {
        let Ok(h) = CreateMutexW(None, false, &nome) else {
            // sem como saber: não impede o app de abrir
            return true;
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(h);
            return false;
        }
    }
    true
}

#[cfg(not(windows))]
fn marcar_viva(_: &str) -> bool {
    true
}

/// `true`: outra cópia deste perfil já está aberta e recebeu o pedido; esta deve fechar. `false`: esta é a
/// primeira (ou a outra não respondeu): segue abrindo e, com a janela pronta, chama [`ouvir`].
pub fn reivindicar(dados: &Path, pedido: &Pedido) -> bool {
    reivindicar_em(dados, pedido, ESPERA)
}

fn reivindicar_em(dados: &Path, pedido: &Pedido, espera: Duration) -> bool {
    let chave = chave_do_perfil(dados);
    #[cfg(windows)]
    let _fila = Fila::entrar(&chave);
    // esta cópia foi chamada pelo usuário: cede à outra o direito de vir para a frente
    #[cfg(windows)]
    // SAFETY: só muda quem pode trazer a própria janela para a frente
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    let fim = std::time::Instant::now() + espera;
    loop {
        if entregar(dados, pedido) {
            return true;
        }
        if marcar_viva(&chave) {
            break;
        }
        // há outra viva que não respondeu: abrindo ou saindo. Nunca duas no mesmo perfil
        if std::time::Instant::now() >= fim {
            tracing::warn!("instância única: a cópia aberta não respondeu; esta fecha");
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    if let Err(e) = assumir(dados) {
        tracing::warn!("instância única: não consegui escutar ({e}); outras cópias vão abrir janelas próprias");
    }
    false
}

fn atender(s: TcpStream, codigo: &str, tx: &async_channel::Sender<ComandoSistema>) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let mut leitor = BufReader::new(match s.try_clone() {
        Ok(c) => c,
        Err(_) => return,
    });
    let mut linha = String::new();
    // um pedido por conexão, e curto (um caminho)
    if leitor.by_ref().take(64 * 1024).read_line(&mut linha).is_err() {
        return;
    }
    let Ok(m) = serde_json::from_str::<Mensagem>(&linha) else {
        return;
    };
    if m.codigo != codigo {
        return;
    }
    let c = match m.pedido {
        Pedido::Mostrar => ComandoSistema::Mostrar,
        Pedido::Abrir(p) => ComandoSistema::Abrir(p),
    };
    let ok = tx.try_send(c).is_ok();
    let mut s = s;
    let _ = s.write_all(if ok { b"ok\n" } else { b"fechando\n" });
}

/// Passa a atender as outras cópias (uma linha por conexão), mandando os pedidos para a interface.
pub fn ouvir(tx: async_channel::Sender<ComandoSistema>) {
    let Some((l, codigo)) = ESCUTA.trava().take() else {
        return;
    };
    let _ = std::thread::Builder::new().name("instancia".into()).spawn(move || {
        for s in l.incoming().flatten() {
            atender(s, &codigo, &tx);
        }
    });
}

/// Ao sair: o endereço deixa de valer (a próxima cópia nem tenta).
pub fn largar(dados: &Path) {
    let _ = std::fs::remove_file(dados.join(ARQUIVO));
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta(nome: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("audiophile-instancia-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_segunda_copia_entrega_e_a_primeira_recebe() {
        let d = pasta("entrega");
        assert!(!reivindicar(&d, &Pedido::Mostrar), "ninguém aberto: esta é a primeira");
        let (tx, rx) = async_channel::unbounded();
        ouvir(tx);
        let arq = d.join("faixa.flac");
        assert!(reivindicar(&d, &Pedido::Abrir(arq.clone())), "a primeira recebe");
        match rx.recv_blocking().unwrap() {
            ComandoSistema::Abrir(p) => assert_eq!(p, arq),
            outro => panic!("{outro:?}"),
        }
        assert!(reivindicar(&d, &Pedido::Mostrar));
        assert!(matches!(rx.recv_blocking().unwrap(), ComandoSistema::Mostrar));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn codigo_errado_ou_endereco_velho_nao_entregam() {
        let d = pasta("codigo");
        // endereço de uma cópia que fechou sem limpar: ninguém escuta, então esta vira a primeira
        std::fs::write(d.join(ARQUIVO), r#"{"porta":1,"codigo":"x"}"#).unwrap();
        assert!(!entregar(&d, &Pedido::Mostrar));
        // alguém escutando, mas o código no arquivo não é o dele
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let porta = l.local_addr().unwrap().port();
        let (tx, rx) = async_channel::unbounded();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                atender(s, "certo", &tx);
            }
        });
        std::fs::write(d.join(ARQUIVO), format!(r#"{{"porta":{porta},"codigo":"errado"}}"#)).unwrap();
        assert!(!entregar(&d, &Pedido::Mostrar), "código errado: recusado");
        assert!(rx.try_recv().is_err());
        std::fs::write(d.join(ARQUIVO), format!(r#"{{"porta":{porta},"codigo":"certo"}}"#)).unwrap();
        assert!(entregar(&d, &Pedido::Mostrar));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A primeira existe mas ainda não escuta (ou está saindo): a segunda não abre outra janela.
    #[cfg(windows)]
    #[test]
    fn com_uma_viva_que_nao_responde_a_segunda_nao_abre() {
        let d = pasta("viva");
        assert!(marcar_viva(&chave_do_perfil(&d)));
        assert!(reivindicar_em(&d, &Pedido::Mostrar, Duration::from_millis(300)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn perfis_diferentes_chaves_diferentes() {
        assert_ne!(chave_do_perfil(Path::new("C:/a")), chave_do_perfil(Path::new("C:/b")));
        assert_eq!(
            chave_do_perfil(Path::new("C:/A/x")) == chave_do_perfil(Path::new("c:/a/X")),
            core_model::chaves::CAIXA_NAO_CONTA
        );
        assert_ne!(codigo_novo(), codigo_novo());
    }
}
