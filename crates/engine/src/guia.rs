//! As regras do tutorial (AFAZERES §4): cinco passos que se marcam sozinhos com o que o app vê.
//!
//! Quase tudo sai de dados que já existem (o que veio do Spotify, os pedidos, os aparelhos). Só se guarda o que é
//! um acontecimento e não deixa rastro: a rede ter respondido à conta, a primeira música baixada ter tocado.

use serde::{Deserialize, Serialize};

use crate::{Motor, Res};

/// Quanto tempo depois do "Agora não" o lembrete aparece no Início.
pub const DIAS_LEMBRETE: i64 = 3;
/// A chave em `esteira_meta` (o banco guarda; nada vai para o `config.toml`).
const META: &str = "guia";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Passo {
    Spotify,
    Conta,
    Compartilhar,
    Baixar,
    Celular,
}

impl Passo {
    pub const TODOS: [Passo; 5] = [
        Passo::Spotify,
        Passo::Conta,
        Passo::Compartilhar,
        Passo::Baixar,
        Passo::Celular,
    ];
}

/// O que fica guardado entre uma abertura e outra.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Marcas {
    /// Quando o convite foi visto (segundos Unix): é daqui que o lembrete conta. Zero: ainda não.
    pub convite_em: i64,
    /// O lembrete do Início já apareceu: não volta.
    pub lembrete_visto: bool,
    /// A conta do Soulseek que já recebeu resposta de uma busca. Trocou de conta, vale de novo.
    pub respondeu_para: String,
    /// Já houve arquivo compartilhado: vale enquanto a pasta não é lida nesta sessão.
    pub compartilhou: bool,
    /// Uma música baixada pelo app já tocou (a música pode sair da coleção depois).
    pub tocou: bool,
    /// A pessoa disse que não precisa baixar agora (quem só quer tocar o que já tem).
    pub baixar_pulado: bool,
    /// A pessoa disse que não usa o celular com o app.
    pub celular_pulado: bool,
}

/// O que a última tentativa de usar a conta mostrou, nesta sessão.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sinal {
    #[default]
    Nenhum,
    /// A busca de teste passou do prazo sem resposta.
    SemResposta,
    /// O servidor recusou a entrada, ou não confirmou a conta.
    Recusada,
}

/// Tudo o que os passos olham.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Fatos {
    pub spotify_trouxe: bool,
    pub spotify_pulado: bool,
    /// O nome da conta, com a senha guardada; vazio sem conta.
    pub conta: String,
    pub sinal: Sinal,
    /// Há pasta escolhida para compartilhar.
    pub tem_pasta: bool,
    /// Arquivos compartilhados agora; `None` enquanto as pastas não foram lidas.
    pub compartilhados: Option<u32>,
    pub do_banco: DoBanco,
    pub marcas: Marcas,
}

/// A parte que vem do banco (lida fora da interface).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DoBanco {
    pub baixadas: core_store::guia::Baixadas,
    pub pareados: usize,
    pub sincronizados: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Situacao {
    Feito,
    /// A pessoa disse que não é para ela.
    Pulado,
    /// Tentou e não deu: o passo diz o que fazer.
    Atencao,
    Falta,
}

impl Situacao {
    pub fn resolvido(self) -> bool {
        matches!(self, Situacao::Feito | Situacao::Pulado)
    }
}

impl Fatos {
    pub fn situacao(&self, p: Passo) -> Situacao {
        use Situacao::*;
        match p {
            Passo::Spotify if self.spotify_trouxe => Feito,
            Passo::Spotify if self.spotify_pulado => Pulado,
            Passo::Spotify => Falta,
            Passo::Conta if self.conta.is_empty() => Falta,
            Passo::Conta if self.sinal != Sinal::Nenhum => Atencao,
            Passo::Conta if self.marcas.respondeu_para == self.conta => Feito,
            // quem já baixava antes do tutorial existir: música que chegou prova que a rede respondia
            Passo::Conta if self.marcas.respondeu_para.is_empty() && self.do_banco.baixadas.pedidos > 0 => Feito,
            Passo::Conta => Falta,
            // uma pasta vazia também vale: o que chegar nela passa a ser compartilhado (quem começa sem música
            // não tem o que mostrar ainda, e não pode ficar parado aqui)
            Passo::Compartilhar => match self.compartilhados {
                Some(n) if n > 0 || self.tem_pasta => Feito,
                None if self.tem_pasta && self.marcas.compartilhou => Feito,
                _ => Falta,
            },
            Passo::Baixar if self.marcas.tocou || self.do_banco.baixadas.tocou => Feito,
            Passo::Baixar if self.marcas.baixar_pulado => Pulado,
            Passo::Baixar => Falta,
            Passo::Celular if self.do_banco.sincronizados > 0 => Feito,
            Passo::Celular if self.marcas.celular_pulado => Pulado,
            Passo::Celular => Falta,
        }
    }

