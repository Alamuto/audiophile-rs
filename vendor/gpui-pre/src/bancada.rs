//! Bancada de testes do Audiophile (não existe no gpui-pre original; veja `vendor/gpui-pre/BANCADA.md`).
//!
//! Com a bancada ligada, cada quadro guarda o que foi pintado: os elementos com id ou com área de mouse
//! (caminho de ids, área, parte visível, o que eles aceitam) e cada linha de texto (texto, área, parte
//! visível, se o GPUI a encurtou). Desligada, custa uma leitura de um `AtomicBool` por elemento.
//! Ligada, as views em cache são repintadas a cada quadro, senão o que veio do cache não apareceria.

use crate::{Bounds, HitboxId, Hsla, Pixels, Point, Size, Window};
use std::sync::atomic::{AtomicBool, Ordering};

static LIGADA: AtomicBool = AtomicBool::new(false);

/// Liga ou desliga a gravação dos quadros (vale para todas as janelas do processo).
pub fn ligar(sim: bool) {
    // sem a feature `bancada` (os pacotes publicados) nunca liga
    LIGADA.store(sim && cfg!(feature = "bancada"), Ordering::Relaxed);
}

static BLOQUEADOS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Com a bancada ligada nada sai do processo (abrir link, pasta ou arquivo no sistema): fica anotado aqui.
pub fn bloquear(o_que: String) {
    log::info!("bancada: efeito externo bloqueado: {o_que}");
    BLOQUEADOS.lock().unwrap_or_else(|p| p.into_inner()).push(o_que);
}

/// Os efeitos externos bloqueados desde a última chamada.
pub fn bloqueados() -> Vec<String> {
    std::mem::take(&mut *BLOQUEADOS.lock().unwrap_or_else(|p| p.into_inner()))
}

/// Se a gravação está ligada.
#[inline]
pub fn ligada() -> bool {
    // constante falsa sem a feature: o compilador tira os ganchos do caminho de pintura
    cfg!(feature = "bancada") && LIGADA.load(Ordering::Relaxed)
}

/// Um elemento pintado.
#[derive(Clone, Debug, Default)]
pub struct No {
    /// O caminho de ids (`raiz.aba-inicio.botao`); vazio quando o elemento não tem id.
    pub id: String,
    /// Área inteira, em pixels lógicos da janela.
    pub limites: Bounds<Pixels>,
    /// A parte que sobra depois dos recortes dos pais.
    pub visivel: Bounds<Pixels>,
    /// A área de mouse dele, para saber se um clique no centro chega nele.
    pub hitbox: Option<HitboxId>,
    /// Tem `on_click`.
    pub clique: bool,
    /// Tem clique com o botão direito (ou do meio).
    pub clique_direito: bool,
    /// Tem outros ouvintes de mouse (apertar, soltar, mover, arrastar).
    pub mouse: bool,
    /// Rola (overflow scroll).
    pub rolagem: bool,
    /// Pode receber o foco.
    pub focavel: bool,
    /// Está com o foco.
    pub focado: bool,
    /// O cursor vira a mãozinha em cima dele.
    pub ponteiro: bool,
    /// Papel de acessibilidade, quando o app definiu.
    pub papel: Option<String>,
    /// Rótulo de acessibilidade.
    pub rotulo: Option<String>,
    /// Valor de acessibilidade.
    pub valor: Option<String>,
    /// Marcado (caixas e chaves).
    pub marcado: Option<bool>,
    /// Selecionado (abas e listas).
    pub selecionado: Option<bool>,
    /// Tem conteúdo sobrando para rolar (na horizontal, na vertical).
    pub sobra: (bool, bool),
    /// A barra de rolagem horizontal pintada.
    pub barra_h: Option<Bounds<Pixels>>,
    /// A barra de rolagem vertical pintada.
    pub barra_v: Option<Bounds<Pixels>>,
    /// A tela pediu para não haver barra, e por quê.
    pub sem_barra: Option<&'static str>,
    /// A tela pediu para o alvo não crescer, e por quê.
    pub alvo_livre: Option<&'static str>,
    /// Algo que a pessoa aperta (clique, ou apertar com a mãozinha).
    pub controle: bool,
    /// O dedo arrasta este controle.
    pub arrasta_com_o_dedo: bool,
    /// Opacidade efetiva.
    pub opacidade: f32,
    /// Ordem de pintura (maior fica por cima).
    pub ordem: usize,
}

