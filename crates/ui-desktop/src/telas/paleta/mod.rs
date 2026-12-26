//! A paleta de comandos (Ctrl K): ações, telas e faixas numa busca só.

pub(crate) mod desenho;

use crate::app::Acao;
use crate::app::Casca;
use crate::app::Tela;
use crate::registro_ui::Ouvir as _;
use crate::render::ModoTema;
use crate::sessao::Sessao;
use crate::sons::Som;
use core_audio::fila::Repetir;
use core_audio::player::Estado;
use core_library::colecao::ColunaFaixa;
pub use core_model::texto::dobrar;
use gpui_kit::AppContext;
use gpui_kit::Entity;
use gpui_kit::Subscription;
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::input::InputState;
use gpui_kit::{Context, Window};

/// O estado da paleta de comandos.
pub struct PaletaUi {
    pub aberta: bool,
    pub campo: Entity<InputState>,
    pub _assinatura: Subscription,
    pub itens: Vec<ItemPaleta>,
    pub sel: usize,
    /// os últimos comandos escolhidos na paleta (a chave de cada um), o mais recente primeiro
    pub recentes: Vec<String>,
}

impl PaletaUi {
    pub fn novo(sessao: &Sessao, window: &mut Window, cx: &mut Context<Casca>) -> Self {
        let paleta = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Buscar ações, telas e faixas…")));
        let assinatura = cx.escuta_texto(
            "paleta",
            &paleta,
            window,
            |this: &mut Casca, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.atualizar_paleta(cx);
                    cx.notify();
                }
            },
        );
        Self {
            aberta: false,
            campo: paleta,
            _assinatura: assinatura,
            itens: Vec::new(),
            sel: 0,
            recentes: sessao.paleta_recentes.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ItemPaleta {
    pub secao: &'static str,
    pub icone: &'static str,
    pub titulo: String,
    pub detalhe: String,
    pub atalho: Option<&'static str>,
    pub acao: Acao,
}

/// Todas as letras da consulta aparecem na ordem (busca aproximada da paleta). Devolve uma nota:
/// menor é melhor (começo de palavra e letras juntas pesam).
/// Ordem de uma faixa achada pela busca: 0 título igual, 1 começa com, 2 uma palavra começa com, 3 o resto.
pub fn ordem_do_titulo(consulta: &str, titulo: &str) -> u8 {
    let (q, t) = (dobrar(consulta), dobrar(titulo));
    if t == q {
        0
    } else if t.starts_with(&q) {
        1
    } else if t.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&q)) {
        2
    } else {
        3
    }
}

pub fn casar(consulta: &str, alvo: &str) -> Option<usize> {
    let alvo = dobrar(alvo);
    let mut nota = 0;
    let mut pos = 0;
    let bytes: Vec<char> = alvo.chars().collect();
    for c in dobrar(consulta).chars().filter(|c| !c.is_whitespace()) {
        let achou = bytes[pos..].iter().position(|x| *x == c)?;
        nota += achou;
        pos += achou + 1;
    }
    Some(nota)
}

/// A chave de um comando da paleta para os recentes: a ação, não o rótulo (que muda com o
/// estado, "Tocar"/"Pausar", e com o idioma).
fn chave_paleta(a: &Acao) -> String {
    format!("{a:?}")
}

/// Põe a chave no começo dos recentes, sem repetir, e guarda só os 5 últimos.
fn lembrar_recente(recentes: &mut Vec<String>, chave: String) {
    recentes.retain(|c| *c != chave);
    recentes.insert(0, chave);
    recentes.truncate(5);
}

impl Casca {
    pub fn abrir_paleta(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.paleta.aberta = true;
        // vindo de um filtro sem resultado, a busca já começa com o que foi digitado
        let q = if self.tela.e_colecao() {
            self.filtro_de(self.tela)
        } else {
            String::new()
        };
        self.paleta.campo.update(cx, |s, cx| {
            s.set_value(q, window, cx);
            s.focus(window, cx);
        });
        self.paleta.sel = 0;
        self.atualizar_paleta(cx);
        self.alvo("paleta", "smooth", 1.0);
        self.alvo("paleta_sel", "snappy", 0.0);
    }

