//! Pastas e nomes do que chega: o modelo da pessoa, com a prévia nas músicas dela, e a faxina das capas
//! guardadas que nenhuma música usa mais.

pub(crate) mod desenho;

use crate::dialogos::Recado;
use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::path::Path;

use core_library::colecao::Faixa;
use core_pipeline::nomes::{self, Tags};
use gpui_kit::component::input::InputState;
use gpui_kit::{Context, Entity, Subscription, Window};

use crate::app::Casca;
use crate::dialogos::Dialogo;

/// (nome, modelo)
pub const MODELOS: [(&str, &str); 4] = [
    (tr_chave!("Como chegou"), ""),
    (
        tr_chave!("Artista e álbum"),
        "{albumartist}/{album}/{track:02d} {title}",
    ),
    (
        tr_chave!("Com o ano"),
        "{albumartist}/({year}) {album}/{track:02d} {title}",
    ),
    (tr_chave!("Só o nome do arquivo"), "{track:02d} {title}"),
];

/// (nome, o que entra no modelo)
const PARTES: [(&str, &str); 9] = [
    (tr_chave!("Artista"), "{artist}"),
    (tr_chave!("Artista do álbum"), "{albumartist}"),
    (tr_chave!("Álbum"), "{album}"),
    (tr_chave!("Título"), "{title}"),
    (tr_chave!("Número da faixa"), "{track:02d}"),
    (tr_chave!("Disco"), "{disc}"),
    (tr_chave!("Ano"), "{year}"),
    (tr_chave!("Gênero"), "{genre}"),
    (tr_chave!("Outra pasta"), "/"),
];

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoNomes {
    Abrir,
    Modelo(&'static str),
    Parte(&'static str),
    /// Apaga as capas guardadas que nenhuma música usa.
    LimparCapas,
}

#[derive(Default)]
pub struct NomesUi {
    pub campo: Option<(Entity<InputState>, Subscription)>,
    /// (tudo, o que sobra), em bytes; medido ao abrir as configurações
    pub capas: Option<(u64, u64)>,
    medindo: bool,
}

/// Uma linha da prévia.
#[derive(Debug, PartialEq)]
pub struct Previa {
    pub pastas: Vec<String>,
    pub nome: String,
}

fn tags(f: &Faixa) -> Tags {
    let num = |n: u32| if n == 0 { String::new() } else { n.to_string() };
    Tags {
        artista: f.artistas.join(", "),
        artista_album: f.artistas_album.join(", "),
        titulo: f.titulo_ou_arquivo().to_owned(),
        album: f.album.clone(),
        data: num(f.ano),
        faixa: num(f.numero),
        disco: num(f.disco),
        genero: f.generos.join(", "),
    }
}

/// Sem o título nem o número, todas as músicas de um disco teriam o mesmo nome.
pub fn problema(modelo: &str) -> Option<&'static str> {
    let ultimo = modelo.rsplit(['/', '\\']).next().unwrap_or("");
    if modelo.trim().is_empty() {
        None
    } else if nomes::alvo(Path::new("x.flac"), modelo, &Tags::default(), None).is_none() {
        Some(tr!("Este modelo tem uma parte que o app não conhece"))
    } else if !ultimo.contains("{title") && !ultimo.contains("{track") {
        Some(tr!("O nome do arquivo precisa do título ou do número da faixa"))
    } else {
        None
    }
}

/// Como ficam até quatro músicas da coleção, de discos diferentes.
pub fn previa(modelo: &str, faixas: &[Faixa]) -> Vec<Previa> {
    let raiz = Path::new("colecao");
    let mut vistos = std::collections::HashSet::new();
    faixas
        .iter()
        .filter(|f| f.copia_de.is_none() && !f.album.trim().is_empty() && f.numero > 0)
        .filter(|f| vistos.insert(f.album_idx))
        .take(4)
        .filter_map(|f| {
            let onde = Path::new(&f.caminho);
            let novo = if modelo.trim().is_empty() {
                onde.to_path_buf()
            } else {
                nomes::alvo(onde, modelo, &tags(f), Some(raiz))?
            };
            let dentro = novo.strip_prefix(raiz);
            let partes: Vec<String> = match dentro {
                Ok(p) => p.iter().map(|x| x.to_string_lossy().into_owned()).collect(),
                // só o nome muda: basta a pasta em que ela já está
                Err(_) => {
                    let mut v: Vec<String> = novo.iter().map(|x| x.to_string_lossy().into_owned()).collect();
                    v.split_off(v.len().saturating_sub(2))
                }
            };
            let (nome, pastas) = partes.split_last()?;
            Some(Previa {
                pastas: pastas.to_vec(),
                nome: nome.clone(),
            })
        })
        .collect()
}

impl Casca {
    fn modelo_digitado(&self, cx: &gpui_kit::App) -> String {
        self.nomes_ui
            .campo
            .as_ref()
            .map(|(e, _)| e.read(cx).value().trim().to_owned())
            .unwrap_or_default()
    }

    pub fn executar_nomes(&mut self, a: &AcaoNomes, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoNomes::Abrir => {
                let atual = self.motor.config().esteira.padrao_nomes.clone();
                let c = self.campo_de_valor(&atual, window, cx);
                c.0.update(cx, |s, cx| {
                    s.set_placeholder(tr!("Como chegou"), window, cx);
                });
                self.nomes_ui.campo = Some(c);
                self.abrir_dialogo_simples(Dialogo::Nomes);
            }
            AcaoNomes::Modelo(m) => self.escrever_modelo((*m).to_owned(), window, cx),
            AcaoNomes::Parte(p) => {
                let mut m = self.modelo_digitado(cx);
                // entre duas partes vai um espaço; a barra de pasta não quer nenhum
                if !m.is_empty() && !m.ends_with('/') && *p != "/" {
                    m.push(' ');
                }
                m.push_str(p);
                self.escrever_modelo(m, window, cx);
            }
            AcaoNomes::LimparCapas => self.limpar_capas(cx),
        }
        cx.notify();
    }

    fn escrever_modelo(&mut self, m: String, window: &mut Window, cx: &mut Context<Self>) {
        self.dialogos.recado = None;
        if let Some((e, _)) = &self.nomes_ui.campo {
            e.update(cx, |s, cx| s.set_value(m, window, cx));
        }
    }

    pub fn nomes_confirmar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let m = self.modelo_digitado(cx);
        if let Some(p) = problema(&m) {
            self.dialogos.recado = Some(Recado::Erro(p.into()));
            cx.notify();
            return;
        }
        if let Err(e) = self.motor.mudar_config(|c| c.esteira.padrao_nomes = m) {
            self.dialogos.recado = Some(Recado::Erro(trf!("Não deu para gravar: {e}", e = e)));
            cx.notify();
            return;
        }
        self.esteira_aplicar(Ok(()));
        self.fechar_dialogo(window, cx);
    }

    /// Mede as capas guardadas, uma vez por visita às configurações.
    fn medir_capas(&mut self, cx: &mut Context<Self>) {
        if self.nomes_ui.capas.is_some() || self.nomes_ui.medindo {
            return;
        }
        self.nomes_ui.medindo = true;
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move { motor.capas_guardadas(false) })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.nomes_ui.medindo = false;
                me.nomes_ui.capas = Some(r.unwrap_or_default());
                cx.notify();
            });
        })
        .detach();
    }

    fn limpar_capas(&mut self, cx: &mut Context<Self>) {
        if self.nomes_ui.medindo {
            return;
        }
        self.nomes_ui.medindo = true;
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move { motor.capas_guardadas(true) })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.nomes_ui.medindo = false;
                match r {
                    Ok((tudo, sobra)) => {
                        me.nomes_ui.capas = Some((tudo.saturating_sub(sobra), 0));
                        me.avisar(trf!("{a0} liberados", a0 = crate::telas::slsk::bytes(sobra)), false);
                    }
                    Err(e) => me.avisar(trf!("Não deu para limpar: {e}", e = e), true),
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
    fn os_modelos_prontos_valem_e_os_ruins_dizem_por_que() {
        for (_, m) in MODELOS {
            assert_eq!(problema(m), None, "{m}");
        }
        assert!(problema("{nada}/{title}").is_some());
        assert!(problema("{artist}/{album}").is_some());
        assert!(problema("{title}/{album}").is_some());
    }
}
