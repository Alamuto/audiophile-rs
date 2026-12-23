//! Segredos dos serviços (chave e segredo da API do Last.fm, sessão, token do ListenBrainz, senha do Soulseek), num
//! arquivo à parte na pasta de dados: a configuração pode ser copiada ou mostrada sem expor nada.
//! Nunca vão para os logs.
//!
//! No Windows, o arquivo do app instalado é cifrado com a DPAPI: só esta conta, neste computador, o abre. Isso
//! protege a cópia do arquivo (um backup, um pendrive), não protege de um programa rodando na mesma conta. O perfil
//! portátil fica em texto, porque é feito para ir de um computador a outro. `audiophile credenciais texto` volta ao
//! texto puro, o que é preciso antes de abrir uma versão do app que ainda não conhece o arquivo cifrado.
//!
//! "Não consegui ler" nunca é "está vazio": quem muda uma senha relê o arquivo antes e, se ele não abre, não grava.

use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Credenciais {
    pub lastfm: CredLastfm,
    pub listenbrainz: CredListenBrainz,
    pub soulseek: CredSoulseek,
    pub acoustid: CredAcoustId,
}

#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CredLastfm {
    pub chave_api: String,
    pub segredo: String,
    pub sessao: String,
}

#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CredListenBrainz {
    pub token: String,
}

#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CredSoulseek {
    pub senha: String,
}

/// Chave de aplicação do AcoustID (criada pelo usuário em acoustid.org; nunca vem embutida).
#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CredAcoustId {
    pub chave: String,
}

// sem `Debug` derivado: um `{:?}` por engano não pode imprimir segredo
impl std::fmt::Debug for Credenciais {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credenciais")
            .field("lastfm_chaves", &(!self.lastfm.chave_api.is_empty()))
            .field("lastfm_sessao", &(!self.lastfm.sessao.is_empty()))
            .field("listenbrainz_token", &(!self.listenbrainz.token.is_empty()))
            .field("soulseek_senha", &(!self.soulseek.senha.is_empty()))
            .field("acoustid_chave", &(!self.acoustid.chave.is_empty()))
            .finish()
    }
}

impl Credenciais {
    pub fn chaves_lastfm(&self) -> core_meta::lastfm::Chaves {
        core_meta::lastfm::Chaves {
            api: self.lastfm.chave_api.clone(),
            segredo: self.lastfm.segredo.clone(),
        }
    }
}

const CABECALHO: &str = "\
# Segredos dos serviços do Audiophile. Não compartilhe este arquivo.
";
const CABECALHO_CIFRADO: &str = "\
# Cifrado para esta conta do Windows: não abre em outra conta nem em outro computador.
# Antes de voltar a uma versão do app anterior à que cifrou, rode: audiophile credenciais texto
";
/// Em texto puro porque a pessoa pediu (`audiophile credenciais texto`): o app não cifra de novo sozinho.
const TEXTO_PEDIDO: &str = "texto_puro";
const CIFRADO: &str = "dpapi";

/// Como os segredos estão no disco.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forma {
    Cifrado,
    Texto,
    /// texto puro, a pedido
    TextoPedido,
}

enum Lido {
    Nada,
    Certo(Credenciais, Forma),
    /// Cifrado por outra conta ou outro computador, ou depois de a senha do Windows ser redefinida.
    OutraConta,
}

/// O arquivo das credenciais e como guardá-lo.
#[derive(Debug, Clone)]
pub struct Cofre {
    arquivo: PathBuf,
    /// cifrar o que ainda está em texto; sem isto, cada arquivo segue na forma em que está
    cifrar: bool,
}

impl Cofre {
    pub fn novo(arquivo: PathBuf, cifrar: bool) -> Self {
        Cofre {
            arquivo,
            cifrar: cifrar && cfg!(windows),
        }
    }

    /// O arquivo que não existe vale como vazio, e o que é de outra conta também (os segredos dele não servem
    /// aqui). O que não abre ou não se entende é erro.
    pub fn ler(&self) -> Result<Credenciais> {
        Ok(match self.abrir()? {
            Lido::Certo(c, _) => c,
            Lido::Nada => Credenciais::default(),
            Lido::OutraConta => {
                warn!("as credenciais foram cifradas por outra conta ou outro computador: é preciso entrar de novo");
                Credenciais::default()
            }
        })
    }

