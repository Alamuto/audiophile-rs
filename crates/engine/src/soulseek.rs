//! O cliente Soulseek dentro do motor: sobe com a configuração `[soulseek]`, entra com a senha das
//! credenciais e fica vivo até ser desligado. A interface ouve os eventos e manda pedidos por aqui.
//!
//! A configuração tem um dono só: o motor. Mudanças da interface vão para o arquivo e para o cliente;
//! mudanças que o cliente faz por dentro (histórico de buscas, wishlist) voltam por
//! [`Motor::soulseek_config_do_cliente`] e só vão para o arquivo.

pub use slsk_client as cliente;
pub use slsk_client::busca::Modo;
pub use slsk_client::{ConfigSoulseek, Estado, Evento, Pedido, PedidoSocial, SEM_RESPOSTA};

use crate::{Motor, Res};

/// A próxima vez que o relógio marcar `texto` ("22:30", "7:05"), em segundos da época: hoje, ou amanhã se a
/// hora já passou.
pub fn proxima_hora(texto: &str) -> Option<i64> {
    proxima_hora_apos(texto, &jiff::ZonedDateTime::now())
}

fn proxima_hora_apos(texto: &str, agora: &jiff::ZonedDateTime) -> Option<i64> {
    let (h, m) = texto.trim().split_once([':', 'h'])?;
    let dois = |s: &str| (s.len() <= 2).then(|| s.parse::<i8>().ok()).flatten();
    let hora = jiff::civil::Time::new(dois(h)?, if m.is_empty() { 0 } else { dois(m)? }, 0, 0).ok()?;
    let hoje = agora.with().time(hora).build().ok()?;
    let alvo = if hoje > *agora {
        hoje
    } else {
        agora.tomorrow().ok()?.with().time(hora).build().ok()?
    };
    Some(alvo.timestamp().as_second())
}

