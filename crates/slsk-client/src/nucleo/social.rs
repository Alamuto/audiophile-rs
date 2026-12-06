//! O lado social: salas (públicas e privadas, tickers, membros e operadores), mensagens privadas,
//! amigos, interesses e recomendações, e o histórico das conversas em arquivo. Regras do Nicotine+:
//! confirma cada privada recebida (MessageAcked), ignorados somem, resposta automática uma vez por
//! pessoa enquanto ausente, salas abertas voltam no próximo login, interesses são reenviados ao
//! entrar.

use slsk_net::proto::servidor::envio;
use slsk_net::proto::servidor::recebe::Recebe;
use slsk_net::proto::tipos::{UsuarioSala, status};
use tracing::warn;

use super::{Evento, Nucleo, agora};
use crate::config::Amigo;
use crate::conversa::{self, Conversa, MembroSala, MudancaSala};

/// Tipo de sala no JoinRoom (`0` pública, `1` privada).
const SALA_PRIVADA: u32 = 1;

/// O que a interface pede ao lado social.
#[derive(Debug)]
pub enum PedidoSocial {
    /// pede a lista de salas (chega em [`Evento::Salas`])
    ListarSalas,
    /// entra (ou cria) uma sala; `privada` só vale se ela ainda não existe
    EntrarSala {
        sala: String,
        privada: bool,
    },
    SairSala {
        sala: String,
    },
    FalarSala {
        sala: String,
        texto: String,
    },
    /// ticker nosso na sala (vazio tira)
    Ticker {
        sala: String,
        texto: String,
    },
    /// dá ou tira acesso a uma sala privada nossa (ou em que somos operadores)
    Membro {
        sala: String,
        usuario: String,
        dar: bool,
    },
    Operador {
        sala: String,
        usuario: String,
        dar: bool,
    },
    /// larga uma sala privada em que fomos aceitos
    LargarSalaPrivada {
        sala: String,
    },
    /// desfaz uma sala privada nossa
    DesfazerSalaPrivada {
        sala: String,
    },
    /// abre a conversa (histórico e status) e lembra dela para reabrir
    AbrirPrivada {
        usuario: String,
    },
    FecharPrivada {
        usuario: String,
    },
    MandarPrivada {
        usuario: String,
        texto: String,
    },
    AdicionarAmigo {
        usuario: String,
    },
    RemoverAmigo {
        usuario: String,
    },
    /// nota e marcas do amigo (pelo nome)
    MudarAmigo(Amigo),
    /// `gosta`: lista de gostos (senão, de não gostos); `por`: adiciona (senão, tira)
    Interesse {
        item: String,
        gosta: bool,
        por: bool,
    },
    /// as nossas (`global` falso) ou as da rede toda
    Recomendacoes {
        global: bool,
    },
    Semelhantes,
    InteressesDe {
        usuario: String,
    },
    RecomendacoesDoItem {
        item: String,
    },
    SemelhantesDoItem {
        item: String,
    },
}