    pub fn forma(&self) -> Result<Option<Forma>> {
        Ok(match self.abrir()? {
            Lido::Certo(_, f) => Some(f),
            Lido::OutraConta => Some(Forma::Cifrado),
            Lido::Nada => None,
        })
    }

    /// Relê, muda e grava. Se não der para ler, nada é gravado.
    pub fn mudar(&self, f: impl FnOnce(&mut Credenciais)) -> Result<Credenciais> {
        let (mut c, forma) = match self.abrir()? {
            Lido::Certo(c, forma) => (c, Some(forma)),
            Lido::Nada => (Credenciais::default(), None),
            Lido::OutraConta => {
                // já está cifrado: guardá-lo ao lado não expõe nada, e serve se a conta voltar a abri-lo
                self.por_de_lado()?;
                (Credenciais::default(), cfg!(windows).then_some(Forma::Cifrado))
            }
        };
        f(&mut c);
        match forma {
            Some(Forma::Cifrado) => self.gravar(&c, Forma::Cifrado)?,
            Some(Forma::Texto) | None if self.cifrar => {
                if let Err(e) = self.gravar(&c, Forma::Cifrado) {
                    // pior que o texto puro de sempre seria a pessoa não conseguir entrar
                    warn!("não deu para cifrar as credenciais, ficam em texto: {e}");
                    self.gravar(&c, Forma::Texto)?;
                }
            }
            _ => self.gravar(&c, forma.unwrap_or(Forma::Texto))?,
        }
        Ok(c)
    }

    /// Cifra o que ainda está em texto puro, se for o caso. O arquivo antigo só sai depois de o novo ser relido do
    /// disco e conferido; qualquer falha o deixa como estava. Devolve se cifrou.
    pub fn migrar(&self) -> Result<bool> {
        if !self.cifrar {
            return Ok(false);
        }
        let Lido::Certo(c, Forma::Texto) = self.abrir()? else {
            return Ok(false);
        };
        self.gravar(&c, Forma::Cifrado)?;
        info!("credenciais cifradas para esta conta do Windows");
        Ok(true)
    }

    /// Troca a forma a pedido da pessoa. Devolve se havia o que trocar.
    pub fn trocar_forma(&self, forma: Forma) -> Result<bool> {
        match self.abrir()? {
            Lido::Certo(c, _) => self.gravar(&c, forma).map(|()| true),
            Lido::Nada => Ok(false),
            Lido::OutraConta => Err(Error::new(
                ErrorKind::PermissionDenied,
                "o arquivo foi cifrado por outra conta do Windows ou em outro computador",
            )),
        }
    }

