//! Os fluxos das verificações da biblioteca, no mundo falso: os plugins falsos do motor
//! (`engine::verificacoes::fontes::FontesFalsas`) respondem sem processo nem rede: um de qualidade que oferece
//! "FLAC 24/96", um de metadados com divergências e um de letras com sincronizada, simples e "instrumental".
//! Cada fluxo clica pela árvore, como a pessoa, e confere o resultado; no fim, o perfil volta como estava.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use engine::verificacoes::fontes::FontesFalsas;
use engine::verificacoes::{Faixa, Progresso, Tipo};

use super::Acao;
use super::fluxos::clicar_visivel;
use super::sem_janela::Bancada;
use crate::app::{self, Tela};
use crate::telas::verificacoes::AcaoVerif;

/// Liga os plugins falsos, roda a verificação `tipo` nestas faixas e abre a tela no filtro dela.
fn preparar(b: &mut Bancada, faixas: Vec<Faixa>, tipo: Tipo, filtro: usize) {
    // um diálogo ou menu que outro caso deixou aberto cobriria a tela
    b.ir(Tela::Verificacoes);
    // o Esc não fecha todos (um campo de texto dentro dele fica com a tecla): fecha como o "Cancelar"
    b.com_casca(|me, w, cx| {
        if me.dialogos.dialogo.is_some() {
            me.executar(&app::Acao::Lista(crate::telas::playlists::AcaoLista::Fechar), w, cx);
        }
    });
    b.com_casca(|me, w, cx| {
        me.motor.verificacoes_usar_fontes(Some(Arc::new(FontesFalsas)));
        let _ = std::fs::remove_file(me.motor.locais().dados.join("verificacoes.json"));
        me.motor.verificacoes_esquecer_feitas();
        me.motor.verificar_faixas(&faixas, &[tipo], &Progresso::default());
        me.verificacoes_reler();
        me.executar(&app::Acao::Ir(Tela::Verificacoes), w, cx);
        me.executar(&app::Acao::Verificacoes(AcaoVerif::Filtro(filtro)), w, cx);
    });
    b.quadros(8);
    descer(b);
}

/// Rola a tela até o fim: os resultados ficam abaixo do painel e da agenda (só o que está pintado entra na
/// árvore).
fn descer(b: &mut Bancada) {
    let _ = b.acao(&Acao::Rolar {
        alvo: "verif_rola".into(),
        dy: 4000.0,
    });
    b.quadros(4);
}

