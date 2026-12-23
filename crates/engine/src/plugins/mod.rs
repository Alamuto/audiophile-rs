//! Plugins: programas à parte que trazem letras, dados, links equivalentes ou arquivos.
//!
//! Aceita os pacotes `.fext` (ou `.zip`) com `extension.json` e o programa. O que cada um pode fazer sai de
//! [`regras`], um arquivo de dados. Um plugin é um programa de terceiros rodando com os direitos da pessoa:
//! instalar é sempre um pedido dela, e as regras leem o que ele declara, não o que ele faz por dentro.

mod ambiente;
pub mod bloqueio;
pub mod estado;
pub mod ficha;
pub mod fonte;
pub mod navegador;
mod processo;
mod rede_publica;
pub mod regras;
mod relatar;
mod retomar;
pub mod rodar;
pub mod servico;
mod site;
pub mod usar;

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub use bloqueio::Bloqueios;
pub use estado::Estado;
pub use ficha::{Ficha, Tipo};
pub use navegador::{FichaNavegador, Situacao};
pub use regras::{Decisao, Efeito, Regras};
pub use usar::{Achado, ImagemDePlugin};

const MAX_ARQUIVOS: usize = 256;
const MAX_BYTES: u64 = 1024 * 1024 * 1024;
/// O navegador dos plugins é bem maior que um plugin: valem estes, com as mesmas proteções.
const NAV_MAX_ARQUIVOS: usize = 8192;
const NAV_MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const CABECALHO: &[u8; 5] = b"FEXT\x01";
/// A chave do formato `.fext`, pública: protege contra pacote estragado, não é segredo. É parte do formato, não
/// pode mudar.
const CHAVE: &[u8; 32] = b"Flacora extension package key v1";

const EXEMPLO: &str = "\
# Suas regras para os plugins. Somam-se às do app e nunca as afrouxam.
#
# efeito: \"avisar\", \"confirmar\" ou \"recusar\"
# tipos:  \"baixar\", \"links\", \"letras\", \"dados\" (sem a linha = todos)
#
# [[regra]]
# nome = \"Exemplo\"
# servicos = [\"Nome do serviço\"]
# sites = [\"exemplo.com\"]
# tipos = [\"baixar\"]
# efeito = \"recusar\"
# motivo = \"a frase que aparece na tela\"
";

/// Um plugin instalado, já com as regras aplicadas à ficha.
#[derive(Debug, Clone)]
pub struct Plugin {
    pub pasta: PathBuf,
    pub ficha: Ficha,
    pub decisao: Decisao,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ErroPlugin {
    #[error("{0}")]
    Pacote(String),
    #[error("{plugin}: {motivo}")]
    Recusado { plugin: String, motivo: String },
    /// falta a pessoa confirmar
    #[error("{plugin}: {motivo}")]
    Confirmar { plugin: String, motivo: String },
}

fn pacote(e: impl std::fmt::Display) -> ErroPlugin {
    ErroPlugin::Pacote(e.to_string())
}

/// Onde os plugins moram.
#[derive(Debug, Clone)]
pub struct Plugins {
    raiz: PathBuf,
}

impl Plugins {
    pub fn em(dados: &Path) -> Self {
        Plugins {
            raiz: dados.join("plugins"),
        }
    }

    /// As regras da pessoa.
    pub fn arquivo_de_regras(&self) -> PathBuf {
        self.raiz.join("regras.toml")
    }

    pub fn regras(&self) -> (Regras, Option<String>) {
        Regras::com_arquivo(&self.arquivo_de_regras())
    }

    /// Cria o arquivo de regras da pessoa com um exemplo comentado, se ainda não existe.
    pub fn criar_regras(&self) -> std::io::Result<PathBuf> {
        let f = self.arquivo_de_regras();
        if !f.exists() {
            std::fs::create_dir_all(&self.raiz)?;
            std::fs::write(&f, EXEMPLO)?;
        }
        Ok(f)
    }

    fn arquivo_de_estado(&self) -> PathBuf {
        self.raiz.join("estado.json")
    }

    pub fn estado(&self) -> Estado {
        Estado::ler(&self.arquivo_de_estado())
    }

    /// Para mudar e gravar: se o arquivo existe e não abre, é erro (gravar apagaria as escolhas da pessoa).
    fn estado_para_mudar(&self) -> std::io::Result<Estado> {
        core_library::guardado::ler_para_mudar(&self.arquivo_de_estado())
    }

