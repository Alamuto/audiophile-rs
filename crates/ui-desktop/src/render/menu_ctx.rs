//! O desenho do menu de contexto.

use crate::render::*;
use gpui_kit::{IntoElement, ParentElement};
use std::rc::Rc;

impl Casca {
    pub(crate) fn menu_ctx_vista(&mut self, ds: &mut Desenho, largura: f32, altura: f32) -> Option<AnyElement> {
        let v = ds.v;
        use crate::telas::playlists::AcaoLista;
        let k = self.v("menu_ctx", 0.0).clamp(0.0, 1.0);
        let m = self.menu.clone()?;
        const W: f32 = 304.0;
        const ITEM: f32 = 32.0;
        let caminhos = self.caminhos_de_ids(&m.ids);
        let pagina = self.listas.pagina_menu;
        // retorno R9, item 10: o menu mostra o que se usa sempre; o resto fica em "Mais opções ›"
        let extras_aberto = !pagina && self.listas.menu_extras;
        let kp = if pagina || extras_aberto {
            self.v("menu_pagina", 1.0).clamp(0.0, 1.0)
        } else {
            1.0
        };

        // (ícone, rótulo, ação, fecha o menu, separador antes, seta à direita)
        let mut itens: Vec<(&'static str, String, Acao, bool, bool, bool)> = Vec::new();
        if pagina && !self.listas.nova_no_menu {
            itens.push((
                "list-plus",
                tr!("Nova playlist").into(),
                Acao::Lista(AcaoLista::NovaNoMenu),
                false,
                false,
                false,
            ));
        }
        if pagina {
            let mut pls: Vec<(String, String, i64)> = self
                .listas
                .playlists
                .iter()
                .filter(|p| p.regras.is_empty())
                .map(|p| {
                    let pasta = p
                        .pasta
                        .and_then(|x| self.listas.pasta(x))
                        .map(|x| x.nome.clone())
                        .unwrap_or_default();
                    (p.nome.clone(), pasta, p.id)
                })
                .collect();
            pls.sort_by_key(|(n, _, _)| crate::app::dobrar(n));
            for (i, (nome, pasta, id)) in pls.into_iter().enumerate() {
                let rotulo = if pasta.is_empty() {
                    nome
                } else {
                    format!("{nome}  ·  {pasta}")
                };
                itens.push((
                    "list-music",
                    rotulo,
                    Acao::Lista(AcaoLista::AdicionarA {
                        id,
                        caminhos: caminhos.clone(),
                    }),
                    true,
                    i == 0,
                    false,
                ));
            }
        } else {
            itens.push((
                "play",
                tr!("Tocar").into(),
                Acao::TocarIds {
                    ids: m.ids.clone(),
                    inicio: 0,
                    aleatorio: false,
                },
                true,
                false,
                false,
            ));
            // R7.10: a ordem do dicionário (seção 4), a mesma da folha de ações do celular (o Amei é a
            // linha de estrelas e coração lá em cima; "Tocar" fica antes, porque no computador o menu
            // de contexto é o jeito de tocar uma seleção)
            use crate::telas::paginas::AcaoPagina;
            let fis: Vec<usize> = m.ids.iter().filter_map(|id| self.por_id.get(id).copied()).collect();
            let uma = m.ids.len() == 1;
            let item = |icone: &'static str, rotulo: String, acao: Acao| (icone, rotulo, acao, true, false, false);
            let mut extras: Vec<(&'static str, String, Acao, bool, bool, bool)> = Vec::new();
            if !caminhos.is_empty() {
                itens.push((
                    "list-plus",
                    tr!("Adicionar à playlist").into(),
                    Acao::Lista(AcaoLista::PaginaDoMenu(true)),
                    false,
                    true,
                    true,
                ));
            }
            if !fis.is_empty() && fis.len() == m.ids.len() {
                let salvas = self.id_salvos().is_some() && caminhos.iter().all(|c| self.descobrir.salvas.contains(c));
                extras.push(item(
                    if salvas { "bookmark-check" } else { "bookmark" },
                    if salvas {
                        tr!("Salva em Salvos").into()
                    } else {
                        tr!("Salvar").into()
                    },
                    Acao::Pagina(AcaoPagina::Salvar(fis.clone())),
                ));
            }
            itens.push(item(
                "list-start",
                tr!("Tocar a seguir").into(),
                Acao::TocarEmSeguida(m.ids.clone()),
            ));
            itens.push(item(
                "list-end",
                tr!("Adicionar à fila").into(),
                Acao::AdicionarAFila(m.ids.clone()),
            ));
            if !caminhos.is_empty() {
                extras.push(item(
                    "smartphone",
                    tr!("Baixar no celular").into(),
                    Acao::Pagina(AcaoPagina::ParaCelular(caminhos.clone())),
                ));
            }
            if uma && let Some(&fi) = fis.first() {
                extras.push(item(
                    "radio-tower",
                    tr!("Começar rádio").into(),
                    Acao::Pagina(AcaoPagina::Radio(fi)),
                ));
            }
            extras.push(("timer", self.rotulo_dormir(), Acao::MenuDormir, true, false, false));
            if uma && let Some(c) = m.caminho.clone() {
                let oculta = self.oculta(&c);
                extras.push(item(
                    if oculta { "eye" } else { "eye-off" },
                    if oculta {
                        tr!("Mostrar a faixa de novo").into()
                    } else {
                        tr!("Ocultar faixa").into()
                    },
                    Acao::Pagina(AcaoPagina::Ocultar(c.clone())),
                ));
                let texto = match m.artista.as_deref().filter(|a| !a.is_empty()) {
                    Some(a) => format!("{} — {a}", m.titulo),
                    None => m.titulo.clone(),
                };
                extras.push(item("share-2", tr!("Compartilhar").into(), Acao::Copiar(texto)));
                extras.push(item(
                    "text-search",
                    tr!("Procurar uma letra melhor").into(),
                    Acao::LetraMelhor(c.clone()),
                ));
                if self.motor.tem_palavras(&c) {
                    extras.push(item(
                        "undo-2",
                        tr!("Voltar a letra ao tempo por linha").into(),
                        Acao::LetraPorLinha(vec![c.clone()]),
                    ));
                }
                extras.push((
                    "text-quote",
                    tr!("Procurar a letra de novo").into(),
                    Acao::LetraDeNovo(c.clone()),
                    true,
                    true,
                    false,
                ));
                use crate::telas::procurar::AcaoProcurar;
                let casa = self.motor.plugins();
                if !casa.ativos(engine::plugins::Tipo::Letras).is_empty() {
                    extras.push(item(
                        "plug",
                        tr!("Comparar as letras dos plugins").into(),
                        Acao::Procurar(AcaoProcurar::Letras(c.clone())),
                    ));
                }
                if !casa.ativos(engine::plugins::Tipo::Links).is_empty() {
                    extras.push(item(
                        "link",
                        tr!("Onde mais está").into(),
                        Acao::Procurar(AcaoProcurar::OndeMais(c.clone())),
                    ));
                }
                if self.motor.letra_online(&c).is_some_and(|g| g.achou && !g.instrumental) {
                    extras.push(item(
                        "file-text",
                        tr!("Gravar a letra no arquivo").into(),
                        Acao::LetraNoArquivo(c),
                    ));
                }
            }
            // "Ir para…" some quando já se está na página (o álbum aberto, o artista aberto)
            let album_aberto = match (self.detalhe.as_ref(), self.colecao.as_ref()) {
                (Some(crate::app::Detalhe::Album(ai)), Some(_)) => Some(*ai),
                _ => None,
            };
            let artista_aberto = match (self.detalhe.as_ref(), self.colecao.as_ref()) {
                (Some(crate::app::Detalhe::Artista(t, i)), Some(c)) => c.artistas(*t).get(*i).map(|a| a.nome.clone()),
                _ => None,
            };
            if let Some(id) = m.faixa {
                let mesmo = self
                    .por_id
                    .get(&id)
                    .zip(self.colecao.as_ref())
                    .is_some_and(|(&fi, c)| Some(c.faixas[fi].album_idx) == album_aberto);
                if !mesmo {
                    itens.push(item(
                        "disc-3",
                        tr!("Ir para o álbum").into(),
                        Acao::AbrirAlbumDaFaixa(id),
                    ));
                }
            }
            if let Some(a) = m.artista.clone().filter(|a| !a.is_empty())
                && !artista_aberto.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(&a))
            {
                itens.push(item(
                    "user-round",
                    tr!("Ir para o artista").into(),
                    Acao::AbrirArtistaDoNome(a),
                ));
            }
            if uma && let Some(&fi) = fis.first() {
                extras.push(item(
                    "file-music",
                    tr!("Créditos").into(),
                    Acao::Pagina(AcaoPagina::AbrirFaixa(fi)),
                ));
            }
            // o que é só do computador, num grupo à parte
            if !m.posicoes.is_empty() {
                let trocas: Vec<i64> = m
                    .caminho
                    .as_ref()
                    .map(|c| {
                        self.listas
                            .trocas
                            .iter()
                            .filter(|t| t.para == *c)
                            .map(|t| t.id)
                            .collect()
                    })
                    .unwrap_or_default();
                if !trocas.is_empty() {
                    itens.push((
                        "undo-2",
                        tr!("Desfazer a troca").into(),
                        Acao::Lista(AcaoLista::DesfazerTrocas(trocas)),
                        true,
                        true,
                        false,
                    ));
                }
                itens.push((
                    "circle-minus",
                    tr!("Tirar desta playlist").into(),
                    Acao::Lista(AcaoLista::RemoverPosicoes(m.posicoes.clone())),
                    true,
                    true,
                    false,
                ));
            }
            if let Some(c) = m.caminho.clone() {
                extras.push((
                    "folder-search",
                    tr!("Mostrar na pasta").into(),
                    Acao::MostrarNaPasta(c),
                    true,
                    true,
                    false,
                ));
            }
            if !caminhos.is_empty() {
                extras.push(item(
                    "pencil",
                    tr!("Editar informações").into(),
                    Acao::Editor(crate::telas::editor::AcaoEditor::Abrir(caminhos.clone())),
                ));
                extras.push((
                    "scan-search",
                    if uma {
                        tr!("Ver o espectro").to_owned()
                    } else {
                        tr!("Conferir no Verificador").to_owned()
                    },
                    Acao::Verificador(crate::telas::verificador::AcaoVerificador::Abrir(
                        caminhos.iter().map(Into::into).collect(),
                    )),
                    true,
                    m.caminho.is_none(),
                    false,
                ));
            }
            // a esteira sobre a coleção: os álbuns das faixas do menu, sem repetir
            let mut albuns: Vec<usize> = Vec::new();
            if let Some(c) = self.colecao.as_ref() {
                for id in &m.ids {
                    if let Some(&fi) = self.por_id.get(id) {
                        let ai = c.faixas[fi].album_idx;
                        if !albuns.contains(&ai) {
                            albuns.push(ai);
                        }
                    }
                }
            }
            if !albuns.is_empty() {
                let (completar, melhorar) = if albuns.len() == 1 {
                    (
                        tr!("Completar o álbum").to_owned(),
                        tr!("Achar versão melhor").to_owned(),
                    )
                } else {
                    (
                        trf!("Completar os {a0} álbuns", a0 = albuns.len()),
                        trf!("Achar versão melhor dos {a0} álbuns", a0 = albuns.len()),
                    )
                };
                if let [ai] = albuns[..] {
                    extras.push(item(
                        "image-plus",
                        tr!("Trocar capa").into(),
                        Acao::Imagens(crate::telas::imagens::AcaoImagens::Capa(ai)),
                    ));
                }
                // um grupo à parte (com separador), como o da playlist
                extras.push((
                    "download",
                    completar,
                    Acao::CompletarAlbuns(albuns.clone()),
                    true,
                    true,
                    false,
                ));
                extras.push(("sparkles", melhorar, Acao::VersaoMelhor(albuns), true, false, false));
            }
            if let Some(a) = m
                .artista
                .clone()
                .filter(|a| !a.is_empty() && !a.eq_ignore_ascii_case(core_library::colecao::varios_artistas()))
            {
                let rotulo = trf!("Álbuns que faltam de {a}", a = a);
                extras.push(("disc-3", rotulo, Acao::AlbunsQueFaltam(a.clone()), true, false, false));
                extras.push(item(
                    "user-round",
                    tr!("Trocar foto").into(),
                    Acao::Imagens(crate::telas::imagens::AcaoImagens::Foto(a)),
                ));
            }
            if extras_aberto {
                itens = extras;
            } else if !extras.is_empty() {
                itens.push((
                    "ellipsis",
                    tr!("Mais opções").into(),
                    Acao::Lista(AcaoLista::ExtrasDoMenu(true)),
                    false,
                    true,
                    true,
                ));
            }
        }

        // avaliação: a nota comum (0 se diferem) e "amei" se todas são amadas
        let avaliacao = (!pagina && !extras_aberto && !caminhos.is_empty()).then(|| {
            let notas: Vec<(u32, bool)> = caminhos.iter().map(|c| self.avaliacao_de(c)).collect();
            let nota = if notas.iter().all(|x| x.0 == notas[0].0) {
                notas[0].0
            } else {
                0
            };
            let amada = notas.iter().all(|x| x.1);
            (nota, amada)
        });
        let seps = itens.iter().filter(|x| x.4).count() as f32;
        let alto_itens = itens.len() as f32 * alvo(ITEM) + seps * 9.0;
        let max_itens = (altura - 160.0).max(200.0);
        let alto = 44.0
            + alto_itens.min(max_itens)
            + 12.0
            + if avaliacao.is_some() { 46.0 } else { 0.0 }
            + if pagina && self.listas.nova_no_menu { 46.0 } else { 0.0 };
        let x = m.x.min(largura - W - 8.0).max(8.0);
        let y = if m.y + alto > altura - 8.0 {
            (m.y - alto).max(8.0)
        } else {
            m.y
        };
        let cabeca: AnyElement = if pagina || extras_aberto {
            let h = self.v("hm_voltar", 0.0);
            let voltar = if pagina {
                Acao::Lista(AcaoLista::PaginaDoMenu(false))
            } else {
                Acao::Lista(AcaoLista::ExtrasDoMenu(false))
            };
            tipo(div(), t().tipo.callout)
                .id("menu_voltar")
                .h(px(32.0))
                .px(px(6.0))
                .mb(px(4.0))
                .rounded(px(t().raio.small))
                .bg(v.ac_a(0.10 * h))
                .flex()
                .items_center()
                .gap(px(6.0))
                .cursor_pointer()
                .font_weight(peso(600.0))
                .child(ico("chevron-left", 16.0, v.fraco()))
                .child(if pagina {
                    tr!("Adicionar à playlist")
                } else {
                    tr!("Mais opções")
                })
                .on_hover(ds.cx.listener(|me, e: &bool, _, cx| {
                    me.alvo("hm_voltar", "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_click(ds.cx.listener(move |me, _, w, cx| {
                    me.executar(&voltar, w, cx);
                }))
                .into_any_element()
        } else {
            tipo(div(), t().tipo.caption)
                .px(px(10.0))
                .pt(px(6.0))
                .pb(px(8.0))
                .text_color(v.tenue())
                .truncate()
                .child(if m.ids.len() > 1 {
                    trf!("{a0} · {a1} faixas", a0 = m.titulo, a1 = m.ids.len())
                } else {
                    m.titulo.clone()
                })
                .into_any_element()
        };
        let mut caixa = div()
            .id("menu_ctx")
            .absolute()
            .left(px(x))
            .top(px(y + 6.0 * (1.0 - k)))
            .w(px(W))
            .p(px(6.0))
            .rounded(px(t().raio.medium + 2.0))
            .bg(hsla(v.p.surface_overlay))
            .border_1()
            .border_color(v.borda())
            .shadow(sombra(4, self.escuro()))
            .opacity(k)
            .flex()
            .flex_col()
            .occlude()
            .child(cabeca);
        if let Some((nota, amada)) = avaliacao {
            let estrelas = self.estrelas_el(
                SharedString::from("menu_estrelas"),
                Rc::new(caminhos.clone()),
                nota,
                16.0,
                1.0,
                ds,
            );
            let coracao = self.coracao_el("menu_amei", caminhos.clone(), amada, 16.0, ds);
            caixa = caixa.child(
                div()
                    .h(px(alvo(40.0)))
                    .mx(px(4.0))
                    .mb(px(6.0))
                    .px(px(6.0))
                    .rounded(px(t().raio.small))
                    .bg(hsla(com_alfa(v.p.text, 0.04)))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(estrelas)
                    .child(coracao),
            );
        }
        // R7.10: a nova playlist se digita aqui dentro (Enter ou "Criar")
        if pagina && self.listas.nova_no_menu {
            let h = self.v("hm_criar", 0.0);
            let vazio = self.playlists.nome.read(ds.cx).value().trim().is_empty();
            caixa = caixa.child(
                div()
                    .mx(px(4.0))
                    .mb(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.campo(&self.playlists.nome.clone(), None, v)),
                    )
                    .child(
                        tipo(div(), t().tipo.callout)
                            .id("menu_criar")
                            .h(px(34.0))
                            .px(px(12.0))
                            .rounded(px(t().raio.small))
                            .flex()
                            .items_center()
                            .font_weight(peso(600.0))
                            .bg(if vazio {
                                hsla(com_alfa(v.p.text, 0.06))
                            } else {
                                hsla(cor::misturar(v.acento, v.p.text, 0.08 * h))
                            })
                            .text_color(if vazio {
                                v.tenue()
                            } else {
                                V::h(cor::sobre_ui(self.acento()))
                            })
                            .cursor_pointer()
                            .child(tr!("Criar"))
                            .on_hover(ds.cx.listener(|me, e: &bool, _, cx| {
                                me.alvo("hm_criar", "snappy", if *e { 1.0 } else { 0.0 });
                                cx.notify();
                            }))
                            .on_click(
                                ds.cx
                                    .listener(|me, _, w, cx| me.executar(&Acao::Lista(AcaoLista::CriarNoMenu), w, cx)),
                            ),
                    ),
            );
        }
        let mut lista = div()
            .id("menu_lista")
            .max_h(px(max_itens))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .opacity(kp)
            .ml(px(if pagina || extras_aberto {
                10.0 * (1.0 - kp)
            } else {
                0.0
            }));
        for (i, (icone, rotulo, acao, fecha, sep, seta)) in itens.into_iter().enumerate() {
            if sep && i > 0 {
                lista = lista.child(
                    div()
                        .h(px(1.0))
                        .my(px(4.0))
                        .flex_none()
                        .bg(hsla(com_alfa(v.p.outline, 0.6))),
                );
            }
            let chave = format!(
                "hm{}{i}",
                if pagina {
                    "p"
                } else if extras_aberto {
                    "x"
                } else {
                    ""
                }
            );
            let h = self.v(&chave, 0.0);
            lista = lista.child(
                tipo(div(), t().tipo.callout)
                    .id((
                        "menu_item",
                        i + if pagina {
                            1000
                        } else if extras_aberto {
                            2000
                        } else {
                            0
                        },
                    ))
                    .com_papel(Role::MenuItem, rotulo.clone())
                    .h(px(alvo(ITEM)))
                    .flex_none()
                    .px(px(10.0))
                    .rounded(px(t().raio.small))
                    .bg(v.ac_a(0.12 * h))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .cursor_pointer()
                    .child(ico(icone, 15.0, if h > 0.5 { v.ac() } else { v.fraco() }))
                    .child(div().flex_1().min_w_0().truncate().child(rotulo))
                    .when(seta, |d| d.child(ico("chevron-right", 14.0, v.tenue())))
                    .on_hover(ds.cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(ds.cx.listener(move |me, _, w, cx| {
                        me.executar(&acao, w, cx);
                        if fecha {
                            me.executar(&Acao::FecharMenu, w, cx);
                        }
                    })),
            );
        }
        caixa = caixa.child(lista);
        Some(
            div()
                .id("menu_fundo")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .on_mouse_down(
                    MouseButton::Left,
                    ds.cx.listener(|me, _, w, cx| me.executar(&Acao::FecharMenu, w, cx)),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    ds.cx.listener(|me, _, w, cx| me.executar(&Acao::FecharMenu, w, cx)),
                )
                .child(caixa)
                .into_any_element(),
        )
    }
}
