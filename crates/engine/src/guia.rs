//! As regras do tutorial: três passos que se marcam sozinhos com o que o app vê. A meta é a primeira música tocando;
//! o resto (Spotify, Soulseek, plugins, Esteira) se aprende onde se usa, numa dica curta na primeira visita.
//!
//! Quase tudo sai de dados que já existem (as faixas da coleção, o que tocou, os aparelhos). Só se guarda o que é
//! um acontecimento e não deixa rastro.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{Motor, Res};

/// Quanto tempo depois do convite o lembrete aparece no Início.
pub const DIAS_LEMBRETE: i64 = 3;
/// A chave em `esteira_meta` (o banco guarda; nada vai para o `config.toml`).
const META: &str = "guia";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Passo {
    /// Ter música na coleção: escolher a pasta, ou baixar a primeira (plugin ou Soulseek).
    Musica,
    /// Tocar uma música.
    Tocar,
    /// Levar a coleção para o celular (dá para pular).
    Celular,
}

impl Passo {
    pub const TODOS: [Passo; 3] = [Passo::Musica, Passo::Tocar, Passo::Celular];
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
    /// Já houve arquivo compartilhado (de versões antigas; fica para não perder o que estava guardado).
    pub compartilhou: bool,
    /// Uma música baixada pelo app já tocou.
    pub tocou: bool,
    /// Alguma música já tocou neste app.
    pub ouviu: bool,
    pub baixar_pulado: bool,
    /// A pessoa disse que não usa o celular com o app.
    pub celular_pulado: bool,
    pub conta_pulada: bool,
    pub compartilhar_pulado: bool,
    /// As abas cuja dica da primeira visita já apareceu.
    pub dicas: Vec<String>,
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
    /// O nome da conta do Soulseek, com a senha guardada; vazio sem conta.
    pub conta: String,
    pub sinal: Sinal,
    /// Há pasta da coleção escolhida.
    pub tem_pasta: bool,
    /// A coleção ainda está sendo lida.
    pub lendo: bool,
    pub do_banco: DoBanco,
    pub marcas: Marcas,
}

