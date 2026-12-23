//! Fluxos da lateral e da tabela de Faixas: o que se guarda entre um quadro e outro, o que aparece antes da coleção e
//! as colunas numa janela estreita.

use std::sync::Arc;

use super::sem_janela::Bancada;
use crate::app::Tela;
use crate::listas::NoArvore;

/// A lateral não reordena a coleção a cada quadro, e mostra as playlists enquanto a coleção ainda é montada.
pub(super) fn lateral(b: &mut Bancada) -> Result<Option<String>, String> {
    b.ir(Tela::Inicio);
    b.quadros(2);
    let (mut ordens, mut nome) = (None, None);
    b.com_casca(|me, _, _| {
        ordens = me.ordens_lateral.clone();
        nome = me.listas.arvore().iter().find_map(|(_, n)| match n {
            NoArvore::Playlist(id) => me.listas.playlist(*id).map(|p| p.nome.clone()),
            NoArvore::Pasta(_) => None,
        });
    });
    let ordens = ordens.ok_or("a coleção devia chegar com as ordens da lateral prontas")?;
    let nome = nome.ok_or("sem a playlist da bancada")?;
    for _ in 0..3 {
        // nada disto muda a ordem: nem um quadro novo, nem outra parte da configuração, nem as listas filtradas
        let mut r = Ok(());
        b.com_casca(|me, _, cx| {
            r = me
                .motor
                .mudar_config(|c| c.interface.barra_onda = !c.interface.barra_onda);
            me.vistas = Default::default();
            cx.notify();
        });
        r.map_err(|e| e.to_string())?;
        b.quadros(2);
    }
    let mut mesmas = false;
    b.com_casca(|me, _, _| mesmas = me.ordens_lateral.as_ref().is_some_and(|o| Arc::ptr_eq(o, &ordens)));
    if !mesmas {
        return Err("a lateral reordenou a coleção sem ela mudar".into());
    }
    let tem = |b: &mut Bancada| {
        b.arvore()
            .elementos
            .iter()
            .any(|e| e.nome.contains("lateral_bib.lat-") && e.visivel[3] > 0.0 && e.texto.contains(&nome))
    };
    if !tem(b) {
        return Err(format!("a playlist “{nome}” devia estar na lateral"));
    }
    let mut colecao = None;
    b.com_casca(|me, _, cx| {
        colecao = me.colecao.take();
        me.carregando = true;
        cx.notify();
    });
    b.quadros(2);
    let antes_dela = tem(b);
    b.com_casca(|me, _, cx| {
        me.colecao = colecao.take();
        me.carregando = false;
        cx.notify();
    });
    b.quadros(2);
    if !antes_dela {
        return Err(format!(
            "antes de a coleção chegar, a lateral devia já ter a playlist “{nome}”"
        ));
    }
    Ok(None)
}

/// Com todas as colunas ligadas, os cabeçalhos da tabela de Faixas têm lugar para o nome e não passam uns por cima dos
/// outros.
pub(super) fn colunas(b: &mut Bancada) -> Result<Option<String>, String> {
    let mut antes = Vec::new();
    let mut r = Ok(());
    b.com_casca(|me, _, cx| {
        antes = me.motor.config().vista.colunas_faixas.clone();
        let todas = crate::render::colecao::COLUNAS.map(|c| c.0.to_owned()).to_vec();
        r = me.motor.mudar_config(|c| c.vista.colunas_faixas = todas);
        cx.notify();
    });
    r.map_err(|e| e.to_string())?;
    let visto = conferir_cabecalhos(b);
    let mut r = Ok(());
    b.com_casca(|me, _, cx| {
        r = me.motor.mudar_config(|c| c.vista.colunas_faixas = antes);
        cx.notify();
    });
    r.map_err(|e| e.to_string())?;
    b.quadros(2);
    visto.map(|()| None)
}

fn conferir_cabecalhos(b: &mut Bancada) -> Result<(), String> {
    b.ir(Tela::Faixas);
    b.quadros(4);
    let arv = b.arvore();
    let mut cols: Vec<_> = arv
        .elementos
        .iter()
        .filter(|e| e.nome.contains("cab_faixas.col-"))
        .collect();
    cols.sort_by(|a, b| a.area[0].total_cmp(&b.area[0]));
    if cols.len() < 2 {
        return Err(format!("esperava o título e mais uma coluna, vieram {}", cols.len()));
    }
    for c in &cols {
        if c.area[2] < 40.0 {
            return Err(format!("“{}” ficou com {} px de largura", c.texto, c.area[2]));
        }
    }
    for p in cols.windows(2) {
        if p[0].area[0] + p[0].area[2] > p[1].area[0] + 0.5 {
            return Err(format!("“{}” passa por cima de “{}”", p[0].texto, p[1].texto));
        }
    }
    Ok(())
}