    fn abrir(&self) -> Result<Lido> {
        let bytes = match ler_insistindo(&self.arquivo) {
            Ok(b) => b,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Lido::Nada),
            Err(e) => return Err(Error::new(e.kind(), format!("{}: {e}", self.ilegivel()))),
        };
        // o que sobra de uma queda de energia no meio de uma gravação: não há segredo ali
        if bytes.iter().all(|b| *b == 0 || b.is_ascii_whitespace()) {
            return Ok(Lido::Nada);
        }
        // o motivo do toml cita o trecho do arquivo, que é segredo: fica só o recado
        let ruim = || Error::new(ErrorKind::InvalidData, self.ilegivel());
        let mut t: toml::Table = std::str::from_utf8(&bytes)
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or_else(ruim)?;
        if let Some(v) = t.get(CIFRADO) {
            let b = v.as_str().and_then(|v| STANDARD.decode(v).ok()).ok_or_else(ruim)?;
            let Ok(claro) = dpapi::abrir(&b) else {
                return Ok(Lido::OutraConta);
            };
            let c = std::str::from_utf8(&claro).ok().and_then(|s| toml::from_str(s).ok());
            return Ok(Lido::Certo(c.ok_or_else(ruim)?, Forma::Cifrado));
        }
        let pedido = t.remove(TEXTO_PEDIDO).and_then(|v| v.as_bool()) == Some(true);
        let c = t.try_into().map_err(|_| ruim())?;
        Ok(Lido::Certo(c, if pedido { Forma::TextoPedido } else { Forma::Texto }))
    }

    fn ilegivel(&self) -> String {
        i18n::trf!(
            "não consegui ler o arquivo das senhas ({arquivo}); nada foi gravado por cima dele",
            arquivo = self.arquivo.display()
        )
    }

    /// Grava ao lado, relê do disco e só então põe no lugar.
    fn gravar(&self, c: &Credenciais, forma: Forma) -> Result<()> {
        let corpo = toml::to_string_pretty(c).map_err(Error::other)?;
        let texto = match forma {
            Forma::Cifrado => {
                let b = STANDARD.encode(dpapi::fechar(corpo.as_bytes())?);
                format!("{CABECALHO}{CABECALHO_CIFRADO}\n{CIFRADO} = \"{b}\"\n")
            }
            Forma::Texto => format!("{CABECALHO}\n{corpo}"),
            Forma::TextoPedido => format!("{CABECALHO}\n{TEXTO_PEDIDO} = true\n\n{corpo}"),
        };
        if let Some(p) = self.arquivo.parent() {
            std::fs::create_dir_all(p)?;
        }
        let novo = Cofre {
            arquivo: self.arquivo.with_extension("toml.tmp"),
            cifrar: false,
        };
        let feito = (|| {
            let mut f = std::fs::File::create(&novo.arquivo)?;
            f.write_all(texto.as_bytes())?;
            f.sync_all()?;
            drop(f);
            match novo.abrir()? {
                Lido::Certo(l, f) if l == *c && f == forma => {}
                _ => return Err(Error::other("o que foi gravado não é o que se leu de volta")),
            }
            std::fs::rename(&novo.arquivo, &self.arquivo)
        })();
        if feito.is_err() {
            let _ = std::fs::remove_file(&novo.arquivo);
        }
        feito
    }

    fn por_de_lado(&self) -> Result<()> {
        let livre = (1..)
            .map(|n| self.arquivo.with_extension(format!("toml.outra-conta-{n}")))
            .find(|p| !p.exists())
            .expect("há sempre um nome livre");
        std::fs::rename(&self.arquivo, livre)
    }
}

/// O antivírus ou um backup pode segurar o arquivo por um instante.
fn ler_insistindo(p: &Path) -> Result<Vec<u8>> {
    for _ in 0..4 {
        match std::fs::read(p) {
            Err(e) if e.kind() != ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(50)),
            r => return r,
        }
    }
    std::fs::read(p)
}

#[cfg(windows)]
mod dpapi {
    use std::io::{Error, Result};
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };

    fn entrada(b: &[u8]) -> Result<CRYPT_INTEGER_BLOB> {
        Ok(CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(b.len()).map_err(Error::other)?,
            // a API recebe `*mut`, mas só lê a entrada
            pbData: b.as_ptr().cast_mut(),
        })
    }

    fn saida(certo: i32, b: CRYPT_INTEGER_BLOB) -> Result<Vec<u8>> {
        if certo == 0 {
            return Err(Error::last_os_error());
        }
        // SAFETY: a chamada deu certo, então `pbData` aponta para `cbData` bytes que ela alocou e agora são nossos.
        unsafe {
            let v = std::slice::from_raw_parts(b.pbData, b.cbData as usize).to_vec();
            // o texto aberto não fica na memória devolvida ao sistema
            std::ptr::write_bytes(b.pbData, 0, b.cbData as usize);
            LocalFree(b.pbData.cast());
            Ok(v)
        }
    }

    pub(super) fn fechar(claro: &[u8]) -> Result<Vec<u8>> {
        let e = entrada(claro)?;
        let mut s = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };
        // SAFETY: entrada e saída vivem durante a chamada; os outros ponteiros são opcionais.
        let certo = unsafe {
            CryptProtectData(
                &raw const e,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &raw mut s,
            )
        };
        saida(certo, s)
    }

    pub(super) fn abrir(cifrado: &[u8]) -> Result<Vec<u8>> {
        let e = entrada(cifrado)?;
        let mut s = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };
        // SAFETY: como em `fechar`.
        let certo = unsafe {
            CryptUnprotectData(
                &raw const e,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &raw mut s,
            )
        };
        saida(certo, s)
    }
}

/// Fora do Windows não há DPAPI: um arquivo cifrado que venha de lá é de outro computador.
#[cfg(not(windows))]
mod dpapi {
    use std::io::{ErrorKind, Result};

