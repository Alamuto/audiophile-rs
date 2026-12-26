//! Tela de configurações (R2.7): seções, opções liga/desliga, deslizadores, pastas da coleção,
//! equalizador e atalhos. Tudo vale na hora e fica salvo no `config.toml`.
//!
//! As opções de serviços e do Windows continuam em `servicos_ui` (`Opcao`); aqui ficam as outras.

pub(crate) mod desenho;

use crate::dialogos::Recado;
use crate::registro_ui::{Ouvir as _, Rodar as _};
use gpui_kit::AppContext;
use gpui_kit::Bounds;
use gpui_kit::Entity;
use gpui_kit::Pixels;
use gpui_kit::ScrollHandle;
use gpui_kit::component::input::InputState;
use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use core_audio::dsp::{AjusteRg, ModoRg};
use core_audio::player::Player;
use engine::config::{Audio, Config};
use gpui_kit::{Context, PathPromptOptions, Window};

use crate::app::Casca;
use crate::dialogos::Dialogo;
use crate::sons::Som;

/// O estado da tela de Configurações.
pub struct ConfigUi {
    // R2.7: tela de configurações
    pub secao: crate::telas::config::Secao,
    /// a seção das configurações em que o app abre (depois de migrar, instalar ou atualizar)
    pub secao_inicial: Option<crate::telas::config::Secao>,
    /// As linhas das Configurações que o mouse já abriu: ficam abertas até trocar de seção ou de tela. Se
    /// encolhessem quando ele sai, puxariam o que a pessoa ia clicar.
    pub linhas_abertas: std::collections::HashSet<&'static str>,
    pub rolagem: ScrollHandle,
    /// a lista das seções rola numa janela baixa; a seção mostrada da última vez (para rolar até a nova)
    pub nav_rolagem: ScrollHandle,
    pub nav_vista: Option<usize>,
    /// capturas: quadros que faltam para rolar a configuração até o fim
    pub rolar_fim: u8,
    pub busca: Entity<InputState>,
    /// configuração mudando enquanto um deslizador é arrastado (grava ao soltar)
    pub em_edicao: Option<engine::config::Config>,
    pub arrastando_ajuste: Option<crate::telas::config::Ajuste>,
    pub ajuste_bounds: HashMap<crate::telas::config::Ajuste, Rc<Cell<Bounds<Pixels>>>>,
    /// Equalizador paramétrico: o filtro escolhido, o que está sendo arrastado (com a escala em dB do
    /// gráfico no começo do arrasto) e a caixa do gráfico na tela.
    pub eq_sel: usize,
    pub eq_arrasto: Option<(usize, f64)>,
    pub eq_caixa: Rc<Cell<Bounds<Pixels>>>,
    /// A cópia do banco com o primeiro clique em "Voltar" dado: o segundo fecha o app e volta.
    pub volta_armada: Option<PathBuf>,
    /// Quanto o cache das conversões ocupava, e quando foi lido (a tela não relê a pasta a cada quadro).
    pub cache_ouvir: Option<(Instant, u64)>,
    /// O IPv6 deste PC, e quando foi visto.
    pub ipv6: Option<(Instant, sync::ipv6::Estado)>,
    /// O pedido de administrador para ligar o IPv6 está aberto.
    pub ipv6_ligando: bool,
    /// R8.7: a última simulação da migração (ou o erro) e se há uma rodando.
    pub migracao_rel: Option<Result<engine::migracao::Relatorio, String>>,
    pub migracao_rodando: bool,
    pub migracao_origens: Option<Vec<engine::migracao::OrigemAchada>>,
    pub migracao_ultimo: Option<String>,
    /// Pacotes instalados (relidos a cada 2 s com a tela de configurações aberta).
    pub pacotes_vistos: (Option<std::time::Instant>, Vec<crate::pacote::Info>),
}

impl ConfigUi {
    pub fn novo(window: &mut Window, cx: &mut Context<Casca>) -> Self {
        let busca_config = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Buscar")));
        Self {
            secao: Default::default(),
            secao_inicial: None,
            linhas_abertas: Default::default(),
            rolagem: ScrollHandle::new(),
            nav_rolagem: ScrollHandle::new(),
            nav_vista: None,
            rolar_fim: 0,
            busca: busca_config,
            em_edicao: None,
            arrastando_ajuste: None,
            ajuste_bounds: HashMap::new(),
            eq_sel: 0,
            eq_arrasto: None,
            eq_caixa: Rc::default(),
            volta_armada: None,
            cache_ouvir: None,
            ipv6: None,
            ipv6_ligando: false,
            migracao_rel: None,
            migracao_rodando: false,
            migracao_origens: None,
            migracao_ultimo: None,
            pacotes_vistos: (None, Vec::new()),
        }
    }
}

/// Seções da tela, na ordem da lateral.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Secao {
    #[default]
    Aparencia,
    Acessibilidade,
    Colecao,
    Reproducao,
    Tocando,
    Servicos,
    Soulseek,
    Esteira,
    Aparelhos,
    Sistema,
    Plugins,
    Avancado,
    /// R8.7: trazer o que os apps antigos guardam.
    Migracao,
}

/// Capturas: `config:N` é a seção N das configurações.
#[cfg(feature = "bancada")]
pub fn secao_do_pedido(qual: &str) -> Option<Secao> {
    Secao::TODAS
        .get(qual.strip_prefix("config:")?.parse::<usize>().ok()?)
        .copied()
}

impl Secao {
    pub const TODAS: [Secao; 13] = [
        Secao::Aparencia,
        Secao::Acessibilidade,
        Secao::Colecao,
        Secao::Reproducao,
        Secao::Tocando,
        Secao::Servicos,
        Secao::Soulseek,
        Secao::Esteira,
        Secao::Aparelhos,
        Secao::Sistema,
        Secao::Plugins,
        Secao::Avancado,
        Secao::Migracao,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Secao::Aparencia => tr!("Aparência"),
            Secao::Acessibilidade => tr!("Acessibilidade"),
            Secao::Colecao => tr!("Coleção"),
            Secao::Reproducao => tr!("Reprodução"),
            Secao::Tocando => tr!("Tocando agora"),
            Secao::Servicos => tr!("Serviços"),
            Secao::Soulseek => tr!("Soulseek"),
            Secao::Esteira => tr!("Esteira"),
            Secao::Aparelhos => tr!("Aparelhos"),
            Secao::Sistema => tr!("Sistema"),
            Secao::Plugins => tr!("Plugins"),
            Secao::Avancado => tr!("Avançado"),
            Secao::Migracao => tr!("Migração"),
        }
    }

    pub fn icone(self) -> &'static str {
        match self {
            Secao::Aparencia => "palette",
            Secao::Acessibilidade => "accessibility",
            Secao::Colecao => "library",
            Secao::Reproducao => "sliders-horizontal",
            Secao::Tocando => "audio-lines",
            Secao::Servicos => "globe",
            Secao::Soulseek => "radio",
            Secao::Esteira => "workflow",
            Secao::Aparelhos => "smartphone",
            Secao::Sistema => "app-window",
            Secao::Plugins => "plug",
            Secao::Avancado => "wrench",
            Secao::Migracao => "package",
        }
    }

    pub fn resumo(self) -> &'static str {
        match self {
            Secao::Aparencia => tr!("Tema, cor e tamanho"),
            Secao::Acessibilidade => tr!("Toque, texto, contraste, foco e movimento"),
            Secao::Colecao => tr!("Pastas, artistas e telas"),
            Secao::Reproducao => tr!("Saída, transições, volume igual e equalizador"),
            Secao::Tocando => tr!("O que aparece enquanto toca, letras e estrelas"),
            Secao::Servicos => tr!("Contas e downloads em segundo plano"),
            Secao::Soulseek => tr!("Conta, rede, pastas, transferências, conversas e avisos"),
            Secao::Esteira => tr!("Pastas, conferência, conversão, metadados e curadoria"),
            Secao::Aparelhos => tr!("Conexão, pareamento, nome do PC e o que não vai"),
            Secao::Sistema => tr!("Windows, bandeja, atalhos, instalação e atualizações"),
            Secao::Plugins => tr!("Letras, dados, links e downloads por programas à parte"),
            Secao::Avancado => tr!("Registros, dados e desempenho"),
            Secao::Migracao => tr!("Dopamine, Nicotine+, Audiophile antigo: simular, trazer e desfazer"),
        }
    }
}

