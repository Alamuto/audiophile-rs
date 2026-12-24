//! As chaves de `--abrir`: cada diálogo, menu e estado que a varredura e a galeria abrem sozinhas.

use crate::dialogos::Dialogo;
use crate::render::*;
use crate::telas::playlists::AcaoLista;
use crate::telas::playlists::desenho::l;
use crate::telas::servicos::AcaoServico;
use core_library::inteligente::{Campo, Ordem, Regras};

/// A página falsa de uma playlist do YouTube (dados inventados), para as capturas sem rede.
const PAGINA_FALSA: &str = include_str!("../../../core-meta/testes/youtube_pagina.html");

/// Tudo o que `abrir_para_captura_agora` sabe abrir. A bancada (docs/BANCADA.md) varre esta lista: um
/// diálogo ou menu novo entra nela aqui, junto do seu caso em `abrir_para_captura_agora`.
pub(crate) const CAPTURAS: &[&str] = &[
    "notificacoes",
    "notificacoes_vazia",
    "notificacoes_longa",
    "playlist_grande",
    "playlist_grande_yt",
    "youtube",
    "youtube_previa",
    "youtube_andamento",
    "youtube_duvidas",
    "plugins",
    "verificador_pasta",
    "verificador_colecao",
    "verificador_trecho",
    "inicio_editar",
    "inicio_albuns",
    "inicio_faixas",
    "substitutas",
    "artista_populares",
    "guia",
    "guia_tocar",
    "guia_acomp",
    "guia_alvo",
    "guia_dialogo",
    "boas_vindas0",
    "boas_vindas1",
    "boas_vindas2",
    "apagar",
    "aparelhos",
    "escolha",
    "artista_foto",
    "cfg_atalho",
    "cfg_item",
    "chegou",
    "esquecidas",
    "faixas_sel",
    "faltam",
    "faltando",
    "lastfm",
    "listenbrainz",
    "discord",
    "lastfm_espera",
    "mais",
    "menu",
    "menu_artista",
    "menu_playlist",
    "nome",
    "nova_regras",
    "nunca",
    "regras",
    "servicos",
    "soulseek_conta",
    "soulseek_criar",
    "soulseek_entrar",
    "soulseek_parado",
    "soulseek_rede",
    "abas",
    "atualizar",
    "atualizar_baixar",
    "barra_mais",
    "comunidade_aviso",
    "comunidade_nota",
    "config_aparelhos",
    "config_esteira",
    "config_esteira_fim",
    "fila_blocos",
    "letra_flut",
    "menu_dormir",
    "menu_esteira",
    "menu_esteira_art",
    "menu_faixa",
    "menu_idioma",
    "menu_nova",
    "migracao_simular",
    "migracao_simular_meio",
    "nomes",
    "pl_dinamica",
    "pl_filtro",
    "plano_downloads",
    "plano_marcado",
    "radio",
    "repetidas",
    "repetidas_sugeridas",
    "repetidas_trecho",
    "soulseek_filtros",
    "soulseek_novo",
    "trocar_foto",
    "soulseek",
    "soulseek_downloads",
    "feedback_queda",
    "feedback_previa",
    "dlg_atalhos",
    "saidas",
    "saidas_andando",
    "saidas_previa",
    "saidas_refazer",
    "dlg_ficha_navegador",
    "dlg_instalar_varios",
    "dlg_editar",
    "dlg_imagens",
    "capa_cheia",
];

impl Casca {
    /// Capturas (`--abrir`), só no build da bancada: abre um menu ou diálogo da R2.5 sem precisar de clique.
    /// Para os casos que não esperam a janela principal desenhar (ela fica minimizada com o mini).
    pub(crate) fn abrir_para_captura_agora(&mut self, qual: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.abrir_inicial = None;
        self.abrir_para_captura(qual, window, cx);
    }