    pub fn acoes(&self) -> Vec<ItemPaleta> {
        let mut v = Vec::new();
        let tocando = self.inst.estado == Estado::Tocando;
        v.push(ItemPaleta {
            secao: tr!("Tocar"),
            icone: if tocando { "pause" } else { "play" },
            titulo: if tocando {
                tr!("Pausar").into()
            } else {
                tr!("Tocar").into()
            },
            detalhe: String::new(),
            atalho: Some(tr!("Espaço")),
            acao: Acao::TocarPausar,
        });
        v.push(ItemPaleta {
            secao: tr!("Tocar"),
            icone: "skip-forward",
            titulo: tr!("Próxima faixa").into(),
            detalhe: String::new(),
            atalho: Some(tr!("Ctrl →")),
            acao: Acao::Proxima,
        });
        v.push(ItemPaleta {
            secao: tr!("Tocar"),
            icone: "skip-back",
            titulo: tr!("Faixa anterior").into(),
            detalhe: String::new(),
            atalho: Some(tr!("Ctrl ←")),
            acao: Acao::Anterior,
        });
        v.push(ItemPaleta {
            secao: tr!("Tocar"),
            icone: "shuffle",
            titulo: tr!("Tocar a coleção no aleatório").into(),
            detalhe: trf!("{a0} faixas", a0 = self.contagens.faixas),
            atalho: None,
            acao: Acao::TocarTudo,
        });
        v.push(ItemPaleta {
            secao: tr!("Tocar"),
            icone: "shuffle",
            titulo: if self.inst.aleatorio {
                tr!("Desligar o aleatório").into()
            } else {
                tr!("Ligar o aleatório").into()
            },
            detalhe: String::new(),
            atalho: Some(tr!("Ctrl S")),
            acao: Acao::AlternarAleatorio,
        });
        v.push(ItemPaleta {
            secao: tr!("Tocar"),
            icone: "repeat",
            titulo: tr!("Mudar a repetição").into(),
            detalhe: match self.inst.repetir {
                Repetir::Desligado => tr!("agora: desligada").into(),
                Repetir::Tudo => tr!("agora: a fila toda").into(),
                Repetir::Uma => tr!("agora: uma faixa").into(),
            },
            atalho: Some(tr!("Ctrl R")),
            acao: Acao::CiclarRepetir,
        });
        {
            use crate::telas::playlists::AcaoLista as L;
            let pasta = self.pasta_da_selecao();
            let mut p = |icone, titulo: &str, detalhe: String, acao| {
                v.push(ItemPaleta {
                    secao: tr!("Playlists"),
                    icone,
                    titulo: titulo.into(),
                    detalhe,
                    atalho: None,
                    acao: Acao::Lista(acao),
                })
            };
            p(
                "list-plus",
                tr!("Nova playlist"),
                String::new(),
                L::NovaPlaylist {
                    pasta,
                    caminhos: Vec::new(),
                },
            );
            p(
                "sparkles",
                tr!("Nova lista inteligente"),
                tr!("regras que se atualizam sozinhas").into(),
                L::NovaInteligente { pasta, modelo: None },
            );
            p(
                "folder-plus",
                tr!("Nova pasta de playlists"),
                String::new(),
                L::NovaPasta { pai: None },
            );
            p(
                "download",
                tr!("Importar playlist"),
                tr!("M3U8, XSPF, CSV, JSON, TXT").into(),
                L::Importar,
            );
            p(
                "upload",
                tr!("Fazer backup das estrelas e do “amei”"),
                tr!("salva um JSON").into(),
                L::ExportarAvaliacoes,
            );
            p(
                "download",
                tr!("Restaurar backup das estrelas e do “amei”"),
                String::new(),
                L::ImportarAvaliacoes,
            );
            let mut pls: Vec<_> = self.listas.playlists.iter().collect();
            pls.sort_by_key(|x| dobrar(&x.nome));
            for pl in pls {
                let n = self.listas.total(pl);
                v.push(ItemPaleta {
                    secao: tr!("Playlists"),
                    icone: if pl.regras.is_empty() { "list-music" } else { "sparkles" },
                    titulo: pl.nome.clone(),
                    detalhe: crate::telas::playlists::plural_faixas(n),
                    atalho: None,
                    acao: Acao::Lista(L::Selecionar(pl.id)),
                });
            }
        }
        {
            use crate::telas::servicos::{AcaoServico as S, Opcao};
            let c = self.motor.config();
            let cred_lfm = c.lastfm.ligado && !c.lastfm.usuario.is_empty();
            let cred_lb = c.listenbrainz.ligado && !c.listenbrainz.usuario.is_empty();
            let mut p = |icone, titulo: String, detalhe: String, acao| {
                v.push(ItemPaleta {
                    secao: tr!("Serviços"),
                    icone,
                    titulo,
                    detalhe,
                    atalho: None,
                    acao: Acao::Servico(acao),
                })
            };
            p(
                "plug",
                tr!("Serviços e integração").into(),
                tr!("Last.fm, ListenBrainz, Discord, downloads, Windows").into(),
                S::Painel,
            );
            if cred_lfm {
                p(
                    "log-out",
                    tr!("Sair do Last.fm").into(),
                    c.lastfm.usuario.clone(),
                    S::Desconectar("lastfm"),
                );
            } else {
                p(
                    "radio",
                    tr!("Conectar ao Last.fm").into(),
                    tr!("scrobbling e “amei”").into(),
                    S::Conectar("lastfm"),
                );
            }
            if cred_lb {
                p(
                    "log-out",
                    tr!("Sair do ListenBrainz").into(),
                    c.listenbrainz.usuario.clone(),
                    S::Desconectar("listenbrainz"),
                );
            } else {
                p(
                    "headphones",
                    tr!("Conectar ao ListenBrainz").into(),
                    tr!("scrobbling aberto").into(),
                    S::Conectar("listenbrainz"),
                );
            }
            p(
                "message-circle",
                if c.discord.ligado {
                    tr!("Discord: parar de mostrar").into()
                } else {
                    tr!("Discord: mostrar o que está tocando").into()
                },
                String::new(),
                if c.discord.ligado {
                    S::Desconectar("discord")
                } else {
                    S::Conectar("discord")
                },
            );
            let liga = |b: bool| if b { tr!("Desligar") } else { tr!("Ligar") };
            p(
                "text-quote",
                trf!("{a0} o download de letras", a0 = liga(c.servicos.baixar_letras)),
                tr!("LRCLIB").into(),
                S::Alternar(Opcao::Letras),
            );
            p(
                "image",
                trf!(
                    "{a0} fotos e resumos de artistas",
                    a0 = liga(c.servicos.imagens_de_artistas)
                ),
                tr!("Wikipédia e Wikimedia Commons").into(),
                S::Alternar(Opcao::Artistas),
            );
            p(
                "app-window",
                trf!(
                    "{a0} o ícone na área de notificação",
                    a0 = liga(c.sistema.icone_na_bandeja)
                ),
                String::new(),
                S::Alternar(Opcao::Icone),
            );
        }
        v.push(ItemPaleta {
            secao: tr!("Ir para"),
            icone: "keyboard",
            titulo: tr!("Atalhos do teclado").into(),
            detalhe: String::new(),
            atalho: Some(tr!("Ctrl /")),
            acao: Acao::Lista(crate::telas::playlists::AcaoLista::VerAtalhos),
        });
        for tl in Tela::TODAS {
            v.push(ItemPaleta {
                secao: tr!("Ir para"),
                icone: tl.icone(),
                titulo: tl.nome().into(),
                detalhe: String::new(),
                atalho: Some(tl.atalho()),
                acao: Acao::Ir(tl),
            });
        }
        for m in ModoTema::TODOS {
            v.push(ItemPaleta {
                secao: tr!("Aparência"),
                icone: match m {
                    ModoTema::Claro => "sun",
                    ModoTema::Sistema => "contrast",
                    _ => "moon",
                },
                titulo: trf!("Tema: {a0}", a0 = m.nome()),
                detalhe: if m == self.aparencia.modo_tema {
                    tr!("em uso").into()
                } else {
                    String::new()
                },
                atalho: None,
                acao: Acao::Tema(m),
            });
        }
        let liga = |b: bool| if b { "ligado" } else { "desligado" };
        v.push(ItemPaleta {
            secao: tr!("Aparência"),
            icone: "palette",
            titulo: tr!("Cor da capa no app").into(),
            detalhe: liga(self.aparencia.cor_da_capa).into(),
            atalho: None,
            acao: Acao::AlternarCorDaCapa,
        });
        v.push(ItemPaleta {
            secao: tr!("Aparência"),
            icone: "sparkles",
            titulo: tr!("Reduzir movimento").into(),
            detalhe: liga(self.aparencia.reduzido).into(),
            atalho: None,
            acao: Acao::AlternarMovimento,
        });
        v.push(ItemPaleta {
            secao: tr!("Aparência"),
            icone: if self.sons_ligados { "bell" } else { "bell-off" },
            titulo: tr!("Sons da interface").into(),
            detalhe: liga(self.sons_ligados).into(),
            atalho: None,
            acao: Acao::AlternarSons,
        });
        v.push(ItemPaleta {
            secao: tr!("Saída de áudio"),
            icone: "shield-check",
            titulo: tr!("Modo exclusivo (bit-perfect)").into(),
            detalhe: liga(self.inst.exclusivo).into(),
            atalho: None,
            acao: Acao::AlternarExclusivo,
        });
        v.push(ItemPaleta {
            secao: tr!("Saída de áudio"),
            icone: "audio-waveform",
            titulo: tr!("Manter a taxa entre faixas").into(),
            detalhe: liga(self.inst.manter_taxa).into(),
            atalho: None,
            acao: Acao::AlternarManterTaxa,
        });
        for s in Som::TODOS {
            v.push(ItemPaleta {
                secao: tr!("Sons"),
                icone: "bell",
                titulo: trf!("Ouvir o som “{a0}”", a0 = s.nome()),
                detalhe: String::new(),
                atalho: None,
                acao: Acao::TestarSom(s),
            });
        }
        v
    }

