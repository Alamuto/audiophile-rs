//! Fluxos com conferência: uma sequência de cliques de verdade (pela árvore, como a pessoa faria) e, no fim, a
//! pergunta "abriu o que devia?". Um fluxo que não confere entra no relatório como falha (`falhou`).
//! Cada fluxo é um caso `fluxo:NOME` da varredura (veja `super::casos`).

use super::Acao;
use super::sem_janela::Bancada;
use crate::app::{self, Detalhe, Tela};
use crate::telas::playlists::AcaoLista;

/// Os fluxos que a varredura roda.
pub const FLUXOS: &[&str] = &[
    "pl_album",
    "pl_artista",
    "pl_voltar",
    "colecao_encolhe",
    "lateral_guardada",
    "faixas_colunas",
    "config_linha",
    "pairar_firme",
    "pop_baixar",
    "nav_ficha",
    "yt_importar",
    "plugins_playlist",
    "verif_versoes",
    "verif_dados",
    "verif_letras",
    "rep_fila",
    "rep_lote",
    "rep_teclado",
    "trecho_repetidas",
    "trecho_verificador",
    "letra_palavras",
    "letra_rotulo",
    "saida_faltam",
    "sino",
    "sino_origens",
    "aba_plugins",
    "aba_verificador",
    "verificador_colecao",
    "aba_duvidas",
    "guia_pasta",
    "guia_sem_nada",
    "guia_spotify",
    "guia_retomar",
    "guia_alvos",
    "listas_sem_leitura",
    "acesso_gestos",
    "acesso_foco",
    "acesso_opcoes",
    "acesso_barra_larga",
    "dialogos_todos",
    "dialogos_0",
    "dialogos_1",
    "dialogos_2",
    "dialogos_3",
    "dialogos_4",
    "dialogos_5",
    "dialogos_6",
    "dialogos_7",
];

/// Espera `alvo` estar (ou deixar de estar) na tela: com o movimento ligado os avisos e cartões chegam e saem em
/// alguns quadros, no relógio de verdade das molas.
pub(super) fn aparecer(b: &mut Bancada, alvo: &str, na_tela: bool) -> bool {
    let ate = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        let arv = b.arvore();
        let ha = arv.achar(alvo).is_ok_and(|e| {
            let rolavel = arv
                .elementos
                .iter()
                .any(|r| r.papel == "rolagem" && !r.nome.is_empty() && e.nome.starts_with(&format!("{}.", r.nome)));
            // subindo, só a beirada aparece: ainda não dá para clicar
            let inteiro = e.visivel[3] > 0.0 && e.visivel[3] + 0.5 >= e.area[3] && !e.coberto;
            rolavel || e.visivel[2] > 0.0 && (inteiro || !na_tela)
        });
        if ha == na_tela || std::time::Instant::now() > ate {
            return ha == na_tela;
        }
        b.quadro();
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
}

