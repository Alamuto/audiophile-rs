//! O sino: o que chega sem a pessoa olhando vira notificação, em séries, com não lidas, desfazer e o lugar certo.

use core_pipeline::estados::Estado;

use super::fluxos::clicar_visivel;
use super::sem_janela::Bancada;
use crate::app::{Casca, Tela};
use crate::telas::config::Secao;
use crate::telas::notificacoes::{self as nu, Alvo, Tipo};

fn com<R>(b: &mut Bancada, f: impl FnOnce(&mut Casca) -> R) -> R {
    let mut r = None;
    b.com_casca(|me, _, _| r = Some(f(me)));
    r.expect("a casca responde")
}

fn confere(vale: bool, oque: impl Into<String>) -> Result<(), String> {
    if vale { Ok(()) } else { Err(oque.into()) }
}

fn titulos(b: &mut Bancada) -> Vec<String> {
    com(b, |me| me.notificacoes.lista.iter().map(nu::titulo).collect())
}

/// Lista vazia, no Início. Antes, espera o que a abertura do app faz em segundo plano: a leitura das guardadas e a
/// revisão da coleção, que avisa (com razão) que a pasta dos cenários não existe. Chegando no meio do fluxo, esse aviso
/// contava como uma notificação a mais.
fn do_zero(b: &mut Bancada) {
    b.ir(Tela::Inicio);
    let ate = std::time::Instant::now() + std::time::Duration::from_secs(10);
    // quieto por 50 ms: o aviso sai da revisão antes de ela terminar, mas passa pela fila dos eventos do motor
    let mut quieto = 0;
    while quieto < 10 && std::time::Instant::now() < ate {
        let ocupado = com(b, |me| me.atualizando || !me.notificacoes.carregada());
        quieto = if ocupado { 0 } else { quieto + 1 };
        b.quadro();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    com(b, |me| {
        me.notificacoes_demo("vazia");
        me.aviso = None;
    });
    b.quadros(2);
}

pub fn sino(b: &mut Bancada) -> Result<Option<String>, String> {
    do_zero(b);
    com(b, |me| {
        for i in 0..4 {
            me.notif_pedido(&format!("sino{i}"), &format!("Disco {i}"), Estado::Pronto, 3, false);
        }
        // de novo o mesmo pedido, agora no celular: já foi contado
        me.notif_pedido("sino0", "Disco 0", Estado::NoCelular, 3, false);
        me.notificar_fim("Verificação pronta", Tela::Verificacoes, true);
        me.notificar_versao("99.0.0");
    });
    b.quadros(2);
    let n = com(b, |me| me.notificacoes.nao_lidas());
    confere(
        n == 3,
        format!("deviam ser 3 não lidas (a série é uma só), são {n}: {:?}", titulos(b)),
    )?;
    let serie = com(b, |me| {
        me.notificacoes
            .lista
            .iter()
            .find(|n| n.tipo == Tipo::Musicas.chave())
            .map(|n| n.quantos)
    });
    confere(
        serie == Some(12),
        format!("a série devia somar 12 músicas, soma {serie:?}"),
    )?;

    clicar_visivel(b, "topo_notificacoes")?;
    b.quadros(6);
    let (tela, n) = com(b, |me| (me.tela, me.notificacoes.nao_lidas()));
    confere(tela == Tela::Notificacoes, format!("o sino abriu {tela:?}"))?;
    confere(n == 0, "abrir a lista devia marcar como lidas")?;

    let id = com(b, |me| {
        me.notificacoes
            .lista
            .iter()
            .find(|n| n.tipo == Tipo::Colecao.chave())
            .map(|n| n.id)
    })
    .ok_or("falta a verificação na lista")?;
    clicar_visivel(b, &format!("notif_x-{id}"))?;
    b.quadros(3);
    let sobram = titulos(b);
    confere(
        sobram.len() == 2,
        format!("dispensar uma devia deixar 2, ficaram {sobram:?}"),
    )?;
    clicar_visivel(b, "aviso_desfazer")?;
    b.quadros(3);
    confere(titulos(b).len() == 3, "Desfazer devia devolver a dispensada")?;

    clicar_visivel(b, "notif_f_musicas")?;
    b.quadros(3);
    let v = com(b, |me| me.notificacoes.no_filtro().count());
    confere(v == 1, format!("o filtro Músicas mostra {v}"))?;
    clicar_visivel(b, "notif_f_todas")?;
    b.quadros(3);

    clicar_visivel(b, "notif_limpar")?;
    b.quadros(3);
    confere(titulos(b).is_empty(), "Limpar devia tirar todas")?;
    clicar_visivel(b, "aviso_desfazer")?;
    b.quadros(3);
    confere(titulos(b).len() == 3, "Desfazer devia devolver todas")?;

    // o que está no banco é o que se vê depois de reabrir
    let guardadas = com(b, |me| {
        me.notificacoes_salvar();
        me.motor.com_banco(|b| b.notificacoes()).map(|v| v.len())
    })
    .map_err(|e| e.to_string())?;
    confere(guardadas == 3, format!("no banco há {guardadas}, na tela 3"))?;

    clicar_visivel(b, &format!("notif-{id}"))?;
    b.quadros(6);
    let tela = com(b, |me| me.tela);
    confere(
        tela == Tela::Verificacoes,
        format!("a verificação devia abrir Verificações, abriu {tela:?}"),
    )?;
    b.com_casca(|me, w, cx| me.abrir_notificacao(Alvo::Config(Secao::Soulseek), w, cx));
    b.quadros(4);
    let onde = com(b, |me| (me.tela, me.secao_config));
    confere(
        onde == (Tela::Config, Secao::Soulseek),
        format!("a opção do Soulseek abriu {onde:?}"),
    )?;

    // os discos novos ficam na busca vazia
    b.com_casca(|me, w, cx| {
        me.buscar.campo.update(cx, |s, cx| s.set_value("texto antigo", w, cx));
        me.abrir_notificacao(Alvo::Tela(Tela::Buscar), w, cx);
    });
    b.quadros(4);
    let mut onde = (Tela::Inicio, String::new());
    b.com_casca(|me, _, cx| onde = (me.tela, me.buscar.campo.read(cx).value().to_string()));
    confere(
        onde == (Tela::Buscar, String::new()),
        format!("um disco novo abriu {onde:?}"),
    )?;

    // limpa o banco do perfil de testes
    com(b, |me| {
        let ids: Vec<i64> = me.notificacoes.lista.iter().map(|n| n.id).collect();
        let _ = me.motor.com_banco(|b| b.notificacoes_gravar(&[], &ids, 0));
    });
    do_zero(b);
    Ok(None)
}

/// O que entra e o que não entra.
pub fn origens(b: &mut Bancada) -> Result<Option<String>, String> {
    do_zero(b);
    com(b, |me| {
        me.avisar("Copiado", false);
        me.recusar("Digite um pouco mais para buscar.");
        me.notif_pedido("antigo", "Disco antigo", Estado::NoCelular, 9, true);
        me.notif_pedido("meio", "Disco no meio", Estado::Convertendo, 9, false);
    });
    let v = titulos(b);
    confere(
        v.is_empty(),
        format!("confirmação, recusa e pedido antigo não são notícia: {v:?}"),
    )?;
    com(b, |me| {
        me.avisar("Não deu para gravar", true);
        me.notificar_nao_tocou("Faixa".into());
        me.notif_pedido("x", "Disco", Estado::Erro, 1, false);
        me.notificar_downloads(0, 2);
        me.notificar_problema("a pasta sumiu");
        me.notificar_sincronizado("ap", "Celular", 34);
        me.notificar_mensagem("ana: oi".into(), "privada:ana".into());
        me.notificar_discos(vec![("g1".into(), "A · B".into()), ("g2".into(), "A · C".into())]);
    });
    let v = titulos(b);
    confere(v.len() == 8, format!("deviam entrar 8, entraram {}: {v:?}", v.len()))?;
    // o pedido que falhou tentou de novo e saiu do erro
    com(b, |me| me.notif_pedido("x", "Disco", Estado::Buscando, 1, false));
    confere(titulos(b).len() == 7, "o pedido que saiu do erro devia sair da lista")?;
    // tipo desligado não entra
    b.com_casca(|me, w, cx| {
        let a = crate::app::Acao::Notificacoes(nu::AcaoNotif::Ligar(Tipo::Mensagens));
        me.executar(&a, w, cx);
        me.notificar_mensagem("ana: e aí".into(), "privada:ana".into());
    });
    let n = com(b, |me| {
        let n = me
            .notificacoes
            .no_filtro()
            .filter(|n| n.tipo == Tipo::Mensagens.chave())
            .count();
        (n, me.motor.config().notificacoes.fora.clone())
    });
    b.com_casca(|me, w, cx| {
        let a = crate::app::Acao::Notificacoes(nu::AcaoNotif::Ligar(Tipo::Mensagens));
        me.executar(&a, w, cx);
    });
    confere(
        n == (0, vec!["mensagens".to_owned()]),
        format!("Mensagens desligadas: {n:?}"),
    )?;
    do_zero(b);
    Ok(None)
}
