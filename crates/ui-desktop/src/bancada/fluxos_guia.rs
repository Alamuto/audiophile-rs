//! O tutorial como três pessoas novas, com cliques e teclas de verdade: quem tem uma pasta de músicas (até a música
//! tocar), quem chega sem nada (até o campo da conta, sem entrar), quem vem do Spotify (até a tela de trazer). Mais:
//! sair no meio e retomar, e cada destino de passo apontando para um elemento que ainda existe na tela.

use engine::guia::{Marcas, Passo, Situacao};

use super::Acao;
use super::fluxos::clicar_visivel;
use super::sem_janela::Bancada;
use crate::app::{self, Tela};
use crate::telas::guia::{AcaoGuia, Destino, GuiaUi};

/// Roda um fluxo do tutorial e devolve o mundo como estava (a pasta da coleção, as marcas, a tela): os fluxos
/// seguintes não podem herdar um perfil "novo".
pub fn com_restauro(
    b: &mut Bancada,
    f: fn(&mut Bancada) -> Result<Option<String>, String>,
) -> Result<Option<String>, String> {
    let mut antes = None;
    b.com_casca(|me, _, _| {
        let c = me.motor.config();
        antes = Some((
            c.biblioteca.colecao.clone(),
            c.biblioteca.pastas.clone(),
            me.motor.guia_marcas(),
        ));
    });
    let r = f(b);
    b.com_casca(|me, w, cx| {
        if let Some((colecao, pastas, marcas)) = antes.take() {
            let _ = me.motor.mudar_config(|c| {
                c.biblioteca.colecao = colecao;
                c.biblioteca.pastas = pastas;
            });
            let _ = me.motor.guia_marcar(&marcas);
        }
        me.guia = GuiaUi::novo(&me.motor);
        me.guia.boas_vindas = None;
        me.guia.boas_vindas_fechando = false;
        me.dialogos.dialogo = None;
        me.executar(&app::Acao::Ir(Tela::Inicio), w, cx);
    });
    b.quadros(6);
    r
}

/// Espera (com quadros) até `pronto` valer.
fn ate(b: &mut Bancada, oque: &str, mut pronto: impl FnMut(&mut app::Casca) -> bool) -> Result<(), String> {
    for _ in 0..400 {
        b.quadro();
        let mut sim = false;
        b.com_casca(|me, _, _| sim = pronto(me));
        if sim {
            return Ok(());
        }
    }
    Err(format!("não chegou a: {oque}"))
}

/// O que o tutorial vê agora, para as mensagens de falha.
fn como_esta(b: &mut Bancada) -> String {
    let mut r = String::new();
    b.com_casca(|me, _, _| {
        let f = me.guia_fatos();
        let botoes: Vec<_> = Passo::TODOS
            .iter()
            .map(|p| {
                (
                    p,
                    f.situacao(*p),
                    me.guia_botoes(*p, &f).iter().map(|b| b.rotulo).collect::<Vec<_>>(),
                )
            })
            .collect();
        r = format!(
            "tela {:?}, cartão {:?}, banco lido {}, passos {botoes:?}",
            me.tela,
            me.guia.acompanhando,
            me.guia.banco.is_some()
        );
    });
    r
}

fn tem_musica(b: &mut Bancada) -> bool {
    let mut n = 0;
    b.com_casca(|me, _, _| n = me.contagens.faixas);
    n > 0
}