impl Nucleo {
    pub(super) fn pedido_social(&mut self, p: PedidoSocial) {
        use PedidoSocial as P;
        if let P::AbrirPrivada { usuario } = &p {
            self.abrir_privada(usuario);
            return;
        }
        match p {
            P::FecharPrivada { usuario } => {
                let antes = self.config.conversas.abertas.len();
                self.config.conversas.abertas.retain(|u| *u != usuario);
                if self.config.conversas.abertas.len() != antes {
                    self.config_mudou();
                }
                return;
            }
            P::AdicionarAmigo { usuario } => {
                let usuario = usuario.trim().to_owned();
                if usuario.is_empty() || self.config.amigos.iter().any(|a| a.nome == usuario) {
                    return;
                }
                self.config.amigos.push(Amigo {
                    nome: usuario.clone(),
                    ..Amigo::default()
                });
                self.config_mudou();
                self.vigiar(&usuario);
                if self.logado() {
                    self.rede().servidor(envio::GetUserStatus { usuario });
                }
                return;
            }
            P::RemoverAmigo { usuario } => {
                let antes = self.config.amigos.len();
                self.config.amigos.retain(|a| a.nome != usuario);
                if self.config.amigos.len() != antes {
                    self.config_mudou();
                }
                return;
            }
            P::MudarAmigo(novo) => {
                if let Some(a) = self.config.amigos.iter_mut().find(|a| a.nome == novo.nome)
                    && *a != novo
                {
                    *a = novo;
                    self.config_mudou();
                }
                return;
            }
            P::Interesse { item, gosta, por } => {
                self.interesse(item, gosta, por);
                return;
            }
            _ => {}
        }
        if !self.logado() {
            self.emitir(Evento::Aviso("sem conexão com o Soulseek".into()));
            return;
        }
        match p {
            P::ListarSalas => self.rede().servidor(envio::RoomList {}),
            P::EntrarSala { sala, privada } => {
                let sala = sala.trim().to_owned();
                if sala.is_empty() {
                    return;
                }
                let tipo = if privada { SALA_PRIVADA } else { 0 };
                self.rede().servidor(envio::JoinRoom { sala, tipo });
            }
            P::SairSala { sala } => {
                self.rede().servidor(envio::LeaveRoom { sala: sala.clone() });
                if self.config.salas_ao_entrar.contains(&sala) {
                    self.config.salas_ao_entrar.retain(|s| *s != sala);
                    self.config_mudou();
                }
            }
            P::FalarSala { sala, texto } => {
                if !texto.trim().is_empty() {
                    self.rede().servidor(envio::SayChatroom { sala, texto });
                }
            }
            P::Ticker { sala, texto } => {
                let texto = texto.replace(['\n', '\r'], " ");
                self.rede().servidor(envio::SetRoomTicker { sala, texto });
            }
            P::Membro { sala, usuario, dar } => {
                if dar {
                    self.rede().servidor(envio::AddRoomMember { sala, usuario });
                } else {
                    self.rede().servidor(envio::RemoveRoomMember { sala, usuario });
                }
            }
            P::Operador { sala, usuario, dar } => {
                if dar {
                    self.rede().servidor(envio::AddRoomOperator { sala, usuario });
                } else {
                    self.rede().servidor(envio::RemoveRoomOperator { sala, usuario });
                }
            }
            P::LargarSalaPrivada { sala } => self.rede().servidor(envio::CancelRoomMembership { sala }),
            P::DesfazerSalaPrivada { sala } => self.rede().servidor(envio::CancelRoomOwnership { sala }),
            P::MandarPrivada { usuario, texto } => self.mandar_privada(&usuario, &texto),
            P::Recomendacoes { global } => {
                if global {
                    self.rede().servidor(envio::GlobalRecommendations {});
                } else {
                    self.rede().servidor(envio::Recommendations {});
                }
            }
            P::Semelhantes => self.rede().servidor(envio::SimilarUsers {}),
            P::InteressesDe { usuario } => self.rede().servidor(envio::UserInterests { usuario }),
            P::RecomendacoesDoItem { item } => self.rede().servidor(envio::ItemRecommendations { item }),
            P::SemelhantesDoItem { item } => self.rede().servidor(envio::ItemSimilarUsers { item }),
            P::AbrirPrivada { .. }
            | P::FecharPrivada { .. }
            | P::AdicionarAmigo { .. }
            | P::RemoverAmigo { .. }
            | P::MudarAmigo(_)
            | P::Interesse { .. } => {}
        }
    }

    fn abrir_privada(&mut self, usuario: &str) {
        let usuario = usuario.trim();
        if usuario.is_empty() {
            return;
        }
        if !self.config.conversas.abertas.iter().any(|u| u == usuario) {
            self.config.conversas.abertas.push(usuario.to_owned());
            self.config_mudou();
        }
        self.historico(Conversa::Privada(usuario.to_owned()));
        self.vigiar(usuario);
        if self.logado() {
            self.rede().servidor(envio::GetUserStatus {
                usuario: usuario.to_owned(),
            });
        }
    }

    /// Manda as últimas linhas guardadas da conversa para a interface.
    fn historico(&self, c: Conversa) {
        let n = match c {
            Conversa::Sala(_) => self.config.conversas.linhas_salas,
            Conversa::Privada(_) => self.config.conversas.linhas_privadas,
        };
        let linhas = conversa::ler(&c.arquivo(&self.pasta), n as usize);
        self.emitir(Evento::Historico { conversa: c, linhas });
    }