    pub fn atualizar_paleta(&mut self, cx: &mut Context<Self>) {
        let q = self.paleta.campo.read(cx).value().to_string();
        let q = q.trim();
        let mut v: Vec<(usize, ItemPaleta)> = self
            .acoes()
            .into_iter()
            .filter_map(|it| {
                if q.is_empty() {
                    return Some((0, it));
                }
                let alvo = format!("{} {}", it.titulo, it.secao);
                casar(q, &alvo).map(|n| (n, it))
            })
            .collect();
        if !q.is_empty() {
            v.sort_by_key(|(n, _)| *n);
            v.truncate(8);
        } else {
            // sem nada digitado: os usados por último em cima, numa seção "Recentes"
            let mut recentes: Vec<(usize, ItemPaleta)> = Vec::new();
            for chave in &self.paleta.recentes {
                if let Some(i) = v.iter().position(|(_, it)| chave_paleta(&it.acao) == *chave) {
                    let (_, mut it) = v.remove(i);
                    it.secao = tr!("Recentes");
                    recentes.push((0, it));
                }
            }
            recentes.extend(v);
            v = recentes;
            v.truncate(9);
        }
        let mut itens: Vec<ItemPaleta> = v.into_iter().map(|x| x.1).collect();
        if q.chars().count() >= 2
            && let Ok(achados) = self.motor.buscar(q, 30)
        {
            // o FTS acha; a ordem vem do título: igual, começa com, contém palavra, o resto
            let mut achados = achados;
            achados.sort_by_key(|a| ordem_do_titulo(q, &a.titulo));
            let ja: std::collections::HashSet<i64> = achados.iter().map(|a| a.id).collect();
            for a in achados {
                let artistas = core_library::delimitado::de_delimitado(&a.artistas).join(", ");
                let detalhe = [artistas.as_str(), a.album.as_str()]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(" · ");
                itens.push(ItemPaleta {
                    secao: tr!("Faixas"),
                    icone: "list-music",
                    titulo: if a.titulo.is_empty() {
                        a.caminho.rsplit(['/', '\\']).next().unwrap_or("").to_owned()
                    } else {
                        a.titulo
                    },
                    detalhe,
                    atalho: None,
                    acao: Acao::TocarFaixa(a.id),
                });
            }
            // depois, as que só a busca aproximada acha (um erro de digitação, ou da própria tag)
            if let Some(col) = self.colecao.clone()
                && col.busca_aproximada
            {
                let mut extras: Vec<usize> = col
                    .faixas_em(ColunaFaixa::Titulo, false, q)
                    .into_iter()
                    .filter(|&i| !ja.contains(&col.faixas[i].id))
                    .collect();
                extras.sort_by_key(|&i| ordem_do_titulo(q, &col.faixas[i].titulo));
                let vagas = 30usize.saturating_sub(ja.len());
                for i in extras.into_iter().take(vagas) {
                    let f = &col.faixas[i];
                    let detalhe = [f.artistas.join(", "), f.album.clone()]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ");
                    itens.push(ItemPaleta {
                        secao: tr!("Faixas"),
                        icone: "list-music",
                        titulo: if f.titulo.is_empty() {
                            f.caminho.rsplit(['/', '\\']).next().unwrap_or("").to_owned()
                        } else {
                            f.titulo.clone()
                        },
                        detalhe,
                        atalho: None,
                        acao: Acao::TocarFaixa(f.id),
                    });
                }
            }
        }
        self.paleta.itens = itens;
        self.paleta.sel = self.paleta.sel.min(self.paleta.itens.len().saturating_sub(1));
        let s = self.paleta.sel as f32;
        self.alvo("paleta_sel", "snappy", s);
    }

