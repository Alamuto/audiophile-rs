//! Letras melhores: para as faixas sem letra sincronizada, procura uma, primeiro nos plugins de letra da
//! pessoa (na ordem deles) e só depois no LRCLIB. Sincronizada ganha de simples; entre duas do mesmo tipo,
//! vale a fonte que vem antes. A letra fica onde o app já guarda as baixadas (o banco, `letras_online`);
//! os arquivos de música nunca mudam (o plugin recebe uma cópia, numa pasta temporária).
//!
//! Quem já tem letra por linha pode ganhar o tempo das palavras do LRCLIB. A letra não é trocada: o tempo fica à
//! parte (`letras_palavras`) e só entra sozinho se as linhas começam na mesma hora. Se mudaria a hora das linhas,
//! vira sugestão na tela Verificações. [`Motor::letra_por_linha`] desfaz.
//!
//! O LRCLIB respeita o ritmo dele (uma consulta por segundo, `core_meta::lrclib`) e só é usado com a busca
//! de letras na internet ligada (Configurações → Serviços), como o resto do app.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use core_meta::http::ErroRede;
use core_meta::letra_palavras;
use core_meta::letras::{Letra, Origem, interpretar};
use core_meta::lrclib::Palavras;
use core_model::trava::Trava as _;
use core_store::servicos::{EstadoPalavras, FaixaSemLetra, LetraGuardada, PalavrasGuardadas};
use tracing::{debug, info};

use crate::Motor;

/// Uma letra achada numa fonte.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Achada {
    pub sincronizada: Option<String>,
    pub simples: Option<String>,
    /// a fonte disse que a faixa não tem letra (só o LRCLIB diz isso)
    pub instrumental: bool,
    /// o tempo das palavras (só o LRCLIB manda à parte)
    pub palavras: Option<String>,
    /// o LRCLIB recusou no meio: as palavras ficam para depois
    pub palavras_depois: bool,
}

/// Procuras sem resultado voltam depois de 30 dias.
pub(crate) const DE_NOVO_S: i64 = 30 * 24 * 3600;

pub(crate) fn agora_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl Achada {
    /// Texto de um plugin: `.lrc` com tempos vira sincronizada; o resto, simples.
    pub fn do_texto(t: String) -> Self {
        if interpretar(&t).is_some_and(|l| l.sincronizada()) {
            Achada {
                sincronizada: Some(t),
                ..Default::default()
            }
        } else {
            Achada {
                simples: Some(t),
                ..Default::default()
            }
        }
    }

    /// 2: sincronizada; 1: simples; 0: nenhuma.
    pub fn grau(&self) -> u8 {
        if self.sincronizada.is_some() {
            2
        } else if self.simples.is_some() {
            1
        } else {
            0
        }
    }
}

/// A melhor entre as achadas, que vêm na ordem das fontes (plugins primeiro, LRCLIB depois): a primeira
/// sincronizada; sem nenhuma, a primeira simples; sem letra, a resposta de instrumental, se houver.
pub fn escolher(achadas: impl IntoIterator<Item = Achada>) -> Option<Achada> {
    let mut melhor: Option<Achada> = None;
    for a in achadas {
        let ganha = match &melhor {
            None => a.grau() > 0 || a.instrumental,
            Some(m) => a.grau() > m.grau(),
        };
        if ganha {
            melhor = Some(a);
        }
    }
    melhor
}

/// O que a faixa já tem: 2 sincronizada, 1 simples, 0 nada (arquivo `.lrc`, tags e a guardada no banco).
pub(crate) fn grau_atual(motor: &Motor, caminho: &str) -> u8 {
    let do_arquivo =
        core_meta::letras::ler(Path::new(caminho)).map_or(0, |(l, _)| if l.sincronizada() { 2 } else { 1 });
    let do_banco = motor.letra_online(caminho).map_or(0, |g| {
        if g.sincronizada.is_some() {
            2
        } else if g.simples.is_some() {
            1
        } else {
            0
        }
    });
    do_arquivo.max(do_banco)
}

