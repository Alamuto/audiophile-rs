//! A rede da esteira (R4.6): a [`Rede`] dos pedidos de busca sobre o cliente Soulseek do motor.
//!
//! O cliente conta tudo por eventos; o [`Espelho`] guarda o que a esteira precisa perguntar (respostas
//! das buscas dela, a lista de downloads, se está conectado), atualizado na linha que já repassa os
//! eventos à interface.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use core_pipeline::busca::{ArquivoFonte, Rede, Resposta, Situacao, Transf};
use slsk_client::busca::Resultado;
use slsk_client::transferencia::{EstadoTransf, Falha, IdTransf, Transferencia};
use slsk_client::{Estado, Evento, Pedido};

use crate::Motor;

/// O que a esteira lê do cliente.
#[derive(Default)]
pub struct Espelho {
    conectado: bool,
    /// respostas das buscas que a esteira começou (as da interface não ficam aqui)
    respostas: HashMap<u32, Vec<Resposta>>,
    downloads: HashMap<IdTransf, Transferencia>,
}

impl Espelho {
    pub(crate) fn ver(&mut self, ev: &Evento) {
        match ev {
            Evento::Estado(e) => self.conectado = matches!(e, Estado::Conectado { .. }),
            Evento::Resultados {
                token,
                usuario,
                resultados,
            } => {
                if let Some(v) = self.respostas.get_mut(token) {
                    v.push(resposta(usuario, resultados));
                }
            }
            Evento::Download(t) => {
                self.downloads.insert(t.id, t.clone());
            }
            Evento::DownloadRemovido(id) => {
                self.downloads.remove(id);
            }
            _ => {}
        }
    }

    /// O cliente caiu: o que ele contava já não vale.
    pub(crate) fn limpar(&mut self) {
        *self = Self::default();
    }
}

fn ou_nada(v: u32) -> Option<u32> {
    (v > 0).then_some(v)
}

/// Uma resposta (um usuário, vários arquivos) no formato do ranqueamento.
fn resposta(usuario: &str, r: &[Resultado]) -> Resposta {
    let primeiro = r.first();
    Resposta {
        usuario: usuario.to_owned(),
        vaga_livre: primeiro.is_some_and(|x| x.vaga_livre),
        velocidade: primeiro.map_or(0, |x| u64::from(x.velocidade)),
        fila: primeiro.map_or(0, |x| u64::from(x.fila)),
        arquivos: r
            .iter()
            .map(|x| ArquivoFonte {
                caminho: x.caminho.clone(),
                tamanho: x.tamanho,
                ext: x
                    .caminho
                    .rsplit(['\\', '/'])
                    .next()
                    .and_then(|n| n.rsplit_once('.'))
                    .map(|(_, e)| e.to_lowercase())
                    .unwrap_or_default(),
                segundos: ou_nada(x.segundos),
                kbps: ou_nada(x.kbps),
                bits: ou_nada(x.bits),
                taxa: ou_nada(x.taxa),
            })
            .collect(),
    }
}

/// Os atributos de áudio de volta no formato do protocolo (vão no pedido de download).
fn atributos(a: &ArquivoFonte) -> Vec<(u32, u32)> {
    // códigos do protocolo: 0 kbps, 1 segundos, 4 taxa, 5 bits
    [(0, a.kbps), (1, a.segundos), (4, a.taxa), (5, a.bits)]
        .into_iter()
        .filter_map(|(c, v)| v.map(|v| (c, v)))
        .collect()
}

fn situacao(e: &EstadoTransf) -> Situacao {
    match e {
        EstadoTransf::Transferindo | EstadoTransf::Pedindo => Situacao::Ativa,
        EstadoTransf::Concluida => Situacao::Concluida,
        EstadoTransf::Falhou(f) => Situacao::Falhou(motivo(f)),
        EstadoTransf::NaFila { .. } | EstadoTransf::Pausada => Situacao::Fila,
    }
}