/// Como um perfil novo: tutorial do zero e as boas-vindas abertas na primeira tela. `pasta`: a coleção numa pasta
/// que existe (a do mundo da bancada é só de mentira); sem ela, nenhuma pasta escolhida.
fn do_zero(b: &mut Bancada, pasta: bool) {
    b.com_casca(|me, _, _| {
        let dir = me.motor.locais().dados.join("colecao-bancada");
        let _ = std::fs::create_dir_all(&dir);
        let _ = me.motor.mudar_config(|c| {
            c.biblioteca.colecao = if pasta { dir.clone() } else { Default::default() };
            if !pasta {
                c.biblioteca.pastas.clear();
            }
        });
    });
    b.com_casca(|me, w, cx| {
        let _ = me.motor.guia_marcar(&Marcas::default());
        // uma captura anterior pode ter deixado o Soulseek de exemplo conectado: a pessoa nova não tem conta
        me.slsk.estado = engine::soulseek::Estado::Desconectado;
        me.slsk.conta_ativa = None;
        me.guia = GuiaUi::novo(&me.motor);
        me.guia.marcas = Marcas::default();
        me.dialogos.dialogo = None;
        me.executar(&app::Acao::Ir(Tela::Inicio), w, cx);
        me.guia.boas_vindas = Some(0);
        me.guia.boas_vindas_fechando = false;
    });
    b.quadros(8);
}

/// As boas-vindas pelos botões de verdade, até "Começar a ouvir"; devolve quantos cliques.
fn boas_vindas(b: &mut Bancada) -> Result<usize, String> {
    let mut cliques = 0;
    for _ in 0..3 {
        clicar_visivel(b, "bv_seguir")?;
        cliques += 1;
        b.quadros(12);
        let mut aberta = true;
        b.com_casca(|me, _, _| aberta = me.guia.boas_vindas.is_some() && !me.guia.boas_vindas_fechando);
        if !aberta {
            return Ok(cliques);
        }
    }
    Err("as boas-vindas não fecharam em 3 cliques".into())
}

/// O cartão que acompanha aparece com o passo esperado.
fn cartao_em(b: &mut Bancada, p: Passo) -> Result<(), String> {
    if ate(b, &format!("cartão no passo {p:?}"), |me| {
        me.guia.acompanhando == Some(p)
    })
    .is_err()
    {
        return Err(format!("o cartão não chegou ao passo {p:?}: {}", como_esta(b)));
    }
    b.quadros(10);
    match super::fluxos::aparecer(b, "guia_a_titulo", true) {
        true => Ok(()),
        false => Err(format!("o cartão do passo {p:?} não apareceu")),
    }
}

/// Pessoa 1: tem uma pasta de músicas. Três cliques nas boas-vindas e um no cartão: a música toca.
pub fn com_pasta(b: &mut Bancada) -> Result<Option<String>, String> {
    if !tem_musica(b) {
        return Ok(Some("cenário sem biblioteca".into()));
    }
    do_zero(b, true);
    let n = boas_vindas(b)?;
    ate(b, "o banco do tutorial", |me| {
        me.guia.banco.is_some() && !me.guia.comecar
    })?;
    let mut ja = false;
    b.com_casca(|me, _, _| ja = me.guia_fatos().situacao(Passo::Tocar) == Situacao::Feito);
    if ja {
        // o mundo da bancada já tocou músicas: o cartão pula o que está feito
        return cartao_em(b, Passo::Celular).map(|()| None);
    }
    cartao_em(b, Passo::Tocar)?;
    clicar_visivel(b, "guia_a_fazer")?;
    ate(b, "a música tocar", |me| me.atual.is_some())?;
    let mut sit = Situacao::Falta;
    b.com_casca(|me, _, _| sit = me.guia_fatos().situacao(Passo::Tocar));
    if sit != Situacao::Feito {
        return Err(format!("tocou, mas o passo ficou {sit:?}"));
    }
    if n + 1 > 4 {
        return Err(format!("{} cliques até tocar (o máximo é 4)", n + 1));
    }
    // o seguinte vem ali mesmo, sem abrir a lista
    clicar_visivel(b, "guia_a_seguir")?;
    cartao_em(b, Passo::Celular)?;
    b.com_casca(|me, _, _| {
        if me.tela == Tela::Guia {
            sit = Situacao::Atencao;
        }
    });
    if sit == Situacao::Atencao {
        return Err("\"Próximo passo\" abriu a lista em vez de seguir no cartão".into());
    }
    Ok(None)
}