/// Clica em `alvo` (um nome ou `#n`); se ele está fora da vista, rola a rolagem que o contém até aparecer
/// (a janela pequena com textos longos empurra a lista para baixo).
pub(super) fn clicar_visivel(b: &mut Bancada, alvo: &str) -> Result<String, String> {
    let mut passo: f32 = 240.0;
    // um diálogo que se despede ainda cobre a tela (e segura a rolagem) por alguns quadros
    let ate = std::time::Instant::now() + std::time::Duration::from_secs(3);
    let mut saindo = true;
    while saindo && std::time::Instant::now() < ate {
        b.com_casca(|me, _, _| saindo = me.dialogos.dialogo_fechando);
        if saindo {
            b.quadro();
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
    }
    aparecer(b, alvo, true);
    let (mut onde_estava, mut paradas, mut voltas, mut rolou) = (None, 0, 0, 0);
    while rolou < 16 {
        let arv = b.arvore();
        let e = arv.achar(alvo)?.clone();
        // só a beirada à vista, com outra coisa no meio dela: rolar resolve
        let beirada = e.coberto && e.visivel[3] + 0.5 < e.area[3];
        if e.coberto && e.visivel[2] > 0.0 && !beirada {
            let [x, y, w, h] = e.visivel;
            let (cx, cy) = (x + w / 2., y + h / 2.);
            let por_cima = arv
                .elementos
                .iter()
                .filter(|o| {
                    let [x, y, w, h] = o.visivel;
                    (x..x + w).contains(&cx) && (y..y + h).contains(&cy)
                })
                .max_by_key(|o| o.ordem)
                .map(|o| format!("{} “{}”", o.nome, o.texto));
            return Err(format!(
                "“{}” está coberto por outro elemento (área {:?}, por cima: {por_cima:?})",
                e.nome, e.visivel
            ));
        }
        if e.visivel[2] > 0.0 && e.visivel[3] > 0.0 && !beirada {
            // o nome é estável; o `#n` muda a cada árvore
            let nome = if e.nome.is_empty() {
                alvo.to_owned()
            } else {
                e.nome.clone()
            };
            // como a pessoa: o mouse chega antes do clique, e a página pode andar com isso (a linha que ele deixou volta
            // a duas linhas de texto) ou por um texto que chega. Só clica no que parou
            if paradas < 3 && voltas < 60 {
                voltas += 1;
                if onde_estava == Some(e.area) {
                    paradas += 1;
                } else {
                    paradas = 0;
                    onde_estava = Some(e.area);
                    b.acao(&Acao::Pairar { alvo: nome })?;
                }
                b.quadro();
                std::thread::sleep(std::time::Duration::from_millis(4));
                continue;
            }
            let onde = format!("{nome} em {:?}, depois de rolar {rolou} vez(es)", e.visivel);
            b.acao(&Acao::Clicar {
                alvo: nome,
                duplo: false,
            })?;
            return Ok(onde);
        }
        // a rolagem mais funda que contém o alvo (pelo caminho de ids) e está à vista
        let rolagem = arv
            .elementos
            .iter()
            .filter(|r| r.visivel[3] > 0.0)
            .filter(|r| r.papel == "rolagem" && !r.nome.is_empty() && e.nome.starts_with(&format!("{}.", r.nome)))
            .max_by_key(|r| r.nome.len())
            .map(|r| (r.nome.clone(), r.visivel[1]))
            .ok_or_else(|| format!("“{alvo}” não está visível e não há rolagem em volta"))?;
        // acima do alto da rolagem (que outro caso pode ter deixado no meio): sobe
        let (rolagem, alto) = rolagem;
        // passou por cima dele (janela baixa): volta com a metade do passo
        if (e.area[1] < alto) != (passo < 0.0) {
            passo *= if rolou == 0 { -1.0 } else { -0.5 };
        }
        b.acao(&Acao::Rolar {
            alvo: rolagem,
            dy: passo,
        })?;
        b.quadros(3);
        rolou += 1;
    }
    let arv = b.arvore();
    let onde = arv.achar(alvo).map(|e| (e.nome.clone(), e.area));
    Err(format!("“{alvo}” não apareceu rolando: {onde:?}"))
}

/// Por que o fluxo não se aplica ao cenário. É a única lista de pulos: um fluxo que desiste por conta própria, por
/// qualquer outro motivo, falha (`rodar`), e o orquestrador cobra que cada fluxo confira em algum cenário.
pub fn nao_se_aplica(qual: &str, c: &super::mundo::Cenario, soulseek: bool) -> Option<&'static str> {
    let cheio = c.disco == "cheio";
    match qual {
        "pl_album" | "pl_artista" | "pl_voltar" | "colecao_encolhe" | "lateral_guardada" | "faixas_colunas"
        | "pop_baixar" | "verif_versoes" | "guia_pasta" | "listas_sem_leitura"
            if c.faixas == 0 =>
        {
            Some("sem biblioteca")
        }
        "acesso_gestos" if c.faixas == 0 => Some("sem biblioteca"),
        "config_linha" if c.idioma != "longo" || c.largura > 960.0 => {
            Some("as explicações à vista cabem em duas linhas")
        }
        // as dúvidas apontam para seis faixas da coleção
        "aba_duvidas" if c.faixas < 6 => Some("sem biblioteca"),
        "guia_sem_nada" | "guia_spotify" if c.faixas > 0 => Some("com biblioteca"),
        "guia_sem_nada" if soulseek => Some("com conta do Soulseek"),
        "rep_fila" | "rep_lote" | "rep_teclado" | "trecho_repetidas" | "verificador_colecao" if cheio => {
            Some("as faixas do fluxo não cabem no banco cheio")
        }
        // os gestos não dependem do tamanho da coleção: numa enorme (ou sem nenhuma, num núcleo só) só demorariam
        k if k.starts_with("dialogos_") && k != "dialogos_todos" && !(1..=10_000).contains(&c.faixas) => {
            Some("os gestos rodam nos cenários com até 10 mil faixas")
        }
        _ => None,
    }
}