    pub(super) fn fechar(_: &[u8]) -> Result<Vec<u8>> {
        Err(ErrorKind::Unsupported.into())
    }
    pub(super) fn abrir(_: &[u8]) -> Result<Vec<u8>> {
        Err(ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const SENHA: &str = "senha-de-verdade";

    fn cheias() -> Credenciais {
        let mut c = Credenciais::default();
        c.listenbrainz.token = "segredo-de-verdade".into();
        c.soulseek.senha = SENHA.into();
        c.acoustid.chave = "chave-de-verdade".into();
        c
    }

    struct Pasta(PathBuf);
    impl Pasta {
        fn nova(nome: &str) -> Self {
            let d = std::env::temp_dir().join(format!("audiophile-cred-{nome}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Pasta(d)
        }
        fn arquivo(&self) -> PathBuf {
            self.0.join("credenciais.toml")
        }
        /// Em quantos arquivos da pasta a senha aparece em claro.
        fn em_claro(&self) -> usize {
            std::fs::read_dir(&self.0)
                .unwrap()
                .flatten()
                .filter(|e| String::from_utf8_lossy(&std::fs::read(e.path()).unwrap_or_default()).contains(SENHA))
                .count()
        }
    }
    impl Drop for Pasta {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Como a 2.3.0 e as anteriores gravavam.
    fn como_antes(p: &Path, c: &Credenciais) {
        let corpo = toml::to_string_pretty(c).unwrap();
        std::fs::write(
            p,
            format!("# Segredos dos serviços do Audiophile. Não compartilhe este arquivo.\n\n{corpo}"),
        )
        .unwrap();
    }

    #[test]
    fn debug_nao_mostra_segredo() {
        let d = format!("{:?}", cheias());
        assert!(!d.contains("de-verdade"), "{d}");
        assert!(d.contains("listenbrainz_token: true"));
    }

    #[test]
    fn o_portatil_segue_em_texto_e_abre_em_qualquer_lugar() {
        let p = Pasta::nova("texto");
        let c = Cofre::novo(p.arquivo(), false);
        assert_eq!(c.ler().unwrap(), Credenciais::default());
        assert_eq!(c.mudar(|c| *c = cheias()).unwrap(), cheias());
        assert!(!c.migrar().unwrap());
        assert_eq!(c.forma().unwrap(), Some(Forma::Texto));
        // é o mesmo arquivo que as versões anteriores leem
        let t = std::fs::read_to_string(p.arquivo()).unwrap();
        assert!(toml::from_str::<Credenciais>(&t).unwrap() == cheias());
    }

    #[cfg(windows)]
    #[test]
    fn cifra_o_arquivo_antigo_sem_perder_nada_e_volta_a_pedido() {
        let p = Pasta::nova("migrar");
        como_antes(&p.arquivo(), &cheias());
        // o resto de uma gravação interrompida das versões anteriores também some
        como_antes(&p.0.join("credenciais.toml.tmp"), &cheias());
        let c = Cofre::novo(p.arquivo(), true);
        assert_eq!(p.em_claro(), 2);
        assert!(c.migrar().unwrap());
        assert_eq!(p.em_claro(), 0);
        assert_eq!(c.ler().unwrap(), cheias());
        assert!(!c.migrar().unwrap(), "só uma vez");
        // mudar uma não mexe nas outras, nem em outro cofre que não cifra (`--dados`)
        for c in [&c, &Cofre::novo(p.arquivo(), false)] {
            let n = c.mudar(|c| c.lastfm.sessao = "nova".into()).unwrap();
            assert_eq!(n.soulseek.senha, SENHA);
            assert_eq!((c.ler().unwrap(), p.em_claro()), (n, 0));
        }
        // a volta: fica em texto, legível pela versão antiga, e o app não cifra de novo sozinho
        assert!(c.trocar_forma(Forma::TextoPedido).unwrap());
        assert!(!c.migrar().unwrap());
        c.mudar(|c| c.lastfm.sessao.clear()).unwrap();
        assert_eq!(c.forma().unwrap(), Some(Forma::TextoPedido));
        let t = std::fs::read_to_string(p.arquivo()).unwrap();
        assert!(toml::from_str::<Credenciais>(&t).unwrap() == cheias());
        assert!(c.trocar_forma(Forma::Cifrado).unwrap());
        assert_eq!((c.ler().unwrap(), p.em_claro()), (cheias(), 0));
    }

    #[cfg(windows)]
    #[test]
    fn arquivo_preso_nao_vira_vazio_nem_perde_as_outras_senhas() {
        use std::os::windows::fs::OpenOptionsExt as _;
        let p = Pasta::nova("preso");
        como_antes(&p.arquivo(), &cheias());
        for cifrar in [true, false] {
            let c = Cofre::novo(p.arquivo(), cifrar);
            let antes = std::fs::read(p.arquivo()).unwrap();
            let preso = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(p.arquivo())
                .unwrap();
            assert!(c.ler().is_err() && c.migrar().is_err() == cifrar);
            assert!(c.mudar(|c| c.lastfm.sessao = "nova".into()).is_err());
            drop(preso);
            assert_eq!(std::fs::read(p.arquivo()).unwrap(), antes);
            assert_eq!(
                c.mudar(|c| c.lastfm.sessao = "nova".into()).unwrap().soulseek.senha,
                SENHA
            );
        }
        assert_eq!(std::fs::read_dir(&p.0).unwrap().count(), 1);
    }

    #[test]
    fn arquivo_ilegivel_fica_como_esta_e_nao_vira_copia() {
        let p = Pasta::nova("ilegivel");
        let c = Cofre::novo(p.arquivo(), true);
        let quebrado = format!("[soulseek]\nsenha = \"{SENHA}\nx");
        std::fs::write(p.arquivo(), &quebrado).unwrap();
        for e in [
            c.ler().unwrap_err(),
            c.migrar().map(|_| ()).err().unwrap_or_else(|| Error::other("")),
            c.mudar(|c| c.lastfm.sessao = "nova".into()).unwrap_err(),
        ] {
            assert!(!e.to_string().contains(SENHA), "o motivo mostrou a senha");
        }
        assert_eq!(std::fs::read_to_string(p.arquivo()).unwrap(), quebrado);
        assert_eq!((std::fs::read_dir(&p.0).unwrap().count(), p.em_claro()), (1, 1));
        // só zeros, de uma queda de energia: não há o que perder
        std::fs::write(p.arquivo(), [0u8; 64]).unwrap();
        assert_eq!(c.mudar(|c| *c = cheias()).unwrap(), cheias());
        assert_eq!(c.ler().unwrap(), cheias());
    }

    #[test]
    fn o_cifrado_de_outra_conta_nao_tranca_a_pessoa_nem_se_perde() {
        let p = Pasta::nova("outra-conta");
        let c = Cofre::novo(p.arquivo(), true);
        let alheio = format!("dpapi = \"{}\"\n", STANDARD.encode(b"cifrado em outro computador"));
        std::fs::write(p.arquivo(), &alheio).unwrap();
        assert_eq!(c.ler().unwrap(), Credenciais::default());
        assert!(!c.migrar().unwrap() && c.trocar_forma(Forma::TextoPedido).is_err());
        assert_eq!(std::fs::read_to_string(p.arquivo()).unwrap(), alheio);
        if cfg!(windows) {
            assert_eq!(c.mudar(|c| *c = cheias()).unwrap(), cheias());
            assert_eq!(c.ler().unwrap(), cheias());
            assert_eq!(p.em_claro(), 0);
            let lado = p.0.join("credenciais.toml.outra-conta-1");
            assert_eq!(std::fs::read_to_string(lado).unwrap(), alheio);
        }
    }

    #[cfg(windows)]
    #[test]
    fn o_motor_se_recupera_de_um_arquivo_preso_ao_abrir() {
        use std::os::windows::fs::OpenOptionsExt as _;
        let p = Pasta::nova("motor");
        let locais = crate::Locais::em(&p.0);
        // só o app instalado cifra sozinho
        assert!(crate::Locais::padrao().cofre().cifrar && !locais.cofre().cifrar);
        como_antes(&p.arquivo(), &cheias());
        let preso = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(p.arquivo())
            .unwrap();
        let m = crate::Motor::abrir(locais).unwrap();
        assert!(m.mudar_credenciais(|c| c.lastfm.sessao = "nova".into()).is_err());
        drop(preso);
        assert_eq!(m.credenciais(), cheias());
        m.mudar_credenciais(|c| c.lastfm.sessao = "nova".into()).unwrap();
        assert_eq!(m.credenciais().soulseek.senha, SENHA);
        assert_eq!(m.locais().cofre().ler().unwrap(), m.credenciais());
    }
}