    pub fn ligar(&self, id: &str, sim: bool) -> std::io::Result<()> {
        let mut e = self.estado_para_mudar()?;
        if sim {
            e.desligados.remove(id);
        } else {
            e.desligados.insert(id.to_owned());
        }
        e.gravar(&self.arquivo_de_estado())
    }

    /// Os plugins de baixar antes do Soulseek.
    pub fn preferir(&self, sim: bool) -> std::io::Result<()> {
        let mut e = self.estado_para_mudar()?;
        e.primeiro = sim;
        e.gravar(&self.arquivo_de_estado())
    }

    /// Velocidade máxima, em KB/s, dos plugins que a respeitam; 0: sem limite.
    pub fn limitar(&self, kbps: u64) -> std::io::Result<()> {
        let mut e = self.estado_para_mudar()?;
        e.limite_kbps = kbps;
        e.gravar(&self.arquivo_de_estado())
    }

    /// Quantos plugins baixam ao mesmo tempo.
    pub fn juntos(&self, n: usize) -> std::io::Result<()> {
        let mut e = self.estado_para_mudar()?;
        e.juntos = n.clamp(1, 8);
        e.gravar(&self.arquivo_de_estado())
    }

    pub fn escolher(&self, id: &str, opcao: &str, valor: &str) -> std::io::Result<()> {
        let mut e = self.estado_para_mudar()?;
        e.opcoes
            .entry(id.to_owned())
            .or_default()
            .insert(opcao.to_owned(), valor.to_owned());
        e.gravar(&self.arquivo_de_estado())
    }

    /// A pasta em que o plugin guarda o que é dele.
    pub fn dados_de(&self, id: &str) -> PathBuf {
        self.raiz.join("dados").join(id)
    }

    fn instalados(&self) -> PathBuf {
        self.raiz.join("instalados")
    }

    /// Os instalados, por nome. As regras valem de novo a cada leitura: mudar o arquivo muda o que já está aqui.
    pub fn listar(&self) -> Vec<Plugin> {
        let (regras, bloqueios) = (self.regras().0, self.bloqueios());
        let mut v: Vec<Plugin> = std::fs::read_dir(self.instalados())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|d| !d.file_name().to_string_lossy().starts_with('.'))
            .filter_map(|d| {
                let pasta = d.path();
                let mut ficha = Ficha::ler(&std::fs::read_to_string(pasta.join("extension.json")).ok()?).ok()?;
                let decisao = decidir(&regras, &bloqueios, &pasta, &mut ficha);
                Some(Plugin { pasta, ficha, decisao })
            })
            .collect();
        v.sort_by_key(|p| p.ficha.nome.to_lowercase());
        v
    }