    pub fn resolvidos(&self) -> usize {
        Passo::TODOS.iter().filter(|p| self.situacao(**p).resolvido()).count()
    }

    pub fn completo(&self) -> bool {
        self.resolvidos() == Passo::TODOS.len()
    }

    /// O primeiro passo por fazer.
    pub fn proximo(&self) -> Option<Passo> {
        Passo::TODOS.into_iter().find(|p| !self.situacao(*p).resolvido())
    }

    /// O lembrete do Início: uma vez, alguns dias depois do convite, e só se falta algo além do Spotify (quem usa o
    /// app e nunca quis trazer nada de lá não precisa ouvir de novo).
    pub fn lembrar(&self, agora: i64) -> bool {
        let m = &self.marcas;
        !m.lembrete_visto
            && m.convite_em > 0
            && agora - m.convite_em >= DIAS_LEMBRETE * 86_400
            && Passo::TODOS
                .into_iter()
                .any(|p| p != Passo::Spotify && !self.situacao(p).resolvido())
    }

    /// Os acontecimentos que acabaram de ser provados e ainda não estão nas marcas.
    pub fn marcas_novas(&self) -> Option<Marcas> {
        let mut m = self.marcas.clone();
        m.tocou |= self.do_banco.baixadas.tocou;
        if self.compartilhados.is_some() {
            m.compartilhou = self.tem_pasta;
        }
        (m != self.marcas).then_some(m)
    }
}

