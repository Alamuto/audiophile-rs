//! O que o motor do PC põe num relato (a crate `feedback` monta, limpa e envia).

use feedback::anonimo::Conhecidos;
use feedback::relato::{Correio, ErroRelato, Rascunho, Relato};

use crate::Motor;

impl Motor {
    pub fn correio(&self) -> Correio {
        Correio::novo(&self.locais().dados, &self.config().feedback.endereco)
    }

    /// O que este perfil sabe que não pode sair num relato.
    pub fn conhecidos(&self) -> Conhecidos {
        let cfg = self.config();
        let cred = self.credenciais();
        let mut nomes = vec![
            cfg.soulseek.usuario.clone(),
            cfg.lastfm.usuario.clone(),
            cfg.listenbrainz.usuario.clone(),
            cfg.rede.nome.clone(),
            crate::remoto::nome_do_pc(""),
        ];
        nomes.extend(["USERNAME", "USER"].iter().filter_map(|v| std::env::var(v).ok()));
        nomes.extend(cfg.soulseek.amigos.iter().map(|a| a.nome.clone()));
        let mut musicas = Vec::new();
        let _ = self.com_banco(|b| {
            nomes.extend(b.aparelhos()?.into_iter().map(|a| a.nome));
            nomes.extend(b.nomes_de_pares()?);
            musicas = b.nomes_de_musicas()?;
            Ok(())
        });
        musicas.extend(self.pedidos(500).unwrap_or_default().into_iter().map(|p| p.titulo));
        Conhecidos {
            nomes,
            segredos: vec![
                cred.lastfm.chave_api,
                cred.lastfm.segredo,
                cred.lastfm.sessao,
                cred.listenbrainz.token,
                cred.soulseek.senha,
                cred.acoustid.chave,
            ],
            musicas,
        }
    }

    /// O estado do motor por inteiro, só com números, chaves e nomes do programa (docs/REGISTRO.md).
    fn detalhe_do_relato(&self) -> Vec<(String, String)> {
        use crate::{achatar, trilha};
        let cfg = self.config();
        let mut v: Vec<(String, String)> = Vec::new();
        let mut por = |n: &str, t: String| v.push((n.to_owned(), t));
        por("computador", maquina());
        let padrao = achatar::achatar(&crate::Config::default());
        let atual = achatar::achatar(&*cfg);
        let mudou: Vec<String> = achatar::diferencas(&padrao, &atual)
            .into_iter()
            .map(|(o, de, para)| format!("{o}={para} (padrão {de})"))
            .collect();
        por("ajustes diferentes do padrão", mudou.join("; "));
        let c = self.contagens().unwrap_or_default();
        por(
            "coleção",
            format!(
                "pastas {}, faixas {}, álbuns {}, artistas {}, capas {}, sem capa {}, com erro {}, GB {}, horas {}",
                c.pastas,
                c.faixas,
                c.albuns,
                c.artistas,
                c.capas,
                c.sem_capa,
                c.com_erro,
                c.bytes / 1_000_000_000,
                c.duracao_ms / 3_600_000
            ),
        );
        let mut pedidos = std::collections::BTreeMap::<&str, usize>::new();
        for p in self.pedidos(2000).unwrap_or_default() {
            *pedidos.entry(p.estado.chave()).or_default() += 1;
        }
        por("pedidos por estado", format!("{pedidos:?}"));
        for a in self.aparelhos_lista() {
            por(
                &format!("aparelho {}", trilha::cod("aparelho", &a.id)),
                format!("{:?}, permissões {:?}", a.estado, a.permissoes),
            );
        }
        let s = self.painel();
        for (n, e) in [
            ("Last.fm", &s.lastfm),
            ("ListenBrainz", &s.listenbrainz),
            ("Discord", &s.discord),
        ] {
            por(&format!("serviço {n}"), crate::limpo::limpar_debug(e));
        }
        let mb = |p: std::path::PathBuf| std::fs::metadata(p).map_or(0, |m| m.len() / 1_000_000).to_string();
        por("banco (MB)", mb(self.locais().banco()));
        if let Ok(n) = self.com_banco(|b| b.versao()) {
            por("versão do banco", n.to_string());
        }
        v
    }