/// Roda o fluxo `qual`. `Ok(None)`: conferiu; `Ok(Some(motivo))`: não se aplica ao cenário ([`nao_se_aplica`]).
pub fn rodar(b: &mut Bancada, qual: &str, p: &super::sem_janela::Pedido) -> Result<Option<String>, String> {
    if let Some(m) = nao_se_aplica(qual, &p.cenario, p.soulseek_falso) {
        return Ok(Some(m.into()));
    }
    match fluxo(b, qual)? {
        Some(m) => Err(format!("desistiu sem conferir: {m}")),
        None => Ok(None),
    }
}

fn fluxo(b: &mut Bancada, qual: &str) -> Result<Option<String>, String> {
    match qual {
        "pl_album" | "pl_artista" => link_da_playlist(b, qual == "pl_album"),
        "pl_voltar" => voltar_as_playlists(b),
        "colecao_encolhe" => colecao_encolhe(b),
        "lateral_guardada" => super::fluxos_colecao::lateral(b),
        "faixas_colunas" => super::fluxos_colecao::colunas(b),
        "config_linha" => super::fluxos_colecao::linha_de_config(b),
        "pairar_firme" => super::fluxos_colecao::pairar_firme(b),
        "pop_baixar" => baixar_popular(b),
        "nav_ficha" => ficha_do_navegador(b),
        "yt_importar" => importar_do_youtube(b),
        "plugins_playlist" => playlist_nos_plugins(b),
        "verif_versoes" => super::fluxos_verif::versoes(b),
        "verif_dados" => super::fluxos_verif::dados(b),
        k if k.starts_with("dialogos") => super::fluxos_dialogos::rodar(b, k),
        "sino" => super::fluxos_notif::sino(b),
        "sino_origens" => super::fluxos_notif::origens(b),
        "aba_plugins" => super::fluxos_abas::plugin_desfazer(b),
        "aba_verificador" => super::fluxos_abas::verificador(b),
        "aba_duvidas" => super::fluxos_abas::duvidas(b),
        "acesso_gestos" => super::fluxos_acesso::gestos(b),
        "acesso_foco" => super::fluxos_acesso::foco(b),
        "acesso_opcoes" => super::fluxos_acesso::opcoes(b),
        "acesso_barra_larga" => super::fluxos_acesso::barra_larga(b),
        "listas_sem_leitura" => super::fluxos_abas::listas_sem_leitura(b),
        "rep_fila" => super::fluxos_repetidas::fila(b),
        "rep_lote" => super::fluxos_repetidas::lote(b),
        "rep_teclado" => super::fluxos_repetidas::teclado(b),
        "trecho_repetidas" => super::fluxos_trecho::repetidas(b),
        "trecho_verificador" => super::fluxos_trecho::verificador(b),
        "letra_palavras" => super::fluxos_letra::palavras(b),
        "letra_rotulo" => super::fluxos_letra::rotulo(b),
        "verificador_colecao" => super::fluxos_conferencia::colecao(b),
        "saida_faltam" => super::fluxos_saidas::faltam(b),
        "verif_letras" => super::fluxos_verif::letras(b),
        "guia_pasta" => super::fluxos_guia::com_restauro(b, super::fluxos_guia::com_pasta),
        "guia_sem_nada" => super::fluxos_guia::com_restauro(b, super::fluxos_guia::sem_nada),
        "guia_spotify" => super::fluxos_guia::com_restauro(b, super::fluxos_guia::do_spotify),
        "guia_retomar" => super::fluxos_guia::com_restauro(b, super::fluxos_guia::retomar),
        "guia_alvos" => super::fluxos_guia::com_restauro(b, super::fluxos_guia::alvos),
        _ => Err(format!("fluxo desconhecido: {qual}")),
    }
}