/// Opção liga/desliga que não é de serviço nem do Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chave {
    ObservarPastas,
    EqLigado,
    EvitarCorte,
    LembrarSessao,
    Crossfade,
    BotaoParar,
    MostrarAlbum,
    MostrarAno,
    ControlesSempre,
    LetraPalavra,
    MostrarEstrelas,
    MostrarAmei,
    GravarNosArquivos,
    FaixasCompactas,
    BuscaAproximada,
    EsconderDuplicadas,
    PularParaTocando,
    LembrarRolagem,
    BarraOnda,
    BarraDoSistema,
    MiniNoTopo,
    MiniTravado,
    MiniSempreMusica,
    BarrasGrossas,
    Visualizador,
    /// `[acessibilidade]`
    FocoSempre,
    AlvosMaiores,
    BarraLarga,
    /// Coluna visível na lista de faixas (chave de `COLUNAS`).
    Coluna(&'static str),
    /// Tela da coleção visível na lateral (`albuns`, `artistas`…).
    Tela(&'static str),
    /// Opção da esteira, pelo nome do campo em `[esteira]` (R4.8).
    Esteira(&'static str),
    /// Aparelhos novos podem parear pelo QR (`[rede] aceitar_pareamento`, R5.5).
    AceitarPareamento,
    /// `[atualizacoes]` (R8.8)
    AtualizacoesVerificar,
    PreLancamentos,
}

impl Chave {
    pub fn ler(self, c: &Config) -> bool {
        match self {
            Chave::ObservarPastas => c.biblioteca.observar_pastas,
            Chave::EqLigado => c.audio.eq_ligado,
            Chave::EvitarCorte => c.audio.evitar_corte,
            Chave::LembrarSessao => c.audio.lembrar_sessao,
            Chave::Crossfade => c.audio.crossfade_s > 0.0,
            Chave::BotaoParar => c.interface.botao_parar,
            Chave::MostrarAlbum => c.tocando.mostrar_album,
            Chave::MostrarAno => c.tocando.mostrar_ano,
            Chave::ControlesSempre => c.tocando.controles_sempre,
            Chave::LetraPalavra => c.tocando.letra_palavra,
            Chave::MostrarEstrelas => c.avaliacao.mostrar_estrelas,
            Chave::MostrarAmei => c.avaliacao.mostrar_amei,
            Chave::GravarNosArquivos => c.avaliacao.gravar_nos_arquivos,
            Chave::FaixasCompactas => c.vista.faixas_compactas,
            Chave::BuscaAproximada => c.biblioteca.busca_aproximada,
            Chave::EsconderDuplicadas => c.biblioteca.esconder_duplicadas,
            Chave::PularParaTocando => c.vista.pular_para_tocando,
            Chave::LembrarRolagem => c.vista.lembrar_rolagem,
            Chave::BarraOnda => c.interface.barra_onda,
            Chave::BarraDoSistema => c.interface.barra_do_sistema,
            Chave::MiniNoTopo => c.tocando.mini_no_topo,
            Chave::MiniTravado => c.tocando.mini_travado,
            Chave::MiniSempreMusica => c.tocando.mini_sempre_musica,
            Chave::BarrasGrossas => c.interface.barras_grossas,
            Chave::Visualizador => c.interface.visualizador,
            Chave::FocoSempre => c.acessibilidade.foco_sempre,
            Chave::AlvosMaiores => c.acessibilidade.alvos_maiores,
            Chave::BarraLarga => c.acessibilidade.barra_larga,
            Chave::Coluna(k) => c.vista.colunas_faixas.iter().any(|x| x == k),
            Chave::Tela(t) => !c.interface.telas_ocultas.iter().any(|x| x == t),
            Chave::Esteira(k) => esteira_bool(&mut c.esteira.clone(), k).is_some_and(|b| *b),
            Chave::AceitarPareamento => c.rede.aceitar_pareamento,
            Chave::AtualizacoesVerificar => c.atualizacoes.verificar,
            Chave::PreLancamentos => c.atualizacoes.pre_lancamentos,
        }
    }

    fn mudar(self, c: &mut Config, v: bool) {
        match self {
            Chave::ObservarPastas => c.biblioteca.observar_pastas = v,
            Chave::EqLigado => c.audio.eq_ligado = v,
            Chave::EvitarCorte => c.audio.evitar_corte = v,
            Chave::LembrarSessao => c.audio.lembrar_sessao = v,
            // ligar volta ao último tempo usado (guardado como negativo quando desligado)
            Chave::Crossfade => {
                let t = c.audio.crossfade_s.abs();
                c.audio.crossfade_s = if v { if t > 0.0 { t } else { 4.0 } } else { -t.max(4.0) };
            }
            Chave::BotaoParar => c.interface.botao_parar = v,
            Chave::MostrarAlbum => c.tocando.mostrar_album = v,
            Chave::MostrarAno => c.tocando.mostrar_ano = v,
            Chave::ControlesSempre => c.tocando.controles_sempre = v,
            Chave::LetraPalavra => c.tocando.letra_palavra = v,
            Chave::MostrarEstrelas => c.avaliacao.mostrar_estrelas = v,
            Chave::MostrarAmei => c.avaliacao.mostrar_amei = v,
            Chave::GravarNosArquivos => c.avaliacao.gravar_nos_arquivos = v,
            Chave::FaixasCompactas => c.vista.faixas_compactas = v,
            Chave::BuscaAproximada => c.biblioteca.busca_aproximada = v,
            Chave::EsconderDuplicadas => c.biblioteca.esconder_duplicadas = v,
            Chave::PularParaTocando => c.vista.pular_para_tocando = v,
            Chave::LembrarRolagem => c.vista.lembrar_rolagem = v,
            Chave::BarraOnda => c.interface.barra_onda = v,
            Chave::BarraDoSistema => c.interface.barra_do_sistema = v,
            Chave::MiniNoTopo => c.tocando.mini_no_topo = v,
            Chave::MiniTravado => c.tocando.mini_travado = v,
            Chave::MiniSempreMusica => c.tocando.mini_sempre_musica = v,
            Chave::BarrasGrossas => c.interface.barras_grossas = v,
            Chave::Visualizador => c.interface.visualizador = v,
            Chave::FocoSempre => c.acessibilidade.foco_sempre = v,
            Chave::AlvosMaiores => c.acessibilidade.alvos_maiores = v,
            Chave::BarraLarga => c.acessibilidade.barra_larga = v,
            Chave::Coluna(k) => {
                c.vista.colunas_faixas.retain(|x| x != k);
                if v {
                    c.vista.colunas_faixas.push(k.to_owned());
                }
            }
            Chave::Tela(t) => {
                c.interface.telas_ocultas.retain(|x| x != t);
                if !v {
                    c.interface.telas_ocultas.push(t.to_owned());
                }
            }
            Chave::Esteira(k) => {
                if let Some(b) = esteira_bool(&mut c.esteira, k) {
                    *b = v;
                }
            }
            Chave::AceitarPareamento => c.rede.aceitar_pareamento = v,
            Chave::AtualizacoesVerificar => c.atualizacoes.verificar = v,
            Chave::PreLancamentos => c.atualizacoes.pre_lancamentos = v,
        }
    }
}

/// O campo liga/desliga de `[esteira]` pelo nome.
fn esteira_bool<'a>(e: &'a mut engine::config::Esteira, k: &str) -> Option<&'a mut bool> {
    Some(match k {
        "ligada" => &mut e.ligada,
        "verificar" => &mut e.verificar,
        "flac_falso" => &mut e.flac_falso,
        "quarentena_flac_falso" => &mut e.quarentena_flac_falso,
        "organizar_arquivos" => &mut e.organizar_arquivos,
        "organizar_generos" => &mut e.organizar_generos,
        "completar_metadados" => &mut e.completar_metadados,
        "revisar_incertas" => &mut e.revisar_incertas,
        "letras_lrc" => &mut e.letras_lrc,
        "letras_online" => &mut e.letras_online,
        "remocao_propagada" => &mut e.remocao_propagada,
        "biblioteca_json" => &mut e.biblioteca_json,
        "playlists_celular" => &mut e.playlists_celular,
        "estatisticas_pc" => &mut e.estatisticas_pc,
        "manter_acordado" => &mut e.manter_acordado,
        "recomprimir_com_perdas" => &mut e.recomprimir_com_perdas,
        _ => return None,
    })
}

/// Valor contínuo mexido por um deslizador.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ajuste {
    Crossfade,
    Preamp,
    Banda(usize),
    LetraTamanho,
    MiniOpacidade,
}

impl Ajuste {
    /// (mínimo, máximo, passo)
    pub fn faixa(self) -> (f32, f32, f32) {
        match self {
            Ajuste::Crossfade => (1.0, 12.0, 0.5),
            Ajuste::Preamp => (-15.0, 15.0, 0.5),
            Ajuste::Banda(_) => (-12.0, 12.0, 0.5),
            Ajuste::LetraTamanho => (0.8, 1.4, 0.05),
            Ajuste::MiniOpacidade => (0.3, 1.0, 0.05),
        }
    }

    pub fn ler(self, c: &Config) -> f32 {
        match self {
            Ajuste::Crossfade => c.audio.crossfade_s.abs().max(1.0),
            Ajuste::Preamp => c.audio.preamp_db,
            Ajuste::Banda(i) => c.audio.equalizador.get(i).copied().unwrap_or(0.0),
            Ajuste::LetraTamanho => c.tocando.letra_tamanho,
            Ajuste::MiniOpacidade => c.tocando.mini_opacidade,
        }
    }

    fn mudar(self, c: &mut Config, v: f32) {
        match self {
            Ajuste::Crossfade => c.audio.crossfade_s = v,
            Ajuste::Preamp => c.audio.preamp_db = v,
            Ajuste::Banda(i) => {
                c.audio.equalizador.resize(10, 0.0);
                c.audio.equalizador[i] = v;
                // mexer numa banda sai do perfil paramétrico (as barras mostravam a aproximação dele)
                c.audio.eq_parametrico.clear();
                c.audio.eq_predefinido = PREDEFINIDOS
                    .iter()
                    .find(|(_, g)| g.iter().zip(&c.audio.equalizador).all(|(a, b)| (a - b).abs() < 0.01))
                    .map(|(n, _)| (*n).to_owned())
                    .unwrap_or_default();
                c.audio.eq_ligado = true;
            }
            Ajuste::LetraTamanho => c.tocando.letra_tamanho = v,
            Ajuste::MiniOpacidade => c.tocando.mini_opacidade = v,
        }
    }

    /// O nome para o leitor de tela.
    pub fn nome(self) -> String {
        match self {
            Ajuste::Crossfade => tr!("Transição entre faixas").into(),
            Ajuste::Preamp => tr!("Pré-amplificação").into(),
            Ajuste::Banda(i) => format!("{} Hz", BANDAS.get(i).copied().unwrap_or_default()),
            Ajuste::LetraTamanho => tr!("Tamanho da letra").into(),
            Ajuste::MiniOpacidade => tr!("Opacidade").into(),
        }
    }

    /// O valor como se lê ("4,5 s", "+3 dB", "110%").
    pub fn texto(self, v: f32) -> String {
        match self {
            Ajuste::Crossfade => format!("{v:.1} s").replace('.', i18n::virgula()),
            Ajuste::Preamp | Ajuste::Banda(_) => {
                let s = format!("{:+.1} dB", v).replace('.', i18n::virgula());
                s.replace("+0,0", "0").replace("-0,0", "0")
            }
            Ajuste::LetraTamanho | Ajuste::MiniOpacidade => format!("{:.0}%", v * 100.0),
        }
    }

    /// Converte a fração do trilho (0 a 1) no valor, arredondado ao passo.
    pub fn de_fracao(self, f: f32) -> f32 {
        let (a, b, p) = self.faixa();
        let v = a + (b - a) * f.clamp(0.0, 1.0);
        ((v / p).round() * p).clamp(a, b)
    }

    pub fn fracao(self, v: f32) -> f32 {
        let (a, b, _) = self.faixa();
        ((v - a) / (b - a)).clamp(0.0, 1.0)
    }
}

fn filtro_cfg(f: &core_audio::dsp::FiltroEq) -> engine::config::FiltroEqCfg {
    use core_audio::dsp::TipoFiltro;
    engine::config::FiltroEqCfg {
        tipo: match f.tipo {
            TipoFiltro::Pico => "PK",
            TipoFiltro::PrateleiraGraves => "LSC",
            TipoFiltro::PrateleiraAgudos => "HSC",
        }
        .into(),
        fc: f.fc,
        ganho: f.ganho,
        q: f.q,
    }
}

fn filtro_eq(f: &engine::config::FiltroEqCfg) -> Option<core_audio::dsp::FiltroEq> {
    use core_audio::dsp::TipoFiltro;
    let tipo = match f.tipo.to_ascii_uppercase().as_str() {
        "PK" => TipoFiltro::Pico,
        "LSC" => TipoFiltro::PrateleiraGraves,
        "HSC" => TipoFiltro::PrateleiraAgudos,
        _ => return None,
    };
    Some(core_audio::dsp::FiltroEq {
        tipo,
        fc: f.fc,
        ganho: f.ganho,
        q: f.q,
    })
}

/// O aviso depois de importar: o nome, e quando for o caso, o quanto as bandas ficam longe do
/// perfil e os filtros deixados de fora.
pub fn texto_autoeq(p: &core_audio::autoeq::Perfil, nome: &str) -> String {
    let mut t = trf!("AutoEQ de “{nome}” aplicado", nome = nome);
    if p.filtros.len() == 1 {
        t.push_str(tr!(": 1 filtro, exato"));
    } else if !p.filtros.is_empty() {
        t.push_str(&trf!(": {n} filtros, exatos", n = p.filtros.len()));
    } else if p.erro_db >= 0.75 {
        t.push_str(
            &trf!(
                "; as 10 bandas ficam a ±{a0_f} dB do perfil",
                a0_f = format!("{:.1}", p.erro_db)
            )
            .replace('.', i18n::virgula()),
        );
    }
    match p.ignorados {
        0 => {}
        1 => t.push_str(tr!("; 1 filtro que não é pico nem prateleira ficou de fora")),
        n => t.push_str(&trf!(
            "; {n} filtros que não são pico nem prateleira ficaram de fora",
            n = n
        )),
    }
    t
}

/// Bandas do equalizador (Hz).
pub const BANDAS: [&str; 10] = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

