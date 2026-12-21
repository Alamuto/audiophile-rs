//! Estados de um pedido da esteira e as transições permitidas.
//!
//! Puro: sem disco e sem rede. O banco grava cada transição; o orquestrador só pede a mudança e este
//! módulo diz se ela vale. Segue o Audiophile em Python (`hub/states.py`), com uma troca: "sem celular"
//! virou [`Estado::Pronto`], porque no sistema novo o celular chega pela sincronização da R5.

use std::fmt;

/// Estado de um pedido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Estado {
    Novo,
    Buscando,
    Escolhendo,
    NaFila,
    Baixando,
    Verificando,
    Importando,
    Convertendo,
    Sincronizando,
    NoCelular,
    Concluido,
    /// Convertido e pronto; nenhum celular recebe ainda (pareamento na R5).
    Pronto,
    SemResultado,
    NaWishlist,
    Quarentena,
    Cancelado,
    Erro,
}

impl Estado {
    pub const TODOS: [Estado; 17] = [
        Estado::Novo,
        Estado::Buscando,
        Estado::Escolhendo,
        Estado::NaFila,
        Estado::Baixando,
        Estado::Verificando,
        Estado::Importando,
        Estado::Convertendo,
        Estado::Sincronizando,
        Estado::NoCelular,
        Estado::Concluido,
        Estado::Pronto,
        Estado::SemResultado,
        Estado::NaWishlist,
        Estado::Quarentena,
        Estado::Cancelado,
        Estado::Erro,
    ];

    /// Nome gravado no banco.
    pub fn chave(self) -> &'static str {
        match self {
            Estado::Novo => "novo",
            Estado::Buscando => "buscando",
            Estado::Escolhendo => "escolhendo",
            Estado::NaFila => "na_fila",
            Estado::Baixando => "baixando",
            Estado::Verificando => "verificando",
            Estado::Importando => "importando",
            Estado::Convertendo => "convertendo",
            Estado::Sincronizando => "sincronizando",
            Estado::NoCelular => "no_celular",
            Estado::Concluido => "concluido",
            Estado::Pronto => "pronto",
            Estado::SemResultado => "sem_resultado",
            Estado::NaWishlist => "na_wishlist",
            Estado::Quarentena => "quarentena",
            Estado::Cancelado => "cancelado",
            Estado::Erro => "erro",
        }
    }

    pub fn da_chave(chave: &str) -> Option<Estado> {
        Estado::TODOS.into_iter().find(|e| e.chave() == chave)
    }

    /// Texto curto para a interface.
    pub fn rotulo(self) -> &'static str {
        match self {
            Estado::Novo => "Novo",
            Estado::Buscando => "Buscando",
            Estado::Escolhendo => "Esperando escolha",
            Estado::NaFila => "Na fila",
            Estado::Baixando => "Baixando",
            Estado::Verificando => "Verificando",
            Estado::Importando => "Organizando",
            Estado::Convertendo => "Convertendo",
            Estado::Sincronizando => "Enviando ao celular",
            Estado::NoCelular => "No celular",
            Estado::Concluido => "Concluído",
            Estado::Pronto => "Pronto",
            Estado::SemResultado => "Sem resultado",
            Estado::NaWishlist => "Na wishlist",
            Estado::Quarentena => "Quarentena",
            Estado::Cancelado => "Cancelado",
            Estado::Erro => "Erro",
        }
    }

    /// O pedido não anda mais sozinho.
    pub fn terminal(self) -> bool {
        matches!(self, Estado::Concluido | Estado::Pronto | Estado::Cancelado)
    }

    /// Parado esperando uma decisão de alguém (ou um "tentar de novo").
    pub fn esperando(self) -> bool {
        matches!(
            self,
            Estado::Escolhendo | Estado::Quarentena | Estado::Erro | Estado::SemResultado | Estado::NaWishlist
        )
    }

    /// Trabalho que o orquestrador retoma ao abrir o app.
    pub fn retomavel(self) -> bool {
        matches!(
            self,
            Estado::Novo | Estado::Verificando | Estado::Importando | Estado::Convertendo | Estado::Sincronizando
        )
    }

    /// A transição `self → novo` vale?
    pub fn pode_ir(self, novo: Estado) -> bool {
        use Estado::*;
        if novo == Cancelado {
            return !matches!(self, Concluido | Cancelado);
        }
        if novo == Erro {
            return !self.terminal() && self != Erro;
        }
        matches!(
            (self, novo),
            // o caminho feliz, um passo por vez
            (Novo, Buscando)
                // a busca passou de uma fonte para a outra (dos plugins para o Soulseek)
                | (Buscando, Buscando)
                | (Buscando, Escolhendo)
                | (Escolhendo, NaFila | Buscando)
                | (NaFila, Baixando)
                | (Baixando, Verificando)
                | (Verificando, Importando)
                | (Importando, Convertendo)
                | (Convertendo, Sincronizando)
                | (Sincronizando, NoCelular)
                | (NoCelular, Concluido)
                // download já concluído / pedido com a fonte escolhida
                | (Novo, Verificando)
                | (Novo, NaFila)
                | (Buscando, SemResultado)
                // veio por um plugin, sem escolha nem fila; ou não veio, e a busca segue na rede
                | (Buscando, Baixando)
                | (Baixando, Buscando)
                | (SemResultado, NaWishlist | Buscando)
                | (NaWishlist, Escolhendo | Buscando)
                // troca de fonte
                | (Baixando, Escolhendo | NaFila)
                | (NaFila, Escolhendo)
                // discografia: virou um pedido por álbum
                | (Escolhendo, Concluido)
                | (Verificando, Quarentena)
                // aceitar mesmo assim / verificar de novo
                | (Quarentena, Importando | Verificando)
                | (Convertendo | Sincronizando, Pronto)
                // celular pareado depois
                | (Pronto, Sincronizando)
                | (Erro, Novo | Verificando | Importando | Convertendo | Sincronizando | Buscando | NaFila)
        )
    }

    /// Todos os destinos válidos a partir daqui.
    pub fn destinos(self) -> Vec<Estado> {
        Estado::TODOS.into_iter().filter(|&n| self.pode_ir(n)).collect()
    }
}

