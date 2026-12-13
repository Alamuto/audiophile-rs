//! O relatório da migração: cada coisa de cada origem, com o que aconteceu com ela. Nada some calado.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Estado {
    /// entrou no app novo
    Importado,
    /// o app novo já tinha; os dois foram juntados
    Juntado,
    /// o app novo já tinha igual (ou já foi trazido antes): nada mudou
    JaTinha,
    /// o app novo faz isso de outro jeito (o detalhe diz qual)
    Absorvido,
    /// não vem, e o detalhe diz por quê
    Descartado,
    /// devia vir e não veio (erro); o detalhe diz o que houve
    Falhou,
}

impl Estado {
    pub fn rotulo(self) -> &'static str {
        match self {
            Estado::Importado => i18n::tr!("importado"),
            Estado::Juntado => i18n::tr!("juntado"),
            Estado::JaTinha => i18n::tr!("já tinha"),
            Estado::Absorvido => i18n::tr!("absorvido"),
            Estado::Descartado => i18n::tr!("descartado"),
            Estado::Falhou => i18n::tr!("falhou"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// `dopamine`, `nicotine`, `audiophile`, `auxio`, `sistema`
    pub origem: String,
    /// "Uso das faixas", "Playlists", "Configurações"…
    pub area: String,
    /// a coisa em si (nome da configuração, da playlist…)
    pub nome: String,
    pub estado: Estado,
    pub detalhe: String,
}

/// Uma origem achada no disco.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrigemAchada {
    pub origem: String,
    pub onde: String,
    pub resumo: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Relatorio {
    /// segundos Unix
    pub quando: i64,
    /// só simulação (nada gravado)
    pub simulacao: bool,
    pub origens: Vec<OrigemAchada>,
    pub itens: Vec<Item>,
    /// pasta do ponto de volta (vazio na simulação)
    pub ponto: String,
}

impl Relatorio {
    pub fn item(
        &mut self,
        origem: &str,
        area: &str,
        nome: impl Into<String>,
        estado: Estado,
        detalhe: impl Into<String>,
    ) {
        self.itens.push(Item {
            origem: origem.into(),
            area: area.into(),
            nome: nome.into(),
            estado,
            detalhe: detalhe.into(),
        });
    }

    pub fn contagem(&self) -> BTreeMap<Estado, usize> {
        let mut m = BTreeMap::new();
        for i in &self.itens {
            *m.entry(i.estado).or_insert(0) += 1;
        }
        m
    }

    pub fn falhas(&self) -> usize {
        self.itens.iter().filter(|i| i.estado == Estado::Falhou).count()
    }

    /// O relatório em texto, por origem e área.
    pub fn texto(&self) -> String {
        let mut s = String::new();
        s.push_str(if self.simulacao {
            i18n::tr!("Simulação da migração (nada foi gravado)")
        } else {
            i18n::tr!("Migração aplicada")
        });
        s.push('\n');
        if !self.ponto.is_empty() {
            s.push_str(&i18n::trf!("Ponto de volta: {pasta}", pasta = self.ponto.as_str()));
            s.push('\n');
        }
        s.push('\n');
        for o in &self.origens {
            s.push_str(&format!("• {} — {} ({})\n", o.origem, o.onde, o.resumo));
        }
        let resumo: Vec<String> = self
            .contagem()
            .iter()
            .map(|(e, n)| format!("{n} {}", e.rotulo()))
            .collect();
        s.push_str(&format!("\n{}\n", resumo.join(" · ")));
        let mut grupos: BTreeMap<(&str, &str), Vec<&Item>> = BTreeMap::new();
        for i in &self.itens {
            grupos.entry((&i.origem, &i.area)).or_default().push(i);
        }
        for ((origem, area), itens) in grupos {
            s.push_str(&format!("\n[{origem}] {area}\n"));
            for i in itens {
                if i.detalhe.is_empty() {
                    s.push_str(&format!("  {:<11} {}\n", i.estado.rotulo(), i.nome));
                } else {
                    s.push_str(&format!("  {:<11} {} — {}\n", i.estado.rotulo(), i.nome, i.detalhe));
                }
            }
        }
        s
    }
}