    pub fn mover_sel(&mut self, d: isize) {
        let n = self.paleta.itens.len();
        if n == 0 {
            return;
        }
        self.paleta.sel = (self.paleta.sel as isize + d).rem_euclid(n as isize) as usize;
        let s = self.paleta.sel as f32;
        self.alvo("paleta_sel", "snappy", s);
    }

    pub fn confirmar_paleta(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(it) = self.paleta.itens.get(self.paleta.sel).cloned() {
            // as faixas achadas pela busca não entram nos recentes: só comandos e lugares
            if !matches!(it.acao, Acao::TocarFaixa(_)) {
                lembrar_recente(&mut self.paleta.recentes, chave_paleta(&it.acao));
                self.sessao_mudou = true;
            }
            self.fechar_paleta_com(window, cx);
            self.executar(&it.acao, window, cx);
        }
    }

    pub fn fechar_paleta_com(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.paleta.aberta = false;
        self.alvo("paleta", "smooth", 0.0);
        window.focus(&self.foco, cx);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn recentes_da_paleta_sem_repetir_e_no_maximo_cinco() {
        let mut r = Vec::new();
        for c in ["a", "b", "c", "a", "d", "e", "f"] {
            super::lembrar_recente(&mut r, c.into());
        }
        assert_eq!(r, ["f", "e", "d", "a", "c"]);
        assert_eq!(super::chave_paleta(&super::Acao::Ir(super::Tela::Config)), "Ir(Config)");
    }

    #[test]
    fn busca_ordena_pelo_titulo() {
        let mut v = vec![
            "Weird Fishes/Arpeggi",
            "Alone Together",
            "Pegasus",
            "Peg",
            "The Peg Leg",
        ];
        v.sort_by_key(|t| ordem_do_titulo("peg", t));
        assert_eq!(
            v,
            [
                "Peg",
                "Pegasus",
                "The Peg Leg",
                "Weird Fishes/Arpeggi",
                "Alone Together"
            ]
        );
        assert_eq!(ordem_do_titulo("pego", "Pêgo"), 0, "sem acento");
    }

    #[test]
    fn busca_aproximada_da_paleta() {
        assert!(casar("cfg", "Configurações").is_some());
        assert!(casar("tocando", "Tocando agora").is_some());
        assert!(casar("xyz", "Tocando agora").is_none());
        assert!(casar("generos", "Gêneros").is_some(), "sem acento");
        assert!(casar("alb", "Álbuns").unwrap() < casar("alb", "Tocar a coleção no aleatório").unwrap_or(99));
    }
}
