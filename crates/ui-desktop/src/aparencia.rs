//! A aparência viva: tema, cor de destaque (da capa, do Windows ou do pacote), movimento reduzido e o fundo da capa.

use crate::app::Casca;
use crate::cor::{self, Cor};
use crate::tokens::{Papeis, t};
use gpui_kit::{App, Context, Window};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoTema {
    Sistema,
    Escuro,
    Claro,
    Preto,
}

impl ModoTema {
    pub const TODOS: [ModoTema; 4] = [ModoTema::Sistema, ModoTema::Escuro, ModoTema::Claro, ModoTema::Preto];

    pub fn nome(self) -> &'static str {
        match self {
            ModoTema::Sistema => tr!("Sistema"),
            ModoTema::Escuro => tr!("Escuro"),
            ModoTema::Claro => tr!("Claro"),
            ModoTema::Preto => tr!("Preto"),
        }
    }

    pub fn chave(self) -> &'static str {
        match self {
            ModoTema::Sistema => "sistema",
            ModoTema::Escuro => "escuro",
            ModoTema::Claro => "claro",
            ModoTema::Preto => "preto",
        }
    }

    pub fn de_chave(s: &str) -> ModoTema {
        Self::TODOS
            .into_iter()
            .find(|m| m.chave() == s)
            .unwrap_or(ModoTema::Sistema)
    }
}

impl Casca {
    /// Relê o movimento reduzido da configuração.
    pub fn reler_movimento(&mut self, cx: &App) {
        self.movimento = self.motor.config().interface.reduzir_movimento.clone();
        self.reduzido = self.calcular_reduzido(cx);
    }

    pub(crate) fn calcular_reduzido(&self, cx: &App) -> bool {
        match self.movimento.as_str() {
            "sim" => true,
            "nao" => false,
            _ => cx.reduce_motion(),
        }
    }

    pub fn papeis_do_modo(m: ModoTema, window: &Window) -> Papeis {
        let tk = t();
        crate::acesso_ui::papeis(match m {
            ModoTema::Escuro => tk.escuro,
            ModoTema::Claro => tk.claro,
            ModoTema::Preto => tk.preto,
            ModoTema::Sistema => match window.appearance() {
                gpui_kit::WindowAppearance::Light | gpui_kit::WindowAppearance::VibrantLight => tk.claro,
                _ => tk.escuro,
            },
        })
    }

    /// O acento quando a capa não dá cor: o escolhido, o do Windows ou o do tema.
    pub fn acento_base(&self) -> Cor {
        let cfg = self.motor.config();
        match cfg.interface.acento.as_str() {
            "" => t().acento_padrao,
            "sistema" => self.cor_windows.unwrap_or(t().acento_padrao),
            h => cor::hex(h).unwrap_or(t().acento_padrao),
        }
    }

    pub fn acento(&self) -> Cor {
        cor::de_oklab(
            [self.v("acento0", 0.6), self.v("acento1", 0.0), self.v("acento2", 0.0)],
            1.0,
        )
    }

    pub fn papeis(&self) -> Papeis {
        self.papeis_de.misturar(&self.papeis_para, self.v("tema", 1.0))
    }

    fn mudar_acento(&mut self, base: Cor) {
        // legível sobre a superfície do tema de destino (WCAG AA para texto)
        let alvo = cor::legivel(
            base,
            crate::acesso_ui::pior_superficie(&self.papeis_para),
            crate::acesso_ui::minimo_do_texto(),
        );
        self.acento_alvo = base;
        let lab = cor::oklab(alvo);
        for (i, v) in lab.iter().enumerate() {
            self.alvo(&format!("acento{i}"), "gentle", *v);
        }
    }

    pub fn mudar_tema(&mut self, m: ModoTema, window: &Window) {
        self.papeis_de = self.papeis();
        self.papeis_para = Self::papeis_do_modo(m, window);
        self.modo_tema = m;
        if let Some(mm) = self.molas.get_mut("tema") {
            mm.pos = 0.0;
            mm.vel = 0.0;
            mm.ir(1.0);
        }
        let base = self.acento_alvo;
        self.mudar_acento(base);
        let _ = self.motor.mudar_config(|c| c.interface.tema = m.chave().into());
    }

    /// Acento e fundo da capa atual, calculados fora da linha da interface (com cache por capa).
    pub fn recalcular_acento(&mut self, cx: &mut Context<Self>) {
        let hash = self.atual.as_ref().and_then(|a| a.capa.clone());
        let Some(hash) = hash else {
            let base = self.acento_base();
            self.mudar_acento(base);
            self.trocar_fundo(None);
            return;
        };
        if let Some(d) = self.derivados.get(&hash).cloned() {
            self.aplicar_derivados(&d);
            return;
        }
        let dir = self.dir_capas.clone();
        let croma = t().croma_min;
        cx.spawn(async move |this, cx| {
            let h = hash.clone();
            let d = cx
                .background_executor()
                .spawn(async move { crate::capa::derivar(&dir, &h, croma) })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.derivados.insert(hash.clone(), d.clone());
                if me.atual.as_ref().and_then(|a| a.capa.as_ref()) == Some(&hash) {
                    me.aplicar_derivados(&d);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn aplicar_derivados(&mut self, d: &crate::capa::Derivados) {
        let base = match (self.cor_da_capa, d.acento) {
            (true, Some(a)) => a,
            _ => self.acento_base(),
        };
        self.mudar_acento(base);
        self.trocar_fundo(d.fundo.clone());
    }

    fn trocar_fundo(&mut self, novo: Option<PathBuf>) {
        if self.fundo_atual == novo {
            return;
        }
        self.fundo_anterior = self.fundo_atual.take();
        self.fundo_atual = novo;
        if let Some(m) = self.molas.get_mut("fundo") {
            m.pos = 0.0;
            m.vel = 0.0;
            m.ir(1.0);
        }
    }
}