/// O estado no contrato com a interface e o celular (`core_model`); "pronto" lá é `SemCelular`.
impl From<Estado> for core_model::RequestState {
    fn from(e: Estado) -> Self {
        use core_model::RequestState as R;
        match e {
            Estado::Novo => R::Novo,
            Estado::Buscando => R::Buscando,
            Estado::Escolhendo => R::Escolhendo,
            Estado::NaFila => R::NaFila,
            Estado::Baixando => R::Baixando,
            Estado::Verificando => R::Verificando,
            Estado::Importando => R::Importando,
            Estado::Convertendo => R::Convertendo,
            Estado::Sincronizando => R::Sincronizando,
            Estado::NoCelular => R::NoCelular,
            Estado::Concluido => R::Concluido,
            Estado::Pronto => R::SemCelular,
            Estado::SemResultado => R::SemResultado,
            Estado::NaWishlist => R::NaWishlist,
            Estado::Quarentena => R::Quarentena,
            Estado::Cancelado => R::Cancelado,
            Estado::Erro => R::Erro,
        }
    }
}

impl fmt::Display for Estado {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.chave())
    }
}

/// Transição recusada.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("transição inválida: {de} → {para}")]
pub struct TransicaoInvalida {
    pub de: Estado,
    pub para: Estado,
}

#[cfg(test)]
mod testes {
    use super::Estado::{self, *};

    #[test]
    fn caminho_feliz_vale() {
        let c = [
            Novo,
            Verificando,
            Importando,
            Convertendo,
            Sincronizando,
            NoCelular,
            Concluido,
        ];
        for p in c.windows(2) {
            assert!(p[0].pode_ir(p[1]), "{} → {}", p[0], p[1]);
        }
        let busca = [Novo, Buscando, Escolhendo, NaFila, Baixando, Verificando];
        for p in busca.windows(2) {
            assert!(p[0].pode_ir(p[1]), "{} → {}", p[0], p[1]);
        }
    }

    #[test]
    fn nao_pula_nem_volta() {
        assert!(!Verificando.pode_ir(Convertendo));
        assert!(!Convertendo.pode_ir(Verificando));
        assert!(!Concluido.pode_ir(Erro));
        assert!(Cancelado.destinos().is_empty());
    }

    #[test]
    fn todo_estado_ativo_pode_falhar_ou_ser_cancelado() {
        for s in Estado::TODOS {
            if !s.terminal() && s != Erro {
                assert!(s.pode_ir(Erro), "{s}");
            }
            if !matches!(s, Concluido | Cancelado) {
                assert!(s.pode_ir(Cancelado), "{s}");
            }
        }
    }

    #[test]
    fn erro_retoma_toda_etapa_retomavel() {
        for s in Estado::TODOS.into_iter().filter(|s| s.retomavel()) {
            assert!(Erro.pode_ir(s), "{s}");
        }
    }

    #[test]
    fn contrato_com_o_celular() {
        use core_model::RequestState;
        let todos: std::collections::HashSet<RequestState> = Estado::TODOS.into_iter().map(Into::into).collect();
        assert_eq!(todos.len(), RequestState::ALL.len());
        for s in Estado::TODOS.into_iter().filter(|&s| s != Pronto) {
            assert_eq!(RequestState::from(s).wire_name(), s.chave());
        }
    }

    #[test]
    fn chaves_vao_e_voltam() {
        for s in Estado::TODOS {
            assert_eq!(Estado::da_chave(s.chave()), Some(s));
        }
        assert_eq!(Estado::da_chave("sem_celular"), None);
    }
}
