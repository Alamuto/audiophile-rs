//! O que se faz com um arquivo que não passou no Verificador: pedir à esteira uma versão sem perdas de verdade
//! (plugins e Soulseek), buscar à mão, ouvir, copiar a lista. A versão antiga só sai quando a nova chega e passa
//! na verificação.

use std::path::{Path, PathBuf};

use engine::esteira::Comando;
use gpui_kit::{Context, Window};
use i18n::{tr, trf};

use crate::app::{Acao, Casca, Tela};
use crate::slsk_ui::{Laudinho, plural};

fn consulta_de(p: &Path) -> String {
    let f = core_pipeline::esteira::faixa_do_arquivo(p);
    let artista = if f.artista_faixa.trim().is_empty() {
        &f.artista
    } else {
        &f.artista_faixa
    };
    format!("{artista} {}", core_pipeline::esteira::titulo_de_busca(&f.titulo))
        .trim()
        .to_owned()
}

impl Casca {
    /// O que falta para a esteira pedir sozinha (`None`: pronta). Um dos dois basta: plugin ou Soulseek.
    fn falta_para_pedir(&self) -> Option<&'static str> {
        if !self.motor.esteira_ligada() {
            Some(tr!("A esteira está desligada"))
        } else if !self.slsk.conectado() && !self.motor.traz_por_plugin() {
            Some(tr!("Não há plugin de baixar ligado, e o Soulseek não está conectado"))
        } else {
            None
        }
    }

    /// Pede à esteira uma versão sem perdas de verdade destes arquivos (os já pedidos ficam de fora). Com a
    /// esteira parada, um arquivo só abre a busca do Soulseek para escolher à mão.
    pub fn pedir_melhores(&mut self, caminhos: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let novos: Vec<PathBuf> = caminhos
            .iter()
            .filter(|c| !self.verificador.pedidos.contains(*c))
            .cloned()
            .collect();
        if novos.is_empty() {
            self.avisar(tr!("Já pedido à esteira: acompanhe na tela Esteira"), false);
            return;
        }
        if let Some(falta) = self.falta_para_pedir() {
            if let ([um], true) = (&novos[..], self.slsk.conectado()) {
                self.avisar(
                    trf!("{falta}: abrindo a busca do Soulseek para você escolher", falta = falta),
                    false,
                );
                self.buscar_arquivo_no_slsk(um, window, cx);
            } else {
                self.avisar(falta, true);
            }
            return;
        }
        // só o que é da coleção é trocado; o arquivo de fora fica onde está, e a versão nova entra na coleção
        let colecao = self.motor.config().esteira.colecao.clone();
        let (da_colecao, de_fora): (Vec<PathBuf>, Vec<PathBuf>) = novos
            .iter()
            .cloned()
            .partition(|p| core_pipeline::arquivos::dentro_de(p, &colecao));
        if !da_colecao.is_empty()
            && !self
                .motor
                .esteira(Comando::MelhorarComPerdas(da_colecao.clone(), false))
        {
            self.avisar(tr!("A esteira não respondeu; tente de novo"), true);
            return;
        }
        for p in &de_fora {
            if !self.esteira_pedir(consulta_de(p), core_pipeline::busca::Tipo::Faixa, true, cx) {
                return;
            }
        }
        let n = plural(novos.len(), tr!("arquivo"), tr!("arquivos"));
        for p in &novos {
            self.verificador.marcados.remove(p);
        }
        self.verificador.pedidos.extend(novos);
        let msg = if da_colecao.is_empty() {
            trf!(
                "Procurando versão sem perdas de {a0}: a nova entra na coleção, e o seu arquivo fica onde está",
                a0 = n
            )
        } else {
            trf!(
                "Procurando versão sem perdas de {a0}: a antiga só sai quando a nova chegar e passar na verificação (acompanhe na tela Esteira)",
                a0 = n
            )
        };
        self.avisar(msg, false);
        self.esteira.sujo = true;
        cx.notify();
    }

    /// Abre a busca do Soulseek com o artista e o título do arquivo, para escolher a fonte à mão.
    pub fn buscar_arquivo_no_slsk(&mut self, p: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.ir(Tela::Soulseek);
        self.executar_slsk(&crate::slsk_ui::AcaoSlsk::BuscarTermo(consulta_de(p)), window, cx);
    }

    /// Toca a seguir, se é da coleção; o de fora abre no programa do sistema.
    pub fn ouvir_arquivo(&mut self, p: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let c = p.to_string_lossy();
        let id = self
            .colecao
            .as_ref()
            .and_then(|x| x.faixas.iter().find(|f| f.caminho == c))
            .map(|f| f.id);
        match id {
            Some(id) => self.executar(&Acao::TocarEmSeguida(vec![id]), window, cx),
            None => crate::config_ui::abrir_no_sistema(p),
        }
    }

    /// Copia os que a lista mostra (veredito, motivo e caminho, um por linha).
    pub fn copiar_conferidos(&mut self, cx: &mut Context<Self>) {
        let ui = &self.verificador;
        let linhas: Vec<String> = ui
            .visiveis()
            .into_iter()
            .filter_map(|i| {
                let item = &ui.lista()[i];
                let r = item.resultado.as_ref()?;
                let (_, rotulo, porque, _) = Laudinho::do_registro(r).selo();
                let (rotulo, porque) = match &r.integridade {
                    Some(x) if !x.ok => (tr!("Arquivo danificado").to_owned(), x.problema.clone()),
                    _ => (rotulo, porque),
                };
                Some(format!("{rotulo}\t{porque}\t{}", item.caminho.display()))
            })
            .collect();
        let n = linhas.len();
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(linhas.join("\n")));
        self.avisar(
            trf!("Lista copiada: {a0}", a0 = plural(n, tr!("arquivo"), tr!("arquivos"))),
            false,
        );
    }
}