/// Pessoa 2: nem música, nem conta, nem plugin. Nenhum beco: o cartão leva ao Soulseek, o botão de criar conta
/// acende e não fica coberto, e o diálogo da conta (o campo que já existe) abre e fecha com Esc.
pub fn sem_nada(b: &mut Bancada) -> Result<Option<String>, String> {
    if tem_musica(b) {
        return Ok(Some("cenário com biblioteca".into()));
    }
    let mut com_conta = false;
    b.com_casca(|me, _, _| com_conta = me.motor.soulseek_tem_senha());
    if com_conta {
        return Ok(Some("cenário com conta do Soulseek".into()));
    }
    do_zero(b, false);
    boas_vindas(b)?;
    cartao_em(b, Passo::Musica)?;
    let arv = b.arvore();
    let primeiro = arv.achar("guia_a_fazer")?.texto.clone();
    clicar_visivel(b, "guia_a_fazer")?;
    if ate(b, "a tela do Soulseek", |me| me.tela == Tela::Soulseek).is_err() {
        return Err(format!("“{primeiro}” não levou ao Soulseek: {}", como_esta(b)));
    }
    b.quadros(10);
    let arv = b.arvore();
    let criar = arv
        .achar("slsk_criar")
        .map_err(|e| format!("o passo “{primeiro}” levou ao Soulseek, mas: {e}"))?;
    if criar.coberto {
        return Err("o cartão do tutorial cobre o botão de criar conta".into());
    }
    let mut aceso = false;
    b.com_casca(|me, _, _| aceso = me.guia_destaca("slsk_criar"));
    if !aceso {
        return Err("o botão de criar conta não está destacado".into());
    }
    clicar_visivel(b, "slsk_criar")?;
    ate(b, "o diálogo da conta", |me| me.dialogos.dialogo.is_some())?;
    b.quadros(30);
    b.acao(&Acao::Teclas {
        teclas: "escape".into(),
    })?;
    ate(b, "o diálogo fechar", |me| {
        me.dialogos.dialogo.is_none() || me.dialogos.dialogo_fechando
    })?;
    // a dica do Soulseek apareceu uma vez e não volta
    let mut vista = false;
    b.com_casca(|me, _, _| vista = me.guia.marcas.dicas.iter().any(|d| d == "soulseek"));
    if !vista {
        return Err("a dica da primeira visita ao Soulseek não apareceu".into());
    }
    Ok(None)
}

/// Pessoa 3: vem do Spotify, sem arquivos. A lista de passos tem "Trazer do Spotify" e ele abre a tela certa,
/// com o botão do site destacado.
pub fn do_spotify(b: &mut Bancada) -> Result<Option<String>, String> {
    if tem_musica(b) {
        return Ok(Some("cenário com biblioteca".into()));
    }
    do_zero(b, false);
    boas_vindas(b)?;
    cartao_em(b, Passo::Musica)?;
    clicar_visivel(b, "guia_a_volta")?;
    ate(b, "a lista de passos", |me| me.tela == Tela::Guia)?;
    b.quadros(10);
    let mut i = None;
    b.com_casca(|me, _, _| {
        let f = me.guia_fatos();
        i = me
            .guia_botoes(Passo::Musica, &f)
            .iter()
            .position(|x| matches!(x.acao, app::Acao::Guia(AcaoGuia::Ir(_, Destino::Spotify))));
    });
    let i = i.ok_or_else(|| format!("o passo 1 não oferece trazer do Spotify: {}", como_esta(b)))?;
    let botao = format!("guia_b{i}");
    clicar_visivel(b, &botao)?;
    ate(b, "a tela do Spotify", |me| me.tela == Tela::Spotify)?;
    b.quadros(10);
    let arv = b.arvore();
    if Destino::Spotify.alvos().iter().any(|a| arv.achar(a).is_ok()) {
        Ok(None)
    } else {
        Err(format!(
            "a tela do Spotify abriu sem nenhum de {:?}",
            Destino::Spotify.alvos()
        ))
    }
}