/// A coleção perde um álbum e é relida: o que o Início e as páginas guardaram da anterior não vale mais (o cache pelo
/// endereço dela acertava por engano quando a memória era reaproveitada, e o índice velho derrubava o app).
fn colecao_encolhe(b: &mut Bancada) -> Result<Option<String>, String> {
    b.quadros(4);
    let mut antes = 0;
    let mut velhos = None;
    b.com_casca(|me, w, cx| {
        let Some(c) = me.colecao.clone() else { return };
        antes = c.albuns.len();
        let pagina = c.albuns.last().and_then(|a| me.pagina_do_artista(&a.artista));
        velhos = me.inicio.prateleiras.clone().zip(pagina);
        me.executar(&app::Acao::Ir(Tela::Config), w, cx);
    });
    let Some((prateleiras, pagina)) = velhos else {
        return Err("o Início e a página do artista deviam estar montados".into());
    };
    let mut r = Ok(());
    b.com_casca(|me, _, cx| {
        let Some(c) = me.colecao.clone() else { return };
        let Some(a) = c.albuns.last() else { return };
        let saem: Vec<String> = a.faixas.iter().map(|&i| c.faixas[i].caminho.clone()).collect();
        r = me
            .motor
            .com_banco(|x| x.apagar_faixas(&saem))
            .map(|_| ())
            .map_err(|e| e.to_string());
        me.carregar_colecao(cx);
    });
    r?;
    let ate = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let (mut n, mut sobrou, mut lendo) = (antes, true, true);
    while std::time::Instant::now() < ate && lendo {
        b.quadro();
        b.com_casca(|me, _, _| {
            n = me.colecao.as_ref().map_or(0, |c| c.albuns.len());
            sobrou = me
                .inicio
                .prateleiras
                .as_ref()
                .is_some_and(|p| std::rc::Rc::ptr_eq(p, &prateleiras))
                || me
                    .paginas
                    .cache_artista
                    .as_ref()
                    .is_some_and(|c| std::rc::Rc::ptr_eq(&c.pagina, &pagina));
            lendo = me.carregando;
        });
    }
    if n >= antes {
        return Err(format!("a coleção devia perder um álbum: {antes} antes, {n} agora"));
    }
    if sobrou {
        return Err("sobrou no Início (ou na página do artista) o que era da coleção anterior".into());
    }
    b.ir(Tela::Inicio);
    b.quadros(4);
    Ok(None)
}

/// Na janela estreita a página Playlists mostra a lista delas ou a playlist, e o botão "Ver as playlists" vai de uma à
/// outra; na larga, as duas ficam lado a lado e o botão não existe.
fn voltar_as_playlists(b: &mut Bancada) -> Result<Option<String>, String> {
    let mut id = None;
    b.com_casca(|me, w, cx| {
        id = me.listas.playlists.first().map(|p| p.id);
        if let Some(id) = id {
            me.executar(&app::Acao::Lista(AcaoLista::Selecionar(id)), w, cx);
        }
    });
    let id = id.ok_or("sem a playlist da bancada")?;
    b.quadros(6);
    // com altura para usar: numa janela baixa a tabela pode começar fora da vista, com a página rolando até ela
    let a_vista = |b: &mut Bancada, alvo: &str| b.arvore().achar(alvo).is_ok_and(|e| e.area[3] > 100.0);
    let ver = |b: &mut Bancada, quando: &str, lista: bool, playlist: bool| {
        let agora = (a_vista(b, "arvore_playlists"), a_vista(b, "tabela_playlist"));
        match agora == (lista, playlist) {
            true => Ok(()),
            false => Err(format!(
                "{quando}: a lista e a playlist à vista deviam ser {:?}, são {agora:?}",
                (lista, playlist)
            )),
        }
    };
    if b.arvore().achar("pl_voltar").is_err() {
        ver(b, "na janela larga", true, true)?;
        return Ok(None);
    }
    ver(b, "na janela estreita", false, true)?;
    clicar_visivel(b, "pl_voltar")?;
    b.quadros(6);
    ver(b, "depois de “Ver as playlists”", true, false)?;
    clicar_visivel(b, &format!("ha_l{id}"))?;
    b.quadros(6);
    ver(b, "depois de escolher a playlist", false, true)?;
    // e a linha dela dá para clicar, com os selos das substitutas já no cabeçalho
    let mut linha = None;
    for _ in 0..6 {
        linha = b
            .arvore()
            .elementos
            .iter()
            .filter(|e| e.visivel[3] > 12.0 && !e.coberto)
            .find_map(|e| {
                e.nome
                    .rsplit('.')
                    .next()
                    .filter(|n| n.starts_with("pl_alb-"))
                    .map(str::to_owned)
            });
        if linha.is_some() {
            break;
        }
        // a tabela começa abaixo da vista: a pessoa rola a página
        b.acao(&Acao::Rolar {
            alvo: format!("pl_detalhe_{id}"),
            dy: 60.0,
        })?;
        b.quadros(3);
    }
    let linha = linha.ok_or("nenhuma linha da playlist aparece rolando a página")?;
    clicar_visivel(b, &linha)?;
    b.quadros(6);
    let mut detalhe = None;
    b.com_casca(|me, _, _| detalhe = me.detalhe);
    match detalhe {
        Some(Detalhe::Album(_)) => Ok(None),
        d => Err(format!("o álbum de “{linha}” devia abrir, abriu {d:?}")),
    }
}