/// Uma linha de texto pintada.
#[derive(Clone, Debug, Default)]
pub struct Texto {
    /// O texto como foi pintado (já com as reticências, se o GPUI encurtou).
    pub texto: String,
    /// Área da linha.
    pub limites: Bounds<Pixels>,
    /// A parte que sobra depois dos recortes.
    pub visivel: Bounds<Pixels>,
    /// O GPUI encurtou o texto (truncate / line_clamp).
    pub encurtado: bool,
    /// Tamanho da letra.
    pub fonte: f32,
    /// As cores das letras, já com a opacidade de quem as contém.
    pub cores: Vec<Hsla>,
    /// A opacidade de quem as contém (algo apagado de propósito ou no meio de uma animação).
    pub opacidade: f32,
    /// Ordem de pintura.
    pub ordem: usize,
}

/// Um fundo pintado.
#[derive(Clone, Debug)]
pub struct Fundo {
    /// A parte visível.
    pub visivel: Bounds<Pixels>,
    /// A cor lisa; `None` para imagem ou degradê (não dá para saber a cor num ponto).
    pub cor: Option<Hsla>,
    /// Quantos nós e textos foram pintados antes dele.
    pub ordem: usize,
}

/// O que um quadro pintou.
#[derive(Clone, Debug, Default)]
pub struct Quadro {
    /// Elementos, na ordem em que foram pintados.
    pub nos: Vec<No>,
    /// Linhas de texto, na ordem em que foram pintadas.
    pub textos: Vec<Texto>,
    /// Os fundos, na ordem em que foram pintados.
    pub fundos: Vec<Fundo>,
    /// Tamanho da janela (pixels lógicos).
    pub tamanho: Size<Pixels>,
    /// Escala da tela.
    pub escala: f32,
    /// Contador de quadros da janela.
    pub numero: u64,
}

impl Quadro {
    pub(crate) fn proxima_ordem(&self) -> usize {
        self.nos.len() + self.textos.len()
    }
}

impl Window {
    /// O último quadro gravado (só com a bancada ligada).
    pub fn bancada_quadro(&self) -> Option<&Quadro> {
        self.bancada_ultimo.as_ref()
    }

    /// As áreas de mouse no ponto, de cima para baixo, até a primeira que bloqueia o mouse.
    pub fn bancada_no_ponto(&self, ponto: Point<Pixels>) -> Vec<HitboxId> {
        self.rendered_frame.hit_test(ponto).ids.to_vec()
    }

    pub(crate) fn bancada_no(&mut self, mut no: No) {
        if let Some(q) = self.bancada_prox.as_mut() {
            no.ordem = q.proxima_ordem();
            q.nos.push(no);
        }
    }

    pub(crate) fn bancada_fundo(&mut self, limites: Bounds<Pixels>, cor: Option<Hsla>) {
        if !ligada() {
            return;
        }
        let visivel = limites.intersect(&self.content_mask().bounds);
        if let Some(q) = self.bancada_prox.as_mut() {
            let ordem = q.proxima_ordem();
            q.fundos.push(Fundo { visivel, cor, ordem });
        }
    }

    pub(crate) fn bancada_texto(
        &mut self,
        texto: &str,
        limites: Bounds<Pixels>,
        encurtado: bool,
        fonte: Pixels,
        cores: impl Iterator<Item = Hsla>,
    ) {
        if !ligada() || texto.trim().is_empty() {
            return;
        }
        let visivel = limites.intersect(&self.content_mask().bounds);
        let opacidade = self.element_opacity();
        let mut vistas: Vec<Hsla> = Vec::new();
        for c in cores {
            let c = c.opacity(opacidade);
            if !vistas.contains(&c) {
                vistas.push(c);
            }
        }
        if let Some(q) = self.bancada_prox.as_mut() {
            let ordem = q.proxima_ordem();
            q.textos.push(Texto {
                texto: texto.to_string(),
                limites,
                visivel,
                encurtado,
                fonte: fonte.into(),
                cores: vistas,
                opacidade,
                ordem,
            });
        }
    }

    pub(crate) fn bancada_comecar(&mut self) {
        if ligada() {
            self.bancada_prox = Some(Quadro::default());
            // nada vem do cache: cada elemento pinta (e grava) de novo
            self.refresh();
        } else {
            self.bancada_prox = None;
            self.bancada_ultimo = None;
        }
    }

    pub(crate) fn bancada_terminar(&mut self) {
        let tamanho = self.viewport_size();
        let escala = self.scale_factor();
        if let Some(mut q) = self.bancada_prox.take() {
            self.bancada_numero += 1;
            q.tamanho = tamanho;
            q.escala = escala;
            q.numero = self.bancada_numero;
            self.bancada_ultimo = Some(q);
        }
    }
}
