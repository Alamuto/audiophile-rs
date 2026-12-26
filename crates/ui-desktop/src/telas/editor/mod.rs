//! O editor de informações: uma ou várias faixas, a capa e o ajuste de volume.

pub(crate) mod desenho;

use crate::dialogos::Recado;
use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use core_pipeline::metadados::editor::{self, Campo, Edicao, MudarCapa};
use engine::plugins::Tipo;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Image, ImageFormat, PathPromptOptions, Window};
use i18n::{tr, trf};

use crate::app::{Acao, Casca};
use crate::dialogos::{Dialogo, ItemSuspenso};
use crate::sons::Som;
use crate::telas::slsk::plural;

/// Capa maior que isto não entra: pesaria em todas as faixas do álbum.
const CAPA_MAX: usize = 20 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoEditor {
    Abrir(Vec<String>),
    /// Abre e já preenche com o primeiro plugin de dados.
    AbrirComSugestao(String),
    CapaEscolher,
    /// Uma imagem escolhida ou solta sobre a capa.
    CapaDe(PathBuf),
    CapaTirar,
    CapaSalvar,
    MedirVolume,
    /// O menu dos plugins de dados.
    Sugestoes,
    Sugerir(String),
    /// Volta um campo ao que está no arquivo.
    Voltar(Campo),
}

pub struct EditorTags {
    pub caminhos: Vec<PathBuf>,
    /// O valor comum de cada campo; `None`: as faixas têm valores diferentes.
    pub antes: BTreeMap<Campo, Option<String>>,
    pub campos: Vec<(Campo, Entity<InputState>)>,
    pub capa: Option<Arc<Image>>,
    capa_nova: Option<MudarCapa>,
    /// Lendo os arquivos.
    pub lendo: bool,
    /// Ao terminar de ler, pergunta ao primeiro plugin de dados.
    sugerir: bool,
    /// Gravando ou medindo: quantos já foram.
    pub feitos: Option<Arc<AtomicUsize>>,
    pub cancelar: Arc<AtomicBool>,
}

fn nome_do_campo(c: Campo) -> &'static str {
    match c {
        Campo::Titulo => tr!("Título"),
        Campo::Artista => tr!("Artista"),
        Campo::Album => tr!("Álbum"),
        Campo::ArtistaAlbum => tr!("Artista do álbum"),
        Campo::Data => tr!("Data"),
        Campo::Genero => tr!("Gênero"),
        Campo::Faixa => tr!("Número da faixa"),
        Campo::Disco => tr!("Número do disco"),
    }
}

fn imagem(dados: Vec<u8>) -> Option<Arc<Image>> {
    let f = match editor::tipo_da_imagem(&dados)? {
        "image/png" => ImageFormat::Png,
        _ => ImageFormat::Jpeg,
    };
    Some(Arc::new(Image::from_bytes(f, dados)))
}

/// O valor de cada campo quando todas as faixas concordam.
fn comum(v: &[BTreeMap<Campo, String>]) -> BTreeMap<Campo, Option<String>> {
    Campo::TODOS
        .into_iter()
        .map(|c| {
            let mut vals = v.iter().map(|m| m.get(&c).cloned().unwrap_or_default());
            let primeiro = vals.next().unwrap_or_default();
            (c, vals.all(|x| x == primeiro).then_some(primeiro))
        })
        .collect()
}

