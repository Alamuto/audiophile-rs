//! Configurações → Plugins.

use engine::plugins::{Efeito, Plugin, Situacao};

use crate::render::dialogos::Estilo;
use crate::render::*;
use crate::telas::config::desenho::{Bloco, Linha};
use crate::telas::plugins::{AcaoPlugins, Quadro, icone_do_tipo, nome_do_tipo, pode_conferir};

fn a(x: AcaoPlugins) -> Acao {
    Acao::Plugins(x)
}

fn nome_do_efeito(e: Efeito) -> &'static str {
    match e {
        Efeito::Permitir => tr!("Permitir"),
        Efeito::Avisar => tr!("Avisar"),
        Efeito::Confirmar => tr!("Pedir confirmação"),
        Efeito::Recusar => tr!("Recusar"),
    }
}

/// Uma pílula curta na cor dada.
pub(crate) fn etiqueta(texto: &str, tom: Cor) -> Div {
    tipo(div(), t().tipo.micro)
        .px(px(8.0))
        .py(px(2.0))
        .flex_none()
        .rounded_full()
        .bg(hsla(com_alfa(tom, 0.14)))
        .text_color(crate::acesso_ui::tom(tom))
        .font_weight(peso(600.0))
        .child(texto.to_owned())
}

fn q_saude(me: &Casca, id: &str) -> Option<(bool, String)> {
    me.plugins.saude.get(id).cloned()
}