/// Desliga os falsos e apaga o que as verificações guardaram no perfil.
fn limpar(b: &mut Bancada, arquivos: Option<&Path>) {
    b.com_casca(|me, _, _| {
        me.motor.verificacoes_usar_fontes(None);
        let _ = std::fs::remove_file(me.motor.locais().dados.join("verificacoes.json"));
        me.motor.verificacoes_esquecer_feitas();
        me.verificacoes_ui.estado = None;
    });
    if let Some(d) = arquivos {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// Rola a tela até `alvo` aparecer (só o que está pintado tem texto na árvore).
fn ver(b: &mut Bancada, alvo: &str) -> Result<(), String> {
    let mut passo: f32 = 240.0;
    for _ in 0..24 {
        let arv = b.arvore();
        let e = arv.achar(alvo)?.clone();
        let alto = arv.achar("verif_rola")?.visivel[1];
        if e.visivel[2] > 0.0 && e.visivel[3] > 0.0 {
            return Ok(());
        }
        // passou por cima dele (janela baixa): volta com a metade do passo
        if (e.area[1] < alto) != (passo < 0.0) {
            passo *= -0.5;
        }
        b.acao(&Acao::Rolar {
            alvo: "verif_rola".into(),
            dy: passo,
        })?;
        b.quadros(3);
    }
    Err(format!("“{alvo}” não apareceu rolando"))
}

/// Clica em `alvo` depois de trazê-lo à vista; se algo está por cima, diz o quê.
fn clicar(b: &mut Bancada, alvo: &str) -> Result<(), String> {
    ver(b, alvo)?;
    // um diálogo de outra parte do app (aberto por um caso anterior) fecha com Esc, como a pessoa faria
    for _ in 0..3 {
        if !b.arvore().achar(alvo)?.coberto {
            break;
        }
        let _ = b.acao(&Acao::Teclas {
            teclas: "escape".into(),
        });
        b.quadros(4);
        ver(b, alvo)?;
    }
    let arv = b.arvore();
    let e = arv.achar(alvo)?.clone();
    if e.coberto {
        let (cx, cy) = (e.visivel[0] + e.visivel[2] / 2.0, e.visivel[1] + e.visivel[3] / 2.0);
        let por_cima: Vec<String> = arv
            .elementos
            .iter()
            .filter(|o| o.papel != "texto" && !e.nome.starts_with(&o.nome) && !o.nome.starts_with(&e.nome))
            .filter(|o| {
                let a = o.visivel;
                cx >= a[0] && cx <= a[0] + a[2] && cy >= a[1] && cy <= a[1] + a[3]
            })
            .map(|o| o.nome.clone())
            .collect();
        let textos: Vec<String> = arv
            .elementos
            .iter()
            .filter(|o| por_cima.iter().any(|p| o.nome.starts_with(p.as_str())) && !o.texto.is_empty())
            .map(|o| o.texto.clone())
            .take(6)
            .collect();
        return Err(format!("“{}” está coberto por {por_cima:?} {textos:?}", e.nome));
    }
    clicar_visivel(b, alvo).map(|_| ())
}

fn texto_da_tela(b: &mut Bancada) -> String {
    let t = texto_da_tela_tudo(b);
    // o começo é o topo e a barra lateral; o que interessa vem depois
    let n = t.chars().count();
    t.chars().skip(n.saturating_sub(900)).collect()
}

pub(super) fn texto_da_tela_tudo(b: &mut Bancada) -> String {
    b.arvore()
        .elementos
        .iter()
        .map(|e| e.texto.clone())
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Versões melhores: a primeira faixa da coleção ganha a oferta "FLAC 24/96" do plugin falso; o cartão mostra
/// antes → depois; "Trocar" com a esteira desligada diz por quê e o resultado continua lá.
pub fn versoes(b: &mut Bancada) -> Result<Option<String>, String> {
    let mut faixas = Vec::new();
    b.com_casca(|me, _, _| {
        if let Some(c) = me.colecao.as_ref() {
            faixas = c
                .faixas
                .iter()
                .filter(|f| !f.titulo.trim().is_empty() && !f.artistas.is_empty())
                .filter(|f| !(f.bits >= 24 && f.taxa >= 96_000))
                .take(3)
                .map(Faixa::da_colecao)
                .collect();
        }
    });
    if faixas.is_empty() {
        return Ok(Some("sem faixas com título e artista (cenário sem biblioteca)".into()));
    }
    preparar(b, faixas, Tipo::Versoes, 1);
    let r = (|| {
        let tela = texto_da_tela(b);
        if !tela.contains("FLAC 24/96") {
            return Err(format!(
                "o cartão devia mostrar a versão FLAC 24/96; a tela tem: {tela}"
            ));
        }
        b.arvore().achar("verif_trocar-0")?;
        clicar(b, "verif_trocar-0")?;
        b.quadros(10);
        let mut ficou = false;
        b.com_casca(|me, _, _| {
            ficou = me
                .verificacoes_ui
                .estado
                .as_ref()
                .is_some_and(|e| e.pendentes.iter().any(|x| x.tipo() == Tipo::Versoes));
        });
        if !ficou {
            return Err("com a esteira desligada, a troca não acontece e o resultado devia continuar".into());
        }
        // ignorar some com o primeiro
        clicar(b, "verif_ign-0")?;
        b.quadros(4);
        Ok(None)
    })();
    limpar(b, None);
    r
}

/// Um WAV curto de verdade (o editor grava nele).
pub(super) fn wav(c: &Path) -> std::io::Result<()> {
    let dados = 4410u32 * 4;
    let mut v = Vec::new();
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + dados).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&44_100u32.to_le_bytes());
    v.extend_from_slice(&(44_100u32 * 4).to_le_bytes());
    v.extend_from_slice(&4u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&dados.to_le_bytes());
    v.resize(v.len() + dados as usize, 0);
    std::fs::create_dir_all(c.parent().unwrap_or(Path::new(".")))?;
    std::fs::write(c, v)
}

/// Dados e metadados: um arquivo de verdade no perfil, com o título em minúsculas; o plugin falso diverge no
/// título, no ano e no gênero. "Aceitar" só no título grava o título e deixa os outros dois pendentes.
pub fn dados(b: &mut Bancada) -> Result<Option<String>, String> {
    use core_pipeline::metadados::editor::{self, Campo, Edicao};
    let mut pasta = PathBuf::new();
    b.com_casca(|me, _, _| pasta = me.motor.locais().dados.join("bancada-verificacoes"));
    let arquivo = pasta.join("01 primeira.wav");
    let _ = std::fs::remove_dir_all(&pasta);
    wav(&arquivo).map_err(|e| e.to_string())?;
    let mut ed = Edicao::default();
    ed.campos.insert(Campo::Titulo, "primeira".into());
    ed.campos.insert(Campo::Artista, "Artista da Bancada".into());
    ed.campos.insert(Campo::Data, "2000".into());
    editor::aplicar(&arquivo, &ed)?;
    let f = Faixa {
        caminho: arquivo.to_string_lossy().into_owned(),
        titulo: "primeira".into(),
        artista: "Artista da Bancada".into(),
        ano: 2000,
        numero: 1,
        formato: "wav".into(),
        ..Default::default()
    };
    preparar(b, vec![f], Tipo::Metadados, 2);
    let r = (|| {
        let mut n_pend = 0;
        b.com_casca(|me, _, _| n_pend = me.verificacoes_ui.estado.as_ref().map_or(0, |e| e.pendentes.len()));
        if n_pend == 0 {
            return Err("o plugin falso de metadados devia ter achado divergências".into());
        }
        // o que o cartão mostra vem destas diferenças; cada uma tem o seu "Aceitar" na tela
        let mut sugeridos = Vec::new();
        b.com_casca(|me, _, _| {
            if let Some(engine::verificacoes::Achado::Dados { diferencas, .. }) = me
                .verificacoes_ui
                .estado
                .as_ref()
                .and_then(|e| e.pendentes.first())
                .map(|x| &x.achado)
            {
                sugeridos = diferencas.iter().map(|d| d.sugerido.clone()).collect();
            }
        });
        if sugeridos != ["Primeira", "2001", "Rock"] {
            return Err(format!(
                "as diferenças deviam ser título, ano e gênero; são {sugeridos:?}"
            ));
        }
        for k in 0..3 {
            b.arvore().achar(&format!("verif_campo-{k}"))?;
        }
        // o primeiro "Aceitar" é o do título
        clicar(b, "verif_campo-0")?;
        b.quadros(12);
        let t = editor::ler(&arquivo);
        if t.get(&Campo::Titulo).map(String::as_str) != Some("Primeira") {
            return Err(format!(
                "aceitar o título devia gravá-lo no arquivo; ficou {:?}",
                t.get(&Campo::Titulo)
            ));
        }
        if t.get(&Campo::Data).map(String::as_str) != Some("2000") {
            return Err("o ano não foi aceito e não devia mudar".into());
        }
        let mut restam = 0;
        b.com_casca(|me, _, _| {
            restam = me
                .verificacoes_ui
                .estado
                .as_ref()
                .and_then(|e| e.pendentes.first())
                .map_or(0, |x| match &x.achado {
                    engine::verificacoes::Achado::Dados { diferencas, .. } => diferencas.len(),
                    _ => 0,
                });
        });
        if restam != 2 {
            return Err(format!("deviam sobrar 2 campos pendentes, sobraram {restam}"));
        }
        // nunca mais sugerir: some da lista
        clicar(b, "verif_nunca-0")?;
        b.quadros(4);
        Ok(None)
    })();
    limpar(b, Some(&pasta));
    r
}

/// Letras: três faixas sem letra; o plugin falso responde simples, "instrumental" e sincronizada. A
/// instrumental fica ok (não é "falta letra"); "É instrumental" à mão tira a simples da lista; "Guardar" guarda
/// a sincronizada no banco.
pub fn letras(b: &mut Bancada) -> Result<Option<String>, String> {
    let mut base = PathBuf::new();
    b.com_casca(|me, _, _| base = me.motor.locais().dados.join("bancada-letras"));
    let faixas: Vec<Faixa> = (1..=3)
        .map(|n| Faixa {
            caminho: base.join(format!("0{n} faixa.flac")).to_string_lossy().into_owned(),
            titulo: format!("Faixa {n}"),
            artista: "Artista da Bancada".into(),
            numero: n,
            formato: "flac".into(),
            ..Default::default()
        })
        .collect();
    preparar(b, faixas.clone(), Tipo::Letras, 3);
    let r = (|| {
        let mut n_pend = 0;
        let mut instr = 0;
        b.com_casca(|me, _, _| {
            if let Some(e) = &me.verificacoes_ui.estado {
                n_pend = e.pendentes.iter().filter(|x| x.tipo() == Tipo::Letras).count();
                instr = e.resumo.as_ref().map_or(0, |r| r.instrumentais);
            }
        });
        if n_pend != 2 || instr != 1 {
            return Err(format!(
                "esperava 2 letras para revisar e 1 instrumental ok; achei {n_pend} e {instr}"
            ));
        }
        // o cartão diz "Sincronizada" (na língua da tela) e tem "Guardar" e "É instrumental"
        for nome in ["verif_letra-0", "verif_instr-0", "verif_letra-1"] {
            ver(b, nome)?;
        }
        let tela = texto_da_tela_tudo(b);
        if !tela.contains(&*i18n::tr!("Sincronizada")) {
            return Err(format!(
                "o cartão devia dizer que a letra achada é sincronizada; a tela tem: {tela}"
            ));
        }
        // a simples (faixa 1): marcar à mão como instrumental. As faixas são conferidas ao mesmo tempo, então ela pode
        // ter chegado antes ou depois da sincronizada
        let mut simples = None;
        b.com_casca(|me, _, _| {
            simples = me
                .verificacoes_ui
                .estado
                .as_ref()
                .and_then(|e| e.pendentes.iter().position(|x| x.caminho == faixas[0].caminho));
        });
        let simples = simples.ok_or("a faixa de letra simples devia estar na lista")?;
        let pendentes = |b: &mut Bancada| {
            let mut n = 0;
            b.com_casca(|me, _, _| n = me.verificacoes_ui.estado.as_ref().map_or(0, |e| e.pendentes.len()));
            n
        };
        let havia = pendentes(b);
        clicar(b, &format!("verif_instr-{simples}"))?;
        // ela sai da lista em segundo plano; até lá os cartões ainda têm os números de antes
        let ate = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while pendentes(b) == havia {
            if std::time::Instant::now() > ate {
                return Err("a marcada como instrumental não saiu da lista".into());
            }
            b.quadros(2);
        }
        b.quadros(4);
        // sobra a sincronizada: guardar
        clicar(b, "verif_letra-0")?;
        let mut guardada = false;
        let mut sobrou = usize::MAX;
        let caminho3 = faixas[2].caminho.clone();
        // guardar é em segundo plano: com o PC ocupado leva mais que uns quadros
        let ate = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while std::time::Instant::now() < ate {
            b.quadros(4);
            b.com_casca(|me, _, _| {
                guardada = me
                    .motor
                    .letra_online(&caminho3)
                    .is_some_and(|g| g.sincronizada.is_some());
                sobrou = me.verificacoes_ui.estado.as_ref().map_or(0, |e| e.pendentes.len());
            });
            if guardada && sobrou == 0 {
                break;
            }
        }
        descer(b);
        if !guardada {
            let mut como = String::new();
            b.com_casca(|me, _, _| {
                como = format!(
                    "sobraram {sobrou}, letra no banco: {:?}, aviso: {:?}",
                    me.motor
                        .letra_online(&caminho3)
                        .map(|g| (g.instrumental, g.simples.is_some())),
                    me.aviso.as_ref().map(|a| (&a.texto, &a.detalhe))
                );
            });
            return Err(format!(
                "\"Guardar\" devia guardar a letra sincronizada no banco ({como})"
            ));
        }
        if sobrou != 0 {
            return Err(format!("a lista devia ficar vazia; ficaram {sobrou}"));
        }
        let mut marcada = false;
        b.com_casca(|me, _, _| {
            marcada = me
                .verificacoes_ui
                .estado
                .as_ref()
                .is_some_and(|e| e.instrumentais.contains(&faixas[0].caminho));
        });
        if !marcada {
            return Err("a faixa marcada à mão devia ficar instrumental".into());
        }
        b.arvore().achar("verif_desinstr-0")?;
        Ok(None)
    })();
    // desfaz as marcas no banco
    b.com_casca(|me, _, _| {
        for f in &faixas {
            me.motor.verificacao_instrumental(&f.caminho, false);
        }
    });
    let _ = b.acao(&Acao::Teclas {
        teclas: "escape".into(),
    });
    limpar(b, Some(&base));
    r
}