/// Abre a playlist da bancada (`mundo::PLAYLIST_FALTANDO`), clica no álbum (ou no artista) da primeira linha
/// e confere que a página certa abriu.
fn link_da_playlist(b: &mut Bancada, album: bool) -> Result<Option<String>, String> {
    let mut id = None;
    b.com_casca(|me, w, cx| {
        id = me
            .listas
            .playlists
            .iter()
            .find(|p| p.nome == super::mundo::PLAYLIST_FALTANDO)
            .map(|p| p.id);
        if let Some(id) = id {
            me.executar(&app::Acao::Ir(Tela::Playlists), w, cx);
            me.executar(&app::Acao::Lista(AcaoLista::Selecionar(id)), w, cx);
        }
    });
    if id.is_none() {
        return Ok(Some("sem a playlist da bancada (cenário sem biblioteca)".into()));
    }
    b.quadros(6);
    // o que a primeira linha diz que é: o álbum e o primeiro artista da faixa
    let mut esperado: Option<(usize, String)> = None;
    b.com_casca(|me, _, _| {
        let c = me.colecao.clone();
        esperado = me
            .listas
            .itens
            .first()
            .and_then(|it| it.fi)
            .and_then(|fi| c.as_ref().map(|c| &c.faixas[fi]))
            .map(|f| (f.album_idx, f.artistas.first().cloned().unwrap_or_default()));
    });
    let Some((album_idx, artista)) = esperado else {
        return Err("a primeira linha da playlist da bancada não está na coleção".into());
    };
    let alvo = if album { "pl_alb-0" } else { "pl_art-0" };
    let arv = b.arvore();
    let Ok(link) = arv.achar(alvo) else {
        // sem a linha: a tabela pode ter ficado sem altura (cabeçalho alto numa janela baixa)
        if let Ok(tabela) = arv.achar("tabela_playlist")
            && tabela.area[3] < 20.0
        {
            return Err(format!(
                "a tabela da playlist ficou com {:.0} px de altura nesta janela: nenhuma linha aparece",
                tabela.area[3]
            ));
        }
        return Err(format!("nenhum elemento “{alvo}” na playlist"));
    };
    let largura = link.area[2];
    if largura < 8.0 {
        return Err(format!(
            "a coluna de “{alvo}” ficou com {largura:.1} px nesta janela (a tabela da playlist não cabe)"
        ));
    }
    let onde = clicar_visivel(b, alvo)?;
    b.quadros(6);
    let mut achado: Option<(Tela, Option<Detalhe>, String)> = None;
    b.com_casca(|me, _, _| {
        let nome = match (me.detalhe, me.colecao.as_ref()) {
            (Some(Detalhe::Artista(t, i)), Some(c)) => c.artistas(t).get(i).map(|a| a.nome.clone()).unwrap_or_default(),
            _ => String::new(),
        };
        achado = Some((me.tela, me.detalhe, nome));
    });
    let Some((tela, detalhe, nome)) = achado else {
        return Err("sem estado do app".into());
    };
    if album {
        if tela == Tela::Albuns && detalhe == Some(Detalhe::Album(album_idx)) {
            return Ok(None);
        }
        Err(format!(
            "clicar no álbum da linha devia abrir o álbum {album_idx} em Álbuns; ficou em {tela:?} com {detalhe:?} (clicou em {onde})"
        ))
    } else {
        let certo = matches!(detalhe, Some(Detalhe::Artista(..)))
            && crate::telas::playlists::dobrar_busca(&nome) == crate::telas::playlists::dobrar_busca(&artista);
        if tela == Tela::Artistas && certo {
            return Ok(None);
        }
        Err(format!(
            "clicar no artista da linha devia abrir “{artista}” em Artistas; ficou em {tela:?} com {detalhe:?} (“{nome}”; clicou em {onde})"
        ))
    }
}

/// A página do artista da bancada: "Mais tocadas" mostra as que faltam; "Baixar" numa delas pede
/// na hora, sem pergunta (o mesmo caminho do "Pedir"); com a esteira desligada só avisa.
fn baixar_popular(b: &mut Bancada) -> Result<Option<String>, String> {
    let mut tem = false;
    b.com_casca(|me, w, cx| {
        tem = me.colecao.as_ref().is_some_and(|c| {
            c.artistas(core_library::colecao::TipoArtista::Faixa)
                .iter()
                .any(|a| a.nome == "Artista da Bancada")
        });
        if tem {
            me.executar(&app::Acao::AbrirArtistaDoNome("Artista da Bancada".into()), w, cx);
        }
    });
    if !tem {
        return Ok(Some("sem o artista da bancada (cenário sem biblioteca)".into()));
    }
    b.quadros(8);
    let arv = b.arvore();
    let faltam: Vec<&super::Elemento> = arv
        .elementos
        .iter()
        .filter(|e| e.nome.contains("pop_baixar-"))
        .collect();
    if faltam.len() != 3 {
        return Err(format!(
            "esperava 3 faixas para baixar em Mais tocadas, achei {}",
            faltam.len()
        ));
    }
    if !arv.elementos.iter().any(|e| e.nome.ends_with("pop_baixar_todas")) {
        return Err("falta o botão Baixar todas as que faltam".into());
    }
    let alvo = faltam[0].nome.clone();
    clicar_visivel(b, &alvo)?;
    b.quadros(4);
    // com a esteira desligada nada é pedido (sem download de verdade)
    let (mut dialogo, mut avisou) = (false, false);
    b.com_casca(|me, _, _| {
        dialogo = me.dialogos.dialogo.is_some();
        avisou = me.aviso.is_some();
    });
    if dialogo {
        return Err("Baixar uma música não devia abrir diálogo".into());
    }
    if !avisou {
        return Err("Baixar devia dizer o que aconteceu".into());
    }
    Ok(None)
}

