//! Uma pasta da coleção para tudo (retorno de 20/12 sobre a 1.1.0).
//!
//! A pessoa escolhe uma pasta e o resto deriva dela: a biblioteca lê dela, a esteira guarda nela o que chega e o
//! Soulseek a compartilha. O que está baixando e as cópias para o celular ficam em pastas internas do app, fora
//! da vista e fora da coleção, então nunca aparecem como música.
//!
//! Quem já usava pastas separadas não perde nada: ao atualizar, nada muda sozinho. [`Motor::colecao_previa`] diz
//! o que mudaria; [`Motor::colecao_juntar`] muda só a configuração (nenhum arquivo é movido) e guarda o antes;
//! [`Motor::colecao_desfazer`] volta como estava.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use slsk_client::config::Pasta;

use crate::config::Config;
use crate::{Motor, Res};

/// As pastas como estavam antes de juntar.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PastasAntes {
    pub biblioteca: Vec<PathBuf>,
    pub esteira_colecao: PathBuf,
    pub esteira_recebidos: PathBuf,
    pub esteira_prontos: PathBuf,
    pub esteira_ligada: bool,
    pub incompletos: PathBuf,
    pub downloads: PathBuf,
    pub compartilhadas: Vec<Pasta>,
}

impl PastasAntes {
    fn de(c: &Config) -> Self {
        let t = &c.soulseek.transferencias;
        PastasAntes {
            biblioteca: c.biblioteca.pastas.clone(),
            esteira_colecao: c.esteira.colecao.clone(),
            esteira_recebidos: c.esteira.recebidos.clone(),
            esteira_prontos: c.esteira.prontos.clone(),
            esteira_ligada: c.esteira.ligada,
            incompletos: t.pasta_incompletos.clone(),
            downloads: t.pasta_downloads.clone(),
            compartilhadas: t.compartilhadas.clone(),
        }
    }

    fn por_em(&self, c: &mut Config) {
        c.biblioteca.pastas = self.biblioteca.clone();
        c.esteira.colecao = self.esteira_colecao.clone();
        c.esteira.recebidos = self.esteira_recebidos.clone();
        c.esteira.prontos = self.esteira_prontos.clone();
        c.esteira.ligada = self.esteira_ligada;
        let t = &mut c.soulseek.transferencias;
        t.pasta_incompletos = self.incompletos.clone();
        t.pasta_downloads = self.downloads.clone();
        t.compartilhadas = self.compartilhadas.clone();
    }
}

/// O que muda ao juntar, para a prévia.
#[derive(Debug, Clone, PartialEq)]
pub enum Mudanca {
    /// A biblioteca deixa de ler estas pastas (os arquivos ficam onde estão).
    BibliotecaDeixa(Vec<PathBuf>),
    /// A biblioteca passa a ler a pasta da coleção.
    BibliotecaLe,
    /// A esteira guardava noutra pasta.
    EsteiraGuardava(PathBuf),
    /// O Soulseek compartilhava outras pastas.
    CompartilhavaOutras(Vec<PathBuf>),
    /// O Soulseek não compartilhava a pasta da coleção.
    PassaACompartilhar,
    /// Os downloads em andamento iam para uma pasta à vista; passam para uma interna.
    DownloadsInternos(PathBuf),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Previa {
    /// A pasta que vira a da coleção.
    pub pasta: PathBuf,
    pub mudancas: Vec<Mudanca>,
}

/// Pastas internas (dentro dos dados do app): o que está baixando e as cópias para o celular.
pub fn internas(dados: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let s = dados.join("soulseek");
    (s.join("incompletos"), s.join("baixados"), dados.join("celular"))
}

/// O nome que os outros veem da pasta compartilhada.
fn nome_publico(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Musica".into())
}

/// Põe na configuração tudo o que deriva da pasta da coleção. Sem pasta, não muda nada.
pub fn derivar(c: &mut Config, dados: &Path) {
    let col = c.biblioteca.colecao.clone();
    if col.as_os_str().is_empty() {
        return;
    }
    let (incompletos, baixados, celular) = internas(dados);
    c.biblioteca.pastas = vec![col.clone()];
    c.esteira.colecao = col.clone();
    // vazio: o que chega é o que o Soulseek terminou de baixar
    c.esteira.recebidos = PathBuf::new();
    if c.esteira.prontos.as_os_str().is_empty() || c.esteira.prontos.starts_with(&col) {
        c.esteira.prontos = celular;
    }
    let t = &mut c.soulseek.transferencias;
    if t.pasta_incompletos.starts_with(&col) || !dentro(&t.pasta_incompletos, dados) {
        t.pasta_incompletos = incompletos;
    }
    if t.pasta_downloads.starts_with(&col) || !dentro(&t.pasta_downloads, dados) {
        t.pasta_downloads = baixados;
    }
    t.compartilhadas = vec![Pasta {
        nome: nome_publico(&col),
        caminho: col,
    }];
}

/// Por que uma pasta não serve, ou merece um aviso, na hora de escolher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problema {
    /// Tem as coisas da pessoa ou do Windows, e o Soulseek compartilharia todo áudio dela (até gravações).
    Pessoal,
    /// O Windows não deixa gravar nela: dá para ouvir, mas o que baixar não chega.
    SemGravar,
}