/// Sair no meio e retomar: fechar o cartão, reabrir pelo menu do perfil (Ajuda › Tutorial), e o progresso
/// sobrevive a reabrir o app.
pub fn retomar(b: &mut Bancada) -> Result<Option<String>, String> {
    do_zero(b, false);
    boas_vindas(b)?;
    let mut p = None;
    ate(b, "o cartão", |me| {
        p = me.guia.acompanhando;
        p.is_some()
    })?;
    b.quadros(10);
    clicar_visivel(b, "guia_a_x")?;
    if !super::fluxos::aparecer(b, "guia_a_titulo", false) {
        return Err("o cartão não fechou".into());
    }
    clicar_visivel(b, "topo_voce")?;
    b.quadros(12);
    // pela posição: com os alvos do dedo o menu passa da janela, e o item espera embaixo, na rolagem
    let mut item = None;
    b.com_casca(|me, _, _| {
        let s = me.dialogos.suspenso.as_ref();
        item = s.and_then(|s| s.itens.iter().position(|i| i.rotulo == tr!("Tutorial")));
    });
    clicar_visivel(
        b,
        &format!("suspenso_item-{}", item.ok_or("o menu não tem o Tutorial")?),
    )?;
    ate(b, "a lista de passos", |me| me.tela == Tela::Guia)?;
    let mut aberto = None;
    b.com_casca(|me, _, _| aberto = me.guia_aberto(&me.guia_fatos()));
    if aberto != p {
        return Err(format!("reabriu em {aberto:?}, devia continuar em {p:?}"));
    }
    // "reabrir o app": o estado do tutorial vem do banco de novo
    let mut antes = Marcas::default();
    let mut depois = Marcas::default();
    b.com_casca(|me, _, _| {
        antes = me.guia.marcas.clone();
        depois = GuiaUi::novo(&me.motor).marcas;
    });
    let mut disco_cheio = false;
    b.com_casca(|me, _, _| disco_cheio = me.motor.guia_marcar(&antes).is_err());
    if !disco_cheio && antes.convite_em != depois.convite_em {
        return Err("o convite não sobreviveu a reabrir".into());
    }
    Ok(None)
}

/// Cada destino de passo leva a uma tela onde o alvo dele existe: um passo nunca aponta para um botão que saiu da
/// tela (o tutorial não envelhece calado).
pub fn alvos(b: &mut Bancada) -> Result<Option<String>, String> {
    let destinos = [
        Destino::Spotify,
        Destino::Conta,
        Destino::Plugins,
        Destino::Musicas,
        Destino::Buscar,
        Destino::Esteira,
        Destino::Aparelhos,
    ];
    let mut faltam = Vec::new();
    // com a conta já guardada o tutorial não manda criar uma
    let mut com_conta = false;
    b.com_casca(|me, _, _| com_conta = me.motor.soulseek_configurado());
    for d in destinos.into_iter().filter(|d| !(com_conta && *d == Destino::Conta)) {
        if d.alvos().is_empty() {
            faltam.push(format!("{d:?}: sem alvo"));
            continue;
        }
        b.com_casca(|me, w, cx| {
            me.dialogos.dialogo = None;
            me.executar(&app::Acao::Guia(AcaoGuia::Ir(Passo::Celular, d)), w, cx);
        });
        b.quadros(20);
        let arv = b.arvore();
        // o alvo muda com o estado da tela (sem conta / conectado, rede ligada / desligada): basta um
        let achou = d.alvos().iter().any(|a| arv.achar(a).is_ok());
        if !achou {
            let mut ha: Vec<&str> = arv.elementos.iter().map(|e| e.nome.as_str()).collect();
            ha.truncate(40);
            faltam.push(format!("{d:?}: nenhum de {:?} na tela (há {ha:?})", d.alvos()));
        }
    }
    b.com_casca(|me, w, cx| {
        me.executar(&app::Acao::Guia(AcaoGuia::Largar), w, cx);
        me.executar(&app::Acao::Ir(Tela::Inicio), w, cx);
    });
    if faltam.is_empty() {
        Ok(None)
    } else {
        Err(faltam.join("; "))
    }
}