    fn guardar(&self, c: &Conversa, quando: u64, autor: &str, texto: &str) {
        let ligado = match c {
            Conversa::Sala(_) => self.config.conversas.guardar_salas,
            Conversa::Privada(_) => self.config.conversas.guardar_privadas,
        };
        if ligado && let Err(e) = conversa::gravar(&c.arquivo(&self.pasta), quando, autor, texto) {
            warn!("não deu para gravar o histórico da conversa: {e}");
        }
    }

    fn mandar_privada(&mut self, usuario: &str, texto: &str) {
        if texto.trim().is_empty() || usuario.trim().is_empty() {
            return;
        }
        self.rede().servidor(envio::MessageUser {
            usuario: usuario.to_owned(),
            texto: texto.to_owned(),
        });
        let quando = agora();
        let nosso = self.nosso.clone();
        self.guardar(&Conversa::Privada(usuario.to_owned()), quando, &nosso, texto);
        self.emitir(Evento::Privada {
            usuario: usuario.to_owned(),
            texto: texto.to_owned(),
            quando,
            nossa: true,
            nova: true,
            mencao: false,
        });
    }

    fn interesse(&mut self, item: String, gosta: bool, por: bool) {
        let item = item.trim().to_lowercase();
        if item.is_empty() {
            return;
        }
        let lista = if gosta {
            &mut self.config.interesses.gosta
        } else {
            &mut self.config.interesses.nao_gosta
        };
        let tem = lista.contains(&item);
        if tem == por {
            return;
        }
        if por {
            lista.push(item.clone());
        } else {
            lista.retain(|x| *x != item);
        }
        self.config_mudou();
        if !self.logado() {
            return;
        }
        match (gosta, por) {
            (true, true) => self.rede().servidor(envio::AddThingILike { item }),
            (true, false) => self.rede().servidor(envio::RemoveThingILike { item }),
            (false, true) => self.rede().servidor(envio::AddThingIHate { item }),
            (false, false) => self.rede().servidor(envio::RemoveThingIHate { item }),
        }
    }

    /// Ao entrar: interesses, convites, salas de antes, amigos e conversas vigiados.
    pub(super) fn social_ao_entrar(&mut self) {
        self.respondidos_ausente.clear();
        let r = self.rede();
        for item in &self.config.interesses.gosta {
            r.servidor(envio::AddThingILike { item: item.clone() });
        }
        for item in &self.config.interesses.nao_gosta {
            r.servidor(envio::AddThingIHate { item: item.clone() });
        }
        r.servidor(envio::EnableRoomInvitations {
            ativar: self.config.salas_privadas,
        });
        for sala in &self.config.salas_ao_entrar {
            r.servidor(envio::JoinRoom {
                sala: sala.clone(),
                tipo: 0,
            });
        }
        r.servidor(envio::RoomList {});
        let mut vigiar: Vec<String> = self.config.amigos.iter().map(|a| a.nome.clone()).collect();
        vigiar.extend(self.config.conversas.abertas.iter().cloned());
        for u in vigiar {
            self.vigiar(&u);
        }
    }

    /// As conversas privadas que estavam abertas (histórico para a interface), ao iniciar.
    pub(super) fn reabrir_privadas(&self) {
        if !self.config.conversas.reabrir_privadas {
            return;
        }
        for u in &self.config.conversas.abertas {
            self.historico(Conversa::Privada(u.clone()));
        }
    }

    pub(super) fn social_ao_sair(&mut self) {
        self.salas_abertas.clear();
    }

    /// Status de alguém mudou (amigo: guarda quando foi visto pela última vez).
    pub(super) fn status_social(&mut self, usuario: &str, st: u32) {
        let Some(a) = self.config.amigos.iter_mut().find(|a| a.nome == usuario) else {
            return;
        };
        if st == status::DESCONECTADO {
            let estava = self.amigos_online.remove(usuario);
            if estava || a.visto == 0 {
                a.visto = agora();
                self.config_mudou();
            }
        } else {
            self.amigos_online.insert(usuario.to_owned());
        }
    }

