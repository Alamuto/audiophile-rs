//! As regras do tutorial (AFAZERES §4): cinco passos que se marcam sozinhos com o que o app vê.
//!
//! Quase tudo sai de dados que já existem (o que veio do Spotify, os pedidos, os aparelhos). Só se guarda o que é
//! um acontecimento e não deixa rastro: a rede ter respondido à conta, a primeira música baixada ter tocado.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{Motor, Res};

/// Quanto tempo depois do "Agora não" o lembrete aparece no Início.
pub const DIAS_LEMBRETE: i64 = 3;
/// A chave em `esteira_meta` (o banco guarda; nada vai para o `config.toml`).
const META: &str = "guia";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Passo {
    Spotify,
    /// De onde a música vem: um plugin que baixa, ou a conta do Soulseek.
    Conta,
    Compartilhar,
    Baixar,
    Celular,
}

impl Passo {
    pub const TODOS: [Passo; 5] = [
        Passo::Spotify,
        Passo::Conta,
        Passo::Baixar,
        Passo::Compartilhar,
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
    /// A pessoa disse que não quer o Soulseek: sem conta, compartilhar e baixar também ficam de lado.
    pub conta_pulada: bool,
    /// A pessoa deixou o compartilhar para depois.
    pub compartilhar_pulado: bool,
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
    /// A pasta da coleção (ou todas as compartilhadas) não está onde devia: apagada, movida, pen drive fora.
    pub pasta_sumida: Option<PathBuf>,
    /// Há um plugin de baixar ligado.
    pub plugins: bool,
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
            Passo::Conta if self.conta_provada() => Feito,
            Passo::Conta if self.conta.is_empty() && self.do_banco.plugins => Feito,
            Passo::Conta if self.marcas.conta_pulada => Pulado,
            Passo::Conta if !self.conta.is_empty() && self.sinal != Sinal::Nenhum => Atencao,
            Passo::Conta => Falta,
            Passo::Compartilhar if self.sem_soulseek() || self.marcas.compartilhar_pulado => Pulado,
            // a pasta escolhida sumiu: dizer "está vazia, e tudo bem" enganaria
            Passo::Compartilhar if self.tem_pasta && self.do_banco.pasta_sumida.is_some() => Atencao,
            // uma pasta vazia também vale: o que chegar nela passa a ser compartilhado (quem começa sem música
            // não tem o que mostrar ainda, e não pode ficar parado aqui)
            Passo::Compartilhar => match self.compartilhados {
                Some(n) if n > 0 || self.tem_pasta => Feito,
                None if self.tem_pasta && self.marcas.compartilhou => Feito,
                _ => Falta,
            },
            Passo::Baixar if self.marcas.tocou || self.do_banco.baixadas.tocou => Feito,
            Passo::Baixar if self.marcas.baixar_pulado || self.sem_fonte() => Pulado,
            Passo::Baixar => Falta,
            Passo::Celular if self.do_banco.sincronizados > 0 => Feito,
            Passo::Celular if self.marcas.celular_pulado => Pulado,
            Passo::Celular => Falta,
        }
    }

    /// A rede já respondeu a esta conta, e nada nesta sessão diz o contrário.
    fn conta_provada(&self) -> bool {
        !self.conta.is_empty()
            && self.sinal == Sinal::Nenhum
            && (self.marcas.respondeu_para == self.conta
                // quem já baixava antes do tutorial existir: música que chegou prova que a rede respondia
                || self.marcas.respondeu_para.is_empty() && self.do_banco.baixadas.pedidos > 0)
    }

    /// Não há conta, e a pessoa não quer ou não precisa do Soulseek: o que só serve para ele não se cobra.
    pub fn sem_soulseek(&self) -> bool {
        self.conta.is_empty() && (self.marcas.conta_pulada || self.do_banco.plugins)
    }

    /// Nem plugin, nem Soulseek: não há de onde baixar.
    pub fn sem_fonte(&self) -> bool {
        self.sem_soulseek() && !self.do_banco.plugins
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

    /// O próximo por fazer a partir de `p` (dando a volta): quem deixou um passo para trás não volta a ele a cada
    /// passo que termina.
    pub fn proximo_depois(&self, p: Passo) -> Option<Passo> {
        let i = Passo::TODOS.iter().position(|q| *q == p).unwrap_or(0);
        (1..=Passo::TODOS.len())
            .map(|n| Passo::TODOS[(i + n) % Passo::TODOS.len()])
            .find(|q| !self.situacao(*q).resolvido())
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

    /// Toca o disco: fora da interface.
    pub fn guia_do_banco(&self) -> Res<DoBanco> {
        let pasta_sumida = pasta_sumida(&self.config());
        let plugins = !self.plugins().ativos(crate::plugins::Tipo::Baixar).is_empty();
        self.com_banco(|b| {
            let (pareados, sincronizados) = b.aparelhos_sincronizados()?;
            Ok(DoBanco {
                baixadas: b.baixadas_pelo_app()?,
                pareados,
                sincronizados,
                pasta_sumida,
                plugins,
            })
        })
    }
}

/// A pasta da coleção que não está no lugar; sem ela, a primeira das compartilhadas, se nenhuma estiver.
fn pasta_sumida(c: &crate::config::Config) -> Option<PathBuf> {
    let col = &c.biblioteca.colecao;
    if !col.as_os_str().is_empty() {
        return (!col.is_dir()).then(|| col.clone());
    }
    let t = &c.soulseek.transferencias;
    let mut pastas = [&t.compartilhadas, &t.so_amigos, &t.de_confianca]
        .into_iter()
        .flatten()
        .map(|p| &p.caminho)
        .peekable();
    let primeira = (*pastas.peek()?).clone();
    pastas.all(|p| !p.is_dir()).then_some(primeira)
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
                pasta_sumida: None,
                plugins: false,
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
    fn sem_soulseek_o_tutorial_termina() {
        // quem só quer tocar o que já tem: recusar a conta resolve os três passos que dependem dela
        let mut f = Fatos {
            spotify_pulado: true,
            ..Default::default()
        };
        f.marcas.conta_pulada = true;
        for p in [Passo::Conta, Passo::Compartilhar, Passo::Baixar] {
            assert_eq!(f.situacao(p), Pulado, "{p:?}");
        }
        f.marcas.celular_pulado = true;
        assert!(f.completo());
        // mudou de ideia: a conta que funciona é feita, e os outros voltam a valer
        f.conta = "ouvinte".into();
        assert_eq!(f.situacao(Passo::Baixar), Falta);
        // com a conta criada e o servidor fora, pular continua valendo
        f.sinal = Sinal::SemResposta;
        assert_eq!(f.situacao(Passo::Conta), Pulado);
        f.sinal = Sinal::Nenhum;
        f.marcas.respondeu_para = "ouvinte".into();
        assert_eq!(f.situacao(Passo::Conta), Feito);
        // compartilhar sozinho também pode ficar para depois
        f.marcas.compartilhar_pulado = true;
        assert_eq!(f.situacao(Passo::Compartilhar), Pulado);
    }

    #[test]
    fn um_plugin_de_baixar_dispensa_o_soulseek() {
        let mut f = Fatos::default();
        f.do_banco.plugins = true;
        assert_eq!(f.situacao(Passo::Conta), Feito);
        assert_eq!(f.situacao(Passo::Compartilhar), Pulado);
        assert_eq!(f.situacao(Passo::Baixar), Falta);
        // quem também cria a conta volta a ver o que é dela
        f.conta = "ouvinte".into();
        assert_eq!(f.situacao(Passo::Conta), Falta);
        assert_eq!(f.situacao(Passo::Compartilhar), Falta);
    }

    #[test]
    fn pasta_que_sumiu_nao_conta_como_vazia() {
        let mut f = com_conta();
        f.tem_pasta = true;
        f.compartilhados = Some(0);
        assert_eq!(f.situacao(Passo::Compartilhar), Feito);
        f.do_banco.pasta_sumida = Some("E:/Musica".into());
        assert_eq!(f.situacao(Passo::Compartilhar), Atencao);

        let dir = std::env::temp_dir().join(format!("audiophile-guia-sumida-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut c = crate::config::Config::default();
        assert_eq!(pasta_sumida(&c), None, "sem pasta escolhida não há o que sumir");
        // pastas separadas (antes da 1.1.1): basta uma estar no lugar
        let p = |c: &std::path::Path| slsk_client::config::Pasta {
            nome: "M".into(),
            caminho: c.into(),
        };
        c.soulseek.transferencias.compartilhadas = vec![p(&dir.join("nao_ha")), p(&dir)];
        assert_eq!(pasta_sumida(&c), None);
        c.soulseek.transferencias.compartilhadas.pop();
        assert_eq!(pasta_sumida(&c), Some(dir.join("nao_ha")));
        c.biblioteca.colecao = dir.clone();
        assert_eq!(pasta_sumida(&c), None);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(pasta_sumida(&c), Some(dir));
    }

    #[test]
    fn o_seguinte_vem_depois_do_que_terminou() {
        let mut f = com_conta();
        f.marcas.respondeu_para = "ouvinte".into();
        // o Spotify ficou para trás: terminar a conta leva ao download, não de volta a ele
        assert_eq!(f.proximo(), Some(Passo::Spotify));
        assert_eq!(f.proximo_depois(Passo::Conta), Some(Passo::Baixar));
        // do último, dá a volta
        assert_eq!(f.proximo_depois(Passo::Celular), Some(Passo::Spotify));
        assert_eq!(antigo().proximo_depois(Passo::Conta), None);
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
            conta_pulada: false,
            compartilhar_pulado: true,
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