impl Casca {
    pub fn executar_editor(&mut self, a: &AcaoEditor, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoEditor::Abrir(v) => self.editor_abrir(v, window, cx),
            AcaoEditor::AbrirComSugestao(c) => {
                self.editor_abrir(std::slice::from_ref(c), window, cx);
                if let Some(e) = self.editor.as_mut() {
                    e.sugerir = true;
                }
            }
            AcaoEditor::CapaEscolher => {
                if std::mem::replace(&mut self.escolhendo, true) {
                    return;
                }
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some(tr!("Abrir").into()),
                });
                cx.tarefa(async move |this, cx| {
                    let r = rx.await;
                    let _ = this.update(cx, |me, cx| {
                        me.escolhendo = false;
                        if let Ok(Ok(Some(v))) = r
                            && let Some(p) = v.first()
                        {
                            me.editor_capa_de(p);
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoEditor::CapaDe(p) => self.editor_capa_de(p),
            AcaoEditor::CapaTirar => {
                if let Some(e) = self.editor.as_mut() {
                    e.capa = None;
                    e.capa_nova = Some(MudarCapa::Tirar);
                }
            }
            AcaoEditor::CapaSalvar => self.editor_capa_salvar(cx),
            AcaoEditor::MedirVolume => self.editor_medir(cx),
            AcaoEditor::Voltar(c) => {
                if let Some(e) = &self.editor
                    && let Some(Some(antes)) = e.antes.get(c)
                    && let Some((_, ent)) = e.campos.iter().find(|x| x.0 == *c)
                {
                    let antes = antes.clone();
                    ent.update(cx, |s, cx| s.set_value(antes, window, cx));
                }
            }
            AcaoEditor::Sugestoes => {
                let itens: Vec<ItemSuspenso> = self
                    .motor
                    .plugins()
                    .ativos(Tipo::Dados)
                    .into_iter()
                    .map(|p| ItemSuspenso::novo("tags", p.ficha.nome, Acao::Editor(AcaoEditor::Sugerir(p.ficha.id))))
                    .collect();
                let (x, y) = self.ponto_menu;
                self.abrir_suspenso(itens, x, y, 240.0);
            }
            AcaoEditor::Sugerir(id) => self.editor_sugerir(id, window, cx),
        }
        cx.notify();
    }

    fn editor_abrir(&mut self, caminhos: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let caminhos: Vec<PathBuf> = caminhos
            .iter()
            .map(PathBuf::from)
            .filter(|p| editor::editavel(p))
            .collect();
        if caminhos.is_empty() {
            self.recusar(tr!("Estes arquivos não guardam informações que dê para editar"));
            return;
        }
        let varias = caminhos.len() > 1;
        let campos = Campo::TODOS
            .into_iter()
            .filter(|c| !varias || c.do_album())
            .map(|c| {
                let e = cx.new(|cx| InputState::new(window, cx).placeholder(nome_do_campo(c)));
                (c, e)
            })
            .collect();
        self.editor = Some(EditorTags {
            caminhos: caminhos.clone(),
            antes: BTreeMap::new(),
            campos,
            capa: None,
            capa_nova: None,
            lendo: true,
            sugerir: false,
            feitos: None,
            cancelar: Arc::default(),
        });
        self.abrir_dialogo_simples(Dialogo::Editar);
        cx.tarefa_em(window, async move |this, cx| {
            let v = caminhos.clone();
            let (antes, capa) = cx
                .background_executor()
                .rodar(async move {
                    let tags: Vec<_> = v.iter().map(|p| editor::ler(p)).collect();
                    let capa = v.first().and_then(|p| editor::capa(p)).and_then(|i| imagem(i.dados));
                    (comum(&tags), capa)
                })
                .await;
            let _ = this.update_in(cx, |me, window, cx| {
                let Some(e) = me.editor.as_mut().filter(|e| e.caminhos == caminhos) else {
                    return;
                };
                e.lendo = false;
                e.capa = capa;
                for (c, ent) in &e.campos {
                    let valor = antes.get(c).cloned().flatten();
                    ent.update(cx, |s, cx| match valor {
                        Some(t) => s.set_value(t, window, cx),
                        None => s.set_placeholder(tr!("Vários valores"), window, cx),
                    });
                }
                e.antes = antes;
                if std::mem::take(&mut e.sugerir)
                    && let ps = me.motor.plugins().ativos(Tipo::Dados)
                    // sem link, quem precisa dele não acharia nada
                    && let Some(p) = ps
                        .iter()
                        .find(|p| !p.ficha.args.iter().any(|a| a.contains("{url}")))
                        .or(ps.first())
                {
                    me.editor_sugerir(&p.ficha.id, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn editor_capa_de(&mut self, p: &Path) {
        let lido = std::fs::metadata(p)
            .ok()
            .filter(|m| m.len() as usize <= CAPA_MAX)
            .and_then(|_| std::fs::read(p).ok());
        let boa = lido.and_then(|b| {
            let mime = editor::tipo_da_imagem(&b)?.to_owned();
            // só o começo certo não basta: a imagem precisa abrir
            image::load_from_memory(&b).ok()?;
            Some((b, mime))
        });
        let Some((dados, mime)) = boa else {
            self.recusar(tr!("Use uma imagem JPEG ou PNG de até 20 MB"));
            return;
        };
        if let Some(e) = self.editor.as_mut() {
            e.capa = imagem(dados.clone());
            e.capa_nova = Some(MudarCapa::Trocar { dados, mime });
        }
    }

    fn editor_capa_salvar(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.editor.as_ref().and_then(|e| e.capa.clone()) else {
            return;
        };
        let nome = if i.format() == ImageFormat::Png {
            "cover.png"
        } else {
            "cover.jpg"
        };
        let pasta = self
            .editor
            .as_ref()
            .and_then(|e| e.caminhos.first()?.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        let rx = cx.prompt_for_new_path(&pasta, Some(nome));
        cx.tarefa(async move |this, cx| {
            let Ok(Ok(Some(p))) = rx.await else { return };
            let r = std::fs::write(&p, i.bytes());
            let _ = this.update(cx, |me, cx| {
                match r {
                    Ok(()) => me.avisar(tr!("Capa salva"), false),
                    Err(e) => me.avisar(trf!("Não deu para gravar: {e}", e = e), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// O que a pessoa mudou de fato.
    fn editor_edicao(e: &EditorTags, cx: &gpui_kit::App) -> Edicao {
        let campos = e
            .campos
            .iter()
            .filter_map(|(c, ent)| {
                let v = ent.read(cx).value().trim().to_owned();
                let antes = e.antes.get(c).cloned().flatten();
                // valores diferentes entre as faixas e o campo vazio: a pessoa não mexeu
                (v != antes.unwrap_or_default()).then_some((*c, v))
            })
            .collect();
        Edicao {
            campos,
            capa: e.capa_nova.clone(),
        }
    }

    pub fn editor_salvar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_ref().filter(|e| !e.lendo && e.feitos.is_none()) else {
            return;
        };
        let ed = Self::editor_edicao(e, cx);
        if ed.vazia() {
            self.fechar_dialogo(window, cx);
            return;
        }
        self.editor_trabalhar(cx, move |p, _| editor::aplicar(p, &ed), |_, _| {});
    }

    fn editor_medir(&mut self, cx: &mut Context<Self>) {
        if self.editor.as_ref().is_none_or(|e| e.lendo || e.feitos.is_some()) {
            return;
        }
        self.editor_trabalhar(cx, editor::medir_volume, |v, k| {
            core_pipeline::sonoridade::aplicar_album(v, k);
        });
    }

    /// Faz `cada` em todos os arquivos, fora da linha da interface, e revê a coleção no fim.
    fn editor_trabalhar(
        &mut self,
        cx: &mut Context<Self>,
        cada: impl Fn(&Path, &AtomicBool) -> Result<bool, String> + Send + 'static,
        fim: impl FnOnce(&[PathBuf], &AtomicBool) + Send + 'static,
    ) {
        let Some(e) = self.editor.as_mut() else { return };
        let feitos = Arc::new(AtomicUsize::new(0));
        e.feitos = Some(feitos.clone());
        self.dialogos.recado = None;
        let (v, k) = (e.caminhos.clone(), e.cancelar.clone());
        cx.tarefa(async move |this, cx| {
            let k2 = k.clone();
            let (mudaram, erros) = cx
                .background_executor()
                .rodar(async move {
                    let (mut mudaram, mut erros) = (0usize, Vec::new());
                    for p in &v {
                        if k2.load(Ordering::Relaxed) {
                            break;
                        }
                        match cada(p, &k2) {
                            Ok(m) => mudaram += usize::from(m),
                            Err(e) => {
                                let nome = p
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_default();
                                erros.push(format!("{nome}: {e}"));
                            }
                        }
                        feitos.fetch_add(1, Ordering::Relaxed);
                    }
                    if mudaram > 0 {
                        fim(&v, &k2);
                    }
                    (mudaram, erros)
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                if let Some(e) = me.editor.as_mut().filter(|e| Arc::ptr_eq(&e.cancelar, &k)) {
                    e.feitos = None;
                    if erros.is_empty() {
                        me.dialogos.dialogo_fechando = true;
                        me.alvo("dialogo", "smooth", 0.0);
                    }
                }
                if let Some(um) = erros.first() {
                    let t = if erros.len() == 1 {
                        um.clone()
                    } else {
                        trf!(
                            "{a0} arquivos não puderam ser gravados. O primeiro: {um}",
                            a0 = erros.len(),
                            um = um
                        )
                    };
                    me.dialogos.recado = Some(Recado::Erro(t.clone()));
                    me.avisar(t, true);
                } else if mudaram == 0 {
                    me.avisar(tr!("Já estava assim: nada foi gravado"), false);
                } else {
                    me.tocar_som(Som::Chegou);
                    me.avisar(
                        trf!("Gravado em {a0}", a0 = plural(mudaram, tr!("arquivo"), tr!("arquivos"))),
                        false,
                    );
                }
                if mudaram > 0 {
                    me.atualizar_colecao_ao_abrir(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Preenche os campos com o que um plugin de dados encontrou para a primeira faixa. Nada é gravado.
    fn editor_sugerir(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let casa = self.motor.plugins();
        let Some(p) = casa.ativos(Tipo::Dados).into_iter().find(|p| p.ficha.id == id) else {
            return;
        };
        let Some(e) = self.editor.as_mut().filter(|e| !e.lendo && e.feitos.is_none()) else {
            return;
        };
        e.lendo = true;
        let (arq, k) = (e.caminhos[0].clone(), e.cancelar.clone());
        cx.tarefa_em(window, async move |this, cx| {
            let k2 = k.clone();
            let r = cx
                .background_executor()
                .rodar(async move { casa.dados(&p, &arq, "", &k2, |c| (editor::ler(c), editor::capa(c))) })
                .await;
            let _ = this.update_in(cx, |me, window, cx| {
                let Some(e) = me.editor.as_mut().filter(|e| Arc::ptr_eq(&e.cancelar, &k)) else {
                    return;
                };
                e.lendo = false;
                match r {
                    Ok((tags, capa)) => {
                        let mut trouxe = false;
                        for (c, ent) in &e.campos {
                            if let Some(v) = tags.get(c).filter(|v| !v.is_empty()) {
                                trouxe |= ent.read(cx).value().as_ref() != v.as_str();
                                ent.update(cx, |s, cx| s.set_value(v.clone(), window, cx));
                            }
                        }
                        if e.capa.is_none()
                            && let Some(i) = capa
                        {
                            trouxe = true;
                            e.capa = imagem(i.dados.clone());
                            e.capa_nova = Some(MudarCapa::Trocar {
                                dados: i.dados,
                                mime: i.mime,
                            });
                        }
                        if !trouxe {
                            me.avisar(tr!("Nada encontrado"), false);
                        }
                    }
                    Err(x) => me.dialogos.recado = Some(Recado::Erro(x.to_string())),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_o_que_todas_tem_igual_vira_valor_comum() {
        let m = |t: &str, a: &str| BTreeMap::from([(Campo::Titulo, t.to_owned()), (Campo::Album, a.to_owned())]);
        let c = comum(&[m("um", "Disco"), m("dois", "Disco")]);
        assert_eq!(c[&Campo::Titulo], None);
        assert_eq!(c[&Campo::Album].as_deref(), Some("Disco"));
        assert_eq!(c[&Campo::Genero].as_deref(), Some(""));
    }
}