/// "22:30", no relógio do computador.
pub fn hora_local(epoca: i64) -> String {
    jiff::Timestamp::from_second(epoca)
        .map(|t| {
            t.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

impl Motor {
    /// Pasta dos arquivos do Soulseek (lista de transferências, cache do compartilhamento).
    pub fn soulseek_pasta(&self) -> std::path::PathBuf {
        self.locais().dados.join("soulseek")
    }

    /// Sobe o cliente (se ainda não estiver de pé) e devolve o canal de eventos. O motor olha cada
    /// evento antes (downloads terminados vão para a esteira) e repassa todos.
    pub fn soulseek_ligar(&self) -> Res<async_channel::Receiver<Evento>> {
        let mut g = self.0.soulseek.lock().unwrap();
        if g.is_some()
            && let Some(rx) = self.0.soulseek_eventos.lock().unwrap().as_ref()
        {
            return Ok(rx.clone());
        }
        let pasta = self.soulseek_pasta();
        std::fs::create_dir_all(&pasta)?;
        self.soulseek_limpar_historico();
        let c = slsk_client::Cliente::iniciar(self.config().soulseek.clone(), pasta)?;
        let original = c.eventos();
        let (tx, rx) = async_channel::unbounded();
        let eu = self.clone();
        std::thread::Builder::new()
            .name("soulseek-eventos".into())
            .spawn(move || {
                while let Ok(ev) = original.recv_blocking() {
                    eu.0.espelho.lock().unwrap().ver(&ev);
                    eu.esteira_do_soulseek(&ev);
                    if tx.send_blocking(ev).is_err() {
                        break;
                    }
                }
            })?;
        *self.0.soulseek_eventos.lock().unwrap() = Some(rx.clone());
        *g = Some(c);
        Ok(rx)
    }

    /// Até a 1.1.0 as buscas da esteira entravam no histórico da tela de busca. Uma vez por perfil, tira de
    /// lá o que a esteira buscou.
    fn soulseek_limpar_historico(&self) {
        const FEITO: &str = "historico_sem_esteira";
        if self.com_banco(|b| b.esteira_meta(FEITO)).ok().flatten().is_some() {
            return;
        }
        let Ok(consultas) = self.com_banco(|b| b.esteira_consultas()) else {
            return;
        };
        let da_esteira: std::collections::HashSet<String> = consultas
            .iter()
            .map(|c| slsk_client::busca::tratar(c).limpo.to_lowercase())
            .collect();
        let antes = self.config().soulseek.busca.historico.len();
        let r = self.mudar_config(|c| {
            c.soulseek
                .busca
                .historico
                .retain(|h| !da_esteira.contains(&h.to_lowercase()))
        });
        if r.is_ok() {
            let tiradas = antes - self.config().soulseek.busca.historico.len();
            tracing::info!("histórico de buscas: {tiradas} buscas da esteira tiradas");
            let _ = self.com_banco(|b| b.definir_esteira_meta(FEITO, "1"));
        }
    }

    /// Derruba o cliente (sai da rede, grava a lista de transferências).
    pub fn soulseek_desligar(&self) {
        let c = self.0.soulseek.lock().unwrap().take();
        self.0.soulseek_eventos.lock().unwrap().take();
        drop(c);
        self.0.espelho.lock().unwrap().limpar();
    }

    pub fn soulseek_ligado(&self) -> bool {
        self.0.soulseek.lock().unwrap().is_some()
    }

    pub fn soulseek_pedir(&self, p: Pedido) {
        if !core_meta::http::sentinela::pode("soulseek") {
            return;
        }
        if let Some(c) = self.0.soulseek.lock().unwrap().as_ref() {
            c.pedir(p);
        }
    }

    /// Começa uma busca; `None` sem cliente.
    pub fn soulseek_buscar(&self, termo: &str, modo: Modo) -> Option<u32> {
        if !core_meta::http::sentinela::pode("soulseek") {
            return None;
        }
        self.0.soulseek.lock().unwrap().as_ref().map(|c| c.buscar(termo, modo))
    }

    /// A busca de teste do app: não entra nas buscas recentes da pessoa.
    pub fn soulseek_buscar_teste(&self, termo: &str) -> Option<u32> {
        self.0.soulseek.lock().unwrap().as_ref().map(|c| {
            let token = c.novo_token();
            c.pedir(Pedido::Buscar {
                token,
                termo: termo.to_owned(),
                modo: Modo::Global,
                auto: true,
            });
            token
        })
    }

    /// Entra na rede com a senha guardada, e a conta fica ligada: é por ela estar ligada que os pedidos saem
    /// ([`Motor::soulseek_configurado`]), então quem conecta (a tela, a CLI) não tem um caminho próprio.
    /// `false`: falta usuário ou senha.
    pub fn soulseek_conectar(&self) -> bool {
        let senha = self.credenciais().soulseek.senha;
        let c = self.config().soulseek.clone();
        if senha.is_empty() || c.usuario.trim().is_empty() {
            return false;
        }
        if !c.ligado
            && let Err(e) = self.soulseek_mudar(|c| c.ligado = true)
        {
            tracing::warn!(erro = %e, "a conta do Soulseek não ficou ligada na configuração");
        }
        self.soulseek_pedir(Pedido::Conectar { senha });
        true
    }

    /// A conta está ligada, com usuário e senha: a verificação única de quem manda pedido para o Soulseek (a
    /// esteira, a wishlist, o celular, o Spotify, o "Baixar" das mais tocadas). Estar conectado agora é outra
    /// coisa ([`Motor::soulseek_conectado`]): a conexão cai e volta sozinha, a conta não se configura sozinha.
    pub fn soulseek_configurado(&self) -> bool {
        let c = self.config().soulseek.clone();
        c.ligado && !c.usuario.trim().is_empty() && self.soulseek_tem_senha()
    }

    pub fn soulseek_tem_senha(&self) -> bool {
        !self.credenciais().soulseek.senha.is_empty()
    }

    /// Guarda a senha (vazia apaga).
    pub fn soulseek_senha(&self, senha: &str) -> Res<()> {
        self.mudar_credenciais(|c| c.soulseek.senha = senha.to_owned())
    }

    /// Muda a configuração do Soulseek: grava e manda ao cliente.
    pub fn soulseek_mudar(&self, f: impl FnOnce(&mut ConfigSoulseek)) -> Res<()> {
        self.mudar_config(|c| f(&mut c.soulseek))?;
        self.soulseek_pedir(Pedido::Config(Box::new(self.config().soulseek.clone())));
        Ok(())
    }

    /// O cliente mudou a configuração por dentro: só grava (ele já está com ela).
    pub fn soulseek_config_do_cliente(&self, nova: ConfigSoulseek) -> Res<()> {
        if self.config().soulseek == nova {
            return Ok(());
        }
        self.mudar_config(|c| c.soulseek = nova)
    }
}

#[cfg(test)]
mod testes {
    use crate::{Locais, Motor};
    use core_store::esteira::NovoPedido;

    #[test]
    fn hora_marcada_e_hoje_ou_amanha() {
        let agora: jiff::ZonedDateTime = "2026-12-21T22:00:00-03:00[America/Sao_Paulo]".parse().unwrap();
        let s = agora.timestamp().as_second();
        let f = |t: &str| super::proxima_hora_apos(t, &agora);
        assert_eq!(f("22:30"), Some(s + 1800));
        assert_eq!(f(" 7:05 "), Some(s + 9 * 3600 + 300));
        assert_eq!(f("22:00"), Some(s + 86_400));
        assert_eq!(f("23h"), Some(s + 3600));
        for ruim in ["", "24:00", "9", "ab:cd", "10:75", "-1:00"] {
            assert_eq!(f(ruim), None, "{ruim}");
        }
    }

    #[test]
    fn historico_perde_so_o_que_a_esteira_buscou_e_uma_vez() {
        let dir = std::env::temp_dir().join(format!("audiophile-slsk-hist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let m = Motor::abrir(Locais::em(&dir)).unwrap();
        m.com_banco(|b| {
            b.criar_pedido(&NovoPedido {
                tipo: "faixas",
                origem: "spotify",
                estado: "novo",
                titulo: "x",
                pasta_fonte: None,
                arquivos: "[]",
                consulta: Some("Green Day 21 Guns"),
                candidato: "{}",
                chave_idem: None,
                motivo: "",
            })
            .map(|_| ())
        })
        .unwrap();
        m.mudar_config(|c| c.soulseek.busca.historico = vec!["green day 21 guns".into(), "Radiohead".into()])
            .unwrap();
        m.soulseek_limpar_historico();
        assert_eq!(m.config().soulseek.busca.historico, ["Radiohead"]);
        // a pessoa busca o mesmo depois: fica
        m.mudar_config(|c| c.soulseek.busca.historico.insert(0, "Green Day 21 Guns".into()))
            .unwrap();
        m.soulseek_limpar_historico();
        assert_eq!(m.config().soulseek.busca.historico.len(), 2);
        drop(m);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn configurado_so_com_a_conta_ligada_usuario_e_senha() {
        use core_pipeline::busca::Rede;
        let dir = std::env::temp_dir().join(format!("audiophile-slsk-conta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let m = Motor::abrir(Locais::em(&dir)).unwrap();
        let rede = crate::rede::RedeMotor(m.clone());
        // o caso do diagnóstico: ligado = false, usuário vazio
        assert!(!m.soulseek_configurado() && !rede.configurada());
        m.mudar_config(|c| c.soulseek.ligado = true).unwrap();
        assert!(!m.soulseek_configurado(), "sem usuário");
        m.mudar_config(|c| c.soulseek.usuario = "  ".into()).unwrap();
        assert!(!m.soulseek_configurado(), "usuário em branco");
        m.mudar_config(|c| c.soulseek.usuario = "bancada".into()).unwrap();
        assert!(!m.soulseek_configurado(), "sem senha");
        m.soulseek_senha("x").unwrap();
        assert!(m.soulseek_configurado() && rede.configurada());
        m.mudar_config(|c| c.soulseek.ligado = false).unwrap();
        assert!(!m.soulseek_configurado(), "desligado de novo");
        // conectar (o botão, a CLI) liga a conta, e isso fica gravado; sem a senha não liga nada
        assert!(m.soulseek_conectar() && m.soulseek_configurado());
        assert!(crate::config::Config::ler(&m.locais().config).unwrap().soulseek.ligado);
        m.soulseek_senha("").unwrap();
        m.mudar_config(|c| c.soulseek.ligado = false).unwrap();
        assert!(!m.soulseek_conectar() && !m.config().soulseek.ligado);
        drop((m, rede));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
