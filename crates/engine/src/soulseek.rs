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
        let c = slsk_client::Cliente::iniciar(self.config().soulseek, pasta)?;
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
        if let Some(c) = self.0.soulseek.lock().unwrap().as_ref() {
            c.pedir(p);
        }
    }

    /// Começa uma busca; `None` sem cliente.
    pub fn soulseek_buscar(&self, termo: &str, modo: Modo) -> Option<u32> {
        self.0.soulseek.lock().unwrap().as_ref().map(|c| c.buscar(termo, modo))
    }

    /// Entra na rede com a senha guardada. `false`: falta usuário ou senha.
    pub fn soulseek_conectar(&self) -> bool {
        let senha = self.credenciais().soulseek.senha;
        if senha.is_empty() || self.config().soulseek.usuario.trim().is_empty() {
            return false;
        }
        self.soulseek_pedir(Pedido::Conectar { senha });
        true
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
        self.soulseek_pedir(Pedido::Config(Box::new(self.config().soulseek)));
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