    pub(crate) fn abrir_para_captura(&mut self, qual: &str, window: &mut Window, cx: &mut Context<Self>) {
        let intel = self
            .listas
            .playlists
            .iter()
            .find(|p| !p.regras.is_empty())
            .map(|p| p.id);
        // capturas da R3.6: `soulseek_conta` (sem conta), `soulseek_entrar` (diálogo), `soulseek_novo`
        // (sem buscas) e as abas com dados de exemplo (`soulseek`, `soulseek_downloads`...)
        // capturas da R4.8: `esteira:ID` (o detalhe do pedido; `esteira+:ID` com o Soulseek de exemplo)
        // e `config_esteira` (a seção das configurações)
        // R7.3: `letra_flut` mostra a letra flutuante; `radio` liga a rádio da faixa atual; `barra_mais` abre o "Mais"
        // R7.4: `inicio_editar` abre o Início no modo personalizar; `inicio_albuns` com a pílula Álbuns
        // `inicio_faixas`: o Início com a pílula Faixas (a lista com os filtros)
        if qual == "inicio_editar" || qual == "inicio_albuns" || qual == "inicio_faixas" {
            self.tela = Tela::Inicio;
            match qual {
                "inicio_editar" => self.inicio.editando = true,
                "inicio_albuns" => self.inicio.filtro = "albuns",
                _ => self.inicio.filtro = "faixas",
            }
            return;
        }
        // `guia` (e `guia_tocar`, `guia_acomp`, `guia_alvo`…): o tutorial com fatos de exemplo
        if qual.starts_with("guia") {
            match qual {
                "guia_alvo_plugin" => self.abrir_para_captura("config:10", window, cx),
                "guia_alvo" => self.abrir_para_captura("soulseek_novo", window, cx),
                "guia_dialogo" => self.abrir_dialogo_simples(Dialogo::Ajuda(crate::telas::guia::Topico::Equivalencias)),
                _ => {}
            }
            self.guia_demo(qual);
            return;
        }
        if matches!(
            qual,
            "youtube_duvidas" | "verificador_pasta" | "verificador_colecao" | "verificador_trecho"
        ) {
            crate::bancada::fluxos_abas::captura(self, qual, window, cx);
            return;
        }
        // `spotify` abre a tela; `spotify:ARQUIVO` para na prévia; `spotify_andamento:ARQUIVO` já aplica
        // e `spotify_playlists:ARQUIVO` vai às playlists
        if let Some(r) = qual.strip_prefix("spotify") {
            self.tela = Tela::Spotify;
            if let Some(a) = r.strip_prefix(':') {
                self.spotify_ler(std::path::Path::new(a), cx);
            } else if let Some(a) = r.strip_prefix("_andamento:") {
                self.spotify_demo(std::path::Path::new(a), cx);
            } else if let Some(a) = r.strip_prefix("_playlists:") {
                self.spotify_demo(std::path::Path::new(a), cx);
                self.tela = Tela::Playlists;
            }
            return;
        }
        // `playlist_grande` e `playlist_grande_yt`: o aviso de um link de playlist que pode ter mais (aba Plugins)
        if let Some(r) = qual.strip_prefix("playlist_grande") {
            let youtube = r == "_yt";
            self.tela = Tela::Plugins;
            self.abrir_dialogo_simples(Dialogo::PlaylistGrande {
                link: if youtube {
                    "https://www.youtube.com/playlist?list=PLexemplo0001".into()
                } else {
                    "https://open.spotify.com/playlist/exemplo0001".into()
                },
                nome: "Domingo de Sol".into(),
                n: if youtube { 100 } else { 50 },
                youtube,
            });
            return;
        }
        // `youtube` abre o começo do YouTube; `youtube:PAGINA` para na prévia de uma página salva e
        // `youtube_andamento:PAGINA` já aplica. Sem arquivo (`youtube_previa`, `youtube_andamento`), a bancada
        // usa a página falsa dos testes; nada sai do PC.
        if let Some(r) = qual.strip_prefix("youtube") {
            self.tela = Tela::Spotify;
            self.spotify.youtube = true;
            self.spotify.outro = true;
            let pagina = |a: &str| std::fs::read_to_string(a).ok();
            match r {
                "_previa" => self.youtube_previa_demo(PAGINA_FALSA.to_owned(), cx),
                "_andamento" => self.youtube_demo(PAGINA_FALSA, cx),
                _ => {
                    if let Some(h) = r.strip_prefix(':').and_then(pagina) {
                        self.youtube_previa_demo(h, cx);
                    } else if let Some(h) = r.strip_prefix("_andamento:").and_then(pagina) {
                        self.youtube_demo(&h, cx);
                    }
                }
            }
            return;
        }
        // R7.6: `busca:TEXTO:N` abre a aba Buscar com o texto e a aba de resultado N; `explorar:CHAVE`
        // abre uma categoria do Explorar (chegou, esquecidas, nunca, 1970...)
        if let Some(r) = qual.strip_prefix("busca:") {
            let (q, n) = r.rsplit_once(':').unwrap_or((r, "0"));
            self.tela = Tela::Buscar;
            let q = q.to_owned();
            self.buscar.campo.update(cx, |s, cx| s.set_value(q, window, cx));
            self.buscar.aba = n.parse().unwrap_or(0);
            return;
        }
        // R7.7: `artista:NOME[:ABA]`, `album_sel:N` (álbum N com três faixas selecionadas), `faixa:N[:ABA]`
        if let Some(r) = qual.strip_prefix("artista:") {
            let (nome, aba) = r
                .rsplit_once(':')
                .filter(|(_, a)| a.parse::<usize>().is_ok())
                .unwrap_or((r, "0"));
            self.paginas.artista_aba = aba.parse().unwrap_or(0);
            self.executar(&Acao::AbrirArtistaDoNome(nome.to_owned()), window, cx);
            return;
        }
        if let Some(n) = qual.strip_prefix("album_sel:").and_then(|n| n.parse::<usize>().ok()) {
            self.tela = Tela::Albuns;
            self.executar(&Acao::AbrirAlbum(n), window, cx);
            if let Some(c) = &self.colecao {
                self.colecao_ui.sel = c.albuns[n].faixas.iter().skip(1).take(3).copied().collect();
            }
            return;
        }
        if let Some(r) = qual.strip_prefix("faixa:") {
            let (n, aba) = r.split_once(':').unwrap_or((r, "0"));
            if let Ok(n) = n.parse::<usize>() {
                self.tela = Tela::Albuns;
                self.executar(
                    &Acao::Pagina(crate::telas::paginas::AcaoPagina::AbrirFaixa(n)),
                    window,
                    cx,
                );
                self.paginas.faixa_aba = aba.parse().unwrap_or(0);
            }
            return;
        }
        if let Some(k) = qual.strip_prefix("explorar:") {
            use crate::telas::buscar::Categoria;
            self.tela = Tela::Buscar;
            self.buscar.categoria = match k {
                "chegou" => Some(Categoria::Chegou),
                "esquecidas" => Some(Categoria::Esquecidas),
                "nunca" => Some(Categoria::Nunca),
                d => d.parse().ok().map(Categoria::Decada),
            };
            return;
        }
        // R7.8: a fila em blocos (um álbum tocando, dois "a seguir" e um "na fila"), parada
        if qual == "fila_blocos" {
            let Some(c) = self.colecao.clone() else { return };
            let ids_do = |a: usize| -> Vec<i64> {
                c.albuns
                    .get(a)
                    .map(|al| al.faixas.iter().map(|&i| c.faixas[i].id).collect())
                    .unwrap_or_default()
            };
            self.detalhe = Some(crate::app::Detalhe::Album(0));
            self.tocar_ids(&ids_do(0), 1, false);
            self.player.pausar();
            self.executar(
                &Acao::TocarEmSeguida(ids_do(1).into_iter().take(3).collect()),
                window,
                cx,
            );
            self.executar(&Acao::AdicionarAFila(ids_do(2)), window, cx);
            self.executar(&Acao::Painel(crate::telas::tocando::Painel::Fila), window, cx);
            return;
        }
        // R7.9: uma lista inteligente com fichas de filtro, filtrada pelo primeiro artista
        if qual == "pl_filtro" || qual == "pl_dinamica" {
            use core_library::inteligente::{Op, Regra};
            let nome = tr!("Mais de um minuto");
            let id = match self.listas.playlists.iter().find(|p| p.nome == nome) {
                Some(p) => p.id,
                None => {
                    let r = Regras {
                        todas: true,
                        regras: vec![Regra {
                            campo: Campo::Duracao,
                            op: Op::Maior,
                            valor: "60".into(),
                        }],
                        limite: None,
                        ordem: Ordem::Artista,
                        decrescente: false,
                    };
                    let Ok(id) = self.motor.com_banco(|b| b.criar_playlist(nome, None, &r.para_json())) else {
                        return;
                    };
                    self.recarregar_listas();
                    id
                }
            };
            self.executar(&l(AcaoLista::Selecionar(id)), window, cx);
            if let Some((campo, valor, _)) = self.listas.facetas.first().cloned() {
                self.executar(&l(AcaoLista::Filtrar(Some((campo, valor)))), window, cx);
            }
            if qual == "pl_dinamica" {
                self.executar(&l(AcaoLista::Dinamica), window, cx);
            }
            return;
        }
        // R7.10: o menu ⋯ de uma faixa (na ordem do dicionário), a página com a nova playlist digitada
        // ali dentro e o timer para dormir ligado no menu da barra
        if qual == "menu_faixa" || qual == "menu_nova" {
            self.menu_da_faixa(0, Vec::new(), 760.0, 160.0);
            if qual == "menu_nova" {
                self.executar(&l(AcaoLista::PaginaDoMenu(true)), window, cx);
                self.executar(&l(AcaoLista::NovaNoMenu), window, cx);
                self.playlists
                    .nome
                    .update(cx, |s, cx| s.set_value(tr!("Para a estrada"), window, cx));
            }
            return;
        }
        if qual == "menu_esteira" || qual == "menu_esteira_art" {
            use crate::telas::esteira::AlvoEsteira;
            let alvo = if qual == "menu_esteira" {
                AlvoEsteira::Album(0)
            } else {
                let a = self
                    .colecao
                    .as_ref()
                    .and_then(|c| c.albuns.first())
                    .map(|a| a.artista.clone())
                    .unwrap_or_default();
                AlvoEsteira::Artista(a)
            };
            self.menu_esteira(alvo, 520.0, 300.0);
            return;
        }
        if qual == "menu_idioma" {
            // R8.10: o menu de idiomas (com a marca "a revisar") aberto no meio da janela
            self.ponto_menu = (700.0, 120.0);
            self.executar(&Acao::Config(crate::telas::config::AcaoConfig::MenuIdioma), window, cx);
            return;
        }
        if qual == "menu_dormir" {
            self.escolher_dormir(crate::telas::barra::dormir::EscolhaDormir::Minutos(30));
            self.executar(&Acao::Barra(crate::telas::barra::AcaoBarra::Mais), window, cx);
            return;
        }
        if qual == "letra_flut" {
            self.barra.letra_flutuante = true;
            return;
        }
        if qual == "radio" || qual == "barra_mais" {
            if qual == "radio" {
                self.executar(&Acao::Barra(crate::telas::barra::AcaoBarra::Radio), window, cx);
            }
            self.executar(&Acao::Barra(crate::telas::barra::AcaoBarra::Mais), window, cx);
            return;
        }
        // R7.2: `abas` abre uma ferramenta, um álbum e um artista em abas (e fixa um álbum e uma playlist)
        if qual == "abas" {
            use crate::abas::Lugar;
            use crate::app::{AcaoAba, Detalhe};
            self.executar(&Acao::Aba(AcaoAba::Ferramenta(Tela::Comunidade)), window, cx);
            let pl = self.listas.playlists.first().map(|p| p.id);
            if let Some(id) = pl {
                self.executar(
                    &Acao::Aba(AcaoAba::Nova(Lugar {
                        tela: Tela::Playlists,
                        detalhe: None,
                        playlist: Some(id),
                    })),
                    window,
                    cx,
                );
                self.executar(&Acao::Fixar(format!("pl:{id}")), window, cx);
            }
            let chave = self
                .colecao
                .as_ref()
                .and_then(|c| c.albuns.get(1).map(|a| a.chave.clone()));
            if let Some(k) = chave {
                self.executar(&Acao::Fixar(format!("al:{k}")), window, cx);
            }
            self.executar(
                &Acao::Aba(AcaoAba::Nova(Lugar {
                    tela: Tela::Albuns,
                    detalhe: Some(Detalhe::Album(2)),
                    playlist: None,
                })),
                window,
                cx,
            );
            return;
        }
        if let Some(resto) = qual.strip_prefix("esteira") {
            let (demo, id) = match resto.strip_prefix('+') {
                Some(r) => (true, r),
                None => (false, resto),
            };
            if demo {
                self.slsk_demo("soulseek");
            }
            self.ir(Tela::Esteira);
            if let Some(id) = id.strip_prefix(':') {
                self.esteira.filtro = crate::telas::esteira::Filtro::Todos;
                self.alvo("est_filtro", "smooth", 3.0);
                self.esteira.sel = Some(id.to_owned());
            }
            self.esteira_recarregar(cx);
            return;
        }
        // `plano_downloads`: o diálogo sobre a aba de downloads; `plano_marcado`: com hora e ação marcadas
        if qual == "plano_downloads" || qual == "plano_marcado" {
            use crate::telas::downloads::{AcaoDownloads, AoTerminar};
            self.abrir_para_captura("soulseek_downloads", window, cx);
            self.downloads_ui.depois = AoTerminar::Avisar;
            if qual == "plano_marcado" {
                let _ = self.motor.soulseek_mudar(|c| {
                    c.transferencias.comecar_em = engine::soulseek::proxima_hora("23:59").unwrap_or(0);
                });
                self.downloads_ui.pouco_espaco = Some(900_000_000);
            } else {
                self.executar(&Acao::Downloads(AcaoDownloads::Plano), window, cx);
            }
            return;
        }
        // o sino: `notificacoes` (cheia), `notificacoes_vazia` e `notificacoes_longa` (nomes que não cabem)
        if let Some(q) = qual.strip_prefix("notificacoes") {
            self.notificacoes_demo(match q {
                "_vazia" => "vazia",
                "_longa" => "longa",
                _ => "cheia",
            });
            self.ir(Tela::Notificacoes);
            return;
        }
        // a capa em tela cheia, com a primeira música da coleção (ou uma inventada, na coleção vazia)
        if qual == "capa_cheia" {
            if self.atual.is_none() {
                self.atual_de_captura();
            }
            if !self.tocando.capa_cheia {
                self.executar(&Acao::AlternarCapaCheia, window, cx);
            }
            return;
        }
        // `repetidas`: a tela; `repetidas_sugeridas`: a pergunta da ação em massa
        // `repetidas_trecho`: uma cópia tocando um trecho
        if qual == "repetidas" || qual == "repetidas_sugeridas" || qual == "repetidas_trecho" {
            self.ir(Tela::Repetidas);
            if qual == "repetidas_trecho" {
                let id = self.repetidas().and_then(|g| g.first().map(|g| g.sugerida));
                if let (Some(c), Some(&i)) = (self.colecao.clone(), id.and_then(|id| self.por_id.get(&id))) {
                    self.trecho.demo(&c.faixas[i].caminho, Tela::Repetidas);
                }
            } else if qual != "repetidas" {
                let acao = crate::telas::repetidas::AcaoRepetidas::Sugeridas;
                self.executar(&Acao::Repetidas(acao), window, cx);
            }
            return;
        }
        // `tema:ID`: aplica um tema pronto e mostra a galeria
        if let Some(id) = qual.strip_prefix("tema:") {
            self.abrir_para_captura("config:0", window, cx);
            let acao = crate::telas::config::AcaoConfig::Pacote(id.to_owned());
            self.executar(&Acao::Config(acao), window, cx);
            self.config
                .rolagem
                .set_offset(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(-900.0)));
            return;
        }
        // `trocar_capa:TÍTULO` e `trocar_foto:NOME`: o diálogo, sobre a página do álbum ou do artista
        if let Some((qual, nome)) = qual.split_once(':').filter(|x| x.0.starts_with("trocar_")) {
            use crate::telas::imagens::AcaoImagens;
            if qual == "trocar_foto" {
                self.executar(&Acao::AbrirArtistaDoNome(nome.to_owned()), window, cx);
                self.executar(&Acao::Imagens(AcaoImagens::Foto(nome.to_owned())), window, cx);
            } else if let Some(ai) = self
                .colecao
                .as_ref()
                .and_then(|c| c.albuns.iter().position(|a| a.titulo == nome))
            {
                self.executar(&Acao::AbrirAlbum(ai), window, cx);
                self.executar(&Acao::Imagens(AcaoImagens::Capa(ai)), window, cx);
            }
            return;
        }
        // `nomes`: o diálogo de pastas e nomes; `nomes:MODELO` com um modelo digitado
        if qual == "nomes" || qual.starts_with("nomes:") {
            use crate::telas::nomes::AcaoNomes;
            self.abrir_para_captura("config:2", window, cx);
            self.executar(&Acao::Nomes(AcaoNomes::Abrir), window, cx);
            let modelo = qual.strip_prefix("nomes:").map(str::to_owned);
            if let (Some(m), Some((e, _))) = (modelo, &self.nomes_ui.campo) {
                e.update(cx, |s, cx| s.set_value(m, window, cx));
            }
            return;
        }
        // `verificador`: a tela; `verificador:CAMINHO` já confere
        if let Some(r) = qual.strip_prefix("verificador") {
            self.ir(Tela::Verificador);
            if let Some(a) = r.strip_prefix(':') {
                let acao = crate::telas::verificador::AcaoVerificador::Abrir(vec![a.into()]);
                self.executar(&Acao::Verificador(acao), window, cx);
            }
            return;
        }
        // `editar:N` abre o editor na faixa N; `editar_album:N`, no álbum N
        if let Some(r) = qual.strip_prefix("editar")
            && let (Some((tipo, n)), Some(c)) = (r.split_once(':'), self.colecao.clone())
            && let Ok(n) = n.parse::<usize>()
        {
            let fis = if tipo.is_empty() {
                vec![n]
            } else {
                c.albuns[n].faixas.clone()
            };
            let v = fis.iter().map(|&f| c.faixas[f].caminho.clone()).collect();
            self.executar(&Acao::Editor(crate::telas::editor::AcaoEditor::Abrir(v)), window, cx);
            return;
        }
        // `sugerir:N`: o editor da faixa N, já com o plugin de dados
        if let (Some(n), Some(c)) = (qual.strip_prefix("sugerir:"), self.colecao.clone())
            && let Some(f) = c.faixas.get(n.parse::<usize>().unwrap_or(0))
        {
            let acao = crate::telas::editor::AcaoEditor::AbrirComSugestao(f.caminho.clone());
            self.executar(&Acao::Editor(acao), window, cx);
            return;
        }
        // `procurar:N`: a tela dos plugins na aba N; `procurar:N:TEXTO` já procura
        if let Some(r) = qual.strip_prefix("procurar:") {
            use crate::telas::procurar::{ABAS, AcaoProcurar};
            let (n, q) = r.split_once(':').unwrap_or((r, ""));
            self.ir_pela_aba(Tela::Plugins, window, cx);
            let aba = ABAS[n.parse().unwrap_or(0).min(ABAS.len() - 1)];
            self.executar_procurar(&AcaoProcurar::Aba(aba), cx);
            // as abas de faixa trabalham na primeira da coleção
            let primeira = self.colecao.as_ref().and_then(|c| c.faixas.first());
            self.procurar.alvo = primeira.map(|f| crate::telas::procurar::Alvo {
                caminho: f.caminho.clone(),
                titulo: f.titulo.clone(),
                artista: f.artistas_texto(),
            });
            let campo = self.procurar.campo.clone();
            campo.update(cx, |s, cx| s.set_value(q.to_owned(), window, cx));
            self.executar_procurar(&AcaoProcurar::Ir, cx);
            return;
        }
        // `plugins`: a seção; `plugins:ARQUIVO` e `plugins_navegador:ARQUIVO` perguntam se instala
        if let Some(r) = qual.strip_prefix("plugins") {
            self.ir(Tela::Config);
            self.config.secao = crate::telas::config::Secao::Plugins;
            if r == "_fim" {
                self.config.rolar_fim = 3;
            }
            use crate::telas::plugins::AcaoPlugins;
            let abrir = r.strip_prefix(':').map(|a| AcaoPlugins::Abrir(a.into()));
            let navegador = r
                .strip_prefix("_navegador:")
                .map(|a| AcaoPlugins::NavegadorAbrir(a.into()));
            if let Some(a) = abrir.or(navegador) {
                self.executar(&Acao::Plugins(a), window, cx);
            }
            return;
        }
        if qual.starts_with("saidas") {
            self.ir(Tela::Config);
            self.executar(
                &Acao::Config(crate::telas::config::AcaoConfig::Secao(
                    crate::telas::config::Secao::Esteira,
                )),
                window,
                cx,
            );
            self.saidas_demo(qual);
            self.config
                .rolagem
                .set_offset(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(-780.0)));
            return;
        }
        if qual == "config_esteira" || qual == "config_esteira_fim" {
            if qual.ends_with("_fim") {
                self.config.rolar_fim = 3;
            }
            self.ir(Tela::Config);
            self.executar(
                &Acao::Config(crate::telas::config::AcaoConfig::Secao(
                    crate::telas::config::Secao::Esteira,
                )),
                window,
                cx,
            );
            return;
        }
        // R8.8: Sistema procurando versão nova (`atualizar`) e já baixando e instalando (`atualizar_baixar`)
        if qual == "atualizar" || qual == "atualizar_baixar" {
            self.ir(Tela::Config);
            self.executar(
                &Acao::Config(crate::telas::config::AcaoConfig::Secao(
                    crate::telas::config::Secao::Sistema,
                )),
                window,
                cx,
            );
            self.atualizacoes_procurar(false, qual == "atualizar_baixar", cx);
            self.config
                .rolagem
                .set_offset(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(-5000.0)));
            return;
        }
        // R8.7: a seção Migração já simulando (capturas)
        if qual == "migracao_simular" || qual == "migracao_simular_meio" {
            self.ir(Tela::Config);
            self.executar(
                &Acao::Config(crate::telas::config::AcaoConfig::Secao(
                    crate::telas::config::Secao::Migracao,
                )),
                window,
                cx,
            );
            self.executar(
                &Acao::Config(crate::telas::config::AcaoConfig::MigrarSimular),
                window,
                cx,
            );
            if qual == "migracao_simular_meio" {
                self.config
                    .rolagem
                    .set_offset(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(-1150.0)));
            }
            return;
        }
        if let Some(s) = crate::telas::config::secao_do_pedido(qual) {
            self.abrir_config_na(s, window, cx);
            return;
        }
        if qual == "config_aparelhos" {
            self.ir(Tela::Config);
            self.executar(
                &Acao::Config(crate::telas::config::AcaoConfig::Secao(
                    crate::telas::config::Secao::Aparelhos,
                )),
                window,
                cx,
            );
            return;
        }
        if qual.starts_with("comunidade") {
            self.slsk_demo("soulseek");
            self.social_demo(qual);
            self.ir(Tela::Comunidade);
            if qual == "comunidade_aviso" {
                // a notificação do Windows de verdade (sem esperar a janela sair da frente)
                if let Some(s) = &self.sistema {
                    s.notificar(
                        "vinil_e_cafe",
                        tr!("achei aquela prensagem japonesa que você procurava"),
                        "privada:vinil_e_cafe",
                    );
                }
            }
            if qual == "comunidade_nota" {
                self.executar(
                    &Acao::Social(crate::telas::social::AcaoSocial::EditarNota("vinil_e_cafe".into())),
                    window,
                    cx,
                );
            }
            return;
        }
        if qual.starts_with("feedback") {
            self.feedback_demo(qual, window, cx);
            return;
        }
        // diálogos que só abrem por um caminho comprido: um exemplo de cada (docs/BANCADA.md, fluxo `dialogos`)
        match qual {
            "dlg_atalhos" => return self.abrir_dialogo_simples(Dialogo::Atalhos),
            "dlg_ficha_navegador" => {
                // sem um navegador instalado não há ficha
                if matches!(self.plugins_quadro().navegador, engine::plugins::Situacao::Pronto(_)) {
                    self.abrir_dialogo_servico(Dialogo::FichaNavegador, window, cx);
                }
                return;
            }
            "dlg_instalar_varios" => {
                self.tela = Tela::Plugins;
                let v = vec!["exemplo-um.fext".into(), "exemplo-dois.fext".into()];
                return self.abrir_dialogo_simples(Dialogo::Fazer {
                    icone: "plug",
                    titulo: trf!("Instalar {n} plugins?", n = v.len()),
                    texto: "Exemplo Um\nExemplo Dois".into(),
                    botao: tr!("Instalar todos").into(),
                    acao: Box::new(Acao::Plugins(crate::telas::plugins::AcaoPlugins::InstalarVarios(v))),
                });
            }
            "dlg_imagens" => {
                let a = crate::telas::imagens::AcaoImagens::Foto("Artista da Bancada".into());
                return self.executar(&Acao::Imagens(a), window, cx);
            }
            // o arquivo não existe: os campos abrem vazios
            "dlg_editar" => {
                let a = crate::telas::editor::AcaoEditor::Abrir(vec!["exemplo.flac".into()]);
                return self.executar(&Acao::Editor(a), window, cx);
            }
            _ => {}
        }
        if qual.starts_with("soulseek") {
            match qual {
                "soulseek_conta" => self.ir(Tela::Soulseek),
                "soulseek_criar" => {
                    self.ir(Tela::Soulseek);
                    self.executar(&Acao::Slsk(crate::telas::slsk::AcaoSlsk::CriarConta), window, cx);
                }
                "soulseek_rede" => {
                    self.slsk_demo("soulseek");
                    self.slsk.teste = crate::telas::slsk::TesteBusca::Vazia(0);
                    self.abrir_rede_slsk();
                    self.slsk.outro_programa = Some("Nicotine+");
                }
                // a conta que parou de achar: buscas automáticas pausadas e um teste velho
                "soulseek_parado" => {
                    self.slsk_demo("soulseek");
                    self.slsk.buscas_paradas = true;
                    self.slsk.teste = crate::telas::slsk::TesteBusca::Respondeu(0);
                    self.slsk.teste_em = std::time::Instant::now().checked_sub(std::time::Duration::from_secs(7200));
                    self.slsk.porta = Some(Err("UPnP".into()));
                    self.abrir_rede_slsk();
                }
                "soulseek_entrar" => {
                    self.ir(Tela::Soulseek);
                    self.executar(&Acao::Slsk(crate::telas::slsk::AcaoSlsk::Entrar), window, cx);
                }
                _ => {
                    self.slsk_demo(qual);
                    if qual == "soulseek_novo" {
                        self.slsk.buscas.clear();
                    }
                    if qual == "soulseek_filtros" {
                        if let Some(b) = self.slsk.buscas.first_mut() {
                            b.filtros.tamanho = ">20m".into();
                            b.filtros.tipo = "flac".into();
                        }
                        self.executar(&Acao::Slsk(crate::telas::slsk::AcaoSlsk::VerFiltros), window, cx);
                    }
                }
            }
            return;
        }
        match qual {
            "menu_playlist" => {
                if let Some(&a) = self.vista_albuns().first() {
                    self.menu_do_album(a, 330.0, 200.0);
                    self.executar(&l(AcaoLista::PaginaDoMenu(true)), window, cx);
                }
            }
            "menu" => {
                if let Some(&a) = self.vista_albuns().first() {
                    self.menu_do_album(a, 330.0, 200.0);
                }
            }
            "menu_artista" => {
                if let Some(c) = self.colecao.clone()
                    && let Some(&ai) = self.vista_artistas().first()
                {
                    let a = &c.artistas(self.colecao_ui.tipo_artista)[ai];
                    self.menu_de_faixas(a.nome.clone(), &a.faixas.clone(), Some(a.nome.clone()), 420.0, 260.0);
                }
            }
            "mais" => {
                let itens = self.itens_mais();
                self.abrir_suspenso(itens, 720.0, 150.0, 300.0);
            }
            "nome" => self.executar(
                &l(AcaoLista::NovaPlaylist {
                    pasta: None,
                    caminhos: Vec::new(),
                }),
                window,
                cx,
            ),
            "regras" => {
                if let Some(id) = intel {
                    self.executar(&l(AcaoLista::Selecionar(id)), window, cx);
                    self.executar(&l(AcaoLista::EditarRegras(id)), window, cx);
                }
            }
            "nova_regras" => self.executar(
                &l(AcaoLista::NovaInteligente {
                    pasta: None,
                    modelo: Some(4),
                }),
                window,
                cx,
            ),
            "apagar" => {
                if let Some(id) = self.listas.sel {
                    self.executar(&l(AcaoLista::Apagar(id)), window, cx);
                }
            }
            // R2.7c: faixas com 4 selecionadas e o menu delas
            "boas_vindas0" | "boas_vindas1" | "boas_vindas2" => {
                let n = qual.as_bytes()[11] - b'0';
                self.guia.boas_vindas = Some(0);
                self.passo_boas_vindas(Some(n as usize));
            }
            // troca o formato do mini 2 s depois de abrir (prova que a janela é refeita no tamanho novo)
            "mini_trocar" => {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
                    let _ = this.update(cx, |me, cx| {
                        let _ = me.motor.mudar_config(|c| {
                            c.tocando.mini_estilo = if c.tocando.mini_estilo == "capa" {
                                "barra".into()
                            } else {
                                "capa".into()
                            };
                        });
                        cx.notify();
                    });
                })
                .detach();
            }
            "faixas_sel" => {
                self.executar(&Acao::Ir(Tela::Faixas), window, cx);
                let v = self.vista_faixas();
                self.colecao_ui.sel = v.iter().skip(2).take(4).copied().collect();
                let sel: Vec<usize> = v.iter().skip(2).take(4).copied().collect();
                self.menu_de_faixas(tr!("4 faixas").into(), &sel, None, 700.0, 420.0);
            }
            // capturas da R2.7: cfg0..cfg12 (seções, na ordem de `Secao::TODAS`), cfg_item, cfg_atalho, cfg_busca
            q if q.starts_with("cfg") => {
                use crate::telas::config::{AcaoConfig, Lista, Secao};
                if q.starts_with("cfg6") || q.starts_with("cfg_busca:slsk") {
                    self.slsk_demo_cfg();
                }
                self.executar(&Acao::Ir(Tela::Config), window, cx);
                let cfg = |a| Acao::Config(a);
                match q {
                    "cfg_item" => {
                        self.executar(&cfg(AcaoConfig::Secao(Secao::Colecao)), window, cx);
                        self.executar(&cfg(AcaoConfig::NovoItem(Lista::Separadores)), window, cx);
                    }
                    "cfg_atalho" => {
                        self.executar(&cfg(AcaoConfig::Secao(Secao::Sistema)), window, cx);
                        self.executar(&cfg(AcaoConfig::Atalho(0)), window, cx);
                    }
                    // `cfg_autoeq:ARQUIVO`: importa o perfil e mostra o equalizador
                    _ if q.starts_with("cfg_autoeq:") => {
                        self.config
                            .busca
                            .update(cx, |i, cx| i.set_value("equalizador", window, cx));
                        let arq = std::path::PathBuf::from(&q["cfg_autoeq:".len()..]);
                        self.executar(&cfg(AcaoConfig::AutoEqDe(arq)), window, cx);
                    }
                    // `cfg_busca` ou `cfg_busca:texto`
                    _ if q.starts_with("cfg_busca") => {
                        let texto = q.split_once(':').map_or("crossfade", |(_, t)| t);
                        let texto = texto.strip_prefix("slsk").unwrap_or(texto).replace('_', " ");
                        self.config.busca.update(cx, |i, cx| i.set_value(texto, window, cx));
                    }
                    _ => {
                        // `cfg3_fim`: a seção rolada até o fim
                        let (n, fim) = q[3..].split_once('_').unwrap_or((&q[3..], ""));
                        let i = n.parse::<usize>().unwrap_or(0).min(Secao::TODAS.len() - 1);
                        self.executar(&cfg(AcaoConfig::Secao(Secao::TODAS[i])), window, cx);
                        // `cfg6_avancado`: o fim do Soulseek com o bloco Avançado aberto
                        if fim == "avancado" {
                            self.slsk.ver_avancado = true;
                        }
                        if fim == "fim" || fim == "avancado" {
                            self.config.rolar_fim = 3;
                        }
                    }
                }
            }
            // capturas da R2.6
            "servicos" => self.executar(&Acao::Servico(AcaoServico::Painel), window, cx),
            "lastfm" | "listenbrainz" | "discord" => {
                let q: &'static str = match qual {
                    "lastfm" => "lastfm",
                    "listenbrainz" => "listenbrainz",
                    _ => "discord",
                };
                self.executar(&Acao::Servico(AcaoServico::Painel), window, cx);
                self.executar(&Acao::Servico(AcaoServico::Conectar(q)), window, cx);
            }
            "lastfm_espera" => {
                self.executar(&Acao::Servico(AcaoServico::Painel), window, cx);
                self.servicos.lastfm_espera = Some((
                    "https://www.last.fm/api/auth".into(),
                    String::new(),
                    std::time::Instant::now(),
                ));
                self.dialogos.mostrar(Dialogo::LastfmEspera);
            }
            "artista_foto" => {
                // o primeiro artista que já tem foto baixada
                let nome = self
                    .integracao
                    .artistas_info
                    .values()
                    .filter(|a| !a.imagem.is_empty() && !a.bio.is_empty())
                    .map(|a| a.nome.clone())
                    .min();
                if let Some(n) = nome {
                    self.executar(&Acao::AbrirArtistaDoNome(n), window, cx);
                }
            }
            // verificação de ponta a ponta das ações (numa cópia do banco, com `--portatil`)
            "teste_acoes" => {
                let Some(c) = self.colecao.clone() else { return };
                let primeiras: Vec<String> = c.faixas.iter().take(3).map(|f| f.caminho.clone()).collect();
                let vazia = self
                    .listas
                    .playlists
                    .iter()
                    .find(|p| p.nome.starts_with("Vazia"))
                    .map(|p| p.id);
                let domingo = self
                    .listas
                    .playlists
                    .iter()
                    .find(|p| p.nome.starts_with("Domingo"))
                    .map(|p| p.id);
                if let (Some(d), Some(z)) = (domingo, vazia) {
                    self.executar(&l(AcaoLista::Selecionar(d)), window, cx);
                    self.executar(&l(AcaoLista::Mover { de: 0, para: 2 }), window, cx);
                    self.executar(&l(AcaoLista::RemoverPosicoes(vec![1])), window, cx);
                    self.executar(
                        &l(AcaoLista::AdicionarA {
                            id: z,
                            caminhos: primeiras.clone(),
                        }),
                        window,
                        cx,
                    );
                    // de novo: nada repete
                    self.executar(
                        &l(AcaoLista::AdicionarA {
                            id: z,
                            caminhos: primeiras.clone(),
                        }),
                        window,
                        cx,
                    );
                    self.executar(
                        &l(AcaoLista::Estrelas {
                            caminhos: vec![primeiras[0].clone()],
                            n: 3,
                        }),
                        window,
                        cx,
                    );
                    self.executar(
                        &l(AcaoLista::Amar {
                            caminhos: vec![primeiras[0].clone()],
                            amada: true,
                        }),
                        window,
                        cx,
                    );
                    self.executar(&l(AcaoLista::Duplicar(d)), window, cx);
                    self.executar(&l(AcaoLista::MoverPara { id: z, pasta: Some(1) }), window, cx);
                }
            }
            // a página do artista da bancada: "Mais tocadas" com as que faltam (popularidade guardada)
            "artista_populares" => {
                self.executar(&Acao::AbrirArtistaDoNome("Artista da Bancada".into()), window, cx);
            }
            // a playlist de faixas faltando da bancada, com a procura de substitutas feita na hora
            // (a de 24 bits entra sozinha; "Duas Gravações" abre a escolha); sem ela, um exemplo fixo
            "substitutas" => {
                let id = self
                    .listas
                    .playlists
                    .iter()
                    .find(|p| p.nome == "Faltando (bancada)")
                    .map(|p| p.id);
                if let Some(id) = id {
                    self.executar(&l(AcaoLista::Selecionar(id)), window, cx);
                    if let Ok(r) = self.motor.substitutas(id, None) {
                        self.depois_das_substitutas(id, r, true);
                    }
                }
                if self.dialogos.dialogo.is_none() {
                    use core_store::substitutas::{Falta, Opcao, Par};
                    let o = |album: &str, dur, formato: &str, bits, taxa| Opcao {
                        fonte_kbps: 0,
                        caminho: format!("C:\\musica\\{album}\\03 Duas Gravações.flac"),
                        titulo: tr!("Duas Gravações").into(),
                        artista: tr!("Artista da Bancada").into(),
                        album: album.into(),
                        duracao_ms: dur,
                        formato: formato.into(),
                        bits,
                        taxa,
                        kbps: 1000,
                    };
                    let f = Falta {
                        playlist: 0,
                        de: "C:\\velho\\03 - Duas Gravações.flac".into(),
                        titulo: tr!("Duas Gravações").into(),
                        artista: tr!("Artista da Bancada").into(),
                        par: Par::Varias(vec![
                            o(tr!("Estúdio"), 180_000, "flac", 16, 44_100),
                            o(tr!("Ao Vivo"), 262_000, "flac", 24, 48_000),
                        ]),
                    };
                    self.abrir_dialogo_simples(Dialogo::Substitutas(vec![(f, Some(0))]));
                }
                self.alvo("dialogo", "smooth", 1.0);
            }
            "faltando" => {
                self.dialogos.mostrar(Dialogo::Faltando {
                    nome: tr!("Rock nacional").into(),
                    achadas: 38,
                    faltando: vec![
                        tr!("Legião Urbana - Tempo Perdido").into(),
                        tr!("Os Paralamas do Sucesso - Lanterna dos Afogados").into(),
                        tr!("Titãs - Epitáfio").into(),
                    ],
                });
                self.alvo("dialogo", "smooth", 1.0);
            }
            // "Álbuns que faltam" com uma lista fixa (sem consultar o MusicBrainz)
            "faltam" => {
                use core_pipeline::busca::faltando::AlbumQueFalta;
                let a = |titulo: &str, ano| AlbumQueFalta {
                    titulo: titulo.into(),
                    ano: Some(ano),
                    mbid: String::new(),
                };
                self.dialogos.mostrar(Dialogo::Faltam {
                    artista: tr!("Portishead").into(),
                    lista: Some(Ok(vec![
                        a(tr!("Dummy"), 1994),
                        a(tr!("Portishead"), 1997),
                        a(tr!("Third"), 2008),
                    ])),
                    pedidos: [1].into_iter().collect(),
                });
                self.alvo("dialogo", "smooth", 1.0);
            }
            // a tela Aparelhos com aparelhos de exemplo (sem ligar o canal); "escolha" abre o diálogo
            "aparelhos" | "escolha" => {
                self.aparelhos_demo();
                self.ir(Tela::Aparelhos);
                if qual == "escolha" {
                    self.executar(
                        &Acao::Aparelhos(crate::telas::aparelhos::AcaoAparelhos::Escolher("b".into())),
                        window,
                        cx,
                    );
                }
            }
            _ => {}
        }
    }
}