fn motivo(f: &Falha) -> String {
    match f {
        Falha::Cancelada => "cancelada".into(),
        Falha::UsuarioSaiu => "o usuário saiu".into(),
        Falha::TempoEsgotado => "tempo esgotado".into(),
        Falha::ConexaoFechada => "conexão fechada".into(),
        Falha::Recusada(m) => format!("recusada: {m}"),
        Falha::Filtrada => "barrada pelos filtros".into(),
        outra => format!("{outra:?}"),
    }
}

impl Motor {
    /// Ligado e dentro da rede.
    pub fn soulseek_conectado(&self) -> bool {
        self.soulseek_ligado() && self.0.espelho.lock().unwrap().conectado
    }

    /// A vez das buscas automáticas (intervalo do servidor, pausa); `None` com o Soulseek desligado.
    pub fn soulseek_vez(&self) -> Option<slsk_client::vez::Vez> {
        self.0.soulseek.lock().unwrap().as_ref().map(|c| c.vez())
    }
}

/// Intervalo das buscas automáticas quando o servidor ainda não disse (o que ele quase sempre manda).
pub const INTERVALO_PADRAO_S: u32 = 720;

/// Quanto tempo levam `buscas` automáticas, uma por intervalo do servidor (`intervalo_s`, 0: o padrão).
pub fn tempo_das_buscas(buscas: usize, intervalo_s: u32) -> std::time::Duration {
    let passo = if intervalo_s == 0 {
        INTERVALO_PADRAO_S
    } else {
        intervalo_s
    };
    let passo = std::time::Duration::from_secs(u64::from(passo)) + slsk_client::vez::FOLGA;
    passo * u32::try_from(buscas).unwrap_or(u32::MAX)
}

/// A rede de verdade: o cliente Soulseek do motor.
pub struct RedeMotor(pub Motor);

impl RedeMotor {
    fn conectado(&self) -> bool {
        self.0.soulseek_conectado()
    }
}

impl Rede for RedeMotor {
    fn configurada(&self) -> bool {
        self.0.soulseek_configurado()
    }

    fn buscar(&self, termo: &str) -> Result<u32, String> {
        if !self.conectado() {
            return Err("Soulseek desconectado".into());
        }
        // registra antes de pedir: as primeiras respostas podem chegar logo
        let Some(token) = self.0.0.soulseek.lock().unwrap().as_ref().map(|c| c.novo_token()) else {
            return Err("Soulseek desligado".into());
        };
        self.0.0.espelho.lock().unwrap().respostas.insert(token, Vec::new());
        self.0.soulseek_pedir(Pedido::Buscar {
            token,
            termo: termo.to_owned(),
            modo: slsk_client::busca::Modo::Global,
            auto: true,
        });
        Ok(token)
    }

    fn buscar_automatica(&self, termo: &str) -> Result<u32, String> {
        if !self.conectado() {
            return Err("Soulseek desconectado".into());
        }
        // um cadeado por vez (o espelho nunca é pego com o do cliente na mão)
        let Some(token) = self.0.0.soulseek.lock().unwrap().as_ref().map(|c| c.novo_token()) else {
            return Err("Soulseek desligado".into());
        };
        // registra antes de pedir: as primeiras respostas podem chegar logo
        self.0.0.espelho.lock().unwrap().respostas.insert(token, Vec::new());
        let r = match self.0.0.soulseek.lock().unwrap().as_ref() {
            Some(c) => c.buscar_automatica(token, termo),
            None => Err("Soulseek desligado".into()),
        };
        if let Err(e) = r {
            self.0.0.espelho.lock().unwrap().respostas.remove(&token);
            return Err(e);
        }
        Ok(token)
    }

    fn respostas(&self, token: u32, desde: usize) -> Vec<Resposta> {
        let g = self.0.0.espelho.lock().unwrap();
        g.respostas
            .get(&token)
            .map(|v| v.iter().skip(desde).cloned().collect())
            .unwrap_or_default()
    }

    fn encerrar(&self, token: u32) {
        self.0.0.espelho.lock().unwrap().respostas.remove(&token);
        self.0.soulseek_pedir(Pedido::PararBusca { token });
    }