    /// Mensagens do servidor do lado social. Devolve a mensagem se não for uma delas.
    pub(super) fn do_servidor_social(&mut self, m: Recebe) -> Option<Recebe> {
        match m {
            Recebe::RoomList(l) => self.emitir(Evento::Salas {
                publicas: l.salas.0,
                nossas: l.donas.0,
                membro: l.membro.0,
                operador: l.operador,
            }),
            Recebe::JoinRoom(j) => {
                let sala = j.sala;
                self.salas_abertas.insert(sala.clone());
                let usuarios = j.usuarios.0.iter().map(membro).collect();
                self.historico(Conversa::Sala(sala.clone()));
                self.emitir(Evento::SalaEntrou {
                    sala: sala.clone(),
                    usuarios,
                    privada: j.privada,
                });
                if !self.config.salas_ao_entrar.contains(&sala) {
                    self.config.salas_ao_entrar.push(sala);
                    self.config_mudou();
                }
            }
            Recebe::LeaveRoom(l) => {
                self.salas_abertas.remove(&l.sala);
                self.emitir(Evento::SalaSaiu { sala: l.sala });
            }
            Recebe::CantCreateRoom(c) => {
                if self.config.salas_ao_entrar.contains(&c.sala) {
                    self.config.salas_ao_entrar.retain(|s| *s != c.sala);
                    self.config_mudou();
                }
                self.emitir(Evento::SalaRecusada { sala: c.sala });
            }
            Recebe::SayChatroom(c) => {
                if self.config.ignorados.contains(&c.usuario) {
                    return None;
                }
                let quando = agora();
                let sala = Conversa::Sala(c.sala.clone());
                self.guardar(&sala, quando, &c.usuario, &c.texto);
                let mencao = c.usuario != self.nosso && self.mencionou(&c.texto);
                self.emitir(Evento::SalaMensagem {
                    sala: c.sala,
                    usuario: c.usuario,
                    texto: c.texto,
                    quando,
                    mencao,
                });
            }
            Recebe::UserJoinedRoom(u) => {
                let m = MembroSala {
                    nome: u.usuario,
                    status: u.status,
                    velocidade: u.estatisticas.velocidade,
                    arquivos: u.estatisticas.arquivos,
                };
                self.emitir(Evento::SalaEntrada {
                    sala: u.sala,
                    membro: m,
                });
            }
            Recebe::UserLeftRoom(u) => self.emitir(Evento::SalaSaida {
                sala: u.sala,
                usuario: u.usuario,
            }),
            Recebe::RoomTickers(t) => self.emitir(Evento::SalaTickers {
                sala: t.sala,
                tickers: t.tickers,
            }),
            Recebe::RoomTickerAdded(t) => self.emitir(Evento::SalaTicker {
                sala: t.sala,
                usuario: t.usuario,
                texto: Some(t.texto),
            }),
            Recebe::RoomTickerRemoved(t) => self.emitir(Evento::SalaTicker {
                sala: t.sala,
                usuario: t.usuario,
                texto: None,
            }),
            Recebe::RoomMembers(r) => self.mudanca(r.sala, MudancaSala::Membros(r.membros)),
            Recebe::RoomOperators(r) => self.mudanca(r.sala, MudancaSala::Operadores(r.operadores)),
            Recebe::AddRoomMember(r) => self.mudanca(r.sala, MudancaSala::MembroEntrou(r.usuario)),
            Recebe::RemoveRoomMember(r) => self.mudanca(r.sala, MudancaSala::MembroSaiu(r.usuario)),
            Recebe::AddRoomOperator(r) => self.mudanca(r.sala, MudancaSala::OperadorEntrou(r.usuario)),
            Recebe::RemoveRoomOperator(r) => self.mudanca(r.sala, MudancaSala::OperadorSaiu(r.usuario)),
            Recebe::RoomMembershipGranted(r) => self.mudanca(r.sala, MudancaSala::Membro(true)),
            Recebe::RoomMembershipRevoked(r) => {
                if self.config.salas_ao_entrar.contains(&r.sala) {
                    self.config.salas_ao_entrar.retain(|s| *s != r.sala);
                    self.config_mudou();
                }
                self.mudanca(r.sala, MudancaSala::Membro(false));
            }
            Recebe::RoomOperatorshipGranted(r) => self.mudanca(r.sala, MudancaSala::Operador(true)),
            Recebe::RoomOperatorshipRevoked(r) => self.mudanca(r.sala, MudancaSala::Operador(false)),
            Recebe::EnableRoomInvitations(e) => {
                if self.config.salas_privadas != e.ativar {
                    self.config.salas_privadas = e.ativar;
                    self.config_mudou();
                }
            }
            Recebe::MessageUser(m) => self.privada_chegou(m),
            Recebe::Recommendations(r) => self.emitir(Evento::Recomendacoes {
                global: false,
                gosta: r.recomendacoes,
                nao_gosta: r.desrecomendacoes.unwrap_or_default(),
            }),
            Recebe::GlobalRecommendations(r) => self.emitir(Evento::Recomendacoes {
                global: true,
                gosta: r.recomendacoes,
                nao_gosta: r.desrecomendacoes.unwrap_or_default(),
            }),
            Recebe::SimilarUsers(s) => self.emitir(Evento::Semelhantes {
                item: None,
                usuarios: s.usuarios,
            }),
            Recebe::ItemSimilarUsers(s) => self.emitir(Evento::Semelhantes {
                item: Some(s.item),
                usuarios: s.usuarios.into_iter().map(|u| (u, 0)).collect(),
            }),
            Recebe::ItemRecommendations(r) => self.emitir(Evento::RecomendacoesDoItem {
                item: r.item,
                recomendacoes: r.recomendacoes,
            }),
            Recebe::UserInterests(i) => self.emitir(Evento::Interesses {
                usuario: i.usuario,
                gosta: i.gosta,
                nao_gosta: i.odeia,
            }),
            m => return Some(m),
        }
        None
    }