    /// Código → música, para quem marcou "com os nomes das músicas".
    fn legenda_dos_codigos(&self) -> Vec<(String, String)> {
        let Ok(c) = self.colecao() else { return Vec::new() };
        let faixas = c.faixas.iter().map(|f| {
            (
                crate::codigo::faixa(&f.caminho).to_string(),
                format!("{} ({})", f.titulo_ou_arquivo(), f.artistas_texto()),
            )
        });
        let albuns = c.albuns.iter().map(|a| {
            (
                crate::codigo::de("album", &a.chave).to_string(),
                format!("{} ({})", a.titulo, a.artista),
            )
        });
        faixas.chain(albuns).collect()
    }

    /// Monta um relato com o que o motor sabe do sistema e do perfil (só contagens e chaves ligadas).
    pub fn montar_relato(&self, mut r: Rascunho) -> Result<Relato, ErroRelato> {
        let cfg = self.config();
        let sim = |v: bool| if v { "sim" } else { "não" }.to_owned();
        let c = self.contagens().unwrap_or_default();
        let mais = [
            ("faixas", c.faixas.to_string()),
            ("álbuns", c.albuns.to_string()),
            ("canal dos aparelhos ligado", sim(cfg.rede.ligada)),
            ("saída exclusiva", sim(cfg.audio.exclusivo)),
            (
                "espaço livre (GB)",
                core_pipeline::conversao::plano::espaco_livre(&self.locais().dados)
                    .map_or_else(|| "?".into(), |b| (b / 1_000_000_000).to_string()),
            ),
            ("Last.fm", sim(cfg.lastfm.ligado)),
            ("ListenBrainz", sim(cfg.listenbrainz.ligado)),
        ];
        r.retrato.extend(mais.map(|(n, t)| (n.into(), t)));
        // uma queda é da sessão anterior, mas o que é do computador e das escolhas da pessoa continua valendo
        let mut detalhe = self.detalhe_do_relato();
        detalhe.append(&mut r.detalhe);
        r.detalhe = detalhe;
        if r.com_musicas {
            r.legenda = self.legenda_dos_codigos();
        }
        r.retrato
            .extend(self.plugins().para_relato().map(|(n, t)| (n.into(), t)));
        let inst = self.correio().comecar().instalacao;
        Relato::montar(r, &self.conhecidos(), &inst, i18n::atual())
    }
}

/// Processadores, memória do computador e a deste programa.
fn maquina() -> String {
    let n = std::thread::available_parallelism().map_or(0, std::num::NonZero::get);
    let t = format!("processadores {n}");
    #[cfg(windows)]
    let t = {
        let mut t = t;
        #[repr(C)]
        struct Memoria {
            tamanho: u32,
            carga: u32,
            total: u64,
            livre: u64,
            resto: [u64; 5],
        }
        #[repr(C)]
        struct Processo {
            tamanho: u32,
            faltas: u32,
            pico: usize,
            usada: usize,
            resto: [usize; 5],
            privada: usize,
        }
        #[link(name = "kernel32", kind = "raw-dylib")]
        unsafe extern "system" {
            fn GlobalMemoryStatusEx(m: *mut Memoria) -> i32;
            fn GetCurrentProcess() -> isize;
            fn K32GetProcessMemoryInfo(p: isize, m: *mut Processo, n: u32) -> i32;
        }
        let mut m = Memoria {
            tamanho: size_of::<Memoria>() as u32,
            carga: 0,
            total: 0,
            livre: 0,
            resto: [0; 5],
        };
        let mut p = Processo {
            tamanho: size_of::<Processo>() as u32,
            faltas: 0,
            pico: 0,
            usada: 0,
            resto: [0; 5],
            privada: 0,
        };
        // SAFETY: as estruturas têm o formato do MEMORYSTATUSEX e do PROCESS_MEMORY_COUNTERS_EX, com o tamanho posto
        unsafe {
            GlobalMemoryStatusEx(&mut m);
            K32GetProcessMemoryInfo(GetCurrentProcess(), &mut p, size_of::<Processo>() as u32);
        }
        t.push_str(&format!(
            ", memória {} MB ({} % em uso), este app {} MB (pico {}, privada {})",
            m.total >> 20,
            m.carga,
            p.usada >> 20,
            p.pico >> 20,
            p.privada >> 20
        ));
        t
    };
    t
}