impl Motor {
    pub fn guia_marcas(&self) -> Marcas {
        self.com_banco(|b| b.esteira_meta(META))
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn guia_marcar(&self, m: &Marcas) -> Res<()> {
        let s = serde_json::to_string(m).unwrap_or_default();
        self.com_banco(|b| b.definir_esteira_meta(META, &s))
    }

    pub fn guia_do_banco(&self) -> Res<DoBanco> {
        self.com_banco(|b| {
            let (pareados, sincronizados) = b.aparelhos_sincronizados()?;
            Ok(DoBanco {
                baixadas: b.baixadas_pelo_app()?,
                pareados,
                sincronizados,
            })
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::Locais;
    use Situacao::*;

    const DIA: i64 = 86_400;

    fn com_conta() -> Fatos {
        Fatos {
            conta: "ouvinte".into(),
            ..Default::default()
        }
    }

    fn antigo() -> Fatos {
        Fatos {
            spotify_trouxe: true,
            conta: "ouvinte".into(),
            tem_pasta: true,
            compartilhados: Some(120),
            do_banco: DoBanco {
                baixadas: core_store::guia::Baixadas {
                    pedidos: 9,
                    tocou: true,
                    uma: None,
                },
                pareados: 1,
                sincronizados: 1,
            },
            ..Default::default()
        }
    }

    #[test]
    fn perfil_novo_comeca_do_zero() {
        let f = Fatos::default();
        assert_eq!(f.resolvidos(), 0);
        assert_eq!(f.proximo(), Some(Passo::Spotify));
        assert!(Passo::TODOS.iter().all(|p| f.situacao(*p) == Falta));
    }

    #[test]
    fn spotify_pulado_nao_segura_o_tutorial() {
        let mut f = antigo();
        f.spotify_trouxe = false;
        assert!(!f.completo());
        f.spotify_pulado = true;
        assert_eq!(f.situacao(Passo::Spotify), Pulado);
        assert!(f.completo());
        // pulou e trouxe depois: é feito, não pulado
        f.spotify_trouxe = true;
        assert_eq!(f.situacao(Passo::Spotify), Feito);
    }

    #[test]
    fn conta_so_com_resposta_da_rede() {
        // o caso do amigo: a conta entrou, ninguém respondeu
        let mut f = com_conta();
        assert_eq!(f.situacao(Passo::Conta), Falta);
        f.sinal = Sinal::SemResposta;
        assert_eq!(f.situacao(Passo::Conta), Atencao);
        f.sinal = Sinal::Nenhum;
        f.marcas.respondeu_para = "ouvinte".into();
        assert_eq!(f.situacao(Passo::Conta), Feito);
        // parou de responder depois: avisa, em vez de repetir a marca velha
        f.sinal = Sinal::SemResposta;
        assert_eq!(f.situacao(Passo::Conta), Atencao);
        f.sinal = Sinal::Recusada;
        assert_eq!(f.situacao(Passo::Conta), Atencao);
        // outra conta, ou nenhuma
        f.sinal = Sinal::Nenhum;
        f.conta = "outra".into();
        assert_eq!(f.situacao(Passo::Conta), Falta);
        f.conta.clear();
        assert_eq!(f.situacao(Passo::Conta), Falta);
    }

    #[test]
    fn compartilhar_precisa_de_pasta_lida_mesmo_vazia() {
        let mut f = com_conta();
        f.compartilhados = Some(0);
        assert_eq!(f.situacao(Passo::Compartilhar), Falta);
        // quem chega sem música escolhe a pasta da coleção vazia: vale, e fica valendo
        f.tem_pasta = true;
        assert_eq!(f.situacao(Passo::Compartilhar), Feito);
        assert!(f.marcas_novas().unwrap().compartilhou);
        // a pasta ainda não foi lida nesta sessão: só vale se já foi antes
        f.compartilhados = None;
        assert_eq!(f.situacao(Passo::Compartilhar), Falta);
        f.marcas.compartilhou = true;
        assert_eq!(f.situacao(Passo::Compartilhar), Feito);
        f.tem_pasta = false;
        assert_eq!(f.situacao(Passo::Compartilhar), Falta);
        f.tem_pasta = true;
        f.compartilhados = Some(1);
        assert_eq!(f.situacao(Passo::Compartilhar), Feito);
    }

    #[test]
    fn download_e_celular() {
        let mut f = com_conta();
        f.do_banco.baixadas.pedidos = 1;
        assert_eq!(f.situacao(Passo::Baixar), Falta);
        f.do_banco.baixadas.tocou = true;
        assert_eq!(f.situacao(Passo::Baixar), Feito);
        // o acontecimento fica, mesmo se a música sair da coleção
        f.marcas = f.marcas_novas().unwrap();
        f.do_banco.baixadas = Default::default();
        assert_eq!(f.situacao(Passo::Baixar), Feito);
        assert_eq!(f.marcas_novas(), None);

        f.do_banco.pareados = 1;
        assert_eq!(f.situacao(Passo::Celular), Falta);
        f.do_banco.sincronizados = 1;
        assert_eq!(f.situacao(Passo::Celular), Feito);
    }

    #[test]
    fn quem_chega_sem_nada_termina_sem_beco() {
        // sem música, sem Spotify, sem celular: cada passo tem saída, e pular só vale quando a pessoa diz
        let mut f = com_conta();
        f.spotify_pulado = true;
        f.marcas.respondeu_para = "ouvinte".into();
        f.tem_pasta = true;
        f.compartilhados = Some(0);
        assert_eq!(f.proximo(), Some(Passo::Baixar));
        f.marcas.baixar_pulado = true;
        assert_eq!(f.situacao(Passo::Baixar), Pulado);
        assert_eq!(f.proximo(), Some(Passo::Celular));
        f.marcas.celular_pulado = true;
        assert!(f.completo());
        assert!(!f.lembrar(100 * DIA));
        // baixou e tocou depois: é feito, não pulado
        f.do_banco.baixadas.tocou = true;
        assert_eq!(f.situacao(Passo::Baixar), Feito);
    }

    #[test]
    fn quem_ja_usa_o_app_aparece_feito_e_nao_e_lembrado() {
        let mut f = antigo();
        assert!(f.completo());
        assert_eq!(f.proximo(), None);
        f.marcas.convite_em = 1;
        assert!(!f.lembrar(100 * DIA));
        // só falta o Spotify: também não incomoda
        f.spotify_trouxe = false;
        assert!(!f.lembrar(100 * DIA));
    }

    #[test]
    fn lembrete_uma_vez_dias_depois() {
        let mut f = com_conta();
        assert!(!f.lembrar(100 * DIA), "sem convite, sem lembrete");
        f.marcas.convite_em = 10 * DIA;
        assert!(!f.lembrar(10 * DIA + 60));
        assert!(!f.lembrar(13 * DIA - 1));
        assert!(f.lembrar(13 * DIA));
        // o relógio do computador voltou
        assert!(!f.lembrar(DIA));
        f.marcas.lembrete_visto = true;
        assert!(!f.lembrar(400 * DIA));
    }

    #[test]
    fn progresso_sobrevive_a_reabrir() {
        let dir = std::env::temp_dir().join(format!("audiophile-guia-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let m = Marcas {
            convite_em: 7,
            lembrete_visto: true,
            respondeu_para: "ouvinte".into(),
            compartilhou: true,
            tocou: true,
            baixar_pulado: true,
            celular_pulado: false,
        };
        {
            let motor = Motor::abrir(Locais::em(&dir)).unwrap();
            assert_eq!(motor.guia_marcas(), Marcas::default());
            assert_eq!(motor.guia_do_banco().unwrap(), DoBanco::default());
            motor.guia_marcar(&m).unwrap();
        }
        let motor = Motor::abrir(Locais::em(&dir)).unwrap();
        assert_eq!(motor.guia_marcas(), m);
        let f = Fatos {
            conta: "ouvinte".into(),
            marcas: motor.guia_marcas(),
            ..Default::default()
        };
        assert_eq!(f.situacao(Passo::Conta), Feito);
        assert_eq!(f.situacao(Passo::Baixar), Feito);
        drop(motor);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