    fn mudanca(&self, sala: String, mudanca: MudancaSala) {
        self.emitir(Evento::SalaPrivada { sala, mudanca });
    }

    fn mencionou(&self, texto: &str) -> bool {
        let c = &self.config.conversas;
        let palavras: &[String] = if c.vigiar_palavras { &c.palavras_chave } else { &[] };
        conversa::mencao(texto, &self.nosso, palavras)
    }

    fn privada_chegou(&mut self, m: slsk_net::proto::servidor::recebe::MessageUser) {
        // confirma sempre, mesmo de ignorados: senão o servidor manda de novo a cada login
        self.rede().servidor(envio::MessageAcked { id: m.id });
        if self.config.ignorados.contains(&m.usuario) {
            return;
        }
        let quando = if m.nova { agora() } else { u64::from(m.quando) };
        let c = Conversa::Privada(m.usuario.clone());
        self.guardar(&c, quando, &m.usuario, &m.texto);
        let mencao = self.mencionou(&m.texto);
        self.emitir(Evento::Privada {
            usuario: m.usuario.clone(),
            texto: m.texto,
            quando,
            nossa: false,
            nova: m.nova,
            mencao,
        });
        if !self.config.conversas.abertas.contains(&m.usuario) {
            self.config.conversas.abertas.push(m.usuario.clone());
            self.config_mudou();
            self.vigiar(&m.usuario);
        }
        // resposta automática: só para mensagem nova, uma vez por pessoa enquanto ausente
        let resposta = self.config.resposta_automatica.trim().to_owned();
        if m.nova && self.config.ausente && !resposta.is_empty() && self.respondidos_ausente.insert(m.usuario.clone()) {
            self.mandar_privada(&m.usuario, &resposta);
        }
    }

    /// Ficamos presentes de novo: a resposta automática volta a valer para todos.
    pub(super) fn voltou_do_ausente(&mut self) {
        self.respondidos_ausente.clear();
    }
}

fn membro(u: &UsuarioSala) -> MembroSala {
    MembroSala {
        nome: u.nome.clone(),
        status: u.status,
        velocidade: u.estatisticas.velocidade,
        arquivos: u.estatisticas.arquivos,
    }
}
