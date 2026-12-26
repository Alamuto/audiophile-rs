//! O diálogo do editor de informações.

use crate::registro_ui::Ouvir as _;
use std::sync::atomic::Ordering;

use core_pipeline::metadados::editor::Campo;

use crate::render::dialogos::Estilo;
use crate::render::*;
use crate::telas::editor::{AcaoEditor, nome_do_campo};
use crate::telas::playlists::AcaoLista;

const CAPA: f32 = 176.0;

fn a(x: AcaoEditor) -> Acao {
    Acao::Editor(x)
}

impl Casca {
    pub(crate) fn dialogo_editar(&mut self, ds: &mut Desenho, altura: f32) -> Div {
        let v = ds.v;
        let Some(e) = self.editor.as_ref() else { return div() };
        let (n, lendo) = (e.caminhos.len(), e.lendo);
        let feitos = e.feitos.as_ref().map(|f| f.load(Ordering::Relaxed));
        let (tem_capa, capa) = (e.capa.is_some(), e.capa.clone());
        let campos = e.campos.clone();
        // o que mudou, com o valor do arquivo: um clique volta
        let mudados: std::collections::BTreeMap<_, String> = campos
            .iter()
            .filter_map(|(c, ent)| {
                let antes = e.antes.get(c)?.as_ref()?;
                (!lendo && ent.read(ds.cx).value().as_ref() != antes.as_str()).then(|| (*c, antes.clone()))
            })
            .collect();
        let nome = e.caminhos[0]
            .file_name()
            .map(|x| x.to_string_lossy().into_owned())
            .unwrap_or_default();
        let tem_plugins = !self.motor.plugins().ativos(engine::plugins::Tipo::Dados).is_empty();

        let titulo = if n == 1 {
            tr!("Editar informações").to_owned()
        } else {
            trf!("Editar {n} faixas", n = n)
        };
        let sub = if n == 1 {
            nome
        } else {
            tr!("Só os campos que você mudar são gravados, em todas elas.").to_owned()
        };

        // a capa: clique ou solte uma imagem
        let hc = self.v("h_ed_capa", 0.0);
        let acento = v.acento;
        let quadro = div()
            .id("ed_capa")
            .size(px(CAPA))
            .rounded(px(t().raio.card))
            .overflow_hidden()
            .relative()
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(v.borda())
            .cursor_pointer()
            .botao_a11y(tr!("Trocar a capa"))
            .child(match capa {
                Some(i) => img(i)
                    .size_full()
                    .rounded(px(t().raio.card))
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
                None => div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .child(ico("image", 28.0, v.tenue()))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.tenue())
                            .child(tr!("Sem capa")),
                    )
                    .into_any_element(),
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .bg(gpui_kit::black().opacity(0.55))
                    .opacity(hc)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico("image-plus", 28.0, gpui_kit::white())),
            )
            .on_hover(ds.cx.ouvir(|me, e: &bool, _, cx| {
                me.alvo("h_ed_capa", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(
                ds.cx
                    .ouvir(|me, _, w, cx| me.executar(&a(AcaoEditor::CapaEscolher), w, cx)),
            )
            .drag_over::<gpui_kit::ExternalPaths>(move |d, _, _, _| d.border_color(hsla(acento)))
            .on_drop(ds.cx.ouvir(|me, p: &gpui_kit::ExternalPaths, w, cx| {
                if let Some(x) = p.paths().first() {
                    me.executar(&a(AcaoEditor::CapaDe(x.clone())), w, cx);
                }
            }));
        let mut mini = div().flex().justify_center().gap(px(8.0));
        if tem_capa {
            mini = mini
                .child(self.mini_botao(
                    ("ed_capa_salvar", 0),
                    "download",
                    tr!("Salvar a capa num arquivo"),
                    false,
                    ds,
                    a(AcaoEditor::CapaSalvar),
                ))
                .child(self.mini_botao(
                    ("ed_capa_tirar", 0),
                    "trash-2",
                    tr!("Tirar a capa"),
                    false,
                    ds,
                    a(AcaoEditor::CapaTirar),
                ));
        }
        let esquerda = div()
            .w(px(CAPA))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(quadro)
            .child(mini);

        // os campos: os curtos dividem a linha
        let mut direita = div().flex_1().min_w_0().flex().flex_col();
        let mut dupla: Option<Div> = None;
        for (c, ent) in &campos {
            let bloco = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(Self::rotulo_campo(nome_do_campo(*c), v).when(c.varios(), |d| {
                    d.child(
                        div()
                            .id(SharedString::from(format!("ed_dica_{c:?}")))
                            .child(tr!("separe com ;"))
                            .opacity(0.7),
                    )
                    .flex()
                    .justify_between()
                }))
                .child(self.campo(ent, None, v).flex_none().w_full())
                .when_some(mudados.get(c).cloned(), |d, antes| {
                    let c = *c;
                    let era = if antes.is_empty() { "—".to_owned() } else { antes };
                    d.child(
                        tipo(div(), t().tipo.caption)
                            .id(SharedString::from(format!("ed_voltar_{c:?}")))
                            .pt(px(4.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .text_color(v.ac())
                            .botao_a11y(tr!("Voltar ao que estava"))
                            .child(ico("rotate-ccw", 12.0, v.ac()))
                            .child(div().min_w_0().truncate().child(trf!("Antes: {a0}", a0 = era)))
                            .on_click(
                                ds.cx
                                    .ouvir(move |me, _, w, cx| me.executar(&a(AcaoEditor::Voltar(c)), w, cx)),
                            ),
                    )
                });
            let curto = matches!(c, Campo::Data | Campo::Genero | Campo::Faixa | Campo::Disco);
            if curto {
                dupla = match dupla.take() {
                    None => Some(div().flex().gap(px(12.0)).child(bloco)),
                    Some(d) => {
                        direita = direita.child(d.child(bloco));
                        None
                    }
                };
            } else {
                direita = direita.child(bloco);
            }
        }
        if let Some(d) = dupla {
            direita = direita.child(d);
        }

        let ocupado = lendo || feitos.is_some();
        let medir = self.botao_dialogo(
            "dlg_medir",
            tr!("Medir o volume"),
            Estilo::Secundario,
            ds,
            a(AcaoEditor::MedirVolume),
        );
        let sugerir = tem_plugins.then(|| {
            self.botao_dialogo(
                "dlg_sugerir",
                tr!("Procurar dados"),
                Estilo::Secundario,
                ds,
                a(AcaoEditor::Sugestoes),
            )
        });
        let cancelar = self.botao_dialogo(
            "dlg_cancelar",
            tr!("Cancelar"),
            Estilo::Secundario,
            ds,
            Acao::Lista(AcaoLista::Fechar),
        );
        let salvar = self.botao_dialogo(
            "dlg_ok",
            tr!("Salvar"),
            Estilo::Primario,
            ds,
            Acao::Lista(AcaoLista::Confirmar),
        );
        let andamento = feitos.map(|f| {
            if !self.aparencia.reduzido {
                self.agendar_tique(std::time::Duration::from_millis(80), ds.cx);
            }
            let k = (f as f32 / n as f32).clamp(0.03, 1.0);
            div()
                .mt(px(16.0))
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .h(px(4.0))
                        .rounded_full()
                        .bg(hsla(com_alfa(v.p.text, 0.10)))
                        .child(div().h_full().w(relative(k)).rounded_full().bg(v.ac())),
                )
                .child(
                    tipo(div(), t().tipo.caption)
                        .text_color(v.fraco())
                        .child(trf!("{a0} de {a1}", a0 = f, a1 = n)),
                )
        });
        div()
            .flex()
            .flex_col()
            .child(tipo(div(), t().tipo.headline).child(titulo))
            .child(
                tipo(div(), t().tipo.callout)
                    .text_color(v.fraco())
                    .truncate()
                    .child(sub),
            )
            .child(
                div()
                    .id("ed_corpo")
                    .mt(px(14.0))
                    .max_h(px((altura - 260.0).max(200.0)))
                    .overflow_y_scroll()
                    .flex()
                    .gap(px(24.0))
                    .opacity(if ocupado { 0.5 } else { 1.0 })
                    .child(esquerda)
                    .child(direita.mt(px(-12.0))),
            )
            .children(andamento)
            .children(self.mensagem_dialogo(v))
            .child(
                div()
                    .mt(px(20.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(medir)
                    .children(sugerir)
                    .child(div().flex_1())
                    .child(cancelar)
                    .child(salvar),
            )
    }
}
