//! A tela dos plugins: procurar músicas, comparar letras, corrigir dados e ver onde mais uma música está.
//!
//! Aqui não há nome de serviço nem de plugin: tudo vem da ficha de cada um, e só as regras dizem o que pode.

pub(crate) mod desenho;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use core_meta::letras::Letra;
use core_pipeline::busca::Tipo as Pedido;
use core_pipeline::esteira::e_link;
use core_store::servicos::LetraGuardada;
use engine::plugins::Tipo;
use engine::plugins::rodar::ErroRodar;
use engine::plugins::usar::{Achado, Resultado};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Subscription, Window};
use i18n::{tr, trf};

use crate::app::{Acao, Casca};

pub const ABAS: [Tipo; 4] = [Tipo::Baixar, Tipo::Letras, Tipo::Dados, Tipo::Links];
/// Quanto esperar a pessoa parar de digitar na Busca: cada procura abre programas.
const PAUSA: Duration = Duration::from_millis(900);

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoProcurar {
    Aba(Tipo),
    /// Trabalha com o que está escrito, ou com a faixa escolhida.
    Ir,
    Parar,
    /// Abre os plugins nas Configurações (feito em `app.rs`).
    Instalar,
    /// As letras desta faixa (caminho), de cada plugin.
    Letras(String),
    /// Onde mais esta faixa está (caminho).
    OndeMais(String),
    UsarLetra(usize),
    /// Pede o link à esteira.
    Trazer(String),
}

/// A faixa em que os plugins trabalham.
#[derive(Debug, Clone, PartialEq)]
pub struct Alvo {
    pub caminho: String,
    pub titulo: String,
    pub artista: String,
}

pub enum Resposta {
    Musicas(Vec<Resultado>),
    /// O que cada plugin trouxe (nome, letra) e a que a música tem hoje.
    Letras(Vec<(String, String)>, Option<String>),
    Links(Achado),
}

enum Tarefa {
    Musicas(String),
    Letras(PathBuf),
    Link(String),
    OndeMais(String),
}

pub struct ProcurarUi {
    pub aba: Tipo,
    pub campo: Entity<InputState>,
    _assinatura: Subscription,
    pub alvo: Option<Alvo>,
    /// O que a aba da Busca já procurou.
    q: String,
    pub trabalhando: Option<Arc<AtomicBool>>,
    pub resposta: Option<Result<Rc<Resposta>, String>>,
    pub pedidos: HashSet<String>,
}

impl ProcurarUi {
    pub fn novo(window: &mut Window, cx: &mut Context<Casca>) -> Self {
        let campo = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Nome ou link")));
        let _assinatura = cx.escuta_texto(
            "nome_ou_link",
            &campo,
            window,
            |me: &mut Casca, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    me.executar(&crate::app::Acao::Procurar(AcaoProcurar::Ir), window, cx);
                }
            },
        );
        Self {
            aba: Tipo::Baixar,
            campo,
            _assinatura,
            alvo: None,
            q: String::new(),
            trabalhando: None,
            resposta: None,
            pedidos: HashSet::new(),
        }
    }

    fn parar(&mut self) {
        if let Some(k) = self.trabalhando.take() {
            k.store(true, Ordering::Relaxed);
        }
    }

    fn ir_para(&mut self, aba: Tipo) {
        self.parar();
        self.aba = aba;
        self.resposta = None;
        self.q.clear();
    }
}

pub fn acao(a: AcaoProcurar) -> Acao {
    Acao::Procurar(a)
}

impl Casca {
    /// A faixa das abas Letras e Dados: a escolhida no menu ou a que toca.
    fn procurar_alvo(&self) -> Option<Alvo> {
        self.procurar.alvo.clone().or_else(|| {
            self.atual.as_ref().map(|a| Alvo {
                caminho: a.caminho.clone(),
                titulo: a.titulo.clone(),
                artista: core_library::delimitado::de_delimitado(&a.artistas).join(", "),
            })
        })
    }

    fn alvo_de(&self, caminho: &str) -> Option<Alvo> {
        let f = self.colecao.as_ref()?.faixas.iter().find(|f| f.caminho == caminho)?;
        Some(Alvo {
            caminho: f.caminho.clone(),
            titulo: f.titulo_ou_arquivo().to_owned(),
            artista: f.artistas_texto(),
        })
    }