/// Predefinidos do equalizador (os mesmos do Dopamine, em dB).
pub const PREDEFINIDOS: [(&str, [f32; 10]); 14] = [
    (tr_chave!("Plano"), [0.0; 10]),
    (
        tr_chave!("Acústico"),
        [5.0, 5.0, 4.0, 1.0, 2.0, 2.0, 4.0, 4.0, 3.0, 2.0],
    ),
    (
        tr_chave!("Mais graves"),
        [7.0, 6.0, 5.0, 3.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    ),
    (
        tr_chave!("Menos graves"),
        [-7.0, -6.0, -5.0, -3.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    ),
    (
        tr_chave!("Clássica"),
        [5.0, 4.0, 3.0, 2.0, -1.0, -1.0, 0.0, 2.0, 3.0, 4.0],
    ),
    ("Dance", [4.0, 7.0, 5.0, 0.0, 2.0, 3.0, 5.0, 4.0, 3.0, 0.0]),
    (
        tr_chave!("Eletrônica"),
        [5.0, 4.0, 1.0, 0.0, -2.0, 2.0, 1.0, 1.0, 4.0, 5.0],
    ),
    ("Hip-hop", [6.0, 5.0, 2.0, 3.0, -1.0, -1.0, 1.0, 0.0, 2.0, 3.0]),
    ("Jazz", [4.0, 3.0, 1.0, 2.0, -1.0, -1.0, 0.0, 1.0, 3.0, 4.0]),
    ("Pop", [-1.0, 0.0, 2.0, 4.0, 5.0, 4.0, 2.0, 0.0, -1.0, -1.0]),
    ("Rock", [6.0, 5.0, 3.0, 1.0, -1.0, -1.0, 1.0, 3.0, 4.0, 5.0]),
    (
        tr_chave!("Mais agudos"),
        [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 3.0, 5.0, 6.0, 7.0],
    ),
    (
        tr_chave!("Menos agudos"),
        [0.0, 0.0, 0.0, 0.0, 0.0, -1.0, -3.0, -5.0, -6.0, -7.0],
    ),
    (tr_chave!("Voz"), [-2.0, -3.0, -2.0, 2.0, 5.0, 5.0, 4.0, 3.0, 0.0, -2.0]),
];

/// Lista de palavras editável em fichas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lista {
    Separadores,
    NaoSeparar,
    Prefixos,
    /// Pastas dos prontos que não vão aos aparelhos (`[rede] ignorar`).
    IgnorarRede,
    /// O nome do PC no aparelho (`[rede] nome`): um valor só, que o diálogo troca.
    NomePc,
    /// `[atualizacoes] endereco` (R8.8): um valor só.
    EnderecoAtualizacoes,
    /// `[rede] relay` (R11.8): um valor só.
    RelayProprio,
}

impl Lista {
    pub fn ler(self, c: &Config) -> Vec<String> {
        match self {
            Lista::Separadores => c.biblioteca.separadores_artista.clone(),
            Lista::NaoSeparar => c.biblioteca.nao_separar.clone(),
            Lista::Prefixos => c.biblioteca.prefixos_ordem.clone(),
            Lista::IgnorarRede => c.rede.ignorar.clone(),
            Lista::RelayProprio => [c.rede.relay.clone()].into_iter().filter(|x| !x.is_empty()).collect(),
            Lista::NomePc => [c.rede.nome.clone()].into_iter().filter(|x| !x.is_empty()).collect(),
            Lista::EnderecoAtualizacoes => [c.atualizacoes.endereco.clone()]
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect(),
        }
    }

    fn lista_mut(self, c: &mut Config) -> &mut Vec<String> {
        match self {
            Lista::Separadores => &mut c.biblioteca.separadores_artista,
            Lista::NaoSeparar => &mut c.biblioteca.nao_separar,
            Lista::Prefixos => &mut c.biblioteca.prefixos_ordem,
            Lista::IgnorarRede | Lista::NomePc | Lista::EnderecoAtualizacoes | Lista::RelayProprio => {
                &mut c.rede.ignorar
            }
        }
    }

    pub fn titulo_dialogo(self) -> &'static str {
        match self {
            Lista::Separadores => tr!("Novo separador de artistas"),
            Lista::NaoSeparar => tr!("Nome que nunca se separa"),
            Lista::Prefixos => tr!("Palavra ignorada ao ordenar"),
            Lista::IgnorarRede => tr!("Pasta que não vai aos aparelhos"),
            Lista::NomePc => tr!("Nome do PC nos aparelhos"),
            Lista::EnderecoAtualizacoes => tr!("Endereço das atualizações"),
            Lista::RelayProprio => tr!("Relay próprio"),
        }
    }

    pub fn dica(self) -> &'static str {
        match self {
            Lista::Separadores => tr!("Por exemplo: feat.  ·  ft.  ·  &  ·  ;  (com espaços em volta, se precisar)"),
            Lista::NaoSeparar => tr!("O nome inteiro, como aparece: Simon & Garfunkel"),
            Lista::Prefixos => tr!("Uma palavra: The, Los, Os…"),
            Lista::IgnorarRede => tr!("O nome da pasta em Para o celular (Podcasts) ou o caminho (Rock/Antigos)"),
            Lista::NomePc => tr!("Vazio usa o nome do computador"),
            Lista::RelayProprio => tr!("https://relay.exemplo.org · vazio usa os públicos"),
            Lista::EnderecoAtualizacoes => tr!("https://api.github.com/repos/DONO/REPO/releases · vazio desliga"),
        }
    }
}

/// Um campo de um filtro do equalizador paramétrico.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CampoEq {
    Freq,
    Ganho,
    Q,
}

