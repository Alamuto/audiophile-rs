//! Repetidas: a mesma música guardada mais de uma vez, e a exportação da coleção.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use core_library::colecao::Colecao;
use core_library::playlist_io::Formato;
use gpui_kit::{Context, ScrollHandle};
use i18n::{tr, trf};

use crate::app::{Acao, Casca};
use crate::listas::Dialogo;
use crate::slsk_ui::plural;
use crate::sons::Som;

/// Grupos por página: a lista cresce quando a pessoa pede mais.
pub const PAGINA: usize = 60;

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoRepetidas {
    /// 0 todas · 1 no mesmo álbum · 2 em álbuns diferentes
    Filtro(usize),
    MostrarMais,
    /// Fica com a versão (id da faixa) e tira as outras do grupo.
    Ficar(i64),
    FicarJa(i64),
    /// Abre o grupo no Verificador.
    Comparar(i64),
    Exportar(Formato),
}

#[derive(Default)]
pub struct RepetidasUi {
    /// Os grupos (ids das faixas) e a coleção de onde vieram.
    grupos: Vec<Vec<i64>>,
    de: Option<Arc<Colecao>>,
    pub filtro: usize,
    pub mostrando: usize,
    /// O grupo que está sendo resolvido (id da que fica).
    pub fazendo: Option<i64>,
    pub rolagem: ScrollHandle,
}

impl Casca {
    /// Os grupos do filtro atual, como índices em `Colecao::faixas`.
    pub fn repetidas(&mut self) -> Option<Vec<Vec<usize>>> {
        let c = self.colecao.clone()?;
        let u = &mut self.repetidas_ui;
        if u.de.as_ref().is_none_or(|x| !Arc::ptr_eq(x, &c)) {
            u.grupos = c
                .repetidas()
                .into_iter()
                .map(|g| g.into_iter().map(|i| c.faixas[i].id).collect())
                .collect();
            u.de = Some(c.clone());
        }
        let filtro = u.filtro;
        Some(
            u.grupos
                .iter()
                .map(|g| {
                    g.iter()
                        .filter_map(|id| self.por_id.get(id).copied())
                        .collect::<Vec<_>>()
                })
                .filter(|g| g.len() > 1)
                .filter(|g| {
                    let mesmo = g.iter().all(|&i| c.faixas[i].album_idx == c.faixas[g[0]].album_idx);
                    filtro == 0 || mesmo == (filtro == 1)
                })
                .collect(),
        )
    }

    fn grupo_de(&self, id: i64) -> Option<Vec<usize>> {
        let g = self.repetidas_ui.grupos.iter().find(|g| g.contains(&id))?;
        Some(g.iter().filter_map(|x| self.por_id.get(x).copied()).collect())
    }

