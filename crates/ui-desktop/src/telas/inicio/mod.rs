//! O Início personalizável da R7.4: pílulas de filtro, seções em carrossel, e o modo "Personalizar"
//! (subir, descer, esconder, tirar e adicionar seções da biblioteca). A ordem e o que está escondido
//! ficam na configuração (`interface.inicio_ordem`, `interface.inicio_ocultas`).

pub(crate) mod desenho;

use gpui_kit::{Context, ScrollHandle, Window, point, px};
use std::collections::HashMap;
use std::rc::Rc;

use crate::app::{Acao, Casca};
use crate::dialogos::ItemSuspenso;

/// O estado da página Início.
pub struct InicioUi {
    /// prateleiras da página Início (refeitas quando a coleção muda ou vira o dia)
    pub prateleiras: Option<Rc<crate::render::Prateleiras>>,
    /// R7.4: Início (modo personalizar, pílula ativa, carrosséis) e o último clique (para menus)
    pub editando: bool,
    pub filtro: &'static str,
    pub rolagens: HashMap<String, ScrollHandle>,
    pub rolagem: ScrollHandle,
}

impl InicioUi {
    pub fn novo() -> Self {
        Self {
            prateleiras: None,
            editando: false,
            filtro: "tudo",
            rolagens: HashMap::new(),
            rolagem: ScrollHandle::new(),
        }
    }
}

/// A ordem padrão das seções fixas.
pub const PADRAO: [&str; 10] = [
    "continuar",
    "recentes",
    "albuns_ouvidos",
    "playlists",
    "artistas",
    "genero",
    "chegaram",
    "mais_tocados",
    "redescobrir",
    "numeros",
];

/// (chave, nome, ícone) das pílulas.
pub const FILTROS: [(&str, &str, &str); 5] = [
    ("tudo", tr_chave!("Tudo"), ""),
    ("albuns", tr_chave!("Álbuns"), "disc-3"),
    ("artistas", tr_chave!("Artistas"), "user-round"),
    ("playlists", tr_chave!("Playlists"), "list-music"),
    // a lista de faixas da biblioteca, com os filtros dela, no lugar das prateleiras
    ("faixas", tr_chave!("Faixas"), "music"),
];

/// A seção aparece com este filtro?
pub fn filtro_aceita(filtro: &str, chave: &str) -> bool {
    match filtro {
        "albuns" => {
            matches!(
                chave,
                "albuns_ouvidos" | "genero" | "chegaram" | "mais_tocados" | "redescobrir"
            ) || chave.starts_with("ge:")
                || chave.starts_with("ar:")
        }
        "artistas" => chave == "artistas" || chave.starts_with("ar:"),
        "playlists" => chave == "playlists" || chave.starts_with("pl:"),
        "faixas" => false,
        _ => true,
    }
}

/// A ordem guardada completada com as seções padrão que faltam (no lugar delas na ordem padrão).
pub fn ordem_completa(guardada: &[String]) -> Vec<String> {
    let mut o: Vec<String> = guardada.to_vec();
    for (i, k) in PADRAO.iter().enumerate() {
        if !o.iter().any(|x| x == k) {
            // entra depois da seção padrão anterior que já está na lista
            let depois = PADRAO[..i].iter().rev().find_map(|a| o.iter().position(|x| x == a));
            o.insert(depois.map_or(0, |p| p + 1), (*k).to_owned());
        }
    }
    o
}