/// O andamento da procura em massa (lido pela interface enquanto roda).
#[derive(Debug, Default)]
pub struct Progresso {
    pub total: AtomicUsize,
    pub feitas: AtomicUsize,
    /// ganharam letra sincronizada
    pub sincronizadas: AtomicUsize,
    /// já tinham por linha e ganharam o tempo das palavras
    pub palavras: AtomicUsize,
    /// o tempo das palavras mudaria a hora das linhas: espera a pessoa em Verificações
    pub sugeridas: AtomicUsize,
    /// as faixas de `palavras`, para o "Desfazer"
    pub ganharam: Mutex<Vec<String>>,
    /// ganharam letra simples (não havia nenhuma)
    pub simples: AtomicUsize,
    /// nada melhor achado
    pub sem: AtomicUsize,
    /// já tinham sincronizada no arquivo ou um `.lrc` ao lado (que vence sempre)
    pub ja_tinham: AtomicUsize,
    pub cancelar: AtomicBool,
    pub fim: AtomicBool,
    /// parou por falta de internet (o erro)
    pub parou: Mutex<Option<String>>,
}

/// O resultado de uma faixa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resultado {
    Sincronizada,
    /// a letra por linha ganhou o tempo das palavras
    Palavras,
    /// há tempo das palavras, mas a hora das linhas mudaria: ficou em Verificações
    Sugerida,
    Simples,
    Nada,
    JaTinha,
}

impl Motor {
    /// A melhor letra para uma faixa: plugins primeiro (para na primeira sincronizada), depois o LRCLIB,
    /// se a busca na internet estiver ligada e os plugins não trouxeram uma sincronizada.
    pub fn letra_melhor(&self, f: &FaixaSemLetra, cancelar: &AtomicBool) -> Result<Option<Achada>, ErroRede> {
        let mut achadas = Vec::new();
        if let Some(t) = self.plugins().letra_melhor(Path::new(&f.caminho), cancelar) {
            achadas.push(Achada::do_texto(t));
        }
        let usar_lrclib = self.config().servicos.baixar_letras;
        if usar_lrclib && !cancelar.load(Ordering::Relaxed) && !achadas.iter().any(|a| a.grau() == 2) {
            let dur = (f.duracao_ms / 1000) as u32;
            match core_meta::lrclib::buscar(&f.artistas, &f.titulo, &f.album, dur) {
                Ok(Some(l)) => achadas.push(Achada {
                    sincronizada: l.sincronizada,
                    simples: l.simples,
                    instrumental: l.instrumental,
                    palavras: l.palavras,
                    palavras_depois: l.palavras_depois,
                }),
                Ok(None) => {}
                // sem internet e sem nada dos plugins: a faixa fica para depois
                Err(e) if e.passageiro() && achadas.is_empty() => return Err(e),
                Err(e) => debug!(erro = %e, faixa = %f.caminho, "LRCLIB"),
            }
        }
        Ok(escolher(achadas))
    }

