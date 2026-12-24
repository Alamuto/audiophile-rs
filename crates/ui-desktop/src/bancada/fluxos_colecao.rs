//! Fluxos da lateral e da tabela de Faixas: o que se guarda entre um quadro e outro, o que aparece antes da coleção e
//! as colunas numa janela estreita. E a linha de Configurações que o mouse abre.

use std::sync::Arc;

use super::Elemento;
use super::fluxos_dialogos::{centro, mover};
use super::sem_janela::Bancada;
use crate::app::Tela;
use crate::telas::config::{AcaoConfig, Secao};
use crate::telas::playlists::NoArvore;

/// A lateral não reordena a coleção a cada quadro, e mostra as playlists enquanto a coleção ainda é montada.
pub(super) fn lateral(b: &mut Bancada) -> Result<Option<String>, String> {
    b.ir(Tela::Inicio);
    b.quadros(2);
    let (mut ordens, mut nome) = (None, None);
    b.com_casca(|me, _, _| {
        ordens = me.lateral.ordens.clone();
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
            me.colecao_ui.vistas = Default::default();
            cx.notify();
        });
        r.map_err(|e| e.to_string())?;
        b.quadros(2);
    }
    let mut mesmas = false;
    b.com_casca(|me, _, _| mesmas = me.lateral.ordens.as_ref().is_some_and(|o| Arc::ptr_eq(o, &ordens)));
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
        let todas = crate::telas::colecao::desenho::COLUNAS.map(|c| c.0.to_owned()).to_vec();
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

/// Nas Configurações, a explicação comprida fica inteira com o mouse em cima. Ao descer para a linha seguinte, a que se
/// abriu não pode encolher: levaria embora o que a pessoa ia clicar.
pub(super) fn linha_de_config(b: &mut Bancada) -> Result<Option<String>, String> {
    b.ir(Tela::Config);
    let mut antes = Secao::default();
    b.com_casca(|me, _, _| antes = me.config.secao);
    let mut visto = Ok(0);
    for s in Secao::TODAS {
        trocar_secao(b, s);
        visto = linhas_que_abrem(b, s);
        if !matches!(visto, Ok(0)) {
            break;
        }
    }
    trocar_secao(b, antes);
    if visto? == 0 {
        return Err("nenhuma linha se abriu com o mouse: o fluxo não conferiu nada".into());
    }
    Ok(None)
}

fn trocar_secao(b: &mut Bancada, s: Secao) {
    b.com_casca(|me, w, cx| {
        me.executar_config(&AcaoConfig::Secao(s), w, cx);
        cx.notify();
    });
    b.quadros(4);
}

/// Quantas linhas à vista em `s` se abriram com o mouse, com a seguinte parada no lugar quando ele desce para ela.
fn linhas_que_abrem(b: &mut Bancada, s: Secao) -> Result<usize, String> {
    let linhas: Vec<Elemento> = b
        .arvore()
        .elementos
        .iter()
        .filter(|e| e.nome.contains("cfg_conteudo.") && e.area[3] >= 50.0 && e.visivel[3] >= e.area[3] - 0.5)
        .cloned()
        .collect();
    let area = |b: &mut Bancada, nome: &str| b.arvore().elementos.iter().find(|e| e.nome == nome).cloned();
    let mut n = 0;
    for l in &linhas {
        let Some(l) = area(b, &l.nome) else { continue };
        mover(b, centro(&l), None);
        b.quadros(3);
        let Some(aberta) = area(b, &l.nome) else { continue };
        if aberta.area[3] < l.area[3] + 4.0 {
            continue;
        }
        let fim = aberta.area[1] + aberta.area[3];
        let Some(seguinte) = b
            .arvore()
            .elementos
            .iter()
            .filter(|e| linhas.iter().any(|x| x.nome == e.nome) && e.area[1] >= fim - 0.5 && e.visivel[3] > 20.0)
            .min_by(|a, b| a.area[1].total_cmp(&b.area[1]))
            .cloned()
        else {
            continue;
        };
        mover(b, centro(&seguinte), None);
        b.quadros(3);
        let y = area(b, &seguinte.nome).map_or(f32::NAN, |e| e.area[1]);
        if (y - seguinte.area[1]).abs() > 0.5 || y.is_nan() {
            return Err(format!(
                "em {s:?}, ao sair de “{}”, “{}” foi de {} para {y}",
                l.nome, seguinte.nome, seguinte.area[1]
            ));
        }
        n += 1;
    }
    Ok(n)
}