/// O editor paramétrico do equalizador.
#[derive(Debug, Clone, PartialEq)]
pub enum AcaoEq {
    /// `PK`, `LSC` ou `HSC`.
    Tipo(usize, &'static str),
    /// Um passo num campo: frequência em sextos de oitava, ganho em 0,5 dB, Q em 10%.
    Passo(usize, CampoEq, i32),
    /// Um filtro novo (pico de 0 dB) no meio do maior vão entre os que existem.
    Adicionar,
    Remover(usize),
}

/// Frequências do gráfico do equalizador (Hz).
pub const EQ_MIN_HZ: f64 = 20.0;
pub const EQ_MAX_HZ: f64 = 20_000.0;
/// Mais filtros que isso não cabem na tela (o AutoEQ usa até 10; o Equalizer APO, uns 20).
pub const EQ_MAX_FILTROS: usize = 24;

/// Os filtros como o editor os mostra: o perfil salvo, ou as 10 bandas como picos de uma oitava (os
/// predefinidos e as configurações antigas).
pub fn filtros_editor(a: &Audio) -> Vec<engine::config::FiltroEqCfg> {
    if !a.eq_parametrico.is_empty() {
        return a.eq_parametrico.clone();
    }
    core_audio::dsp::BANDAS
        .iter()
        .enumerate()
        .map(|(i, &fc)| engine::config::FiltroEqCfg {
            tipo: "PK".into(),
            fc,
            ganho: f64::from(a.equalizador.get(i).copied().unwrap_or(0.0)),
            q: std::f64::consts::SQRT_2,
        })
        .collect()
}

/// Fração horizontal (0 a 1) de uma frequência no gráfico (escala logarítmica).
pub fn eq_x(fc: f64) -> f32 {
    ((fc.max(1.0).ln() - EQ_MIN_HZ.ln()) / (EQ_MAX_HZ.ln() - EQ_MIN_HZ.ln())) as f32
}

/// A frequência numa fração horizontal, arredondada a 3 algarismos ("1,23 kHz").
pub fn eq_fc(x: f32) -> f64 {
    let f = (EQ_MIN_HZ.ln() + f64::from(x.clamp(0.0, 1.0)) * (EQ_MAX_HZ.ln() - EQ_MIN_HZ.ln())).exp();
    let casa = 10f64.powf(f.log10().floor() - 2.0);
    (f / casa).round() * casa
}

/// Fração vertical (0 em cima) de um ganho, com o gráfico indo de -r a +r dB.
pub fn eq_y(g: f64, r: f64) -> f32 {
    (0.5 - g / (2.0 * r)).clamp(0.0, 1.0) as f32
}

/// O ganho numa fração vertical, em décimos de dB.
pub fn eq_g(y: f32, r: f64) -> f64 {
    ((0.5 - f64::from(y.clamp(0.0, 1.0))) * 2.0 * r * 10.0).round() / 10.0
}

/// A altura do gráfico em dB (±12, ou mais quando a curva passa disso).
pub fn eq_faixa(curva_max: f64) -> f64 {
    if curva_max <= 11.0 {
        12.0
    } else {
        ((curva_max + 1.0) / 6.0).ceil() * 6.0
    }
    .min(24.0)
}

/// A resposta somada dos filtros em `n` pontos de 20 Hz a 20 kHz (dB), a 48 kHz.
pub fn eq_curva(filtros: &[engine::config::FiltroEqCfg], n: usize) -> Vec<f64> {
    let ks: Vec<[f64; 5]> = filtros
        .iter()
        .filter_map(filtro_eq)
        .filter(|f| f.ganho.abs() > 1e-3)
        .map(|f| core_audio::dsp::coeficientes(f, 48_000.0))
        .collect();
    (0..n)
        .map(|i| {
            let f = (EQ_MIN_HZ.ln() + (EQ_MAX_HZ.ln() - EQ_MIN_HZ.ln()) * i as f64 / (n - 1) as f64).exp();
            ks.iter().map(|&k| core_audio::dsp::resposta_db(k, f, 48_000.0)).sum()
        })
        .collect()
}

/// "1,2 kHz", "125 Hz".
pub fn texto_hz(f: f64) -> String {
    if f >= 1000.0 {
        let s = if f >= 10_000.0 {
            format!("{:.1}", f / 1000.0)
        } else {
            format!("{:.2}", f / 1000.0)
        };
        let s = s
            .trim_end_matches('0')
            .trim_end_matches('.')
            .replace('.', i18n::virgula());
        format!("{s} kHz")
    } else {
        format!("{f:.0} Hz")
    }
}

/// Ações da tela de configurações.
#[derive(Debug, Clone, PartialEq)]
pub enum AcaoConfig {
    Secao(Secao),
    Alternar(Chave),
    /// Um passo para cima ou para baixo (teclado, roda do mouse).
    Passo(Ajuste, i32),
    AdicionarPasta,
    RemoverPasta(usize),
    /// Escolhe (ou troca) a pasta da coleção: tudo passa a derivar dela.
    EscolherColecao,
    /// Junta as pastas separadas na da coleção (só a configuração), desfaz, ou "agora não".
    JuntarPastas,
    DesfazerJuntar,
    RecusarJuntar,
    AbrirPasta(PathBuf),
    Atualizar,
    MenuSaida,
    Saida(String),
    ModoRg(&'static str),
    MenuPredefinido,
    Predefinido(usize),
    ZerarEq,
    Eq(AcaoEq),
    /// Menu do AutoEQ: abrir um arquivo ou colar o texto.
    MenuAutoEq,
    AutoEqArquivo,
    AutoEqColar,
    /// Um arquivo do AutoEQ escolhido ou solto no cartão.
    AutoEqDe(PathBuf),
    NovoItem(Lista),
    TirarItem(Lista, usize),
    /// Abre a captura de um atalho global (índice em `ATALHOS`).
    Atalho(usize),
    AtalhosPadrao,
    NivelLog(&'static str),
    AbrirDados,
    /// Quando o PC fica acordado por causa dos aparelhos (R11).
    PcAcordado(engine::streaming::PcAcordado),
    /// Espaço do cache das conversões para o celular (GB).
    CacheDoStreaming(u32),
    EsvaziarCacheDoStreaming,
    /// Liga o IPv6 na placa da internet (o GUID dela), com o pedido de administrador do Windows.
    LigarIpv6(String),
    /// Voltar o banco a uma cópia (R11): o primeiro clique arma, o segundo fecha o app e volta.
    VoltarCopia(PathBuf),
    /// `""` (o do tema), `"sistema"` ou `"#RRGGBB"`.
    Acento(String),
    TamanhoTexto(f32),
    /// `auto`, `sempre` ou `nunca`.
    ModoToque(&'static str),
    /// `sistema`, `sim` ou `nao`.
    AltoContraste(&'static str),
    /// Tudo da seção Acessibilidade como veio de fábrica.
    AcessibilidadePadrao,
    /// Retorno R9, item 20: `auto` ou a porcentagem.
    TamanhoInterface(String),
    /// R7.12: menu de idiomas e a escolha (`sistema` ou um código de `i18n::IDIOMAS`).
    MenuIdioma,
    Idioma(String),
    /// Pasta do pacote em `temas/`; vazio: o tema padrão.
    Pacote(String),
    MenuPacote,
    NovoPacote,
    AbrirTemas,
    /// `pequena`, `media` ou `grande`.
    Capa(&'static str),
    /// Tamanho do mosaico da playlist.
    CapaPlaylist(&'static str),
    /// Formato do miniplayer: `barra` ou `capa`.
    MiniEstilo(&'static str),
    /// O que define um álbum: `titulo_artista`, `titulo` ou `pasta`.
    AlbunsPor(&'static str),
    /// Estilo do visualizador (`chamas`, `linhas`, `barras`).
    EstiloVis(&'static str),
    /// Quadros por segundo do visualizador.
    FpsVis(u32),
    /// R8.7: simular a migração (o perfil não muda).
    MigrarSimular,
    /// R8.7: `aplicar`, `trocar` ou `desfazer`: o app fecha, faz e abre de novo.
    MigrarRodar(&'static str),
    /// R8.8
    AtualizacoesProcurar,
    AtualizacoesBaixar,
    AtualizacoesPagina,
    InstalarAqui,
    /// R9: gera o pacote de diagnóstico e mostra no Explorer.
    Diagnostico,
}

/// Cores fixas para o acento (as do Dopamine são parecidas: um arco do espectro).
pub const AMOSTRAS: [(&str, &str); 8] = [
    (tr_chave!("Violeta"), "#7C6CF2"),
    (tr_chave!("Azul"), "#3E8BF5"),
    (tr_chave!("Ciano"), "#14B3C7"),
    (tr_chave!("Verde"), "#2FB36A"),
    ("Âmbar", "#F2A33A"),
    (tr_chave!("Laranja"), "#F07032"),
    (tr_chave!("Rosa"), "#E8508C"),
    (tr_chave!("Vermelho"), "#E5484D"),
];

/// Tamanhos do texto da interface.
/// Tamanho da interface: o rótulo e o valor gravado (`auto` ou a porcentagem).
pub const ZOOMS: [(&str, &str); 6] = [
    (tr_chave!("Automático"), "auto"),
    ("90%", "90"),
    ("100%", "100"),
    ("110%", "110"),
    ("125%", "125"),
    ("150%", "150"),
];

pub const TAMANHOS: [(&str, f32); 7] = [
    (tr_chave!("Menor"), 0.9),
    (tr_chave!("Normal"), 1.0),
    (tr_chave!("Maior"), 1.1),
    (tr_chave!("Grande"), 1.2),
    ("140%", 1.4),
    ("170%", 1.7),
    ("200%", 2.0),
];

/// Modo toque e alto contraste: o rótulo e o valor gravado.
pub const MODOS_TOQUE: [(&str, &str); 3] = [
    (tr_chave!("Automático"), "auto"),
    (tr_chave!("Sempre"), "sempre"),
    (tr_chave!("Nunca"), "nunca"),
];
pub const CONTRASTES: [(&str, &str); 3] = [
    (tr_chave!("O do Windows"), "sistema"),
    (tr_chave!("Ligado"), "sim"),
    (tr_chave!("Desligado"), "nao"),
];

/// O nome de um idioma para os menus: no próprio idioma; `sistema` diz qual o sistema escolheu.
pub fn nome_idioma(codigo: &str) -> String {
    fn nome(k: &str) -> String {
        i18n::IDIOMAS
            .iter()
            .find(|(c, ..)| *c == k)
            .map_or_else(|| k.to_owned(), |(_, n, _)| (*n).to_owned())
    }
    if codigo.is_empty() || codigo == "sistema" {
        trf!("Do sistema ({a0})", a0 = nome(i18n::do_sistema()))
    } else if i18n::a_revisar(codigo) {
        // R8.10: tradução de máquina que ninguém revisou ainda
        trf!("{a0} · a revisar", a0 = nome(codigo))
    } else {
        nome(codigo)
    }
}

/// Atalhos globais editáveis: (nome, ler, gravar).
pub const ATALHOS: [&str; 7] = [
    tr_chave!("Tocar ou pausar"),
    tr_chave!("Próxima"),
    tr_chave!("Anterior"),
    tr_chave!("Aumentar o volume"),
    tr_chave!("Diminuir o volume"),
    tr_chave!("Amei"),
    "Mostrar o Audiophile",
];

pub fn atalho(c: &Config, i: usize) -> String {
    let a = &c.sistema.atalhos;
    match i {
        0 => a.tocar_pausar.clone(),
        1 => a.proxima.clone(),
        2 => a.anterior.clone(),
        3 => a.volume_mais.clone(),
        4 => a.volume_menos.clone(),
        5 => a.amei.clone(),
        _ => a.mostrar.clone(),
    }
}

fn mudar_atalho(c: &mut Config, i: usize, v: String) {
    let a = &mut c.sistema.atalhos;
    match i {
        0 => a.tocar_pausar = v,
        1 => a.proxima = v,
        2 => a.anterior = v,
        3 => a.volume_mais = v,
        4 => a.volume_menos = v,
        5 => a.amei = v,
        _ => a.mostrar = v,
    }
}

/// O atalho de uma tecla apertada, no formato do `config.toml` ("Ctrl+Alt+Espaço"). `None` se falta
/// modificador ou a tecla não serve.
pub fn atalho_da_tecla(k: &gpui_kit::Keystroke) -> Option<String> {
    let tecla = match k.key.as_str() {
        "space" => tr!("Espaço").to_owned(),
        "right" => tr!("Direita").to_owned(),
        "left" => tr!("Esquerda").to_owned(),
        "up" => tr!("Cima").to_owned(),
        "down" => tr!("Baixo").to_owned(),
        "home" => tr!("Home").to_owned(),
        "end" => tr!("End").to_owned(),
        "pageup" => tr!("PageUp").to_owned(),
        "pagedown" => tr!("PageDown").to_owned(),
        "insert" => tr!("Insert").to_owned(),
        "delete" => tr!("Delete").to_owned(),
        "," | "." | "-" | "=" => k.key.clone(),
        t if t.len() == 1 && t.chars().all(|c| c.is_ascii_alphanumeric()) => t.to_uppercase(),
        t if t.starts_with('f') && t[1..].parse::<u32>().is_ok_and(|n| (1..=24).contains(&n)) => t.to_uppercase(),
        _ => return None,
    };
    let m = &k.modifiers;
    if !(m.control || m.alt || m.platform) {
        return None;
    }
    let mut s = String::new();
    if m.control {
        s.push_str(tr!("Ctrl+"));
    }
    if m.alt {
        s.push_str(tr!("Alt+"));
    }
    if m.shift {
        s.push_str(tr!("Shift+"));
    }
    if m.platform {
        s.push_str(tr!("Win+"));
    }
    s.push_str(&tecla);
    crate::sistema::interpretar_atalho(&s).map(|_| s)
}

/// Põe no player tudo o que é de áudio na configuração (ao abrir e a cada mudança).
pub fn aplicar_audio(player: &Player, a: &Audio) {
    player.definir_crossfade(a.crossfade_s.max(0.0));
    if a.eq_ligado && !a.eq_parametrico.is_empty() {
        player.definir_equalizador_parametrico(a.eq_parametrico.iter().filter_map(filtro_eq).collect());
    } else {
        let mut g = [0.0; 10];
        if a.eq_ligado && a.equalizador.len() == 10 {
            g.copy_from_slice(&a.equalizador);
        }
        player.definir_equalizador(g);
    }
    player.definir_replaygain(AjusteRg {
        modo: match a.replaygain.as_str() {
            "faixa" => ModoRg::Faixa,
            "album" | "álbum" => ModoRg::Album,
            _ => ModoRg::Desligado,
        },
        preamp_db: f64::from(a.preamp_db),
        evitar_corte: a.evitar_corte,
    });
}

impl Casca {
    pub fn executar_config(&mut self, a: &AcaoConfig, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoConfig::Secao(s) => {
                if self.config.secao != *s {
                    self.config.secao = *s;
                    self.config.linhas_abertas.clear();
                    self.config
                        .rolagem
                        .set_offset(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(0.0)));
                    // o conteúdo novo entra deslizando
                    self.mola("secao_cfg", || crate::mola::Mola::de("smooth", 0.0))
                        .saltar_para(0.0);
                    self.alvo("secao_cfg", "smooth", 1.0);
                }
            }
            AcaoConfig::Alternar(k) => {
                let novo = !k.ler(&self.motor.config());
                if let Err(e) = self.motor.mudar_config(|c| k.mudar(c, novo)) {
                    self.avisar(trf!("Não deu para gravar: {e}", e = e), true);
                    return;
                }
                self.tocar_som(if novo { Som::Chegou } else { Som::Enviado });
                self.depois_de_mudar(*k, cx);
            }
            AcaoConfig::Passo(aj, d) => {
                let (_, _, p) = aj.faixa();
                let v = aj.ler(&self.motor.config()) + p * *d as f32;
                self.ajustar(*aj, aj.fracao(v));
                self.soltar_ajuste();
            }
            AcaoConfig::EscolherColecao => {
                // bancada: o seletor do Windows não se aciona pelo canal; a pasta vem pronta
                #[cfg(feature = "bancada")]
                if let Some(p) = std::env::var_os("AUDIOPHILE_BANCADA_PASTA") {
                    self.colecao_escolhida(p.into(), cx);
                    cx.notify();
                    return;
                }
                if std::mem::replace(&mut self.escolhendo, true) {
                    return;
                }
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some(tr!("Pasta da coleção").into()),
                });
                cx.tarefa(async move |this, cx| {
                    let r = rx.await;
                    let _ = this.update(cx, |me, cx| {
                        me.escolhendo = false;
                        if let Ok(Ok(Some(pastas))) = r
                            && let Some(p) = pastas.into_iter().next()
                        {
                            me.colecao_escolhida(p, cx);
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoConfig::JuntarPastas => match self.motor.colecao_juntar() {
                Ok(Some(p)) => {
                    self.avisar(
                        trf!(
                            "Agora é uma pasta só: {p}. Nenhum arquivo saiu do lugar.",
                            p = p.display().to_string()
                        ),
                        false,
                    );
                    self.colecao_mudou(cx);
                }
                Ok(None) => {}
                Err(e) => self.avisar(trf!("Não deu para gravar: {e}", e = e), true),
            },
            AcaoConfig::DesfazerJuntar => match self.motor.colecao_desfazer() {
                Ok(true) => {
                    self.avisar(tr!("As pastas voltaram a ser como antes."), false);
                    self.colecao_mudou(cx);
                }
                Ok(false) => {}
                Err(e) => self.avisar(trf!("Não deu para gravar: {e}", e = e), true),
            },
            AcaoConfig::RecusarJuntar => {
                if let Err(e) = self.motor.colecao_recusar() {
                    self.avisar(trf!("Não deu para gravar: {e}", e = e), true);
                }
            }
            AcaoConfig::AdicionarPasta => {
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: true,
                    prompt: Some(tr!("Adicionar à coleção").into()),
                });
                cx.tarefa(async move |this, cx| {
                    let Ok(Ok(Some(pastas))) = rx.await else { return };
                    let _ = this.update(cx, |me, cx| {
                        let mut novas = 0;
                        let r = me.motor.mudar_config(|c| {
                            for p in pastas {
                                let ja = c.biblioteca.pastas.iter().any(|x| {
                                    p.starts_with(x) || x.to_string_lossy().eq_ignore_ascii_case(&p.to_string_lossy())
                                });
                                if !ja {
                                    c.biblioteca.pastas.push(p);
                                    novas += 1;
                                }
                            }
                        });
                        match r {
                            Ok(()) if novas > 0 => {
                                me.tocar_som(Som::Chegou);
                                me.atualizar_colecao(cx);
                            }
                            Ok(()) => {
                                me.avisar(tr!("Essa pasta já está na coleção (ou dentro de uma que está)."), false)
                            }
                            Err(e) => me.avisar(trf!("Não deu para gravar: {e}", e = e), true),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoConfig::RemoverPasta(i) => {
                let i = *i;
                let mut tirada = None;
                let r = self.motor.mudar_config(|c| {
                    if i < c.biblioteca.pastas.len() {
                        tirada = Some(c.biblioteca.pastas.remove(i));
                    }
                });
                if let Err(e) = r {
                    self.avisar(trf!("Não deu para gravar: {e}", e = e), true);
                } else if let Some(p) = tirada {
                    self.avisar(
                        trf!(
                            "{a0} saiu da coleção. Os arquivos continuam no disco.",
                            a0 = p.display()
                        ),
                        false,
                    );
                    self.atualizar_colecao(cx);
                }
            }
            AcaoConfig::AbrirPasta(p) => abrir_no_sistema(p),
            AcaoConfig::Atualizar => self.atualizar_colecao(cx),
            AcaoConfig::MenuSaida => {
                let atual = self.motor.config().audio.dispositivo.clone();
                let mut itens = vec![{
                    let mut i = crate::dialogos::ItemSuspenso::novo(
                        "speaker",
                        tr!("Padrão do Windows"),
                        crate::app::Acao::Config(AcaoConfig::Saida(String::new())),
                    );
                    i.marcado = atual.is_empty();
                    i
                }];
                for d in self.player.dispositivos() {
                    let mut i = crate::dialogos::ItemSuspenso::novo(
                        "speaker",
                        if d.padrao {
                            trf!("{a0} (padrão agora)", a0 = d.nome)
                        } else {
                            d.nome.clone()
                        },
                        crate::app::Acao::Config(AcaoConfig::Saida(d.id.clone())),
                    );
                    i.marcado = d.id == atual;
                    itens.push(i);
                }
                let (x, y) = self.ponto_menu;
                self.abrir_suspenso(itens, x - 300.0, y + 14.0, 340.0);
            }
            AcaoConfig::Saida(id) => {
                let id = id.clone();
                self.player
                    .definir_dispositivo(if id.is_empty() { None } else { Some(id.clone()) });
                let _ = self.motor.mudar_config(|c| c.audio.dispositivo = id);
                self.fechar_suspenso();
                self.tocar_som(Som::Enviado);
            }
            AcaoConfig::ModoRg(m) => {
                let m = (*m).to_owned();
                let _ = self.motor.mudar_config(|c| c.audio.replaygain = m);
                aplicar_audio(&self.player, &self.motor.config().audio);
            }
            AcaoConfig::MenuPredefinido => {
                let atual = self.motor.config().audio.eq_predefinido.clone();
                let itens = PREDEFINIDOS
                    .iter()
                    .enumerate()
                    .map(|(i, (n, _))| {
                        let mut it = crate::dialogos::ItemSuspenso::novo(
                            "sliders-horizontal",
                            i18n::tr(n),
                            crate::app::Acao::Config(AcaoConfig::Predefinido(i)),
                        );
                        it.marcado = *n == atual;
                        it
                    })
                    .collect();
                let (x, y) = self.ponto_menu;
                self.abrir_suspenso(itens, x - 200.0, y + 14.0, 240.0);
            }
            AcaoConfig::Predefinido(i) => {
                if let Some((n, g)) = PREDEFINIDOS.get(*i) {
                    let _ = self.motor.mudar_config(|c| {
                        c.audio.equalizador = g.to_vec();
                        c.audio.eq_parametrico.clear();
                        c.audio.eq_predefinido = (*n).to_owned();
                        c.audio.eq_ligado = true;
                    });
                    self.animar_bandas();
                    aplicar_audio(&self.player, &self.motor.config().audio);
                }
                self.fechar_suspenso();
            }
            AcaoConfig::MenuAutoEq => {
                let itens = vec![
                    crate::dialogos::ItemSuspenso::novo(
                        "folder-open",
                        tr!("Abrir arquivo do AutoEQ…"),
                        crate::app::Acao::Config(AcaoConfig::AutoEqArquivo),
                    ),
                    crate::dialogos::ItemSuspenso::novo(
                        "clipboard-paste",
                        tr!("Colar perfil do AutoEQ"),
                        crate::app::Acao::Config(AcaoConfig::AutoEqColar),
                    ),
                ];
                let (x, y) = self.ponto_menu;
                self.abrir_suspenso(itens, x - 230.0, y + 14.0, 250.0);
            }
            AcaoConfig::AutoEqArquivo => {
                self.fechar_suspenso();
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some(tr!("Importar").into()),
                });
                cx.tarefa(async move |this, cx| {
                    let Ok(Ok(Some(arqs))) = rx.await else { return };
                    let Some(arq) = arqs.into_iter().next() else { return };
                    let _ = this.update(cx, |me, cx| {
                        me.importar_autoeq_de(&arq);
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoConfig::AutoEqColar => {
                self.fechar_suspenso();
                match cx.read_from_clipboard().and_then(|c| c.text()) {
                    Some(t) if !t.trim().is_empty() => self.aplicar_autoeq(&t, tr!("perfil colado")),
                    _ => self.recusar(tr!(
                        "A área de transferência está vazia. Copie o texto do ParametricEQ ou do GraphicEQ do AutoEQ."
                    )),
                }
            }
            AcaoConfig::AutoEqDe(arq) => self.importar_autoeq_de(&arq.clone()),
            AcaoConfig::Eq(e) => self.acao_eq(e.clone()),
            AcaoConfig::ZerarEq => {
                let _ = self.motor.mudar_config(|c| {
                    c.audio.equalizador = vec![0.0; 10];
                    c.audio.eq_parametrico.clear();
                    c.audio.eq_predefinido = "Plano".into();
                });
                self.animar_bandas();
                aplicar_audio(&self.player, &self.motor.config().audio);
            }
            AcaoConfig::NovoItem(l) => self.abrir_dialogo_servico(Dialogo::ItemDeLista(*l), window, cx),
            AcaoConfig::TirarItem(l, i) => {
                let (l, i) = (*l, *i);
                let _ = self.motor.mudar_config(|c| {
                    let v = l.lista_mut(c);
                    if i < v.len() {
                        v.remove(i);
                    }
                });
                if l == Lista::IgnorarRede {
                    self.motor.sincronia_avaliar();
                    self.aparelhos_recarregar(cx);
                } else {
                    self.carregar_colecao(cx);
                }
            }
            AcaoConfig::Atalho(i) => self.abrir_dialogo_servico(Dialogo::Atalho(*i), window, cx),
            AcaoConfig::MigrarSimular => self.migracao_simular(cx),
            AcaoConfig::MigrarRodar(cmd) => self.migracao_rodar(cmd, cx),
            AcaoConfig::AtualizacoesProcurar => self.atualizacoes_procurar(false, false, cx),
            AcaoConfig::AtualizacoesBaixar => self.atualizacoes_baixar(cx),
            AcaoConfig::AtualizacoesPagina => {
                if let crate::instalar_ui::Atualizacao::Achou(Ok(engine::atualizacoes::Estado::Nova(l))) =
                    &self.atualizacao
                    && !l.pagina.is_empty()
                {
                    cx.open_url(&l.pagina);
                }
            }
            AcaoConfig::InstalarAqui => self.instalar_aqui(cx),
            AcaoConfig::Diagnostico => {
                let motor = self.motor.clone();
                let s = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let nome = format!("diagnostico-{s}.zip");
                let saida = motor.locais().dados.join(nome);
                cx.tarefa(async move |this, cx| {
                    let r = cx
                        .background_executor()
                        .rodar(async move { engine::diagnostico::gerar(&motor, &saida) })
                        .await;
                    let _ = this.update(cx, |me, cx| {
                        match r {
                            Ok(p) => {
                                crate::app::mostrar_na_pasta(&p.to_string_lossy());
                                me.avisar(tr!("Pacote de diagnóstico pronto"), false);
                            }
                            Err(e) => me.avisar(trf!("Não deu para gerar o pacote: {e}", e = e.to_string()), true),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoConfig::AtalhosPadrao => {
                let _ = self
                    .motor
                    .mudar_config(|c| c.sistema.atalhos = engine::config::Atalhos::default());
                self.integracao.avisar_atalhos = true;
                self.reconfigurar_integracao();
            }
            AcaoConfig::NivelLog(n) => {
                let n = (*n).to_owned();
                let _ = self.motor.mudar_config(|c| c.logs.nivel = n);
            }
            AcaoConfig::AbrirDados => abrir_no_sistema(&self.motor.locais().dados),
            AcaoConfig::PcAcordado(q) => {
                let q = *q;
                let _ = self.motor.mudar_config(|c| c.streaming.pc_acordado = q);
            }
            AcaoConfig::CacheDoStreaming(n) => {
                let n = *n;
                let _ = self.motor.mudar_config(|c| c.streaming.cache_gb = n);
            }
            AcaoConfig::LigarIpv6(guid) => {
                if std::mem::replace(&mut self.config.ipv6_ligando, true) {
                    return;
                }
                let guid = guid.clone();
                cx.tarefa(async move |este, cx| {
                    let r = cx
                        .background_executor()
                        .rodar(async move { sync::ipv6::ligar(&guid) })
                        .await;
                    let _ = este.update(cx, |a, cx| {
                        a.config.ipv6_ligando = false;
                        a.config.ipv6 = None;
                        match r {
                            sync::ipv6::Ligar::Feito => a.tocar_som(Som::Chegou),
                            sync::ipv6::Ligar::Recusado => {}
                            sync::ipv6::Ligar::Falhou => a.avisar(tr!("O Windows não ligou o IPv6"), true),
                        }
                        cx.notify();
                    });
                    // o roteador leva uns segundos para dar o endereço
                    if r == sync::ipv6::Ligar::Feito {
                        for _ in 0..15 {
                            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
                            let _ = este.update(cx, |a, cx| {
                                a.config.ipv6 = None;
                                cx.notify();
                            });
                        }
                    }
                })
                .detach();
            }
            AcaoConfig::EsvaziarCacheDoStreaming => {
                self.motor.esvaziar_cache_de_ouvir();
                self.config.cache_ouvir = None;
                self.tocar_som(Som::Chegou);
            }
            AcaoConfig::VoltarCopia(p) => {
                if self.config.volta_armada.as_ref() != Some(p) {
                    self.config.volta_armada = Some(p.clone());
                    self.tocar_som(Som::Atencao);
                    return;
                }
                let banco = self.motor.locais().banco();
                let copia = core_store::copias::listar(&banco).into_iter().find(|c| c.arquivo == *p);
                self.config.volta_armada = None;
                match copia.map(|c| core_store::copias::pedir_volta(&banco, Some(&c))) {
                    // a volta acontece com tudo fechado (main.rs); se algo ainda segurar o banco, na próxima abertura
                    Some(Ok(())) => cx.quit(),
                    _ => self.tocar_som(Som::Atencao),
                }
            }
            AcaoConfig::Acento(a) => {
                let a = a.clone();
                let _ = self.motor.mudar_config(|c| c.interface.acento = a);
                self.aparencia.cor_windows = crate::sistema::cor_do_windows();
                self.tocar_som(Som::Chegou);
                self.recalcular_acento(cx);
            }
            AcaoConfig::MenuIdioma => {
                let atual = self.motor.config().interface.idioma.clone();
                let mut itens = vec![
                    crate::dialogos::ItemSuspenso::novo(
                        "monitor",
                        nome_idioma("sistema"),
                        crate::app::Acao::Config(AcaoConfig::Idioma("sistema".into())),
                    )
                    .marcado(atual.is_empty() || atual == "sistema"),
                ];
                for (k, _, _) in i18n::oferecidos() {
                    itens.push(
                        crate::dialogos::ItemSuspenso::novo(
                            "languages",
                            nome_idioma(k),
                            crate::app::Acao::Config(AcaoConfig::Idioma((*k).into())),
                        )
                        .marcado(atual == *k),
                    );
                }
                let (x, y) = self.ponto_menu;
                self.abrir_suspenso(itens, x - 120.0, y + 14.0, 260.0);
            }
            AcaoConfig::Idioma(k) => {
                let k = k.clone();
                let _ = self.motor.mudar_config(|c| c.interface.idioma = k.clone());
                i18n::definir(&k);
                self.tocar_som(Som::Chegou);
                // tudo o que se desenha relê o idioma; recarregar também refaz o que ficou guardado
                self.recarregar_visual(window, cx);
            }
            AcaoConfig::TamanhoInterface(k) => {
                let _ = self.motor.mudar_config(|c| c.interface.tamanho = k.clone());
                crate::zoom::reaplicar(k, self.motor.config().interface.tamanho_texto, self.integracao.hwnd);
            }
            AcaoConfig::TamanhoTexto(k) => {
                let k = *k;
                let _ = self.motor.mudar_config(|c| c.interface.tamanho_texto = k);
                self.reaplicar_tamanhos(window, cx);
            }
            AcaoConfig::ModoToque(k) => {
                let k = (*k).to_owned();
                let _ = self.motor.mudar_config(|c| c.acessibilidade.toque = k);
            }
            AcaoConfig::AltoContraste(k) => {
                let k = (*k).to_owned();
                let _ = self.motor.mudar_config(|c| c.acessibilidade.alto_contraste = k);
                self.acesso.reler_windows();
            }
            AcaoConfig::AcessibilidadePadrao => {
                let _ = self.motor.mudar_config(|c| {
                    let fabrica = engine::config::Interface::default();
                    c.acessibilidade = Default::default();
                    c.interface.tamanho_texto = fabrica.tamanho_texto;
                    c.interface.reduzir_movimento = fabrica.reduzir_movimento;
                });
                self.acesso.reler_windows();
                self.reler_movimento(cx);
                self.reaplicar_tamanhos(window, cx);
                self.tocar_som(Som::Chegou);
            }
            AcaoConfig::Pacote(nome) => self.trocar_pacote(nome.clone(), window, cx),
            AcaoConfig::MenuPacote => {
                let atual = crate::pacote::dir()
                    .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
                    .unwrap_or_default();
                let mut itens = vec![
                    crate::dialogos::ItemSuspenso::novo(
                        "palette",
                        tr!("Padrão do Audiophile"),
                        crate::app::Acao::Config(AcaoConfig::Pacote(String::new())),
                    )
                    .marcado(atual.is_empty()),
                ];
                for p in crate::pacote::todos(&self.motor.locais().temas()) {
                    let rotulo = if p.erro.is_some() {
                        trf!("{a0} (com erro)", a0 = p.nome)
                    } else {
                        p.nome.clone()
                    };
                    let marcado = p.pasta == atual;
                    itens.push(
                        crate::dialogos::ItemSuspenso::novo(
                            "package",
                            rotulo,
                            crate::app::Acao::Config(AcaoConfig::Pacote(p.pasta)),
                        )
                        .marcado(marcado),
                    );
                }
                let (x, y) = self.ponto_menu;
                self.abrir_suspenso(itens, x, y, 280.0);
            }
            AcaoConfig::NovoPacote => match crate::pacote::criar_exemplo(&self.motor.locais().temas()) {
                Ok(d) => {
                    let nome = d
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.trocar_pacote(nome, window, cx);
                    abrir_no_sistema(&d.join("tokens.toml"));
                    self.avisar(
                        tr!("Pacote criado. Edite o tokens.toml e salve: o app aplica na hora."),
                        false,
                    );
                }
                Err(e) => self.avisar(trf!("Não deu para criar o pacote: {e}", e = e), true),
            },
            AcaoConfig::EstiloVis(e) => {
                let e = (*e).to_owned();
                let _ = self.motor.mudar_config(|c| c.interface.visualizador_estilo = e);
            }
            AcaoConfig::FpsVis(f) => {
                let f = *f;
                let _ = self.motor.mudar_config(|c| c.interface.visualizador_fps = f);
            }
            AcaoConfig::MiniEstilo(k) => {
                let k = (*k).to_owned();
                let _ = self.motor.mudar_config(|c| c.tocando.mini_estilo = k);
            }
            AcaoConfig::AlbunsPor(k) => {
                let k = (*k).to_owned();
                if self.motor.config().biblioteca.albuns_por != k {
                    let _ = self.motor.mudar_config(|c| c.biblioteca.albuns_por = k);
                    self.carregar_colecao(cx);
                }
            }
            AcaoConfig::CapaPlaylist(t) => {
                let t = (*t).to_owned();
                let _ = self.motor.mudar_config(|c| c.vista.capa_playlist = t);
            }
            AcaoConfig::Capa(t) => {
                let t = (*t).to_owned();
                let _ = self.motor.mudar_config(|c| c.vista.capa = t);
                self.tocar_som(Som::Chegou);
            }
            AcaoConfig::AbrirTemas => {
                let d = self.motor.locais().temas();
                let _ = std::fs::create_dir_all(&d);
                abrir_no_sistema(&d);
            }
        }
        cx.notify();
    }

    /// Menu do cabeçalho da lista de faixas: liga e desliga colunas.
    pub fn menu_colunas(&mut self, x: f32, y: f32) {
        let cfg = self.motor.config();
        let itens = crate::render::COLUNAS
            .iter()
            .map(|&(k, _, rotulo, _, _)| {
                crate::dialogos::ItemSuspenso::novo(
                    "columns-3",
                    i18n::tr(rotulo),
                    crate::app::Acao::Config(AcaoConfig::Alternar(Chave::Coluna(k))),
                )
                .marcado(Chave::Coluna(k).ler(&cfg))
            })
            .collect();
        self.abrir_suspenso(itens, x, y, 220.0);
    }

    /// Troca o pacote de tema sem reabrir o app.
    pub fn trocar_pacote(&mut self, nome: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(e) = crate::pacote::preparar(&self.motor.locais().temas(), nome.trim()) {
            self.avisar(trf!("Não deu para gravar: {e}", e = e), true);
            return;
        }
        let n = nome.clone();
        if let Err(e) = self.motor.mudar_config(|c| c.interface.pacote = n) {
            self.avisar(trf!("Não deu para gravar: {e}", e = e), true);
            return;
        }
        let dir = (!nome.trim().is_empty()).then(|| self.motor.locais().temas().join(nome.trim()));
        crate::pacote::definir(dir);
        self.config.pacotes_vistos.0 = None;
        self.tocar_som(Som::Chegou);
        self.recarregar_visual(window, cx);
    }

    /// O tamanho do texto mudou: as letras pelos tokens, e o que passa de 140% pela escala da interface.
    fn reaplicar_tamanhos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let c = self.motor.config();
        crate::zoom::reaplicar(&c.interface.tamanho, c.interface.tamanho_texto, self.integracao.hwnd);
        self.recarregar_visual(window, cx);
    }

    /// Relê tokens (pacote, escala do texto) e fontes, e refaz tema e acento em mola.
    pub fn recarregar_visual(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let escala = self.motor.config().interface.tamanho_texto;
        let mut aviso = crate::tokens::recarregar(escala);
        // R7.13: o layout do pacote; o primeiro problema vira aviso
        if let Some(a) = crate::layout::recarregar().into_iter().next() {
            aviso.get_or_insert(a);
        }
        let fontes = crate::pacote::fontes();
        if !fontes.is_empty()
            && cx
                .text_system()
                .add_fonts(fontes.into_iter().map(std::borrow::Cow::Owned).collect())
                .is_err()
        {
            aviso.get_or_insert_with(|| tr!("Uma fonte do pacote de tema não carregou; usando a Figtree.").into());
        }
        aviso = aviso.or_else(|| crate::pacote::avisos().into_iter().next());
        self.aparencia.pacote_assinatura = crate::pacote::assinatura();
        let m = self.aparencia.modo_tema;
        self.mudar_tema(m, window);
        self.recalcular_acento(cx);
        if let Some(a) = aviso {
            self.recusar(a);
        }
        window.refresh();
    }

    /// O que muda fora do arquivo quando uma opção muda.
    fn depois_de_mudar(&mut self, k: Chave, cx: &mut Context<Self>) {
        match k {
            Chave::EqLigado | Chave::EvitarCorte | Chave::Crossfade => {
                aplicar_audio(&self.player, &self.motor.config().audio)
            }
            Chave::ObservarPastas => self.reiniciar_observador(),
            // a esteira recebe os ajustes novos (ou liga/desliga)
            Chave::Esteira(_) => self.esteira_aplicar(Ok(())),
            // o servidor lê a configuração a cada pareamento; a tela mostra (ou esconde) o QR
            Chave::AceitarPareamento => self.aparelhos_recarregar(cx),
            // o filtro e a lista de faixas são montados pela coleção: remonta
            Chave::BuscaAproximada | Chave::EsconderDuplicadas => self.carregar_colecao(cx),
            Chave::Tela(t) => {
                // escondeu a tela aberta: vai para o início
                if !Chave::Tela(t).ler(&self.motor.config()) && self.tela.chave() == t {
                    self.ir(crate::app::Tela::Inicio);
                }
            }
            Chave::GravarNosArquivos if k.ler(&self.motor.config()) => self.avisar(
                tr!("As próximas estrelas vão também para os arquivos (FLAC, Ogg, MP3, WAV). As antigas ficam só no banco."),
                false,
            ),
            _ => {}
        }
        cx.notify();
    }

    /// Deslizador arrastado: muda o valor (a gravação no arquivo fica para quando soltar).
    pub fn ajustar(&mut self, aj: Ajuste, fracao: f32) {
        let v = aj.de_fracao(fracao);
        let mut c = engine::Config::clone(&self.motor.config());
        if (aj.ler(&c) - v).abs() < f32::EPSILON {
            return;
        }
        aj.mudar(&mut c, v);
        self.config.em_edicao = Some(c.clone());
        aplicar_audio(&self.player, &c.audio);
        self.alvo(&format!("aj_{aj:?}"), "snappy", aj.fracao(v));
    }

    /// Soltou o deslizador: grava.
    pub fn soltar_ajuste(&mut self) {
        self.config.arrastando_ajuste = None;
        if let Some(c) = self.config.em_edicao.take() {
            let _ = self.motor.mudar_config(|x| *x = c);
        }
    }

    /// Valor mostrado por um deslizador (o que está sendo arrastado ganha do arquivo).
    pub fn valor_ajuste(&self, aj: Ajuste) -> f32 {
        match &self.config.em_edicao {
            Some(c) => aj.ler(c),
            None => aj.ler(&self.motor.config()),
        }
    }

    fn importar_autoeq_de(&mut self, arq: &std::path::Path) {
        match std::fs::read(arq) {
            Ok(b) => {
                let nome = core_audio::autoeq::nome_do_arquivo(&arq.to_string_lossy());
                self.aplicar_autoeq(&String::from_utf8_lossy(&b), &nome);
            }
            Err(e) => self.avisar(trf!("Não consegui abrir o arquivo: {e}", e = e), true),
        }
    }

    /// Ajusta as 10 bandas ao perfil do AutoEQ e liga o equalizador.
    pub fn aplicar_autoeq(&mut self, texto: &str, nome: &str) {
        let p = match core_audio::autoeq::ler(texto) {
            Ok(p) => p,
            Err(e) => {
                self.avisar(trf!("Não deu para ler o perfil: {e}.", e = e), true);
                return;
            }
        };
        let r = self.motor.mudar_config(|c| {
            c.audio.equalizador = p.ganhos.to_vec();
            // paramétrico toca exato; as barras ficam com a aproximação, só para mostrar
            c.audio.eq_parametrico = p.filtros.iter().map(filtro_cfg).collect();
            c.audio.eq_predefinido = trf!("AutoEQ · {nome}", nome = nome);
            c.audio.eq_ligado = true;
        });
        if let Err(e) = r {
            self.avisar(trf!("Não deu para gravar: {e}", e = e), true);
            return;
        }
        self.animar_bandas();
        aplicar_audio(&self.player, &self.motor.config().audio);
        self.tocar_som(Som::Chegou);
        self.avisar(texto_autoeq(&p, nome), false);
    }

    /// Muda a lista de filtros (o editor paramétrico). `gravar`: vai para o arquivo agora; senão fica em
    /// edição (o arrasto grava ao soltar). Ganhos de ±20 dB, Q de 0,1 a 10, 20 Hz a 20 kHz.
    pub fn mudar_eq(&mut self, gravar: bool, f: impl FnOnce(&mut Vec<engine::config::FiltroEqCfg>)) {
        let mut c = self
            .config
            .em_edicao
            .clone()
            .unwrap_or_else(|| engine::Config::clone(&self.motor.config()));
        let mut l = filtros_editor(&c.audio);
        f(&mut l);
        for x in &mut l {
            x.fc = x.fc.clamp(EQ_MIN_HZ, EQ_MAX_HZ);
            x.ganho = x.ganho.clamp(-20.0, 20.0);
            x.q = x.q.clamp(0.1, 10.0);
        }
        c.audio.eq_parametrico = l;
        c.audio.eq_predefinido = String::new();
        c.audio.eq_ligado = true;
        aplicar_audio(&self.player, &c.audio);
        if gravar {
            self.config.em_edicao = None;
            let _ = self.motor.mudar_config(|x| *x = c);
        } else {
            self.config.em_edicao = Some(c);
        }
    }

    /// Os filtros que a tela mostra agora (o arrasto em curso ganha do arquivo).
    pub fn filtros_na_tela(&self) -> Vec<engine::config::FiltroEqCfg> {
        match &self.config.em_edicao {
            Some(c) => filtros_editor(&c.audio),
            None => filtros_editor(&self.motor.config().audio),
        }
    }

    fn acao_eq(&mut self, a: AcaoEq) {
        let n = self.filtros_na_tela().len();
        match a {
            AcaoEq::Tipo(i, t) => self.mudar_eq(true, |l| {
                if let Some(x) = l.get_mut(i) {
                    x.tipo = t.into();
                    // prateleiras com o Q de uma rampa suave (0,71), como no AutoEQ
                    if t != "PK" && x.q > 1.0 {
                        x.q = std::f64::consts::FRAC_1_SQRT_2;
                    }
                }
            }),
            AcaoEq::Passo(i, campo, s) => self.mudar_eq(true, |l| {
                if let Some(x) = l.get_mut(i) {
                    let s = f64::from(s);
                    match campo {
                        CampoEq::Freq => x.fc = eq_fc(eq_x(x.fc * 2f64.powf(s / 6.0))),
                        CampoEq::Ganho => x.ganho = ((x.ganho + 0.5 * s) * 2.0).round() / 2.0,
                        CampoEq::Q => x.q = (x.q * 1.1f64.powf(s) * 100.0).round() / 100.0,
                    }
                }
            }),
            AcaoEq::Adicionar if n < EQ_MAX_FILTROS => {
                let l = self.filtros_na_tela();
                let mut xs: Vec<f32> = l.iter().map(|f| eq_x(f.fc)).collect();
                xs.push(0.0);
                xs.push(1.0);
                xs.sort_by(f32::total_cmp);
                let meio = xs
                    .windows(2)
                    .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))
                    .map_or(0.5, |w| (w[0] + w[1]) / 2.0);
                self.mudar_eq(true, |l| {
                    l.push(engine::config::FiltroEqCfg {
                        tipo: "PK".into(),
                        fc: eq_fc(meio),
                        ganho: 0.0,
                        q: std::f64::consts::SQRT_2,
                    });
                });
                self.config.eq_sel = n;
            }
            AcaoEq::Adicionar => self.recusar(trf!("No máximo {n} filtros", n = EQ_MAX_FILTROS)),
            AcaoEq::Remover(i) if i < n => {
                self.mudar_eq(true, |l| {
                    l.remove(i);
                });
                self.config.eq_sel = self.config.eq_sel.min(n.saturating_sub(2));
            }
            AcaoEq::Remover(_) => {}
        }
    }

    /// Clique no gráfico: pega o ponto mais perto (até 16 px) e começa a arrastar; dois cliques no vazio
    /// criam um filtro ali; o botão direito num ponto o tira.
    pub fn clique_eq(&mut self, pos: gpui_kit::Point<gpui_kit::Pixels>, direito: bool, cliques: usize) {
        let b = self.config.eq_caixa.get();
        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
        if w < 1.0 || h < 1.0 {
            return;
        }
        let (px_, py_) = (
            f32::from(pos.x) - f32::from(b.origin.x),
            f32::from(pos.y) - f32::from(b.origin.y),
        );
        let l = self.filtros_na_tela();
        let r = eq_faixa(
            eq_curva(&l, 200)
                .iter()
                .chain(l.iter().map(|f| &f.ganho))
                .fold(0.0, |m, g| m.max(g.abs())),
        );
        let perto = l
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let (x, y) = (eq_x(f.fc) * w, eq_y(f.ganho, r) * h);
                (i, (x - px_).hypot(y - py_))
            })
            .filter(|&(_, d)| d <= 16.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        match (perto, direito) {
            (Some(i), true) => self.acao_eq(AcaoEq::Remover(i)),
            (Some(i), false) => {
                self.config.eq_sel = i;
                self.config.eq_arrasto = Some((i, r));
            }
            (None, false) if cliques >= 2 && l.len() < EQ_MAX_FILTROS => {
                let (fc, g) = (eq_fc(px_ / w), eq_g(py_ / h, r));
                self.mudar_eq(true, |l| {
                    l.push(engine::config::FiltroEqCfg {
                        tipo: "PK".into(),
                        fc,
                        ganho: g,
                        q: std::f64::consts::SQRT_2,
                    });
                });
                self.config.eq_sel = l.len();
            }
            _ => {}
        }
    }

    /// Arrastando um ponto: frequência e ganho seguem o mouse (grava ao soltar).
    pub fn arrastar_eq(&mut self, pos: gpui_kit::Point<gpui_kit::Pixels>) {
        let Some((i, r)) = self.config.eq_arrasto else { return };
        let b = self.config.eq_caixa.get();
        let (w, h) = (f32::from(b.size.width).max(1.0), f32::from(b.size.height).max(1.0));
        let fc = eq_fc((f32::from(pos.x) - f32::from(b.origin.x)) / w);
        let g = eq_g((f32::from(pos.y) - f32::from(b.origin.y)) / h, r);
        self.mudar_eq(false, |l| {
            if let Some(x) = l.get_mut(i) {
                x.fc = fc;
                x.ganho = g;
            }
        });
    }

    /// Soltou o ponto: grava.
    pub fn soltar_eq(&mut self) {
        self.config.eq_arrasto = None;
        if let Some(c) = self.config.em_edicao.take() {
            let _ = self.motor.mudar_config(|x| *x = c);
        }
    }

    /// Roda do mouse num ponto (ou no escolhido): o Q (mais estreito para cima).
    /// A roda em cima de um ponto muda o Q dele; fora dos pontos devolve `false` e a página rola.
    pub fn roda_eq(&mut self, pos: gpui_kit::Point<gpui_kit::Pixels>, sobe: bool) -> bool {
        let b = self.config.eq_caixa.get();
        let (w, h) = (f32::from(b.size.width).max(1.0), f32::from(b.size.height).max(1.0));
        let l = self.filtros_na_tela();
        let r = eq_faixa(
            eq_curva(&l, 200)
                .iter()
                .chain(l.iter().map(|f| &f.ganho))
                .fold(0.0, |m, g| m.max(g.abs())),
        );
        let (px_, py_) = (
            f32::from(pos.x) - f32::from(b.origin.x),
            f32::from(pos.y) - f32::from(b.origin.y),
        );
        let alvo = l
            .iter()
            .enumerate()
            .map(|(i, f)| (i, (eq_x(f.fc) * w - px_).hypot(eq_y(f.ganho, r) * h - py_)))
            .filter(|&(_, d)| d <= 24.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        let Some(alvo) = alvo else { return false };
        self.config.eq_sel = alvo;
        self.acao_eq(AcaoEq::Passo(alvo, CampoEq::Q, if sobe { 1 } else { -1 }));
        true
    }

    fn animar_bandas(&mut self) {
        let c = self.motor.config();
        for i in 0..10 {
            let aj = Ajuste::Banda(i);
            self.alvo(&format!("aj_{aj:?}"), "bouncy", aj.fracao(aj.ler(&c)));
        }
    }

    /// Revê as pastas da coleção numa thread de trabalho; o progresso chega pelos eventos do motor.
    /// A pasta da coleção mudou (escolhida, juntada ou desfeita): relê a coleção, a esteira e o compartilhado.
    /// A pessoa escolheu a pasta da coleção: ela vira a pasta de tudo, compartilhada no Soulseek inclusive.
    pub fn colecao_escolhida(&mut self, p: PathBuf, cx: &mut Context<Self>) {
        use engine::colecao::Problema;
        let problema = engine::colecao::problema(&p);
        if problema == Some(Problema::Pessoal) {
            self.recusar(
                tr!(
                    "Essa pasta não serve: ela guarda também as suas coisas, e o Soulseek compartilharia todo áudio que houver nela, até as suas gravações. Escolha uma pasta só de música, ou crie uma nova."
                )
            );
            self.tocar_som(Som::Atencao);
            return;
        }
        if let Err(e) = self.motor.colecao_definir(p) {
            self.avisar(trf!("Não deu para gravar: {e}", e = e), true);
            return;
        }
        self.tocar_som(Som::Chegou);
        self.colecao_mudou(cx);
        if problema == Some(Problema::SemGravar) {
            self.recusar(
                tr!(
                    "O Windows não deixa gravar nessa pasta: dá para ouvir o que está nela, mas o que você baixar não vai chegar. Prefira outra."
                )
            );
        }
    }

    pub fn colecao_mudou(&mut self, cx: &mut Context<Self>) {
        // em silêncio se não há música nova: "nada mudou nas pastas" não diz nada a quem acabou de escolher
        self.reler_colecao = self.atualizando;
        self.atualizar_colecao_com(false, cx);
        self.esteira_aplicar(Ok(()));
        if self.motor.config().soulseek.ligado {
            if self.slsk.rx.is_none() {
                self.slsk_ligar(cx);
            } else {
                self.motor.soulseek_pedir(engine::soulseek::Pedido::Reescanear);
            }
            self.slsk.compartilhado.0 = true;
        }
        self.guia.sujo = true;
    }

    pub fn atualizar_colecao(&mut self, cx: &mut Context<Self>) {
        self.atualizar_colecao_com(true, cx);
    }

    /// Ao abrir o app: revê a coleção em silêncio (só avisa se algo mudou com o app fechado). Antes o app
    /// só via o que mudava com ele aberto; o que entrava ou saía das pastas com ele fechado ficava de fora
    /// até alguém clicar em "Atualizar".
    pub fn atualizar_colecao_ao_abrir(&mut self, cx: &mut Context<Self>) {
        if !self.motor.config().biblioteca.pastas.is_empty() {
            self.atualizar_colecao_com(false, cx);
        }
    }

    fn atualizar_colecao_com(&mut self, avisar_sem_mudanca: bool, cx: &mut Context<Self>) {
        if self.atualizando {
            return;
        }
        self.atualizando = true;
        self.varredura = Some((String::new(), 0, 0));
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            let r = cx.background_executor().rodar(async move { motor.indexar() }).await;
            let _ = this.update(cx, |me, cx| {
                me.varredura = None;
                me.atualizando = false;
                match r {
                    Ok(rel) => {
                        let (n, m, x): (u64, u64, u64) = rel.iter().fold((0, 0, 0), |a, (_, r)| {
                            (a.0 + r.novos as u64, a.1 + r.alterados as u64, a.2 + r.removidos as u64)
                        });
                        if n + m + x > 0 || avisar_sem_mudanca {
                            me.avisar(
                                if n + m + x == 0 {
                                    tr!("Coleção em dia: nada mudou nas pastas.").to_owned()
                                } else {
                                    trf!(
                                        "Coleção atualizada: {n} novas, {m} alteradas, {x} saíram.",
                                        n = n,
                                        m = m,
                                        x = x
                                    )
                                },
                                false,
                            );
                        }
                        if avisar_sem_mudanca {
                            me.tocar_som(Som::Chegou);
                        }
                    }
                    Err(e) => me.avisar(trf!("Não deu para atualizar a coleção: {e}", e = e), true),
                }
                me.carregar_colecao(cx);
                me.reiniciar_observador();
                if std::mem::take(&mut me.reler_colecao) {
                    me.atualizar_colecao_com(false, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Liga (ou desliga) o observador das pastas, conforme a configuração.
    pub fn reiniciar_observador(&mut self) {
        self.integracao.observador = None;
        let c = self.motor.config().biblioteca.clone();
        if c.observar_pastas && !c.pastas.is_empty() {
            match self.motor.observar() {
                Ok(o) => self.integracao.observador = Some(o),
                Err(e) => tracing::warn!(erro = %e, "observador das pastas"),
            }
        }
    }

    /// Enter / botão principal nos diálogos da tela de configurações.
    pub fn confirmar_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.dialogos.dialogo.as_ref().map(|d| match d {
            Dialogo::ItemDeLista(l) => (Some(*l), None),
            Dialogo::Atalho(i) => (None, Some(*i)),
            _ => (None, None),
        }) {
            Some((Some(Lista::EnderecoAtualizacoes), _)) => {
                let texto = self
                    .servicos
                    .campos
                    .first()
                    .map(|e| e.read(cx).value().trim().to_owned())
                    .unwrap_or_default();
                if !texto.is_empty() && !engine::atualizacoes::endereco_valido(&texto) {
                    self.dialogos.recado = Some(Recado::Erro(tr!("O endereço precisa começar com https://").into()));
                    self.tocar_som(Som::Atencao);
                    return;
                }
                let _ = self.motor.mudar_config(|c| c.atualizacoes.endereco = texto);
                self.atualizacao = Default::default();
                self.tocar_som(Som::Chegou);
                self.fechar_dialogo(window, cx);
            }
            Some((Some(Lista::RelayProprio), _)) => {
                let texto = self
                    .servicos
                    .campos
                    .first()
                    .map(|e| e.read(cx).value().trim().to_owned())
                    .unwrap_or_default();
                if !texto.is_empty() && sync::ponto::ler_relay(&texto).is_none() {
                    self.dialogos.recado = Some(Recado::Erro(tr!("O endereço precisa começar com https://").into()));
                    self.tocar_som(Som::Atencao);
                    return;
                }
                let _ = self.motor.mudar_config(|c| c.rede.relay = texto);
                self.tocar_som(Som::Chegou);
                self.fechar_dialogo(window, cx);
                // aplica no canal já aberto, fora da linha da interface (fala com a rede)
                if self.motor.remoto().is_some() {
                    let m = self.motor.clone();
                    let _ = engine::trilha::em_fundo("relay-proprio", move || {
                        if let Err(e) = m.remoto_ligar() {
                            tracing::warn!(erro = %e, "relay próprio");
                        }
                    });
                }
            }
            Some((Some(Lista::NomePc), _)) => {
                let texto = self
                    .servicos
                    .campos
                    .first()
                    .map(|e| e.read(cx).value().trim().to_owned())
                    .unwrap_or_default();
                let _ = self.motor.mudar_config(|c| c.rede.nome = texto);
                self.tocar_som(Som::Chegou);
                self.fechar_dialogo(window, cx);
                if self.motor.remoto().is_some() {
                    self.avisar(tr!("O nome novo vale quando o canal religar"), false);
                }
            }
            Some((Some(l), _)) => {
                let texto = self
                    .servicos
                    .campos
                    .first()
                    .map(|e| e.read(cx).value().to_string())
                    .unwrap_or_default();
                // separadores podem ter espaços de propósito (" & "); os outros, não
                let texto = if l == Lista::Separadores {
                    texto
                } else {
                    texto.trim().to_owned()
                };
                if texto.trim().is_empty() {
                    self.dialogos.recado = Some(Recado::Erro(tr!("Escreva alguma coisa.").into()));
                    self.tocar_som(Som::Atencao);
                    return;
                }
                if l.ler(&self.motor.config())
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(&texto))
                {
                    self.dialogos.recado = Some(Recado::Erro(tr!("Já está na lista.").into()));
                    self.tocar_som(Som::Atencao);
                    return;
                }
                let _ = self.motor.mudar_config(|c| l.lista_mut(c).push(texto));
                self.tocar_som(Som::Chegou);
                self.fechar_dialogo(window, cx);
                if l == Lista::IgnorarRede {
                    self.motor.sincronia_avaliar();
                    self.aparelhos_recarregar(cx);
                } else {
                    self.carregar_colecao(cx);
                }
            }
            Some((_, Some(_))) => self.fechar_dialogo(window, cx),
            _ => {}
        }
    }

    /// Tecla apertada com o diálogo de atalho aberto. Devolve `true` se usou a tecla.
    pub fn tecla_no_atalho(&mut self, k: &gpui_kit::Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(&Dialogo::Atalho(i)) = self.dialogos.dialogo.as_ref() else {
            return false;
        };
        if k.key == "escape" {
            return false;
        }
        // só modificadores: espera a tecla
        if matches!(k.key.as_str(), "control" | "alt" | "shift" | "platform" | "") {
            return true;
        }
        match atalho_da_tecla(k) {
            Some(s) => {
                let c = self.motor.config();
                if let Some(j) = (0..ATALHOS.len()).find(|&j| j != i && atalho(&c, j).eq_ignore_ascii_case(&s)) {
                    self.dialogos.recado =
                        Some(Recado::Erro(trf!("{s} já é “{a0}”.", s = s, a0 = i18n::tr(ATALHOS[j]))));
                    self.tocar_som(Som::Atencao);
                } else {
                    let _ = self.motor.mudar_config(|c| {
                        mudar_atalho(c, i, s.clone());
                        c.sistema.atalhos_globais = true;
                    });
                    self.integracao.avisar_atalhos = true;
                    self.reconfigurar_integracao();
                    self.tocar_som(Som::Chegou);
                    self.fechar_dialogo(window, cx);
                }
            }
            None => {
                self.dialogos.recado = Some(Recado::Erro(
                    tr!("Use Ctrl, Alt ou Win junto com uma letra, número, seta, F1–F24 ou Espaço.").into(),
                ));
                self.tocar_som(Som::Atencao);
            }
        }
        cx.notify();
        true
    }
}

/// Abre uma pasta no gerenciador de arquivos.
pub fn abrir_no_sistema(p: &std::path::Path) {
    if crate::sistema::bancada_bloqueia(&format!("abrir pasta {}", p.display())) {
        return;
    }
    #[cfg(windows)]
    let r = std::process::Command::new("explorer").arg(p).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(p).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(p).spawn();
    if let Err(e) = r {
        tracing::warn!(erro = %e, pasta = %p.display(), "abrir pasta");
    }
}

impl Casca {
    /// R8.7: roda a simulação numa thread de trabalho (copia o perfil para uma pasta temporária).
    pub fn migracao_simular(&mut self, cx: &mut Context<Self>) {
        if self.config.migracao_rodando {
            return;
        }
        self.config.migracao_rodando = true;
        let locais = self.motor.locais().clone();
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move {
                    engine::migracao::simular(&locais, &engine::migracao::Origens::achar()).map_err(|e| e.to_string())
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.config.migracao_rodando = false;
                me.config.migracao_rel = Some(r);
                cx.notify();
            });
        })
        .detach();
    }

    /// R8.7: aplicar, trocar e desfazer mexem no banco e na config: o app abre outra cópia dele com
    /// `--migrar CMD --esperar PID` e fecha; a cópia espera esta sair, faz e segue aberta no relatório.
    pub fn migracao_rodar(&mut self, cmd: &'static str, cx: &mut Context<Self>) {
        if crate::sistema::PORTATIL.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        let pid = std::process::id().to_string();
        match std::process::Command::new(exe)
            .args(["--migrar", cmd, "--esperar", &pid])
            .spawn()
        {
            Ok(_) => cx.quit(),
            Err(e) => self.avisar(trf!("Não deu para recomeçar o app: {e}", e = e), true),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn opcoes_da_esteira_pelo_nome() {
        let mut c = Config::default();
        for k in [
            "ligada",
            "verificar",
            "flac_falso",
            "quarentena_flac_falso",
            "organizar_arquivos",
            "organizar_generos",
            "completar_metadados",
            "revisar_incertas",
            "letras_lrc",
            "letras_online",
            "remocao_propagada",
            "biblioteca_json",
            "playlists_celular",
            "estatisticas_pc",
            "manter_acordado",
        ] {
            let ch = Chave::Esteira(k);
            let antes = ch.ler(&c);
            ch.mudar(&mut c, !antes);
            assert_eq!(ch.ler(&c), !antes, "{k}");
        }
        // nome desconhecido: lê falso e não mexe em nada
        let antes = c.clone();
        Chave::Esteira("nao_existe").mudar(&mut c, true);
        assert!(!Chave::Esteira("nao_existe").ler(&c));
        assert_eq!(c, antes);
    }

    #[test]
    fn deslizador_arredonda_ao_passo() {
        let a = Ajuste::Crossfade;
        assert_eq!(a.de_fracao(0.0), 1.0);
        assert_eq!(a.de_fracao(1.0), 12.0);
        assert_eq!(a.de_fracao(0.5), 6.5);
        assert!((a.fracao(a.de_fracao(0.3)) - 0.3).abs() < 0.05);
        assert_eq!(Ajuste::Preamp.texto(3.0), "+3,0 dB");
        assert_eq!(Ajuste::Banda(0).texto(0.0), "0 dB");
        assert_eq!(Ajuste::LetraTamanho.texto(1.1), "110%");
    }

    #[test]
    fn crossfade_lembra_o_tempo() {
        let mut c = Config::default();
        assert!(!Chave::Crossfade.ler(&c));
        Chave::Crossfade.mudar(&mut c, true);
        assert_eq!(c.audio.crossfade_s, 4.0);
        Ajuste::Crossfade.mudar(&mut c, 7.5);
        Chave::Crossfade.mudar(&mut c, false);
        assert!(!Chave::Crossfade.ler(&c));
        Chave::Crossfade.mudar(&mut c, true);
        assert_eq!(c.audio.crossfade_s, 7.5);
    }

    #[test]
    fn banda_mexida_perde_o_predefinido() {
        let mut c = Config::default();
        Ajuste::Banda(0).mudar(&mut c, 3.0);
        assert!(c.audio.eq_predefinido.is_empty());
        assert!(c.audio.eq_ligado);
        Ajuste::Banda(0).mudar(&mut c, 0.0);
        assert_eq!(c.audio.eq_predefinido, "Plano");
    }

    #[test]
    fn telas_escondidas() {
        let mut c = Config::default();
        assert!(Chave::Tela("generos").ler(&c));
        Chave::Tela("generos").mudar(&mut c, false);
        assert_eq!(c.interface.telas_ocultas, vec!["generos".to_owned()]);
        Chave::Tela("generos").mudar(&mut c, true);
        assert!(c.interface.telas_ocultas.is_empty());
    }

    #[test]
    fn aviso_do_autoeq_conta_o_que_importa() {
        // paramétrico: toca exato, o aviso diz quantos filtros e o que ficou de fora
        let mut p = core_audio::autoeq::ler("Filter 1: ON PK Fc 1000 Hz Gain 3 dB Q 1.41").unwrap();
        assert_eq!(
            texto_autoeq(&p, "HD 600"),
            "AutoEQ de “HD 600” aplicado: 1 filtro, exato"
        );
        p.ignorados = 2;
        assert_eq!(
            texto_autoeq(&p, "HD 600"),
            "AutoEQ de “HD 600” aplicado: 1 filtro, exato; 2 filtros que não são pico nem prateleira ficaram de fora"
        );
        // GraphicEQ: fica nas 10 bandas e o aviso diz o quanto se afastam do perfil
        let mut g = core_audio::autoeq::ler("GraphicEQ: 20 -3; 1000 0; 20000 2").unwrap();
        g.erro_db = 1.14;
        assert_eq!(
            texto_autoeq(&g, "HD 600"),
            "AutoEQ de “HD 600” aplicado; as 10 bandas ficam a ±1,1 dB do perfil"
        );
    }
}