    fn baixar(&self, usuario: &str, arquivos: &[ArquivoFonte], pasta: &Path) -> Result<(), String> {
        if !self.conectado() {
            return Err("Soulseek desconectado".into());
        }
        for a in arquivos {
            self.0.soulseek_pedir(Pedido::Baixar {
                usuario: usuario.to_owned(),
                caminho: a.caminho.clone(),
                tamanho: a.tamanho,
                atributos: atributos(a),
                pasta: Some(pasta.to_path_buf()),
            });
        }
        Ok(())
    }

    fn transferencias(&self, usuario: &str) -> Vec<Transf> {
        let g = self.0.0.espelho.lock().unwrap();
        g.downloads
            .values()
            .filter(|t| t.usuario == usuario)
            .map(|t| Transf {
                usuario: t.usuario.clone(),
                caminho: t.caminho.clone(),
                pasta: t.local.clone(),
                tamanho: t.tamanho,
                feito: t.feito,
                velocidade: t.velocidade,
                situacao: situacao(&t.estado),
            })
            .collect()
    }

    fn cancelar(&self, usuario: &str, caminhos: &[String]) {
        let quais: HashSet<&str> = caminhos.iter().map(String::as_str).collect();
        let ids: Vec<IdTransf> = {
            let g = self.0.0.espelho.lock().unwrap();
            g.downloads
                .values()
                .filter(|t| t.usuario == usuario && quais.contains(t.caminho.as_str()))
                .map(|t| t.id)
                .collect()
        };
        if !ids.is_empty() {
            self.0.soulseek_pedir(Pedido::LimparDownloads(ids));
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn res(caminho: &str, bits: u32) -> Resultado {
        Resultado {
            usuario: "a".into(),
            caminho: caminho.into(),
            tamanho: 10,
            kbps: 0,
            segundos: 200,
            vbr: false,
            taxa: 44100,
            bits,
            vaga_livre: true,
            velocidade: 1000,
            fila: 3,
            privado: false,
            pais: String::new(),
        }
    }

    #[test]
    fn espelho_so_guarda_as_buscas_da_esteira() {
        let mut e = Espelho::default();
        e.respostas.insert(7, Vec::new());
        let ev = |token| Evento::Resultados {
            token,
            usuario: "a".into(),
            resultados: vec![res(r"@@x\Album\01.FLAC", 16), res(r"@@x\Album\capa", 0)],
        };
        e.ver(&ev(7));
        e.ver(&ev(8));
        assert_eq!(e.respostas.len(), 1);
        let r = &e.respostas[&7][0];
        assert_eq!(
            (r.usuario.as_str(), r.vaga_livre, r.fila, r.velocidade),
            ("a", true, 3, 1000)
        );
        assert_eq!(r.arquivos[0].ext, "flac");
        assert_eq!((r.arquivos[0].bits, r.arquivos[0].kbps), (Some(16), None));
        assert_eq!((r.arquivos[1].ext.as_str(), r.arquivos[1].bits), ("", None));
        assert_eq!(
            atributos(&r.arquivos[0]),
            [(1, 200), (4, 44100), (5, 16)],
            "kbps zero não vai"
        );
    }

    #[test]
    fn estados_das_transferencias() {
        assert_eq!(situacao(&EstadoTransf::Pausada), Situacao::Fila);
        assert_eq!(situacao(&EstadoTransf::Pedindo), Situacao::Ativa);
        assert_eq!(
            situacao(&EstadoTransf::Falhou(Falha::UsuarioSaiu)),
            Situacao::Falhou("o usuário saiu".into())
        );
    }
}

#[cfg(test)]
mod testes_vez {
    use super::*;

    /// 500 álbuns do Spotify: uma busca por álbum, uma a cada 12 min (o intervalo que o servidor manda).
    #[test]
    fn quinhentos_albuns_levam_uns_quatro_dias() {
        let t = tempo_das_buscas(500, 720);
        let horas = t.as_secs_f64() / 3600.0;
        assert!((100.0..101.0).contains(&horas), "{horas} h");
        assert_eq!(tempo_das_buscas(500, 0), t, "sem o servidor dizer, vale o padrão");
        // com privilégios o servidor manda 2 min
        assert!(tempo_das_buscas(500, 120).as_secs() / 3600 < 18);
    }
}