/// Instala no perfil um navegador que não é nenhum (`remover_navegador` tira).
pub(super) fn navegador_de_mentira(me: &mut app::Casca) -> Result<(), String> {
    let casa = me.motor.plugins();
    let pacote = casa.pasta_de_bloqueio().with_file_name("pacote-bancada");
    let programa = if cfg!(windows) { "bin/motor.exe" } else { "bin/motor" };
    std::fs::create_dir_all(pacote.join("bin")).map_err(|e| e.to_string())?;
    std::fs::write(pacote.join(programa), b"x").map_err(|e| e.to_string())?;
    let ficha = serde_json::json!({
        "id": "bancada",
        "name": "Navegador da Bancada",
        "version": "1.2.3",
        "executable": { engine::plugins::ficha::plataforma(): programa },
        "protocol": "exemplo-1",
    });
    std::fs::write(pacote.join("browser.json"), ficha.to_string()).map_err(|e| e.to_string())?;
    casa.instalar_navegador(&pacote).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&pacote);
    me.plugins.quadro = None;
    Ok(())
}

/// Configurações › Plugins com um navegador de mentira instalado no perfil: o lápis abre a ficha com os dois campos
/// de compatibilidade (`home_env`, `home_layout`); um valor ruim fica no diálogo com o erro e não grava, o bom grava
/// e fecha. No fim o navegador sai do perfil.
fn ficha_do_navegador(b: &mut Bancada) -> Result<Option<String>, String> {
    // o caso anterior pode ter deixado um menu ou diálogo aberto por cima
    b.ir(Tela::Inicio);
    b.quadros(4);
    let mut preparo = Ok(());
    b.com_casca(|me, w, cx| {
        preparo = navegador_de_mentira(me);
        me.abrir_para_captura_agora("plugins", w, cx);
    });
    preparo.map_err(|e| format!("não deu para instalar o navegador de mentira: {e}"))?;
    b.quadros(8);
    let resultado = conferir_ficha(b);
    b.com_casca(|me, _, _| {
        let _ = me.motor.plugins().remover_navegador();
        me.plugins.quadro = None;
    });
    b.ir(Tela::Inicio);
    resultado
}