/// Move `chave` `passo` posições (negativo sobe).
pub fn mover(ordem: &mut Vec<String>, chave: &str, passo: i32) {
    let Some(i) = ordem.iter().position(|x| x == chave) else {
        return;
    };
    let j = (i as i64 + i64::from(passo)).clamp(0, ordem.len() as i64 - 1) as usize;
    let k = ordem.remove(i);
    ordem.insert(j, k);
}

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoInicio {
    Filtro(&'static str),
    /// Entra ou sai do modo "Personalizar".
    Editar,
    Mover(String, i32),
    /// Esconde ou mostra.
    Alternar(String),
    /// Tira uma seção vinda da biblioteca.
    Tirar(String),
    /// Põe uma seção no topo.
    Fixar(String),
    Adicionar(String),
    /// Rola o carrossel uma página para um lado.
    Rolar(String, i32),
    MenuSecao(String),
    MenuAdicionar,
}

impl Casca {
    pub fn ultimo_mouse(&self) -> (f32, f32) {
        self.mouse
    }

    pub fn ordem_inicio(&self) -> Vec<String> {
        ordem_completa(&self.motor.config().interface.inicio_ordem)
    }

    pub fn rolagem_inicio(&mut self, chave: &str) -> ScrollHandle {
        self.inicio.rolagens.entry(chave.to_owned()).or_default().clone()
    }

    fn mudar_ordem(&mut self, f: impl FnOnce(&mut Vec<String>)) {
        let mut o = self.ordem_inicio();
        f(&mut o);
        let _ = self.motor.mudar_config(|c| c.interface.inicio_ordem = o);
    }

    pub fn executar_inicio(&mut self, a: &AcaoInicio, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoInicio::Filtro(f) => {
                self.inicio.filtro = f;
                // o campo de filtro passa a editar o texto da lista certa
                self.sincronizar_filtro(window, cx);
            }
            AcaoInicio::Editar => {
                self.inicio.editando = !self.inicio.editando;
                self.inicio.filtro = "tudo";
                self.inicio.rolagem.set_offset(point(px(0.0), px(0.0)));
            }
            AcaoInicio::Mover(k, p) => self.mudar_ordem(|o| mover(o, k, *p)),
            AcaoInicio::Fixar(k) => self.mudar_ordem(|o| mover(o, k, -(o.len() as i32))),
            AcaoInicio::Alternar(k) => {
                let k = k.clone();
                let _ = self.motor.mudar_config(|c| {
                    let o = &mut c.interface.inicio_ocultas;
                    if let Some(i) = o.iter().position(|x| *x == k) {
                        o.remove(i);
                    } else {
                        o.push(k);
                    }
                });
            }
            AcaoInicio::Tirar(k) => {
                let k2 = k.clone();
                self.mudar_ordem(|o| o.retain(|x| *x != k2));
                let k = k.clone();
                let _ = self
                    .motor
                    .mudar_config(|c| c.interface.inicio_ocultas.retain(|x| *x != k));
            }
            AcaoInicio::Adicionar(k) => {
                let k = k.clone();
                if !self.ordem_inicio().contains(&k) {
                    // entra logo depois do "continuar", onde se vê
                    self.mudar_ordem(|o| o.insert(1.min(o.len()), k));
                }
                self.avisar(tr!("Seção adicionada ao Início"), false);
            }
            AcaoInicio::Rolar(k, lado) => {
                let alca = self.rolagem_inicio(k);
                let largura = f32::from(alca.bounds().size.width).max(300.0);
                let atual = f32::from(alca.offset().x);
                let max = f32::from(alca.max_offset().x);
                // offset é negativo para a direita
                let novo = (atual - *lado as f32 * largura * 0.8).clamp(-max, 0.0);
                alca.set_offset(point(px(novo), alca.offset().y));
            }
            AcaoInicio::MenuSecao(k) => {
                let oculta = self.motor.config().interface.inicio_ocultas.contains(k);
                let mut itens = vec![
                    ItemSuspenso::novo("pin", tr!("Pôr no topo"), Acao::Inicio(AcaoInicio::Fixar(k.clone()))),
                    ItemSuspenso::novo(
                        if oculta { "eye" } else { "eye-off" },
                        if oculta {
                            tr!("Mostrar")
                        } else {
                            tr!("Esconder do Início")
                        },
                        Acao::Inicio(AcaoInicio::Alternar(k.clone())),
                    ),
                    ItemSuspenso::novo(
                        "sliders-horizontal",
                        tr!("Personalizar o Início"),
                        Acao::Inicio(AcaoInicio::Editar),
                    ),
                ];
                if k.contains(':') {
                    itens.push(ItemSuspenso::novo(
                        "x",
                        tr!("Tirar do Início"),
                        Acao::Inicio(AcaoInicio::Tirar(k.clone())),
                    ));
                }
                let (x, y) = self.ultimo_mouse();
                self.abrir_suspenso(itens, x - 220.0, y + 12.0, 230.0);
            }
            AcaoInicio::MenuAdicionar => {
                let mut itens = Vec::new();
                let ordem = self.ordem_inicio();
                for p in self.listas.playlists.iter().take(12) {
                    let k = format!("pl:{}", p.id);
                    if !ordem.contains(&k) {
                        let mut it =
                            ItemSuspenso::novo("list-music", p.nome.clone(), Acao::Inicio(AcaoInicio::Adicionar(k)));
                        if itens.is_empty() {
                            it.secao = Some(tr!("Playlists"));
                        }
                        itens.push(it);
                    }
                }
                if let Some(c) = &self.colecao {
                    let mut generos: Vec<_> = c.generos.iter().filter(|g| !g.nome.trim().is_empty()).collect();
                    generos.sort_by_key(|g| std::cmp::Reverse(g.albuns.len()));
                    let mut primeiro = true;
                    for g in generos.into_iter().take(10) {
                        let k = format!("ge:{}", g.nome);
                        if !ordem.contains(&k) {
                            let mut it =
                                ItemSuspenso::novo("tag", g.nome.clone(), Acao::Inicio(AcaoInicio::Adicionar(k)));
                            if std::mem::take(&mut primeiro) {
                                it.secao = Some(tr!("Gêneros"));
                            }
                            itens.push(it);
                        }
                    }
                    let mut por: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
                    for a in &c.albuns {
                        if !a.artista.trim().is_empty() {
                            *por.entry(a.artista.as_str()).or_default() += 1;
                        }
                    }
                    let mut ar: Vec<_> = por.into_iter().collect();
                    ar.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
                    let mut primeiro = true;
                    for (nome, _) in ar.into_iter().take(10) {
                        let k = format!("ar:{nome}");
                        if !ordem.contains(&k) {
                            let mut it = ItemSuspenso::novo(
                                "user-round",
                                nome.to_owned(),
                                Acao::Inicio(AcaoInicio::Adicionar(k)),
                            );
                            if std::mem::take(&mut primeiro) {
                                it.secao = Some(tr!("Artistas"));
                            }
                            itens.push(it);
                        }
                    }
                }
                if itens.is_empty() {
                    self.avisar(tr!("Tudo da biblioteca já está no Início"), false);
                } else {
                    let (x, y) = self.ultimo_mouse();
                    let alto = (itens.len() as f32 * 36.0 + 60.0).min(520.0);
                    let topo = f32::from(window.viewport_size().height) - alto - 110.0;
                    self.abrir_suspenso(itens, x, y.min(topo).max(60.0), 280.0);
                }
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ordem_completa_e_mover() {
        let o = ordem_completa(&[]);
        assert_eq!(o.len(), PADRAO.len());
        // guardada com uma seção da biblioteca e sem algumas padrão
        let g = vec!["redescobrir".to_owned(), "pl:3".to_owned(), "continuar".to_owned()];
        let o = ordem_completa(&g);
        assert_eq!(o.len(), PADRAO.len() + 1);
        assert_eq!(o[0], "redescobrir");
        assert!(o.iter().position(|x| x == "numeros").unwrap() > 0);
        let mut m = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        mover(&mut m, "c", -1);
        assert_eq!(m, ["a", "c", "b"]);
        mover(&mut m, "a", -5);
        assert_eq!(m, ["a", "c", "b"]);
        mover(&mut m, "a", 9);
        assert_eq!(m, ["c", "b", "a"]);
        assert!(filtro_aceita("albuns", "ge:Rock") && !filtro_aceita("albuns", "pl:1"));
        assert!(filtro_aceita("playlists", "pl:1") && filtro_aceita("tudo", "x"));
    }
}
