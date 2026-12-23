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
        r.retrato
            .extend(self.plugins().para_relato().map(|(n, t)| (n.into(), t)));
        let inst = self.correio().comecar().instalacao;
        Relato::montar(r, &self.conhecidos(), &inst, i18n::atual())
    }
}