fn conferir_ficha(b: &mut Bancada) -> Result<Option<String>, String> {
    let lapis = b
        .arvore()
        .elementos
        .iter()
        .find(|e| e.nome.contains("navegador_ficha"))
        .map(|e| e.nome.clone())
        .ok_or("o lápis Editar a ficha não aparece com um navegador instalado")?;
    // o mouse pode ter ficado parado em outro lugar pelo caso anterior, com uma dica aberta por cima
    // a dica de um botão aparece onde o mouse parou (no caso anterior, talvez em cima do lápis): o mouse vai
    // para o meio da página, a dica some, e só então o clique
    let _ = b.acao(&Acao::Pairar {
        alvo: "cfg_conteudo".into(),
    });
    b.quadros(30);
    // perto da borda de baixo a barra do player fica por cima: rola a página até o lápis sair de baixo dela
    for _ in 0..4 {
        match clicar_visivel(b, &lapis) {
            Err(e) if e.contains("coberto") => {
                let rolagem = b
                    .arvore()
                    .elementos
                    .iter()
                    .filter(|r| {
                        r.papel == "rolagem" && !r.nome.is_empty() && lapis.starts_with(&format!("{}.", r.nome))
                    })
                    .max_by_key(|r| r.nome.len())
                    .map(|r| r.nome.clone())
                    .ok_or(e)?;
                b.acao(&Acao::Rolar {
                    alvo: rolagem,
                    dy: 200.0,
                })?;
                b.quadros(6);
            }
            r => {
                r?;
                break;
            }
        }
    }
    b.quadros(6);
    let mut campos = 0;
    b.com_casca(|me, _, _| {
        if matches!(me.dialogos.dialogo, Some(crate::dialogos::Dialogo::FichaNavegador)) {
            campos = me.servicos.campos.len();
        }
    });
    if campos != 2 {
        return Err(format!("o lápis devia abrir a ficha com 2 campos; abriu com {campos}"));
    }
    // digitado de verdade: o primeiro campo tem o foco
    b.acao(&Acao::Digitar {
        alvo: None,
        texto: "minusculo_home".into(),
    })?;
    b.quadros(3);
    clicar_visivel(b, "dlg_ok")?;
    b.quadros(4);
    // o erro aparece ao vivo no diálogo; salvar não grava nada
    let mut ficou = (false, String::new(), String::new());
    b.com_casca(|me, _, cx| {
        ficou = (
            matches!(me.dialogos.dialogo, Some(crate::dialogos::Dialogo::FichaNavegador)),
            me.servicos
                .campos
                .first()
                .map(|c| c.read(cx).value().to_string())
                .unwrap_or_default(),
            std::fs::read_to_string(me.motor.plugins().ficha_do_navegador()).unwrap_or_default(),
        );
    });
    let recusado = engine::plugins::navegador::conferir_home_env(ficou.1.trim()).is_err();
    if !ficou.0 || !recusado || ficou.2.contains("home_env") {
        return Err(format!(
            "um home_env ruim devia ficar no diálogo, com o erro ao vivo e sem gravar; ficou {ficou:?}"
        ));
    }
    b.com_casca(|me, w, cx| {
        for (i, x) in ["NAVEGADOR_EXEMPLO_HOME", "motor-{version}"].into_iter().enumerate() {
            if let Some(c) = me.servicos.campos.get(i).cloned() {
                c.update(cx, |s, cx| s.set_value(x, w, cx));
            }
        }
    });
    b.quadros(3);
    clicar_visivel(b, "dlg_ok")?;
    b.quadros(6);
    let mut fim = (true, String::new());
    b.com_casca(|me, _, _| {
        fim = (
            me.dialogos.dialogo.is_some() && !me.dialogos.dialogo_fechando,
            std::fs::read_to_string(me.motor.plugins().ficha_do_navegador()).unwrap_or_default(),
        );
    });
    let gravou = engine::plugins::FichaNavegador::ler(&fim.1)
        .is_ok_and(|f| f.home_env == "NAVEGADOR_EXEMPLO_HOME" && f.subpasta() == Ok(Some("motor-1.2.3".into())));
    if fim.0 || !gravou {
        return Err(format!(
            "salvar devia gravar os dois campos e fechar (aberto: {}, ficha: {})",
            fim.0, fim.1
        ));
    }
    Ok(None)
}