/// Olha a pasta que a pessoa acabou de escolher. Toca o disco.
pub fn problema(p: &Path) -> Option<Problema> {
    if contem_alguma(p, &pessoais()) {
        return Some(Problema::Pessoal);
    }
    let teste = p.join(format!(".audiophile-{}.tmp", std::process::id()));
    let gravou = std::fs::write(&teste, b"").is_ok();
    let _ = std::fs::remove_file(&teste);
    (!gravou).then_some(Problema::SemGravar)
}

/// As pastas da pessoa e do sistema que não são de música.
fn pessoais() -> Vec<PathBuf> {
    let do_windows = ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(|v| std::env::var_os(v).map(PathBuf::from));
    [
        dirs::home_dir(),
        dirs::document_dir(),
        dirs::download_dir(),
        dirs::desktop_dir(),
        dirs::picture_dir(),
        dirs::video_dir(),
        dirs::data_dir(),
        dirs::data_local_dir(),
    ]
    .into_iter()
    .flatten()
    .chain(do_windows)
    .collect()
}

/// `p` é uma delas, ou tem uma delas dentro (a raiz do disco tem todas). Uma pasta dentro delas serve.
fn contem_alguma(p: &Path, pessoais: &[PathBuf]) -> bool {
    // em todo sistema: aqui juntar duas pastas só recusa a mais, e separar deixaria passar a pasta da pessoa
    let m = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let p = m(p);
    pessoais.iter().any(|q| m(q).starts_with(&p))
}

fn dentro(p: &Path, dados: &Path) -> bool {
    p.starts_with(dados)
}

/// A pasta que vira a da coleção para quem tinha pastas separadas: a da esteira, senão a primeira lida.
fn alvo(c: &Config) -> Option<PathBuf> {
    Some(c.esteira.colecao.clone())
        .filter(|p| !p.as_os_str().is_empty())
        .or_else(|| c.biblioteca.pastas.first().cloned())
}

/// O que juntar mudaria; `None` quando já é uma pasta só ou não há pasta nenhuma.
pub fn previa(c: &Config, dados: &Path) -> Option<Previa> {
    if !c.biblioteca.colecao.as_os_str().is_empty() {
        return None;
    }
    let pasta = alvo(c)?;
    let mut d = c.clone();
    d.biblioteca.colecao = pasta.clone();
    derivar(&mut d, dados);
    let mut m = Vec::new();
    let deixa: Vec<PathBuf> = c.biblioteca.pastas.iter().filter(|p| **p != pasta).cloned().collect();
    if !deixa.is_empty() {
        m.push(Mudanca::BibliotecaDeixa(deixa));
    }
    if !c.biblioteca.pastas.contains(&pasta) {
        m.push(Mudanca::BibliotecaLe);
    }
    if !c.esteira.colecao.as_os_str().is_empty() && c.esteira.colecao != pasta {
        m.push(Mudanca::EsteiraGuardava(c.esteira.colecao.clone()));
    }
    let t = &c.soulseek.transferencias;
    let outras: Vec<PathBuf> = t
        .compartilhadas
        .iter()
        .map(|p| p.caminho.clone())
        .filter(|p| *p != pasta)
        .collect();
    if !outras.is_empty() {
        m.push(Mudanca::CompartilhavaOutras(outras));
    }
    if !t.compartilhadas.iter().any(|p| p.caminho == pasta) {
        m.push(Mudanca::PassaACompartilhar);
    }
    if d.soulseek.transferencias.pasta_downloads != t.pasta_downloads {
        m.push(Mudanca::DownloadsInternos(t.pasta_downloads.clone()));
    }
    Some(Previa { pasta, mudancas: m })
}