    /// Lê a ficha de um pacote e diz se ele poderia entrar, sem instalar.
    pub fn espiar(&self, arquivo: &Path) -> Result<(Ficha, Decisao), ErroPlugin> {
        let tmp = self.raiz.join(format!("tmp/espiar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).map_err(pacote)?;
        let r = self.preparar(arquivo, &tmp, true);
        let _ = std::fs::remove_dir_all(&tmp);
        r
    }

    /// Instala um pacote. `confirmado`: a pessoa já viu o aviso de uma regra "confirmar".
    pub fn instalar(&self, arquivo: &Path, confirmado: bool) -> Result<Plugin, ErroPlugin> {
        let destino = self.instalados();
        std::fs::create_dir_all(&destino).map_err(pacote)?;
        let tmp = destino.join(format!(".novo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let r = self.preparar(arquivo, &tmp, confirmado).and_then(|(ficha, decisao)| {
            let pasta = destino.join(&ficha.id);
            trocar(&tmp, &pasta, &destino.join(format!(".velho-{}", ficha.id))).map_err(pacote)?;
            self.herdar(&ficha);
            Ok(Plugin { pasta, ficha, decisao })
        });
        let _ = std::fs::remove_dir_all(&tmp);
        r
    }

    fn preparar(&self, arquivo: &Path, tmp: &Path, confirmado: bool) -> Result<(Ficha, Decisao), ErroPlugin> {
        abrir_pacote(arquivo, tmp)?;
        let json = std::fs::read_to_string(tmp.join("extension.json"))
            .map_err(|_| pacote(i18n::tr!("o pacote não tem extension.json")))?;
        let mut ficha = Ficha::ler(&json).map_err(pacote)?;
        let decisao = decidir(&self.regras().0, &self.bloqueios(), tmp, &mut ficha);
        let plugin = ficha.nome.clone();
        match decisao.efeito {
            Efeito::Recusar => {
                let motivo = decisao.frase();
                return Err(ErroPlugin::Recusado { plugin, motivo });
            }
            Efeito::Confirmar if !confirmado => {
                return Err(ErroPlugin::Confirmar {
                    plugin,
                    motivo: decisao.frase(),
                });
            }
            _ => {}
        }
        let programa = ficha.programa().ok_or_else(|| {
            pacote(i18n::trf!(
                "{plugin} não tem versão para este computador",
                plugin = plugin
            ))
        })?;
        let programa = tmp.join(programa);
        if !programa.is_file() {
            return Err(pacote(i18n::tr!("o programa do plugin não está no pacote")));
        }
        if !soma_confere(&programa, ficha.sha256.as_ref()).map_err(pacote)? {
            return Err(pacote(i18n::tr!(
                "o programa do plugin não confere com a ficha (SHA-256)"
            )));
        }
        executavel(&programa);
        Ok((ficha, decisao))
    }

    /// Um pacote que trocou de id leva o lugar e as escolhas do antigo.
    fn herdar(&self, nova: &Ficha) {
        let antigos: Vec<Plugin> = self
            .listar()
            .into_iter()
            .filter(|p| nova.substitui(&p.ficha.id, &p.ficha.nome))
            .collect();
        if antigos.is_empty() {
            return;
        }
        let lido = self.estado_para_mudar();
        let da_para_gravar = lido.is_ok();
        let mut e = lido.unwrap_or_default();
        for p in antigos {
            let id = &p.ficha.id;
            if e.desligados.remove(id) {
                e.desligados.insert(nova.id.clone());
            }
            if let Some(o) = e.opcoes.remove(id) {
                e.opcoes.entry(nova.id.clone()).or_insert(o);
            }
            let dados = self.dados_de(id);
            if dados.exists() && !self.dados_de(&nova.id).exists() {
                let _ = std::fs::rename(dados, self.dados_de(&nova.id));
            }
            let _ = std::fs::remove_dir_all(self.instalados().join(id));
        }
        if da_para_gravar {
            let _ = e.gravar(&self.arquivo_de_estado());
        }
    }

    /// O último plugin tirado espera aqui, fora de uso, para o "Desfazer".
    fn removidos(&self) -> PathBuf {
        self.raiz.join("removidos")
    }

    /// Tira o plugin; a pasta de dados dele fica, para quando voltar. [`Self::devolver`] desfaz, até
    /// outro ser tirado.
    pub fn remover(&self, id: &str) -> std::io::Result<()> {
        if !ficha::caminho_seguro(id) || id.contains(['/', '\\']) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let (pasta, espera) = (self.instalados().join(id), self.removidos());
        if !pasta.is_dir() {
            return Err(std::io::ErrorKind::NotFound.into());
        }
        let _ = std::fs::remove_dir_all(&espera);
        std::fs::create_dir_all(&espera)?;
        std::fs::rename(pasta, espera.join(id))
    }

    /// Põe de volta o último plugin tirado. As regras valem de novo na próxima leitura.
    pub fn devolver(&self, id: &str) -> std::io::Result<()> {
        if !ficha::caminho_seguro(id) || id.contains(['/', '\\']) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let pasta = self.instalados().join(id);
        if pasta.exists() {
            return Err(std::io::ErrorKind::AlreadyExists.into());
        }
        std::fs::rename(self.removidos().join(id), pasta)
    }
}

/// O bloqueio vale antes das regras de serviço.
fn decidir(regras: &Regras, bloqueios: &Bloqueios, pasta: &Path, ficha: &mut Ficha) -> Decisao {
    let d = regras.ficha(ficha);
    bloqueios.ficha(pasta, ficha).unwrap_or(d)
}

/// Põe `nova` no lugar de `pasta`; se não der, a de antes volta.
fn trocar(nova: &Path, pasta: &Path, velha: &Path) -> std::io::Result<()> {
    let _ = std::fs::remove_dir_all(velha);
    let tinha = pasta.exists();
    if tinha {
        std::fs::rename(pasta, velha)?;
    }
    if let Err(e) = std::fs::rename(nova, pasta) {
        if tinha {
            let _ = std::fs::rename(velha, pasta);
        }
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(velha);
    Ok(())
}

/// Sem soma na ficha para este computador, vale.
fn soma_confere(programa: &Path, somas: Option<&BTreeMap<String, String>>) -> std::io::Result<bool> {
    let Some(esperado) = somas.and_then(|m| m.get(ficha::plataforma())) else {
        return Ok(true);
    };
    let bytes = std::fs::read(programa)?;
    let soma: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    Ok(soma.eq_ignore_ascii_case(esperado))
}

/// Deixa o arquivo poder rodar (no Windows, todos já podem).
#[cfg_attr(windows, expect(unused_variables, reason = "só o Unix tem essa permissão"))]
fn executavel(programa: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(programa, std::fs::Permissions::from_mode(0o700));
    }
}

fn abrir_pacote(arquivo: &Path, destino: &Path) -> Result<(), ErroPlugin> {
    let mut f = std::fs::File::open(arquivo).map_err(pacote)?;
    if f.metadata().map_err(pacote)?.len() > MAX_BYTES {
        return Err(pacote(i18n::tr!("o pacote é grande demais")));
    }
    let mut inicio = [0u8; 4];
    f.read_exact(&mut inicio)
        .map_err(|_| pacote(i18n::tr!("isto não é um pacote de plugin")))?;
    f.rewind().map_err(pacote)?;
    if &inicio != b"FEXT" {
        return extrair(f, destino, (MAX_ARQUIVOS, MAX_BYTES));
    }
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    let mut tudo = Vec::new();
    f.read_to_end(&mut tudo).map_err(pacote)?;
    if tudo.len() < 17 || &tudo[..5] != CABECALHO {
        return Err(pacote(i18n::tr!("versão do pacote que o Audiophile não conhece")));
    }
    let claro = aes_gcm::Aes256Gcm::new(CHAVE.into())
        .decrypt(
            aes_gcm::Nonce::from_slice(&tudo[5..17]),
            Payload {
                msg: &tudo[17..],
                aad: CABECALHO,
            },
        )
        .map_err(|_| pacote(i18n::tr!("o pacote está estragado")))?;
    extrair(Cursor::new(claro), destino, (MAX_ARQUIVOS, MAX_BYTES))
}

/// Abre um zip conferindo, durante a extração, o número de arquivos e os bytes (`limites`).
fn extrair(de: impl Read + Seek, destino: &Path, limites: (usize, u64)) -> Result<(), ErroPlugin> {
    let mut z = zip::ZipArchive::new(de).map_err(|_| pacote(i18n::tr!("isto não é um pacote de plugin")))?;
    if z.len() > limites.0 {
        return Err(pacote(i18n::tr!("o pacote tem arquivos demais")));
    }
    let mut resta = limites.1;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(pacote)?;
        let nome = e
            .enclosed_name()
            .filter(|n| n.to_str().is_some_and(ficha::caminho_seguro));
        let Some(nome) = nome.filter(|_| !e.is_symlink()) else {
            return Err(pacote(i18n::tr!("o pacote tem um caminho que sai da pasta dele")));
        };
        let alvo = destino.join(nome);
        if e.is_dir() {
            std::fs::create_dir_all(&alvo).map_err(pacote)?;
            continue;
        }
        if let Some(p) = alvo.parent() {
            std::fs::create_dir_all(p).map_err(pacote)?;
        }
        let mut saida = std::fs::File::create(&alvo).map_err(pacote)?;
        let n = std::io::copy(&mut e.by_ref().take(resta + 1), &mut saida).map_err(pacote)?;
        resta = resta
            .checked_sub(n)
            .ok_or_else(|| pacote(i18n::tr!("o pacote é grande demais")))?;
        // os programas que o principal abre também precisam poder rodar
        if e.unix_mode().is_some_and(|m| m & 0o111 != 0) {
            executavel(&alvo);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "paridade_testes.rs"]
mod paridade_testes;

#[cfg(test)]
mod testes {
    use std::io::Write;

    use super::*;

    fn pasta(nome: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("plugins-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn zip_com(ficha: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let o = zip::write::SimpleFileOptions::default();
        for (n, b) in [("extension.json", ficha.as_bytes()), ("p.exe", b"MZ".as_slice())]
            .iter()
            .chain(extra)
        {
            w.start_file(*n, o).unwrap();
            w.write_all(b).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn json(f: &Ficha) -> String {
        serde_json::to_string(f).unwrap()
    }

    fn rede() -> Ficha {
        Ficha {
            servicos: vec!["Rede Direta".into()],
            sites: vec!["rede.example".into()],
            ..Ficha::de_teste("rede")
        }
    }

    #[test]
    fn instala_zip_e_fext_atualiza_e_remove() {
        use aes_gcm::aead::{Aead, KeyInit, Payload};
        let d = pasta("instala");
        let p = Plugins::em(&d);
        let z = zip_com(&json(&rede()), &[]);
        std::fs::write(d.join("a.zip"), &z).unwrap();
        assert_eq!(p.instalar(&d.join("a.zip"), false).unwrap().ficha.id, "rede");
        let nova = zip_com(
            &json(&Ficha {
                versao: "2.0.0".into(),
                ..rede()
            }),
            &[],
        );
        let cifrado = aes_gcm::Aes256Gcm::new(CHAVE.into())
            .encrypt(
                &[7u8; 12].into(),
                Payload {
                    msg: &nova,
                    aad: CABECALHO,
                },
            )
            .unwrap();
        let mut fext = CABECALHO.to_vec();
        fext.extend([7u8; 12]);
        fext.extend(cifrado);
        std::fs::write(d.join("b.fext"), &fext).unwrap();
        p.instalar(&d.join("b.fext"), false).unwrap();
        let l = p.listar();
        assert_eq!((l.len(), l[0].ficha.versao.as_str()), (1, "2.0.0"));
        *fext.last_mut().unwrap() ^= 1;
        std::fs::write(d.join("c.fext"), &fext).unwrap();
        assert!(p.instalar(&d.join("c.fext"), false).is_err());
        assert!(p.remover("../rede").is_err());
        p.remover("rede").unwrap();
        assert!(p.listar().is_empty());
        assert!(p.remover("rede").is_err(), "já saiu: a que espera não some");
        p.devolver("rede").unwrap();
        assert_eq!(p.listar()[0].ficha.versao, "2.0.0");
        assert!(p.devolver("rede").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn recusa_servico_pago_caminho_que_sai_e_soma_errada() {
        let d = pasta("recusa");
        let p = Plugins::em(&d);
        regras::recusar_loja_de_teste(&p);
        let tenta = |f: &Ficha, extra: &[(&str, &[u8])]| {
            std::fs::write(d.join("x.zip"), zip_com(&json(f), extra)).unwrap();
            p.instalar(&d.join("x.zip"), true)
        };
        let pago = Ficha {
            servicos: vec!["Loja".into()],
            ..rede()
        };
        assert!(matches!(tenta(&pago, &[]), Err(ErroPlugin::Recusado { .. })));
        assert!(tenta(&rede(), &[("../fora.txt", b"x")]).is_err());
        assert!(!d.join("plugins/fora.txt").exists());
        let soma = Some([(ficha::plataforma().to_owned(), "00".to_owned())].into());
        assert!(tenta(&Ficha { sha256: soma, ..rede() }, &[]).is_err());
        assert!(p.listar().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn regra_da_pessoa_pede_confirmacao_e_vale_para_os_ja_instalados() {
        let d = pasta("confirma");
        let p = Plugins::em(&d);
        std::fs::write(d.join("a.zip"), zip_com(&json(&rede()), &[])).unwrap();
        p.instalar(&d.join("a.zip"), false).unwrap();
        let regra = |e: &str| format!("[[regra]]\nnome='R'\nservicos=['Rede Direta']\nefeito='{e}'\n");
        std::fs::write(p.arquivo_de_regras(), regra("confirmar")).unwrap();
        assert!(matches!(
            p.instalar(&d.join("a.zip"), false),
            Err(ErroPlugin::Confirmar { .. })
        ));
        p.instalar(&d.join("a.zip"), true).unwrap();
        std::fs::write(p.arquivo_de_regras(), regra("recusar")).unwrap();
        assert_eq!(p.listar()[0].decisao.efeito, Efeito::Recusar);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn o_exemplo_de_regras_e_valido_e_as_escolhas_ficam() {
        let d = pasta("exemplo");
        let p = Plugins::em(&d);
        p.criar_regras().unwrap();
        assert_eq!(p.regras().1, None);
        p.ligar("a", false).unwrap();
        p.escolher("a", "formato", "lrc").unwrap();
        let e = p.estado();
        assert!(e.desligados.contains("a"));
        assert_eq!(e.opcoes["a"]["formato"], "lrc");
        p.ligar("a", true).unwrap();
        assert!(p.estado().desligados.is_empty());
        // o arquivo existe e não abre: é erro, e as escolhas não são trocadas pelo padrão
        std::fs::remove_file(p.arquivo_de_estado()).unwrap();
        std::fs::create_dir(p.arquivo_de_estado()).unwrap();
        assert!(p.juntos(3).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