    /// Procura uma letra melhor para a faixa e guarda se melhorar o que ela tem.
    /// `pedido`: a pessoa pediu por esta faixa (não olha se já se procurou há pouco).
    pub fn melhorar_letra(
        &self,
        f: &FaixaSemLetra,
        pedido: bool,
        cancelar: &AtomicBool,
    ) -> Result<Resultado, ErroRede> {
        // o `.lrc` ao lado é o que a pessoa editou: vence sempre, então não adianta guardar outra
        let lrc = core_meta::letras::ler(Path::new(&f.caminho)).is_some_and(|(_, o)| o == Origem::ArquivoLrc);
        let atual = grau_atual(self, &f.caminho);
        if lrc || atual == 2 {
            return self.procurar_palavras(f, pedido);
        }
        let achada = self.letra_melhor(f, cancelar)?;
        let agora = agora_s();
        let r = match achada {
            Some(a) if a.grau() > atual => {
                let g = LetraGuardada {
                    sincronizada: a.sincronizada.clone(),
                    simples: a.simples.clone(),
                    instrumental: false,
                    achou: true,
                    quando: agora,
                };
                let _ = self.com_banco(|b| b.gravar_letra_online(&f.caminho, &g));
                let grau = a.grau();
                if a.palavras.is_some() {
                    self.guardar_palavras(&f.caminho, a.palavras, a.palavras_depois);
                } else if grau == 2 && !a.palavras_depois {
                    // a de um plugin pode ganhar as palavras do LRCLIB; sem rede agora, fica para depois
                    let _ = self.procurar_palavras(f, pedido);
                }
                if grau == 2 {
                    Resultado::Sincronizada
                } else {
                    Resultado::Simples
                }
            }
            Some(a) if a.instrumental && atual == 0 => {
                let g = LetraGuardada {
                    instrumental: true,
                    achou: true,
                    quando: agora,
                    ..Default::default()
                };
                let _ = self.com_banco(|b| b.gravar_letra_online(&f.caminho, &g));
                Resultado::Nada
            }
            _ => {
                // registra a tentativa só se não apaga uma letra guardada
                if self.letra_online(&f.caminho).is_none_or(|g| !g.achou) {
                    let g = LetraGuardada {
                        quando: agora,
                        ..Default::default()
                    };
                    let _ = self.com_banco(|b| b.gravar_letra_online(&f.caminho, &g));
                }
                Resultado::Nada
            }
        };
        if matches!(r, Resultado::Sincronizada | Resultado::Simples) {
            self.avisar(core_model::Event::LyricsFound {
                path: f.caminho.clone(),
            });
        }
        Ok(r)
    }

    /// Põe em `l` o tempo das palavras que o app guardou para a faixa.
    pub fn com_palavras(&self, caminho: &str, l: &mut Letra) -> bool {
        match self.palavras_guardadas(caminho) {
            Some(p) if p.estado == EstadoPalavras::Tem => letra_palavras::aplicar_na_letra(l, &p.palavras),
            _ => false,
        }
    }

    fn palavras_guardadas(&self, caminho: &str) -> Option<PalavrasGuardadas> {
        self.com_banco(|b| b.palavras_da_letra(caminho)).ok().flatten()
    }

    /// A faixa está com o tempo das palavras que o app achou (dá para voltar ao tempo por linha)?
    pub fn tem_palavras(&self, caminho: &str) -> bool {
        self.palavras_guardadas(caminho)
            .is_some_and(|p| p.estado == EstadoPalavras::Tem)
    }

    /// Vale procurar o tempo das palavras desta faixa? Só com a busca de letras ligada, e não de novo tão cedo.
    pub fn palavras_devidas(&self, caminho: &str) -> bool {
        self.config().servicos.baixar_letras
            && self.palavras_guardadas(caminho).is_none_or(|p| match p.estado {
                // o guardado não serve para a letra de agora (quem chama já tentou): ela mudou
                EstadoPalavras::Tem => p.quando < agora_s() - 24 * 3600,
                EstadoPalavras::NaoTem | EstadoPalavras::SemLinhas => p.quando < agora_s() - DE_NOVO_S,
                EstadoPalavras::Recusada => false,
            })
    }

    pub(crate) fn gravar_palavras(&self, caminho: &str, estado: EstadoPalavras, palavras: String) {
        let p = PalavrasGuardadas {
            palavras,
            estado,
            quando: agora_s(),
        };
        let _ = self.com_banco(|b| b.gravar_palavras(caminho, &p));
    }