    pub fn executar_repetidas(&mut self, a: &AcaoRepetidas, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        match a {
            AcaoRepetidas::Filtro(i) => {
                self.repetidas_ui.filtro = *i;
                self.repetidas_ui.mostrando = PAGINA;
                self.repetidas_ui.rolagem.set_offset(Default::default());
            }
            AcaoRepetidas::MostrarMais => {
                self.repetidas_ui.mostrando = self.repetidas_ui.mostrando.max(PAGINA) + PAGINA;
            }
            AcaoRepetidas::Comparar(id) => {
                let (Some(g), Some(c)) = (self.grupo_de(*id), self.colecao.clone()) else {
                    return;
                };
                let v = g.iter().map(|&i| PathBuf::from(&c.faixas[i].caminho)).collect();
                self.executar(
                    &Acao::Verificador(crate::verificador_ui::AcaoVerificador::Abrir(v)),
                    window,
                    cx,
                );
            }
            AcaoRepetidas::Ficar(id) => {
                let (Some(g), Some(c), Some(&fi)) = (self.grupo_de(*id), self.colecao.clone(), self.por_id.get(id))
                else {
                    return;
                };
                let f = &c.faixas[fi];
                let outras: Vec<String> = g
                    .iter()
                    .filter(|&&i| i != fi)
                    .map(|&i| c.faixas[i].caminho.clone())
                    .collect();
                let lista = outras
                    .iter()
                    .take(4)
                    .map(|p| {
                        Path::new(p)
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                self.abrir_dialogo_simples(Dialogo::Fazer {
                    icone: "copy-check",
                    titulo: trf!("Ficar só com a versão {a0}?", a0 = f.qualidade()),
                    texto: trf!(
                        "Vai para a lixeira do app: {lista}. A nota e o amei passam para a que fica, e as playlists são atualizadas.",
                        lista = lista
                    ),
                    botao: tr!("Ficar com esta").into(),
                    acao: Box::new(Acao::Repetidas(AcaoRepetidas::FicarJa(*id))),
                });
            }
            AcaoRepetidas::FicarJa(id) => self.repetidas_ficar(*id, cx),
            AcaoRepetidas::Exportar(f) => self.exportar_colecao(*f, cx),
        }
        cx.notify();
    }

    fn repetidas_ficar(&mut self, id: i64, cx: &mut Context<Self>) {
        if self.repetidas_ui.fazendo.is_some() {
            return;
        }
        let (Some(g), Some(c), Some(&fi)) = (self.grupo_de(id), self.colecao.clone(), self.por_id.get(&id)) else {
            return;
        };
        self.repetidas_ui.fazendo = Some(id);
        let motor = self.motor.clone();
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move {
                    let nota = g.iter().map(|&i| c.faixas[i].nota).max().unwrap_or(0);
                    let amada = g.iter().any(|&i| c.faixas[i].amada);
                    let fica = &c.faixas[fi];
                    let saem: Vec<PathBuf> = g
                        .iter()
                        .filter(|&&i| i != fi)
                        .map(|&i| PathBuf::from(&c.faixas[i].caminho))
                        .collect();
                    // só grava o que muda na que fica
                    motor.ficar_com_uma(
                        Path::new(&fica.caminho),
                        &saem,
                        if nota > fica.nota { nota } else { 0 },
                        amada && !fica.amada,
                        &AtomicBool::new(false),
                    )
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.repetidas_ui.fazendo = None;
                match r {
                    Ok(n) => {
                        me.tocar_som(Som::Chegou);
                        me.avisar(
                            trf!(
                                "{a0} na lixeira do app",
                                a0 = plural(n, tr!("arquivo"), tr!("arquivos"))
                            ),
                            false,
                        );
                        me.atualizar_colecao_ao_abrir(cx);
                    }
                    Err(e) => me.avisar(trf!("Nada foi tirado: {e}", e = e), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn exportar_colecao(&mut self, f: Formato, cx: &mut Context<Self>) {
        let Some(c) = self.colecao.clone().filter(|c| !c.faixas.is_empty()) else {
            self.avisar(tr!("A coleção está vazia"), true);
            return;
        };
        let nome = format!("audiophile.{}", f.extensao());
        let rx = cx.prompt_for_new_path(&crate::listas::pasta_de_musica(), Some(&nome));
        let motor = self.motor.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(mut p))) = rx.await else { return };
            if Formato::do_caminho(&p).is_none() {
                p.set_extension(f.extensao());
            }
            let r = cx
                .background_executor()
                .spawn(async move { motor.exportar_colecao(&c, &p) })
                .await;
            let _ = this.update(cx, |me, cx| {
                match r {
                    Ok(n) => {
                        me.tocar_som(Som::Enviado);
                        me.avisar(
                            trf!("Coleção exportada: {a0}", a0 = plural(n, tr!("faixa"), tr!("faixas"))),
                            false,
                        );
                    }
                    Err(e) => me.avisar(trf!("Não consegui exportar: {e}", e = e), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Procura a letra da faixa outra vez, mesmo que já haja uma.
    pub fn letra_de_novo(&mut self, caminho: &str, cx: &mut Context<Self>) {
        let Some(f) = self
            .colecao
            .as_ref()
            .and_then(|c| c.faixas.iter().find(|f| f.caminho == caminho))
        else {
            return;
        };
        let pedido = core_store::servicos::FaixaSemLetra {
            caminho: f.caminho.clone(),
            titulo: f.titulo.clone(),
            artistas: f.artistas_texto(),
            album: f.album.clone(),
            duracao_ms: f.duracao_ms,
        };
        self.motor.pedir(engine::fundo::Pedido::LetraDeNovo(pedido));
        self.letra_pedida = Some((caminho.to_owned(), std::time::Instant::now()));
        self.avisar(tr!("Procurando a letra…"), false);
        cx.notify();
    }

    /// Procura uma letra melhor para a faixa (sincronizada > simples; plugins de letra primeiro, depois o
    /// LRCLIB) e diz o que achou. Guarda no banco, nunca no arquivo.
    pub fn letra_melhor(&mut self, caminho: &str, cx: &mut Context<Self>) {
        let Some(f) = self
            .colecao
            .as_ref()
            .and_then(|c| c.faixas.iter().find(|f| f.caminho == caminho))
        else {
            return;
        };
        let pedido = core_store::servicos::FaixaSemLetra {
            caminho: f.caminho.clone(),
            titulo: f.titulo.clone(),
            artistas: f.artistas_texto(),
            album: f.album.clone(),
            duracao_ms: f.duracao_ms,
        };
        self.avisar(tr!("Procurando uma letra melhor…"), false);
        let motor = self.motor.clone();
        let c = caminho.to_owned();
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move { motor.melhorar_letra(&pedido, &std::sync::atomic::AtomicBool::new(false)) })
                .await;
            let _ = this.update(cx, |me, cx| {
                use engine::letras::Resultado;
                match r {
                    Ok(Resultado::Sincronizada) => me.avisar(tr!("Achei uma letra sincronizada"), false),
                    Ok(Resultado::Simples) => me.avisar(tr!("Achei uma letra (sem tempos)"), false),
                    Ok(Resultado::JaTinha) => me.avisar(tr!("Esta faixa já tem letra sincronizada"), false),
                    Ok(Resultado::Nada) => me.avisar(tr!("Nenhuma letra melhor nos plugins nem no LRCLIB"), false),
                    Err(e) => me.avisar(trf!("Não deu para procurar a letra: {e}", e = e), true),
                }
                // relê a letra da faixa tocando e a da página aberta
                if me.letra.as_ref().is_some_and(|(x, _)| *x == c) {
                    me.letra = None;
                    me.carregar_letra(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Põe a letra que o app achou dentro do arquivo da música.
    pub fn letra_no_arquivo(&mut self, caminho: &str, cx: &mut Context<Self>) {
        let texto = self
            .motor
            .letra_online(caminho)
            .and_then(|g| g.sincronizada.or(g.simples));
        let Some(texto) = texto else {
            self.avisar(tr!("Não há letra baixada para esta faixa"), true);
            return;
        };
        let (p, caminho) = (PathBuf::from(caminho), caminho.to_owned());
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move {
                    let r = core_pipeline::metadados::editor::gravar_letra(&p, &texto);
                    // o `.lrc` ao lado manda na leitura: um antigo esconderia a letra nova
                    let lado = p.with_extension("lrc");
                    if lado.is_file() && std::fs::read_to_string(&lado).ok().as_deref() != Some(texto.as_str()) {
                        std::fs::write(&lado, &texto).map_err(|e| e.to_string())?;
                        return Ok(true);
                    }
                    r
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                match r {
                    Ok(true) => {
                        me.avisar(tr!("Letra gravada no arquivo"), false);
                        me.atualizar_colecao_ao_abrir(cx);
                    }
                    Ok(false) => me.avisar(tr!("Já estava assim: nada foi gravado"), false),
                    Err(e) => me.avisar(trf!("Não deu para gravar: {e}", e = e), true),
                }
                // só agora o arquivo tem a letra nova
                if me.atual.as_ref().is_some_and(|a| a.caminho == caminho) {
                    me.letra = None;
                    me.carregar_letra(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}