    pub fn executar_procurar(&mut self, a: &AcaoProcurar, cx: &mut Context<Self>) {
        match a {
            AcaoProcurar::Aba(t) => {
                if self.procurar.aba != *t {
                    self.procurar.ir_para(*t);
                }
            }
            AcaoProcurar::Instalar => {}
            AcaoProcurar::Parar => self.procurar.parar(),
            AcaoProcurar::Letras(c) => {
                self.procurar.alvo = self.alvo_de(c);
                self.procurar.ir_para(Tipo::Letras);
                self.procurar_ir(cx);
            }
            AcaoProcurar::OndeMais(c) => {
                self.procurar.ir_para(Tipo::Links);
                if let Some(f) = self.alvo_de(c) {
                    self.procurar_fazer(
                        Tarefa::OndeMais(format!("{} {}", f.artista, f.titulo)),
                        Duration::ZERO,
                        cx,
                    );
                }
            }
            AcaoProcurar::Ir => self.procurar_ir(cx),
            AcaoProcurar::UsarLetra(i) => self.procurar_usar_letra(*i, cx),
            AcaoProcurar::Trazer(l) => {
                if self.esteira_pedir(l.clone(), Pedido::Album, true, cx) {
                    self.procurar.pedidos.insert(l.clone());
                    self.avisar(tr!("Pedido: acompanhe na Esteira"), false);
                }
            }
        }
        cx.notify();
    }

    /// A aba Plugins da Busca: procura `q` quando a pessoa para de digitar. Chamado ao desenhar.
    fn procurar_na_busca(&mut self, q: &str, cx: &mut Context<Self>) {
        if self.procurar.q == q && self.procurar.aba == Tipo::Baixar {
            return;
        }
        self.procurar.ir_para(Tipo::Baixar);
        q.clone_into(&mut self.procurar.q);
        self.procurar_fazer(Tarefa::Musicas(q.to_owned()), PAUSA, cx);
    }

    fn procurar_ir(&mut self, cx: &mut Context<Self>) {
        let texto = self.procurar.campo.read(cx).value().trim().to_owned();
        let tarefa = match self.procurar.aba {
            Tipo::Dados => return,
            Tipo::Letras => match self.procurar_alvo() {
                Some(f) => Tarefa::Letras(f.caminho.into()),
                None => return,
            },
            _ if texto.is_empty() => return,
            Tipo::Links if e_link(&texto) => Tarefa::Link(texto),
            Tipo::Links => Tarefa::OndeMais(texto),
            // um link já diz o que é: vai direto para a esteira
            Tipo::Baixar if e_link(&texto) => return self.pedir_link(&texto, cx),
            Tipo::Baixar => Tarefa::Musicas(texto),
        };
        self.procurar.q.clear();
        self.procurar_fazer(tarefa, Duration::ZERO, cx);
    }