    /// Junto de uma letra que acabou de chegar. `depois`: a procura não terminou, então nada fica anotado.
    pub(crate) fn guardar_palavras(&self, caminho: &str, palavras: Option<String>, depois: bool) {
        let recusou = self
            .palavras_guardadas(caminho)
            .is_some_and(|p| p.estado == EstadoPalavras::Recusada);
        match palavras {
            _ if recusou => {}
            Some(p) => self.gravar_palavras(caminho, EstadoPalavras::Tem, p),
            None if !depois => self.gravar_palavras(caminho, EstadoPalavras::NaoTem, String::new()),
            None => {}
        }
    }

    /// O tempo das palavras para a letra por linha que a faixa já tem, no LRCLIB. A letra não muda.
    pub fn procurar_palavras(&self, f: &FaixaSemLetra, pedido: bool) -> Result<Resultado, ErroRede> {
        let ligada = self.config().servicos.baixar_letras;
        let Some((Letra::Sincronizada(linhas), _)) = self.letra_da_faixa(&f.caminho) else {
            self.gravar_palavras(&f.caminho, EstadoPalavras::SemLinhas, String::new());
            return Ok(Resultado::Nada);
        };
        let rica = linhas.iter().any(|l| !l.palavras.is_empty());
        if rica && self.palavras_guardadas(&f.caminho).is_none() {
            // já veio com as palavras: não há o que procurar
            self.gravar_palavras(&f.caminho, EstadoPalavras::NaoTem, String::new());
        }
        if rica || !ligada || !(pedido || self.palavras_devidas(&f.caminho)) {
            return Ok(Resultado::JaTinha);
        }
        let dur = (f.duracao_ms / 1000) as u32;
        let achadas = match core_meta::lrclib::buscar_palavras(&f.artistas, &f.titulo, &f.album, dur, &linhas) {
            Err(e) if e.passageiro() => return Err(e),
            r => r.unwrap_or(None),
        };
        Ok(self.receber_palavras(f, &linhas, achadas))
    }

    /// O que fazer com a resposta do LRCLIB para a letra que a faixa já tem.
    pub(crate) fn receber_palavras(
        &self,
        f: &FaixaSemLetra,
        linhas: &[core_meta::letras::Linha],
        achadas: Option<Palavras>,
    ) -> Resultado {
        match achadas {
            Some(Palavras::Certas(p)) => {
                self.gravar_palavras(&f.caminho, EstadoPalavras::Tem, p);
                self.avisar(core_model::Event::LyricsFound {
                    path: f.caminho.clone(),
                });
                Resultado::Palavras
            }
            Some(Palavras::MudamLinhas(p)) => {
                self.gravar_palavras(&f.caminho, EstadoPalavras::NaoTem, String::new());
                if self.sugerir_palavras(f, linhas, p) {
                    Resultado::Sugerida
                } else {
                    Resultado::Nada
                }
            }
            None => {
                self.gravar_palavras(&f.caminho, EstadoPalavras::NaoTem, String::new());
                Resultado::Nada
            }
        }
    }

    /// Volta estas faixas ao tempo por linha, e não procura mais o das palavras sozinho. A letra é a mesma.
    pub fn letra_por_linha(&self, caminhos: &[String]) {
        for c in caminhos {
            self.gravar_palavras(c, EstadoPalavras::Recusada, String::new());
            self.avisar(core_model::Event::LyricsFound { path: c.clone() });
        }
    }