/// A página falsa da playlist do YouTube (`--abrir youtube_previa`, nada sai do PC) vira a prévia; "Trazer para o
/// Audiophile" cria a playlist na pasta YouTube. Trazer de novo não repete a playlist.
fn importar_do_youtube(b: &mut Bancada) -> Result<Option<String>, String> {
    use crate::telas::spotify::{AcaoSpotify, Fase};
    use engine::spotify::{Baixar, Fonte, PASTA_YOUTUBE};
    let contar = |b: &mut Bancada| {
        let mut n = (0, false);
        b.com_casca(|me, _, _| {
            let pasta = me.listas.pastas.iter().find(|p| p.nome == PASTA_YOUTUBE).map(|p| p.id);
            n = (
                me.listas
                    .playlists
                    .iter()
                    .filter(|p| p.nome == "Domingo de Sol" && pasta.is_some() && p.pasta == pasta)
                    .count(),
                pasta.is_some(),
            );
        });
        n
    };
    for vez in 0..2 {
        b.ir(Tela::Inicio);
        b.quadros(3);
        b.com_casca(|me, w, cx| me.abrir_para_captura_agora("youtube_previa", w, cx));
        let mut previa = false;
        for _ in 0..40 {
            b.quadros(3);
            b.com_casca(|me, _, _| {
                previa = me.spotify.fase() == Fase::Previa
                    && me.spotify.previa.as_ref().is_some_and(|p| p.fonte == Fonte::YouTube);
            });
            if previa {
                break;
            }
        }
        if !previa {
            return Err(format!(
                "a página falsa não virou a prévia do YouTube ({}ª vez)",
                vez + 1
            ));
        }
        // na janela mínima a lista fica abaixo da dobra: rola a página até ela aparecer
        let mut viu = false;
        for _ in 0..8 {
            let arv = b.arvore();
            if arv.elementos.iter().any(|e| e.texto.contains("Domingo de Sol")) {
                viu = true;
                break;
            }
            let Some(rolagem) = arv
                .elementos
                .iter()
                .find(|r| r.papel == "rolagem" && r.nome.ends_with("spotify_rola"))
                .map(|r| r.nome.clone())
            else {
                break;
            };
            b.acao(&Acao::Rolar {
                alvo: rolagem,
                dy: 240.0,
            })?;
            b.quadros(3);
        }
        if !viu {
            return Err("a prévia não mostra a playlist “Domingo de Sol”".into());
        }
        // nada é baixado: só a playlist
        b.com_casca(|me, w, cx| me.executar(&app::Acao::Spotify(AcaoSpotify::Baixar(Baixar::Nada)), w, cx));
        b.quadros(3);
        clicar_visivel(b, "sp_trazer")?;
        let mut pronto = false;
        for _ in 0..40 {
            b.quadros(3);
            b.com_casca(|me, _, _| pronto = me.spotify.previa.is_none() && !me.spotify.aplicando);
            if pronto {
                break;
            }
        }
        if !pronto {
            return Err("“Trazer para o Audiophile” não terminou".into());
        }
        let (n, pasta) = contar(b);
        if !pasta || n != 1 {
            return Err(format!(
                "depois de trazer {} vez(es), esperava 1 playlist “Domingo de Sol” na pasta YouTube; achei {n} \
                 (pasta: {pasta})",
                vez + 1
            ));
        }
    }
    // quem vem depois encontra a tela do Spotify no começo
    b.com_casca(|me, _, _| (me.spotify.outro, me.spotify.youtube) = (true, false));
    b.ir(Tela::Inicio);
    Ok(None)
}

/// Um link de playlist na aba Plugins que trouxe o máximo que o link mostra abre o aviso com as três saídas. A
/// leitura é simulada (nada sai do PC): Cancelar fecha; no Spotify, o botão principal abre "Trazer do Spotify".
fn playlist_nos_plugins(b: &mut Bancada) -> Result<Option<String>, String> {
    use core_meta::links::{FaixaDoLink, ListaDoLink};
    let lista = |n: usize| ListaDoLink {
        artista: String::new(),
        titulo: "Lista da Bancada".into(),
        playlist: true,
        faixas: (0..n)
            .map(|i| FaixaDoLink {
                artista: "Banda".into(),
                titulo: format!("Faixa {i}"),
                numero: i as u32 + 1,
                link: None,
            })
            .collect(),
    };
    let casos = [
        ("https://www.youtube.com/playlist?list=PLbancada0001", 100, true),
        ("https://open.spotify.com/playlist/bancada0001", 50, false),
    ];
    for (link, n, youtube) in casos {
        b.ir(Tela::Plugins);
        b.quadros(4);
        b.com_casca(|me, _, cx| me.depois_de_ler_playlist(link.into(), Ok(Some((lista(n), Some(n)))), cx));
        b.quadros(6);
        let mut aberto = None;
        b.com_casca(|me, _, _| {
            if let Some(crate::dialogos::Dialogo::PlaylistGrande { n, youtube, .. }) = &me.dialogos.dialogo {
                aberto = Some((*n, *youtube));
            }
        });
        if aberto != Some((n, youtube)) {
            return Err(format!(
                "o link {link} devia abrir o aviso de {n} músicas; abriu {aberto:?}"
            ));
        }
        let arv = b.arvore();
        if !arv.elementos.iter().any(|e| e.nome.ends_with("dlg_so")) {
            return Err("falta o botão “Pedir só as N” no aviso".into());
        }
        if youtube {
            // o principal leria a playlist pela rede: aqui só o Cancelar
            clicar_visivel(b, "dlg_cancelar")?;
            b.quadros(8);
            let mut fechou = false;
            b.com_casca(|me, _, _| fechou = me.dialogos.dialogo.is_none() || me.dialogos.dialogo_fechando);
            if !fechou {
                return Err("Cancelar devia fechar o aviso".into());
            }
        } else {
            clicar_visivel(b, "dlg_ok")?;
            b.quadros(8);
            let mut foi = (Tela::Inicio, true);
            b.com_casca(|me, _, _| foi = (me.tela, me.spotify.youtube));
            if foi != (Tela::Spotify, false) {
                return Err(format!(
                    "“Trazer do Spotify” devia abrir a tela do Spotify; abriu {foi:?}"
                ));
            }
        }
    }
    b.ir(Tela::Inicio);
    Ok(None)
}