impl Casca {
    pub(crate) fn blocos_plugins(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Bloco> {
        let q = self.plugins_quadro();
        let mut instalados: Vec<Linha> = Vec::new();
        for (i, p) in q.plugins.iter().enumerate() {
            instalados.push(self.linha_plugin(i, p, &q, v, cx));
        }
        if q.plugins.iter().filter(|p| pode_conferir(p)).count() > 1 {
            let controle = if self.plugins.conferindo.is_empty() {
                self.botao(
                    "plugin_conferir_todos",
                    Some("activity"),
                    tr!("Conferir todos"),
                    false,
                    v,
                    cx,
                    a(AcaoPlugins::ConferirTodos),
                )
                .into_any_element()
            } else {
                Self::girando(18.0, v).into_any_element()
            };
            instalados.push(self.linha_cfg(
                "plugin_todos",
                "activity",
                tr!("Serviços dos plugins"),
                tr!("Pergunta a cada um se o serviço dele funciona agora"),
                Some(controle),
                None,
                v,
                cx,
            ));
        }
        let nenhum = instalados.is_empty();
        if nenhum {
            let titulo = tr!("Nenhum plugin instalado");
            let sub = tr!("Plugins são programas à parte: trazem mais lugares para procurar letras, dados e músicas.");
            instalados.push(Linha {
                titulo: titulo.to_owned(),
                sub: sub.to_owned(),
                el: Self::vazio_slsk("plug", titulo, sub, false, None, v)
                    .pt(px(28.0))
                    .pb(px(28.0))
                    .into_any_element(),
            });
        }
        let instalados = Bloco {
            titulo: tr!("Instalados"),
            linhas: instalados,
        };
        let instalar = Bloco {
            titulo: tr!("Instalar"),
            linhas: vec![self.linha_instalar_plugin(nenhum, v, cx)],
        };
        // sem nenhum, instalar é a única coisa a fazer: vem primeiro
        let topo = if nenhum {
            [instalar, instalados]
        } else {
            [instalados, instalar]
        };
        topo.into_iter()
            .chain([
                Bloco {
                    titulo: tr!("Pedidos"),
                    linhas: self.linhas_pedidos_plugin(&q, v, cx),
                },
                Bloco {
                    titulo: tr!("Navegador"),
                    linhas: vec![self.linha_navegador(&q, v, cx)],
                },
                Bloco {
                    titulo: tr!("Regras"),
                    linhas: self.linhas_regras(&q, v, cx),
                },
            ])
            .collect()
    }

    fn linha_plugin(&mut self, i: usize, p: &Plugin, q: &Quadro, v: &V, cx: &mut Context<Self>) -> Linha {
        let f = &p.ficha;
        let recusado = p.decisao.efeito == Efeito::Recusar;
        let ligado = !recusado && !q.estado.desligados.contains(&f.id);
        let saude = q_saude(self, &f.id);
        let falta = q.faltas.get(&f.id);
        let sub = if recusado {
            p.decisao.frase()
        } else if let Some(prog) = falta {
            trf!("Precisa do programa {p}, que não está instalado", p = prog)
        } else if let Some((_, s)) = &saude {
            s.clone()
        } else if f.sites.is_empty() {
            f.descricao.clone()
        } else {
            f.sites.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
        };
        let id = f.id.clone();
        let chave = self
            .chave_liga(&format!("plugin_{id}"), ligado, !recusado, v)
            .id(("plugin_liga", i))
            .when(!recusado, |d| {
                d.cursor_pointer()
                    .botao_a11y(f.nome.clone())
                    .on_click(cx.listener(move |me, _, w, cx| {
                        me.executar(&a(AcaoPlugins::Ligar(id.clone(), !ligado)), w, cx);
                    }))
            });
        let tirar = self.mini_botao(
            ("plugin_tirar", i),
            "trash-2",
            tr!("Remover"),
            false,
            v,
            cx,
            a(AcaoPlugins::Remover(f.id.clone())),
        );
        let conferir = pode_conferir(p).then(|| {
            if self.plugins.conferindo.contains(&f.id) {
                Self::girando(16.0, v).into_any_element()
            } else {
                self.mini_botao(
                    ("plugin_conferir", i),
                    "activity",
                    tr!("Conferir o serviço agora"),
                    false,
                    v,
                    cx,
                    a(AcaoPlugins::Conferir(f.id.clone())),
                )
                .into_any_element()
            }
        });
        let site = crate::telas::plugins::site_de(&f.descricao).map(|u| {
            self.mini_botao(
                ("plugin_site", i),
                "external-link",
                tr!("Abrir o site do plugin"),
                false,
                v,
                cx,
                a(AcaoPlugins::Site(u)),
            )
        });
        let tem_opcoes = ligado && !f.opcoes.is_empty();
        let mut opcoes = div().flex().flex_wrap().gap(px(8.0));
        for (n, o) in f.opcoes.iter().enumerate().filter(|_| tem_opcoes) {
            let valor = q.escolha(&f.id, &o.chave).unwrap_or(&o.padrao);
            let mostra = o
                .escolhas
                .iter()
                .find(|e| e.valor == valor)
                .map_or(valor, |e| if e.rotulo.is_empty() { &e.valor } else { &e.rotulo });
            let nome = if o.rotulo.is_empty() { &o.chave } else { &o.rotulo };
            let acao = a(AcaoPlugins::Opcao(f.id.clone(), n));
            let fundo = v.ac_a(0.10);
            opcoes = opcoes.child(
                tipo(div(), t().tipo.caption)
                    .id(SharedString::from(format!("plugin_op_{i}_{n}")))
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded_full()
                    .border_1()
                    .border_color(v.borda())
                    .cursor_pointer()
                    .hover(move |s| s.bg(fundo))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().text_color(v.tenue()).child(nome.clone()))
                    .child(mostra.to_owned())
                    .child(ico("chevron-down", 12.0, v.tenue()))
                    .on_click(cx.listener(move |me, _, w, cx| me.executar(&acao, w, cx))),
            );
        }
        let nome = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                tipo(div(), t().tipo.body)
                    .font_weight(peso(560.0))
                    .truncate()
                    .child(f.nome.clone()),
            )
            .child(if recusado {
                etiqueta(tr!("Recusado"), t().tom_erro)
            } else {
                etiqueta(nome_do_tipo(f.tipo), v.acento)
            })
            .when(f.navegador && !recusado, |d| {
                // em tom de aviso enquanto falta: assim ele não abre
                let tem = matches!(q.navegador, Situacao::Pronto(_));
                let tom = if tem { v.acento } else { t().tom_aviso };
                d.child(etiqueta(tr!("Precisa do navegador"), tom))
            })
            .when(falta.is_some() && !recusado, |d| {
                d.child(etiqueta(tr!("Falta um programa"), t().tom_aviso))
            })
            .child(
                tipo(div(), t().tipo.caption)
                    .flex_none()
                    .text_color(v.tenue())
                    .child(f.versao.clone()),
            );
        let tom_sub = match &saude {
            Some((false, _)) => crate::acesso_ui::tom(t().tom_erro),
            _ if falta.is_some() => crate::acesso_ui::tom(t().tom_aviso),
            _ => v.tenue(),
        };
        let cor_i = if ligado { v.ac() } else { v.tenue() };
        let linha = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .size(px(36.0))
                    .flex_none()
                    .rounded(px(t().raio.medium))
                    .bg(v.ac_a(if ligado { 0.14 } else { 0.05 }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico(icone_do_tipo(f.tipo), 17.0, cor_i)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(nome)
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(tom_sub)
                            .truncate()
                            .child(sub.clone()),
                    ),
            )
            .children(site)
            .children(conferir)
            .child(tirar)
            .child(chave);
        let el = div()
            .id(("plugin", i))
            .px(px(10.0))
            .py(px(10.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(linha)
            .when(tem_opcoes, |d| d.child(opcoes.pl(px(48.0))))
            .into_any_element();
        Linha {
            titulo: f.nome.clone(),
            sub,
            el,
        }
    }

    fn linha_instalar_plugin(&mut self, principal: bool, v: &V, cx: &mut Context<Self>) -> Linha {
        let controle = if self.plugins.trabalhando {
            Self::girando(18.0, v).into_any_element()
        } else {
            self.botao(
                "plugin_escolher",
                Some("folder-open"),
                tr!("Escolher arquivo"),
                principal,
                v,
                cx,
                a(AcaoPlugins::Escolher),
            )
            .into_any_element()
        };
        let mut l = self.linha_cfg(
            "plugin_novo",
            "package",
            tr!("Solte aqui um ou vários plugins"),
            tr!("Serve .fext ou .zip. O app mostra o que ele faz antes de instalar"),
            Some(controle),
            None,
            v,
            cx,
        );
        let acento = v.acento;
        l.el = div()
            .id("plugin_soltar")
            .m(px(6.0))
            .rounded(px(t().raio.medium))
            .border_1()
            .border_dashed()
            .border_color(hsla(v.p.outline))
            .child(l.el)
            .drag_over::<gpui_kit::ExternalPaths>(move |d, _, _, _| {
                d.border_color(hsla(acento)).bg(hsla(com_alfa(acento, 0.08)))
            })
            .on_drop(cx.listener(|me, p: &gpui_kit::ExternalPaths, w, cx| {
                me.executar(&a(AcaoPlugins::AbrirVarios(p.paths().to_vec())), w, cx);
            }))
            .into_any_element();
        l
    }

    fn linha_navegador(&mut self, q: &Quadro, v: &V, cx: &mut Context<Self>) -> Linha {
        let (icone, sub) = match &q.navegador {
            Situacao::Nenhum => (
                "globe",
                tr!("Nenhum. O app não traz nem procura um: escolha o .zip do navegador e o app monta a ficha")
                    .to_owned(),
            ),
            Situacao::Pronto(n) if n.ficha.gerada => (
                "globe",
                format!(
                    "{} · {} · {}",
                    n.ficha.nome,
                    n.ficha.versao,
                    tr!("ficha gerada pelo app")
                ),
            ),
            Situacao::Pronto(n) => ("globe", format!("{} · {}", n.ficha.nome, n.ficha.versao)),
            Situacao::Ausente(nome) => (
                "circle-alert",
                if nome.is_empty() {
                    tr!("O arquivo do navegador sumiu. Escolha de novo").to_owned()
                } else {
                    trf!("O arquivo de {nome} sumiu. Escolha de novo", nome = nome)
                },
            ),
            Situacao::Bloqueado(nome, motivo) => ("circle-alert", format!("{nome} · {motivo}")),
        };
        let controle = if self.plugins.trabalhando {
            Self::girando(18.0, v).into_any_element()
        } else {
            let escolher = self.botao(
                "navegador_escolher",
                Some("folder-open"),
                tr!("Escolher arquivo…"),
                false,
                v,
                cx,
                a(AcaoPlugins::NavegadorEscolher),
            );
            let tirar = (q.navegador != Situacao::Nenhum).then(|| {
                self.mini_botao(
                    ("navegador_tirar", 0),
                    "trash-2",
                    tr!("Remover"),
                    false,
                    v,
                    cx,
                    a(AcaoPlugins::NavegadorRemover),
                )
            });
            let gerada = match &q.navegador {
                Situacao::Pronto(n) if n.ficha.gerada => n.ficha.programa().map(str::to_owned),
                _ => None,
            };
            let programa =
                gerada.map(|p| self.seletor("navegador_programa", p, a(AcaoPlugins::NavegadorProgramas), v, cx));
            // a ficha que veio no pacote também: os campos para plugins .fext são da pessoa
            let ficha = matches!(q.navegador, Situacao::Pronto(_)).then(|| {
                self.mini_botao(
                    ("navegador_ficha", 0),
                    "pencil",
                    tr!("Editar a ficha"),
                    false,
                    v,
                    cx,
                    a(AcaoPlugins::NavegadorFicha),
                )
            });
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .children(programa)
                .children(ficha)
                .children(tirar)
                .child(escolher)
                .into_any_element()
        };
        self.linha_cfg(
            "plugin_navegador",
            icone,
            tr!("Navegador dos plugins"),
            &sub,
            Some(controle),
            None,
            v,
            cx,
        )
    }

    /// Quem baixa primeiro, e quantos de cada vez.
    fn linhas_pedidos_plugin(&mut self, q: &Quadro, v: &V, cx: &mut Context<Self>) -> Vec<Linha> {
        let sim = q.estado.primeiro;
        let chave = self.chave_liga("plugin_primeiro", sim, true, v);
        let mut linhas = vec![self.linha_cfg(
            "plugin_primeiro_l",
            "list-start",
            tr!("Baixar primeiro pelos plugins"),
            tr!("Todo pedido tenta os plugins de baixar. O Soulseek entra quando eles não têm ou falham"),
            Some(chave.into_any_element()),
            Some(a(AcaoPlugins::Primeiro(!sim))),
            v,
            cx,
        )];
        if sim {
            const QUANTOS: [usize; 4] = [1, 2, 3, 4];
            let atual = QUANTOS.iter().position(|n| *n >= q.estado.juntos).unwrap_or(3);
            let seg = self.segmentos(
                "plugin_juntos",
                &[("", "1"), ("", "2"), ("", "3"), ("", "4")],
                atual,
                56.0,
                QUANTOS.iter().map(|n| a(AcaoPlugins::Juntos(*n))).collect(),
                v,
                cx,
            );
            const LIMITES: [u64; 4] = [0, 1024, 5 * 1024, 20 * 1024];
            let atual = LIMITES.iter().position(|n| *n == q.estado.limite_kbps).unwrap_or(0);
            let limite = self.segmentos(
                "plugin_limite",
                &[("", tr!("Livre")), ("", "1 MB/s"), ("", "5 MB/s"), ("", "20 MB/s")],
                atual,
                72.0,
                LIMITES.iter().map(|n| a(AcaoPlugins::Limite(*n))).collect(),
                v,
                cx,
            );
            linhas.push(self.linha_cfg(
                "plugin_limite_l",
                "gauge",
                tr!("Velocidade máxima"),
                tr!("Vale para os plugins que aceitam um limite"),
                Some(limite.into_any_element()),
                None,
                v,
                cx,
            ));
            linhas.push(self.linha_cfg(
                "plugin_juntos_l",
                "layers-2",
                tr!("Ao mesmo tempo"),
                tr!("Quantos pedidos os plugins baixam juntos"),
                Some(seg.into_any_element()),
                None,
                v,
                cx,
            ));
        }
        linhas
    }

    fn linhas_regras(&mut self, q: &Quadro, v: &V, cx: &mut Context<Self>) -> Vec<Linha> {
        let abrir = self.botao(
            "plugin_regras",
            Some("file-pen"),
            tr!("Editar"),
            false,
            v,
            cx,
            a(AcaoPlugins::Regras),
        );
        let (icone, sub) = match &q.erro_regras {
            Some(_) => (
                "circle-alert",
                tr!("O seu arquivo de regras tem um erro e não está valendo. As do app continuam."),
            ),
            None => (
                "list-checks",
                tr!("Um arquivo de texto com o que cada serviço pode. Vale assim que você salva"),
            ),
        };
        let mut linhas = vec![self.linha_cfg(
            "plugin_regras_l",
            icone,
            tr!("Suas regras"),
            sub,
            Some(abrir.into_any_element()),
            None,
            v,
            cx,
        )];
        if let Some(e) = &q.erro_regras {
            linhas.push(Linha {
                titulo: String::new(),
                sub: e.clone(),
                el: tipo(div(), t().tipo.caption)
                    .mx(px(16.0))
                    .my(px(8.0))
                    .p(px(10.0))
                    .rounded(px(t().raio.medium))
                    .bg(hsla(com_alfa(t().tom_erro, 0.10)))
                    .text_color(crate::acesso_ui::tom(t().tom_erro))
                    .child(e.clone())
                    .into_any_element(),
            });
        }
        let abrir = self.botao(
            "plugin_bloqueio",
            Some("file-pen"),
            tr!("Editar"),
            false,
            v,
            cx,
            a(AcaoPlugins::Bloqueio),
        );
        let (icone, sub) = match &q.erro_bloqueio {
            Some(e) => (
                "circle-alert",
                trf!(
                    "Tem um erro, e até você corrigir nenhum plugin usa navegador. {e}",
                    e = e
                ),
            ),
            None => (
                "ban",
                tr!("Navegadores e programas que os plugins não podem usar. Vale assim que você salva").to_owned(),
            ),
        };
        linhas.push(self.linha_cfg(
            "plugin_bloqueio_l",
            icone,
            tr!("Lista de bloqueio"),
            &sub,
            Some(abrir.into_any_element()),
            None,
            v,
            cx,
        ));
        for r in &q.regras {
            let tom = match r.efeito {
                Efeito::Recusar => t().tom_erro,
                Efeito::Permitir => t().tom_ok,
                _ => t().tom_aviso,
            };
            let quais = if r.tipos.is_empty() {
                tr!("Todos os tipos").to_owned()
            } else {
                r.tipos.iter().map(|x| nome_do_tipo(*x)).collect::<Vec<_>>().join(", ")
            };
            let origem = if r.do_app {
                tr!("regra do app")
            } else {
                tr!("regra sua")
            };
            linhas.push(Linha {
                titulo: r.nome.clone(),
                sub: r.sites.join(" "),
                el: div()
                    .px(px(16.0))
                    .py(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(r.nome.clone()),
                    )
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.tenue())
                            .child(format!("{quais} · {origem}")),
                    )
                    .child(etiqueta(nome_do_efeito(r.efeito), tom))
                    .into_any_element(),
            });
        }
        linhas
    }

    /// Os dois campos para plugins feitos para o Flacora (`.fext`), que procuram o navegador numa pasta própria.
    pub(crate) fn dialogo_ficha_navegador(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let Situacao::Pronto(n) = self.plugins_quadro().navegador.clone() else {
            return div();
        };
        let valor = |me: &Self, i: usize, cx: &Context<Self>| {
            me.servicos
                .campos
                .get(i)
                .map(|e| e.read(cx).value().trim().to_owned())
                .unwrap_or_default()
        };
        let (env, layout) = (valor(self, 0, cx), valor(self, 1, cx));
        // a conferência ao vivo: a mesma que vale ao salvar
        let previa = match (
            engine::plugins::navegador::conferir_home_env(&env),
            engine::plugins::navegador::subpasta_home(&layout, &n.ficha.versao),
        ) {
            (Err(e), _) | (_, Err(e)) => Some((true, e)),
            (Ok(()), Ok(Some(nome))) => {
                let programa = n
                    .ficha
                    .programa()
                    .and_then(|p| std::path::Path::new(p).file_name())
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Some((
                    false,
                    trf!(
                        "O plugin vai achar o programa em {caminho}",
                        caminho = format!("…/{nome}/{programa}")
                    ),
                ))
            }
            (Ok(()), Ok(None)) if !env.is_empty() => Some((
                false,
                tr!("Sem subpasta: a variável recebe a pasta do pacote").to_owned(),
            )),
            _ => None,
        };
        let dica = |texto: &str| {
            tipo(div(), t().tipo.caption)
                .mt(px(4.0))
                .text_color(v.tenue())
                .child(texto.to_owned())
        };
        let c0 = self.campo_servico(0, v);
        let c1 = self.campo_servico(1, v);
        let arquivo = self.botao_dialogo(
            "dlg_arquivo",
            tr!("Abrir o arquivo"),
            Estilo::Secundario,
            v,
            cx,
            a(AcaoPlugins::NavegadorFichaArquivo),
        );
        let cancelar = self.botao_dialogo(
            "dlg_cancelar",
            tr!("Cancelar"),
            Estilo::Secundario,
            v,
            cx,
            Acao::Lista(crate::telas::playlists::AcaoLista::Fechar),
        );
        let salvar = self.botao_dialogo(
            "dlg_ok",
            tr!("Salvar"),
            Estilo::Primario,
            v,
            cx,
            Acao::Lista(crate::telas::playlists::AcaoLista::Confirmar),
        );
        // o erro ao vivo já diz o que falta; o de salvar (bloqueio, disco) só quando os campos estão certos
        let erro_ao_vivo = previa.as_ref().is_some_and(|(e, _)| *e);
        let gravar = if erro_ao_vivo { None } else { self.mensagem_dialogo(v) };
        div()
            .flex()
            .flex_col()
            .child(Self::cabeca_conta(
                "pencil",
                tr!("Ficha do navegador"),
                &format!("{} · {}", n.ficha.nome, n.ficha.versao),
                v,
            ))
            .child(
                tipo(div(), t().tipo.callout)
                    .mt(px(14.0))
                    .text_color(v.fraco())
                    .child(tr!("Só para plugins feitos para o Flacora (.fext) que procuram o navegador numa pasta própria. Preencha com o que o plugin pede; vazio, nada muda.")),
            )
            .child(Self::rotulo_campo(tr!("Variável da pasta (home_env)"), v))
            .child(c0)
            .child(dica(tr!(
                "O nome que o plugin lê, em maiúsculas. Só quem pede navegador recebe."
            )))
            .child(Self::rotulo_campo(tr!("Subpasta (home_layout)"), v))
            .child(c1)
            .child(dica(&trf!(
                "A pasta que o plugin procura lá dentro, um nível só; {marca} vira a versão.",
                marca = "{version}"
            )))
            .when_some(previa, |d, (erro, texto)| {
                let cor = if erro { crate::acesso_ui::tom(t().tom_erro) } else { v.fraco() };
                d.child(
                    tipo(div(), t().tipo.caption)
                        .mt(px(10.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_color(cor)
                        .child(ico(if erro { "circle-alert" } else { "folder-open" }, 14.0, cor))
                        .child(texto),
                )
            })
            .when_some(gravar, |d, e| d.child(e))
            .child(
                div()
                    .mt(px(22.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(arquivo)
                    .child(div().flex().gap(px(10.0)).child(cancelar).child(salvar)),
            )
    }
}
