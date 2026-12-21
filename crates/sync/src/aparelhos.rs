//! Um aparelho pareado: estado, permissões e o que o banco guarda dele.

use core_model::Permission;
use core_store::aparelhos::AparelhoSalvo;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Estado do pareamento (o `approved`/`revoked` do Python).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoAparelho {
    /// Pareou, esperando "Permitir" no PC.
    Pendente,
    Permitido,
    /// Revogado no PC: toda chamada é recusada até parear de novo (e ser permitido de novo).
    Revogado,
}

impl EstadoAparelho {
    pub fn nome(self) -> &'static str {
        match self {
            Self::Pendente => "pendente",
            Self::Permitido => "permitido",
            Self::Revogado => "revogado",
        }
    }

    pub fn de(s: &str) -> Self {
        match s {
            "permitido" => Self::Permitido,
            "revogado" => Self::Revogado,
            _ => Self::Pendente,
        }
    }
}

/// O nome de cada permissão no banco e no fio.
pub fn nome_permissao(p: Permission) -> &'static str {
    match p {
        Permission::Request => "pedir",
        Permission::RemoteControl => "controlar",
        Permission::Receive => "receber",
        Permission::Listen => "ouvir",
        Permission::Admin => "admin",
    }
}

/// Lê "pedir,controlar,receber". `admin` nunca vale para um aparelho (seção 6.3 do plano).
pub fn ler_permissoes(s: &str) -> Vec<Permission> {
    let mut v = Vec::new();
    for p in s.split(',').map(str::trim) {
        let p = match p {
            "pedir" => Permission::Request,
            "controlar" => Permission::RemoteControl,
            "receber" => Permission::Receive,
            "ouvir" => Permission::Listen,
            _ => continue,
        };
        if !v.contains(&p) {
            v.push(p);
        }
    }
    v
}

pub fn escrever_permissoes(ps: &[Permission]) -> String {
    let mut v: Vec<&str> = PERMISSOES_PADRAO
        .iter()
        .copied()
        .filter(|p| ps.contains(p))
        .map(nome_permissao)
        .collect();
    v.dedup();
    v.join(",")
}

/// As permissões de um aparelho recém-pareado: tudo o que um aparelho pode ter (o celular do Python
/// pedia, recebia e acompanhava). O PC pode tirar qualquer uma na tela Aparelhos.
pub const PERMISSOES_PADRAO: &[Permission] = &[
    Permission::Request,
    Permission::RemoteControl,
    Permission::Receive,
    Permission::Listen,
];

/// Um aparelho como o resto do sistema vê.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Aparelho {
    pub id: String,
    pub nome: String,
    pub tipo: String,
    pub estado: EstadoAparelho,
    pub permissoes: Vec<String>,
    pub criado: i64,
    pub visto: Option<i64>,
    /// "direto" ou "relay" no último contato.
    pub caminho: String,
    /// O que vai para o aparelho (R5.4).
    pub selecao: Value,
    /// Último evento entregue.
    pub cursor: i64,
}

impl Aparelho {
    pub fn pode(&self, p: Permission) -> bool {
        self.estado == EstadoAparelho::Permitido && self.permissoes.iter().any(|n| n == nome_permissao(p))
    }
}

impl From<AparelhoSalvo> for Aparelho {
    fn from(a: AparelhoSalvo) -> Self {
        Self {
            permissoes: ler_permissoes(&a.permissoes)
                .into_iter()
                .map(|p| nome_permissao(p).to_string())
                .collect(),
            estado: EstadoAparelho::de(&a.estado),
            selecao: serde_json::from_str(&a.selecao).unwrap_or(Value::Object(Default::default())),
            id: a.id,
            nome: a.nome,
            tipo: a.tipo,
            criado: a.criado,
            visto: a.visto,
            caminho: a.caminho,
            cursor: a.cursor,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn permissoes_vao_e_voltam_sem_admin() {
        let p = ler_permissoes("receber, pedir,admin,xyz,pedir");
        assert_eq!(p, vec![Permission::Receive, Permission::Request]);
        assert_eq!(escrever_permissoes(&p), "pedir,receber");
        assert_eq!(escrever_permissoes(PERMISSOES_PADRAO), "pedir,controlar,receber,ouvir");
        assert_eq!(escrever_permissoes(&[Permission::Admin]), "");
    }

    #[test]
    fn so_permitido_pode() {
        let mut a = Aparelho::from(AparelhoSalvo {
            id: "k".into(),
            estado: "pendente".into(),
            permissoes: "pedir".into(),
            selecao: "{}".into(),
            ..Default::default()
        });
        assert!(!a.pode(Permission::Request));
        a.estado = EstadoAparelho::Permitido;
        assert!(a.pode(Permission::Request));
        assert!(!a.pode(Permission::Receive));
        a.estado = EstadoAparelho::Revogado;
        assert!(!a.pode(Permission::Request));
    }
}