    /// "Procurar letras" em massa: todas as faixas sem letra sincronizada ou sem o tempo das palavras (ou só as sem letra nenhuma), uma
    /// por vez, até acabar ou `p.cancelar`. Um serviço recusando (429, 5xx) espera e tenta a mesma faixa de
    /// novo; sem internet, para e diz por quê.
    pub fn procurar_letras(&self, so_sem_letra: bool, p: &Progresso) {
        let faixas = self
            .com_banco(|b| b.faixas_para_letras(so_sem_letra, agora_s() - DE_NOVO_S))
            .unwrap_or_default();
        p.total.store(faixas.len(), Ordering::Relaxed);
        info!(n = faixas.len(), so_sem_letra, "procurando letras melhores");
        let mut espera = Duration::from_secs(30);
        let mut i = 0;
        while i < faixas.len() && !p.cancelar.load(Ordering::Relaxed) {
            let f = &faixas[i];
            match self.melhorar_letra(f, false, &p.cancelar) {
                Ok(r) => {
                    if r == Resultado::Palavras {
                        p.ganharam.trava().push(f.caminho.clone());
                    }
                    let n = match r {
                        Resultado::Palavras => &p.palavras,
                        Resultado::Sugerida => &p.sugeridas,
                        Resultado::Sincronizada => &p.sincronizadas,
                        Resultado::Simples => &p.simples,
                        Resultado::Nada => &p.sem,
                        Resultado::JaTinha => &p.ja_tinham,
                    };
                    n.fetch_add(1, Ordering::Relaxed);
                    p.feitas.fetch_add(1, Ordering::Relaxed);
                    espera = Duration::from_secs(30);
                    i += 1;
                }
                Err(ErroRede::Status(c, _)) if c == 429 || c >= 500 => {
                    // o serviço pediu calma: espera (dobrando até 10 min) e tenta a mesma faixa
                    debug!(status = c, espera_s = espera.as_secs(), "LRCLIB recusando");
                    let ate = std::time::Instant::now() + espera;
                    while std::time::Instant::now() < ate && !p.cancelar.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(200));
                    }
                    espera = (espera * 2).min(Duration::from_secs(600));
                }
                Err(e) => {
                    *p.parou.trava() = Some(e.to_string());
                    break;
                }
            }
        }
        info!(
            feitas = p.feitas.load(Ordering::Relaxed),
            sincronizadas = p.sincronizadas.load(Ordering::Relaxed),
            palavras = p.palavras.load(Ordering::Relaxed),
            sugeridas = p.sugeridas.load(Ordering::Relaxed),
            simples = p.simples.load(Ordering::Relaxed),
            "letras procuradas"
        );
        p.fim.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn sinc(t: &str) -> Achada {
        Achada {
            sincronizada: Some(t.into()),
            ..Default::default()
        }
    }
    fn simples(t: &str) -> Achada {
        Achada {
            simples: Some(t.into()),
            ..Default::default()
        }
    }

    #[test]
    fn sincronizada_ganha_de_simples_mesmo_vindo_depois() {
        // plugin com simples, LRCLIB com sincronizada: fica a do LRCLIB
        let m = escolher([simples("plugin"), sinc("lrclib")]).unwrap();
        assert_eq!(m.sincronizada.as_deref(), Some("lrclib"));
    }

    #[test]
    fn mesma_qualidade_vale_a_fonte_que_vem_antes() {
        // plugins vêm antes do LRCLIB
        assert_eq!(
            escolher([sinc("plugin"), sinc("lrclib")])
                .unwrap()
                .sincronizada
                .as_deref(),
            Some("plugin")
        );
        assert_eq!(
            escolher([simples("plugin"), simples("lrclib")])
                .unwrap()
                .simples
                .as_deref(),
            Some("plugin")
        );
    }

    #[test]
    fn instrumental_so_sem_letra_e_nada_volta_vazio() {
        let instr = Achada {
            instrumental: true,
            ..Default::default()
        };
        assert!(escolher([instr.clone()]).unwrap().instrumental);
        assert_eq!(escolher([instr, simples("x")]).unwrap().grau(), 1);
        assert_eq!(escolher([Achada::default()]), None);
        assert_eq!(escolher(Vec::new()), None);
    }

    #[test]
    fn texto_de_plugin_vira_o_tipo_certo() {
        assert_eq!(Achada::do_texto("[00:01.00]oi\n[00:02.00]tchau".into()).grau(), 2);
        assert_eq!(Achada::do_texto("oi\ntchau".into()).grau(), 1);
    }
}
