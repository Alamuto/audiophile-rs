//! Navegar pelos arquivos de alguém e ver o perfil (com as estatísticas e o status do servidor).
//! Pedir a nós mesmos responde na hora, com o nosso índice, como o Nicotine+ faz.

use slsk_net::proto::pares::{self, Par};
use slsk_net::proto::servidor::envio;

use super::{Evento, Nucleo};
use crate::compartilhar::Permissao;

impl Nucleo {
    pub(super) fn navegar(&mut self, usuario: &str) {
        if usuario == self.nosso || (!self.logado() && usuario == self.config.usuario) {
            let lista = self.indice.lista(&Permissao::Confiavel, self.revelar());
            self.emitir(Evento::Lista {
                usuario: usuario.to_owned(),
                pastas: lista.pastas,
                privadas: lista.privadas,
            });
            return;
        }
        if !self.logado() {
            self.usuario_falhou(usuario, Oque::Lista, "sem conexão com o Soulseek");
            return;
        }
        self.navegando.insert(usuario.to_owned());
        self.rede().par(usuario, pares::SharedFileListRequest {});
    }

    pub(super) fn ver_perfil(&mut self, usuario: &str) {
        if usuario == self.nosso || (!self.logado() && usuario == self.config.usuario) {
            let p = self.perfil_para(usuario, None);
            self.emitir(perfil(usuario, p));
            if !self.logado() {
                return;
            }
        } else if !self.logado() {
            self.usuario_falhou(usuario, Oque::Perfil, "sem conexão com o Soulseek");
            return;
        } else {
            self.perfis.insert(usuario.to_owned());
            self.rede().par(usuario, pares::UserInfoRequest {});
        }
        self.rede().servidor(envio::GetUserStats {
            usuario: usuario.to_owned(),
        });
        self.rede().servidor(envio::GetUserStatus {
            usuario: usuario.to_owned(),
        });
    }

    pub(super) fn parar_usuario(&mut self, usuario: &str) {
        self.navegando.remove(usuario);
        self.perfis.remove(usuario);
    }

    /// Respostas de pares a pedidos daqui. Devolve a mensagem se não for uma delas.
    pub(super) fn resposta_de_usuario(&mut self, usuario: &str, msg: Par) -> Option<Par> {
        match msg {
            Par::SharedFileListResponse(l) => {
                // chega mesmo sem pedido (alguns clientes mandam ao navegarmos de novo); só mostra o pedido
                if self.navegando.remove(usuario) {
                    self.emitir(Evento::Lista {
                        usuario: usuario.to_owned(),
                        pastas: l.pastas,
                        privadas: l.privadas,
                    });
                }
                None
            }
            Par::UserInfoResponse(p) => {
                if self.perfis.remove(usuario) {
                    self.emitir(perfil(usuario, p));
                }
                None
            }
            m => Some(m),
        }
    }

    /// A conexão com o par não saiu: os pedidos de lista e perfil que esperavam falharam.
    pub(super) fn falha_par_usuario(&mut self, usuario: &str, mensagens: &[Par], desconectado: bool) {
        let motivo = if desconectado {
            "o usuário está desconectado"
        } else {
            "não deu para falar com o usuário (porta fechada dos dois lados?)"
        };
        for m in mensagens {
            match m {
                Par::SharedFileListRequest(_) if self.navegando.remove(usuario) => {
                    self.usuario_falhou(usuario, Oque::Lista, motivo);
                }
                Par::UserInfoRequest(_) if self.perfis.remove(usuario) => {
                    self.usuario_falhou(usuario, Oque::Perfil, motivo);
                }
                _ => {}
            }
        }
    }

    fn usuario_falhou(&self, usuario: &str, oque: Oque, motivo: &str) {
        self.emitir(Evento::UsuarioFalhou {
            usuario: usuario.to_owned(),
            lista: matches!(oque, Oque::Lista),
            motivo: motivo.to_owned(),
        });
    }
}

enum Oque {
    Lista,
    Perfil,
}

fn perfil(usuario: &str, p: pares::UserInfoResponse) -> Evento {
    Evento::Perfil {
        usuario: usuario.to_owned(),
        descricao: p.descricao,
        imagem: p.imagem,
        vagas: p.vagas,
        fila: p.fila,
        vaga_livre: p.vaga_livre,
        permissao: p.permissao,
    }
}