    fn procurar_fazer(&mut self, tarefa: Tarefa, espera: Duration, cx: &mut Context<Self>) {
        self.procurar.parar();
        self.procurar.resposta = None;
        let casa = self.motor.plugins();
        let k = Arc::new(AtomicBool::new(false));
        self.procurar.trabalhando = Some(k.clone());
        cx.tarefa(async move |this, cx| {
            cx.background_executor().timer(espera).await;
            if k.load(Ordering::Relaxed) {
                return;
            }
            let k2 = k.clone();
            let r =
                cx.background_executor()
                    .rodar(async move {
                        match tarefa {
                        Tarefa::Musicas(q) => casa.procurar(&q, &k2).map(Resposta::Musicas),
                        Tarefa::Letras(c) => {
                            let atual = core_meta::letras::ler(&c).map(|(l, _)| texto_da_letra(&l));
                            Ok(Resposta::Letras(casa.letras(&c, &k2), atual))
                        }
                        Tarefa::Link(l) => match casa.links(&l, &k2) {
                            Err(ErroRodar::Falhou(_)) if tem_parte(&l, &["album", "playlist", "playlists"]) => {
                                Err(ErroRodar::Falhou(
                                    tr!("Este link é de um álbum ou de uma playlist. Aqui vai o link de uma música só.")
                                        .into(),
                                ))
                            }
                            r => r.map(Resposta::Links),
                        },
                        Tarefa::OndeMais(q) => casa.onde_mais(&q, &k2).map(Resposta::Links),
                    }
                    })
                    .await;
            let _ = this.update(cx, |me, cx| {
                if me.procurar.trabalhando.as_ref().is_some_and(|x| Arc::ptr_eq(x, &k)) {
                    me.procurar.trabalhando = None;
                    me.procurar.resposta = Some(r.map(Rc::new).map_err(|e| e.to_string()));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn procurar_usar_letra(&mut self, i: usize, cx: &mut Context<Self>) {
        let (Some(Ok(r)), Some(alvo)) = (self.procurar.resposta.clone(), self.procurar_alvo()) else {
            return;
        };
        let Resposta::Letras(l, _) = &*r else { return };
        let Some((_, texto)) = l.get(i) else { return };
        let (sincronizada, simples) = if tem_tempo(texto) {
            (Some(texto.clone()), None)
        } else {
            (None, Some(texto.clone()))
        };
        let g = LetraGuardada {
            sincronizada,
            simples,
            instrumental: false,
            achou: true,
            quando: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64),
        };
        match self.motor.com_banco(|b| b.gravar_letra_online(&alvo.caminho, &g)) {
            Ok(()) => self.letra_no_arquivo(&alvo.caminho, cx),
            Err(e) => self.avisar(trf!("Não deu para gravar: {e}", e = e), true),
        }
    }
}

fn tem_tempo(letra: &str) -> bool {
    core_meta::letras::interpretar(letra).is_some_and(|x| x.sincronizada())
}

/// O link tem uma destas partes no caminho?
fn tem_parte(link: &str, partes: &[&str]) -> bool {
    let caminho = link.split(['?', '#']).next().unwrap_or(link).to_lowercase();
    e_link(link) && caminho.split('/').skip(3).any(|p| partes.contains(&p))
}

/// Link de playlist. As do Spotify e do YouTube são lidas (`links::e_playlist_legivel`); as de outros sites, não.
pub fn e_playlist(link: &str) -> bool {
    tem_parte(link, &["playlist", "playlists"])
}

pub fn aviso_de_playlist() -> &'static str {
    tr!(
        "Desta playlist não sei ler as músicas. Servem as do Spotify e as do YouTube; de outros sites, cole o link de uma música ou de um álbum."
    )
}

/// Só as palavras, uma linha por verso.
fn texto_limpo(l: &Letra) -> String {
    match l {
        Letra::Sincronizada(v) => v.iter().map(|x| x.texto.as_str()).collect::<Vec<_>>().join("\n"),
        Letra::Simples(v) => v.join("\n"),
    }
}

/// A letra lida, de volta a LRC.
fn texto_da_letra(l: &Letra) -> String {
    let Letra::Sincronizada(v) = l else {
        return texto_limpo(l);
    };
    let linha = |x: &core_meta::letras::Linha| {
        let t = x.inicio_ms;
        format!(
            "[{:02}:{:02}.{:02}]{}",
            t / 60_000,
            t / 1000 % 60,
            t % 1000 / 10,
            x.texto
        )
    };
    v.iter().map(linha).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn playlist_nao_e_musica() {
        assert!(e_playlist("https://exemplo.com/playlist/1AB?si=x"));
        assert!(e_playlist("https://exemplo.com/playlist?list=1"));
        assert!(!e_playlist("https://exemplo.com/watch?v=1&list=playlist"));
        assert!(!e_playlist("https://exemplo.com/album/playlist-de-verao"));
        assert!(!e_playlist("playlist"));
        assert!(tem_parte("https://exemplo.com/intl-pt/album/6P?si=O", &["album"]));
    }

    #[test]
    fn a_letra_rica_aparece_so_com_as_palavras() {
        let l = core_meta::letras::interpretar("[ar:A]\n[00:14.79]<00:14.79>Ola <00:15.70>mundo").unwrap();
        assert_eq!(texto_limpo(&l).trim(), "Ola mundo");
        assert!(texto_da_letra(&l).starts_with("[00:14.79]Ola"));
    }
}