/// A parte que vem do banco (lida fora da interface).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DoBanco {
    pub baixadas: core_store::guia::Baixadas,
    /// Faixas na coleção, uma delas para tocar agora, e se alguma já tocou.
    pub colecao: core_store::guia::Colecao,
    pub pareados: usize,
    pub sincronizados: usize,
    /// A pasta da coleção não está onde devia: apagada, movida, pen drive fora.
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
            // a pasta sumiu: as faixas do banco não tocam, e dizer "pronto" enganaria
            Passo::Musica if self.tem_pasta && self.do_banco.pasta_sumida.is_some() => Atencao,
            Passo::Musica if self.do_banco.colecao.faixas > 0 => Feito,
            Passo::Musica => Falta,
            Passo::Tocar if self.ouviu() => Feito,
            Passo::Tocar => Falta,
            Passo::Celular if self.do_banco.pareados > 0 || self.do_banco.sincronizados > 0 => Feito,
            Passo::Celular if self.marcas.celular_pulado => Pulado,
            Passo::Celular => Falta,
        }
    }

    /// Alguma música já tocou (aqui ou num aparelho).
    pub fn ouviu(&self) -> bool {
        self.marcas.ouviu || self.marcas.tocou || self.do_banco.colecao.tocou || self.do_banco.baixadas.tocou
    }

    /// A rede já respondeu a esta conta, e nada nesta sessão diz o contrário.
    pub fn conta_provada(&self) -> bool {
        !self.conta.is_empty()
            && self.sinal == Sinal::Nenhum
            && (self.marcas.respondeu_para == self.conta
                // quem já baixava antes: música que chegou prova que a rede respondia
                || self.marcas.respondeu_para.is_empty() && self.do_banco.baixadas.pedidos > 0)
    }

    /// Há de onde baixar: um plugin, ou a conta do Soulseek.
    pub fn tem_fonte(&self) -> bool {
        self.do_banco.plugins || !self.conta.is_empty()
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

    /// O lembrete do Início: uma vez, alguns dias depois do convite, e só se a primeira música ainda não tocou (o
    /// celular é opcional e não é cobrado).
    pub fn lembrar(&self, agora: i64) -> bool {
        let m = &self.marcas;
        !m.lembrete_visto
            && m.convite_em > 0
            && agora - m.convite_em >= DIAS_LEMBRETE * 86_400
            && !self.situacao(Passo::Tocar).resolvido()
    }

    /// Os acontecimentos que acabaram de ser provados e ainda não estão nas marcas.
    pub fn marcas_novas(&self) -> Option<Marcas> {
        let mut m = self.marcas.clone();
        m.tocou |= self.do_banco.baixadas.tocou;
        m.ouviu |= self.do_banco.colecao.tocou || m.tocou;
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
                colecao: b.guia_colecao()?,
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

    fn com_musica(n: usize) -> Fatos {
        Fatos {
            tem_pasta: true,
            do_banco: DoBanco {
                colecao: core_store::guia::Colecao {
                    faixas: n,
                    uma: (n > 0).then_some(1),
                    tocou: false,
                },
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn perfil_novo_comeca_pela_musica() {
        let f = Fatos::default();
        assert_eq!(f.resolvidos(), 0);
        assert_eq!(f.proximo(), Some(Passo::Musica));
        assert!(Passo::TODOS.iter().all(|p| f.situacao(*p) == Falta));
        assert!(!f.tem_fonte());
    }

    #[test]
    fn quem_tem_pasta_pula_direto_para_tocar() {
        let f = com_musica(3);
        assert_eq!(f.situacao(Passo::Musica), Feito);
        assert_eq!(f.proximo(), Some(Passo::Tocar));
    }

    #[test]
    fn tocar_qualquer_musica_fecha_o_passo() {
        let mut f = com_musica(3);
        f.do_banco.colecao.tocou = true;
        assert_eq!(f.situacao(Passo::Tocar), Feito);
        assert!(f.marcas_novas().is_some_and(|m| m.ouviu));
        assert_eq!(f.proximo(), Some(Passo::Celular));
    }

    #[test]
    fn pasta_que_sumiu_pede_atencao() {
        let mut f = com_musica(3);
        f.do_banco.pasta_sumida = Some(PathBuf::from("E:\\musica"));
        assert_eq!(f.situacao(Passo::Musica), Atencao);
        assert_eq!(f.proximo(), Some(Passo::Musica));
    }

    #[test]
    fn plugin_ou_conta_e_fonte() {
        let mut f = Fatos::default();
        f.do_banco.plugins = true;
        assert!(f.tem_fonte());
        let f = Fatos {
            conta: "ouvinte".into(),
            ..Default::default()
        };
        assert!(f.tem_fonte());
        assert!(!f.conta_provada());
    }

    #[test]
    fn celular_pareado_ou_pulado() {
        let mut f = com_musica(1);
        f.marcas.ouviu = true;
        assert!(!f.completo());
        f.marcas.celular_pulado = true;
        assert!(f.completo());
        f.marcas.celular_pulado = false;
        f.do_banco.pareados = 1;
        assert_eq!(f.situacao(Passo::Celular), Feito);
        assert!(f.completo());
    }

    #[test]
    fn o_seguinte_vem_depois_do_que_terminou() {
        let f = Fatos::default();
        assert_eq!(f.proximo_depois(Passo::Musica), Some(Passo::Tocar));
        assert_eq!(f.proximo_depois(Passo::Celular), Some(Passo::Musica));
    }

    #[test]
    fn lembrete_uma_vez_dias_depois_e_so_sem_musica_tocando() {
        let mut f = Fatos::default();
        f.marcas.convite_em = 1_000;
        assert!(!f.lembrar(1_000 + DIA));
        assert!(f.lembrar(1_000 + 3 * DIA));
        f.marcas.lembrete_visto = true;
        assert!(!f.lembrar(1_000 + 9 * DIA));
        let mut g = com_musica(2);
        g.marcas.convite_em = 1_000;
        g.marcas.ouviu = true;
        assert!(!g.lembrar(1_000 + 9 * DIA), "o celular sozinho não é lembrado");
    }

    #[test]
    fn marcas_antigas_ainda_se_leem() {
        let m: Marcas = serde_json::from_str(r#"{"convite_em":5,"tocou":true,"conta_pulada":true}"#).unwrap();
        assert_eq!(m.convite_em, 5);
        let f = Fatos {
            marcas: m,
            ..com_musica(1)
        };
        assert_eq!(f.situacao(Passo::Tocar), Feito);
    }

    #[test]
    fn progresso_sobrevive_a_reabrir() {
        let dir = std::env::temp_dir().join(format!("audiophile-guia-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let m = Marcas {
            convite_em: 42,
            ouviu: true,
            dicas: vec!["esteira".into()],
            ..Default::default()
        };
        {
            let motor = Motor::abrir(Locais::em(&dir)).unwrap();
            assert_eq!(motor.guia_marcas(), Marcas::default());
            assert_eq!(motor.guia_do_banco().unwrap(), DoBanco::default());
            motor.guia_marcar(&m).unwrap();
        }
        let motor = Motor::abrir(Locais::em(&dir)).unwrap();
        assert_eq!(motor.guia_marcas(), m);
        drop(motor);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