impl Motor {
    /// Escolhe a pasta da coleção (uma pessoa nova, ou trocando a pasta): tudo passa a derivar dela.
    pub fn colecao_definir(&self, pasta: PathBuf) -> Res<()> {
        let dados = self.locais().dados.clone();
        self.mudar_config(|c| {
            c.biblioteca.colecao = pasta;
            c.esteira.ligada = true;
            derivar(c, &dados);
        })?;
        self.colecao_avisar_cliente();
        Ok(())
    }

    pub fn colecao_previa(&self) -> Option<Previa> {
        // juntar passaria a compartilhar a pasta: a que tem coisas da pessoa fica como está
        previa(&self.config(), &self.locais().dados).filter(|p| !contem_alguma(&p.pasta, &pessoais()))
    }

    /// Junta as pastas separadas na da coleção. Só muda a configuração: nenhum arquivo sai do lugar.
    pub fn colecao_juntar(&self) -> Res<Option<PathBuf>> {
        let dados = self.locais().dados.clone();
        let Some(p) = self.colecao_previa() else {
            return Ok(None);
        };
        self.mudar_config(|c| {
            c.biblioteca.antes_de_juntar = Some(PastasAntes::de(c));
            c.biblioteca.colecao = p.pasta.clone();
            derivar(c, &dados);
        })?;
        self.colecao_avisar_cliente();
        Ok(Some(p.pasta))
    }

    /// Volta as pastas como estavam antes de juntar. `false`: não havia o que desfazer.
    pub fn colecao_desfazer(&self) -> Res<bool> {
        let Some(antes) = self.config().biblioteca.antes_de_juntar.clone() else {
            return Ok(false);
        };
        self.mudar_config(|c| {
            antes.por_em(c);
            c.biblioteca.colecao = PathBuf::new();
            c.biblioteca.antes_de_juntar = None;
            c.biblioteca.juntar_recusado = true;
        })?;
        self.colecao_avisar_cliente();
        Ok(true)
    }

    /// "Agora não": continua com as pastas separadas, como até a 1.1.0.
    pub fn colecao_recusar(&self) -> Res<()> {
        self.mudar_config(|c| c.biblioteca.juntar_recusado = true)
    }

    /// O cliente do Soulseek recebe as pastas novas (compartilhamento, downloads).
    fn colecao_avisar_cliente(&self) {
        self.soulseek_pedir(slsk_client::Pedido::Config(Box::new(self.config().soulseek.clone())));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn dados() -> PathBuf {
        PathBuf::from("C:/dados")
    }

    #[test]
    fn pasta_com_coisas_da_pessoa_nao_serve() {
        let pessoais: Vec<PathBuf> = ["C:/Users/Ana", "C:/Users/Ana/Documents", "C:/Users/Ana/Downloads"]
            .map(PathBuf::from)
            .into();
        for p in [
            "C:/",
            "C:/Users",
            "c:/users/ANA",
            "C:/Users/Ana/Documents/",
            "C:/Users/Ana/Downloads",
        ] {
            assert!(contem_alguma(Path::new(p), &pessoais), "{p}");
        }
        for p in [
            "C:/Users/Ana/Music",
            "C:/Users/Ana/Documents/Músicas",
            "D:/",
            "D:/music",
            "C:/Usersx",
        ] {
            assert!(!contem_alguma(Path::new(p), &pessoais), "{p}");
        }
        // de verdade, neste computador
        assert_eq!(problema(&dirs::home_dir().unwrap()), Some(Problema::Pessoal));
    }

    #[test]
    fn pasta_que_nao_grava_avisa_e_o_teste_nao_deixa_rastro() {
        let d = std::env::temp_dir().join(format!("audiophile-grava-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(problema(&d), None);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(problema(&d), Some(Problema::SemGravar));
    }

    #[test]
    fn pessoa_nova_escolhe_uma_pasta_e_tudo_deriva_dela() {
        let mut c = Config::default();
        c.biblioteca.colecao = "D:/Musica".into();
        derivar(&mut c, &dados());
        let col = PathBuf::from("D:/Musica");
        assert_eq!(c.biblioteca.pastas, std::slice::from_ref(&col));
        assert_eq!(c.esteira.colecao, col);
        assert!(c.esteira.recebidos.as_os_str().is_empty());
        let t = &c.soulseek.transferencias;
        assert_eq!(t.compartilhadas.len(), 1);
        assert_eq!(
            (t.compartilhadas[0].nome.as_str(), &t.compartilhadas[0].caminho),
            ("Musica", &col)
        );
        // o que está baixando e as cópias do celular ficam dentro do app, fora da coleção
        for p in [&t.pasta_incompletos, &t.pasta_downloads, &c.esteira.prontos] {
            assert!(p.starts_with(dados()) && !p.starts_with(&col), "{p:?}");
        }
        assert!(previa(&c, &dados()).is_none(), "já é uma pasta só");
    }

    #[test]
    fn sem_pasta_nada_muda() {
        let c0 = Config::default();
        let mut c = c0.clone();
        derivar(&mut c, &dados());
        assert_eq!(c, c0);
        assert!(previa(&c, &dados()).is_none());
    }

    fn separadas() -> Config {
        let mut c = Config::default();
        c.biblioteca.pastas = vec!["D:/music/flacs".into(), "E:/mp3".into()];
        c.esteira.colecao = "D:/music/flacs".into();
        c.esteira.prontos = "D:/music/prontos".into();
        c.esteira.ligada = true;
        let t = &mut c.soulseek.transferencias;
        t.pasta_downloads = "D:/music/slsk".into();
        t.compartilhadas = vec![Pasta {
            nome: "minha".into(),
            caminho: "D:/music".into(),
        }];
        c
    }

    #[test]
    fn previa_diz_o_que_muda_sem_mudar() {
        let c = separadas();
        let p = previa(&c, &dados()).unwrap();
        assert_eq!(p.pasta, PathBuf::from("D:/music/flacs"));
        assert_eq!(
            p.mudancas,
            [
                Mudanca::BibliotecaDeixa(vec!["E:/mp3".into()]),
                Mudanca::CompartilhavaOutras(vec!["D:/music".into()]),
                Mudanca::PassaACompartilhar,
                Mudanca::DownloadsInternos("D:/music/slsk".into()),
            ]
        );
        assert_eq!(c, separadas(), "a prévia não muda nada");
    }

    #[test]
    fn juntar_e_desfazer_voltam_ao_mesmo() {
        let dir = std::env::temp_dir().join(format!("audiophile-colecao-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let m = Motor::abrir(crate::Locais::em(&dir)).unwrap();
        let antes = separadas();
        m.mudar_config(|c| *c = antes.clone()).unwrap();
        assert_eq!(m.colecao_juntar().unwrap(), Some(PathBuf::from("D:/music/flacs")));
        let c = m.config();
        assert_eq!(c.biblioteca.pastas, [PathBuf::from("D:/music/flacs")]);
        // os prontos de quem já tinha ficam onde estavam (o celular continua recebendo de lá)
        assert_eq!(c.esteira.prontos, PathBuf::from("D:/music/prontos"));
        assert!(m.colecao_previa().is_none());
        assert!(m.colecao_desfazer().unwrap());
        let mut depois = Config::clone(&m.config());
        assert!(
            depois.biblioteca.juntar_recusado,
            "desfeito, a tela não oferece de novo sozinha"
        );
        depois.biblioteca.juntar_recusado = false;
        assert_eq!(depois, antes);
        assert!(!m.colecao_desfazer().unwrap());
        drop(m);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
