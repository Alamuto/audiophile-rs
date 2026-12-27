//! A letra palavra por palavra em Tocando: o tempo das palavras entra na letra por linha sem mexer nela, a linha comprida
//! quebra, árabe, hebraico e japonês sem espaços aparecem, clicar numa linha vai até ela, avançar, voltar e pausar não
//! deixam a pintura fora do lugar, e "Voltar a letra ao tempo por linha" desfaz. A letra é inventada.

use std::path::{Path, PathBuf};

use core_audio::fila::Item;
use core_audio::player::Estado;
use core_meta::letra_palavras;
use core_meta::letras::{Letra, interpretar, linha_em, palavras_da_linha};
use core_store::servicos::{EstadoPalavras, PalavrasGuardadas};

use super::fluxos::clicar_visivel;
use super::fluxos_trecho::{ate, tom};
use super::sem_janela::Bancada;
use crate::app::{Acao, Tela};
use crate::telas::tocando::Painel;

const LRC: &str = "[00:01.00]a lontra azul conta caracóis\n\
    [00:06.00]e se a chaleira cantar mais alto que o telhado de vidro eu guardo as nuvens todas dentro da gaveta da cozinha até quinta\n\
    [00:14.00]قطة زرقاء تعد النجوم\n\
    [00:20.00]חתול כחול סופר עננים\n\
    [00:26.00]青いカワウソが雲を数える\n\
    [00:32.00]fim da lontra\n";

pub fn palavras(b: &mut Bancada) -> Result<Option<String>, String> {
    com_pasta(b, fazer)
}

/// O tipo e a origem da letra, ao lado das abas, aparecem inteiros em janela larga e estreita (até menor que a mínima: o
/// Windows encosta duas lado a lado), em toda origem.
pub fn rotulo(b: &mut Bancada) -> Result<Option<String>, String> {
    let (antes, mut lateral) = (b.tamanho(), None);
    // a lateral estreita: com a de sempre, numa janela menor que a mínima não sobra painel
    b.com_casca(|me, _, _| lateral = me.lateral.largura.replace(200.0));
    let r = com_pasta(b, fazer_rotulo);
    b.com_casca(|me, _, _| me.lateral.largura = lateral);
    b.redimensionar(antes);
    r
}

fn com_pasta(
    b: &mut Bancada,
    fazer: impl FnOnce(&mut Bancada, &Path) -> Result<(), String>,
) -> Result<Option<String>, String> {
    let (mut pasta, mut baixar) = (PathBuf::new(), false);
    b.com_casca(|me, _, _| {
        pasta = me.motor.locais().dados.join("bancada-letra");
        // nada de perguntar ao LRCLIB por música inventada
        baixar = me.motor.config().servicos.baixar_letras;
        let _ = me.motor.mudar_config(|c| c.servicos.baixar_letras = false);
    });
    let _ = std::fs::remove_dir_all(&pasta);
    let r = fazer(b, &pasta);
    b.com_casca(|me, _, _| {
        me.player.limpar_fila();
        me.aviso = None;
        let _ = me.motor.mudar_config(|c| c.servicos.baixar_letras = baixar);
    });
    b.ir(Tela::Inicio);
    let _ = std::fs::remove_dir_all(&pasta);
    r.map(|()| None)
}

/// O tempo das palavras como o LRCLIB daria: um pedaço a cada 300 ms (o japonês, letra por letra).
fn com_palavras(lrc: &str) -> String {
    let Some(Letra::Sincronizada(linhas)) = interpretar(lrc) else {
        return String::new();
    };
    let mut com = linhas.clone();
    for l in &mut com {
        let pedacos: Vec<String> = if l.texto.contains(' ') {
            l.texto.split_inclusive(' ').map(str::to_owned).collect()
        } else {
            l.texto.chars().map(String::from).collect()
        };
        l.palavras = pedacos
            .into_iter()
            .enumerate()
            .map(|(n, texto)| core_meta::letras::Palavra {
                inicio_ms: l.inicio_ms + n as u64 * 300,
                texto,
            })
            .collect();
    }
    letra_palavras::escrever(&linhas, &com)
}

fn fazer_rotulo(b: &mut Bancada, pasta: &Path) -> Result<(), String> {
    use core_meta::letras::Origem;
    abrir(b, pasta)?;
    b.com_casca(|me, _, _| me.player.pausar());
    ate(b, "a pausa", |me| me.player.instantaneo().estado == Estado::Pausado)?;
    let por_linha = interpretar(LRC).ok_or("a letra inventada não se leu")?;
    let mut por_palavra = por_linha.clone();
    letra_palavras::aplicar_na_letra(&mut por_palavra, &com_palavras(LRC));
    let sem_tempo = Letra::Simples(vec!["a lontra azul".into()]);
    let da_janela = b.tamanho();
    let mut ruins = Vec::new();
    for tamanho in [
        da_janela,
        gpui_kit::size(gpui_kit::px(960.0), gpui_kit::px(600.0)),
        gpui_kit::size(gpui_kit::px(760.0), gpui_kit::px(700.0)),
    ] {
        b.redimensionar(tamanho);
        for origem in [Origem::ArquivoLrc, Origem::Tags, Origem::Lrclib] {
            for (tipo, letra) in [
                (i18n::tr!("palavra por palavra"), &por_palavra),
                (i18n::tr!("sincronizada"), &por_linha),
                (i18n::tr!("sem tempos"), &sem_tempo),
            ] {
                b.com_casca(|me, _, _| {
                    if let Some(l) = &mut me.letra.atual {
                        l.1 = Some(std::rc::Rc::new((letra.clone(), origem)));
                    }
                });
                b.quadros(2);
                let dito = format!("{tipo} · {}", origem.nome());
                if let Err(e) = conferir_rotulo(b, &dito) {
                    ruins.push(format!("{tamanho:?} “{dito}”: {e}"));
                }
            }
        }
    }
    match ruins.len() {
        0 => Ok(()),
        n => Err(format!("{n} rótulos ruins: {}", ruins[..n.min(4)].join("; "))),
    }
}

/// Ao lado das abas ele cabe inteiro; se não, desce, e só aí pode ganhar reticências (a dica diz tudo).
fn conferir_rotulo(b: &mut Bancada, dito: &str) -> Result<(), String> {
    let aba = b.arvore().achar("painel-0")?.area;
    let t = b
        .textos()
        .into_iter()
        .find(|t| {
            let comeco = t.texto.strip_suffix('…');
            t.texto == dito || comeco.is_some_and(|c| c.chars().count() > 3 && dito.starts_with(c.trim_end()))
        })
        .ok_or("não está na tela")?;
    let (l, v) = (t.limites, t.visivel);
    if f32::from(l.size.width - v.size.width) > 1.0 || f32::from(l.size.height - v.size.height) > 1.0 {
        return Err(format!("cortado: só {v:?} de {l:?} à vista"));
    }
    if t.texto != dito && f32::from(l.origin.y) < aba[1] + aba[3] {
        return Err(format!("encurtado (“{}”) ao lado das abas, sem descer", t.texto));
    }
    Ok(())
}

/// Toca um tom com o `.lrc` inventado ao lado e mostra a letra em Tocando.
fn abrir(b: &mut Bancada, pasta: &Path) -> Result<PathBuf, String> {
    let faixa = pasta.join("lontra.wav");
    tom(&faixa, 60)?;
    std::fs::write(faixa.with_extension("lrc"), LRC).map_err(|e| e.to_string())?;
    b.com_casca(|me, _, _| me.player.tocar_fila(vec![Item::arquivo(&faixa)], 0));
    b.ir(Tela::Tocando);
    b.com_casca(|me, w, cx| {
        if me.tocando.painel != Painel::Letra {
            me.executar(&Acao::Painel(Painel::Letra), w, cx);
        }
    });
    ate(b, "a letra por linha na tela", |me| rica(me) == Some(false))?;
    Ok(faixa)
}

fn rica(me: &crate::app::Casca) -> Option<bool> {
    Some(me.letra.atual.as_ref()?.1.as_ref()?.0.rica())
}

fn fazer(b: &mut Bancada, pasta: &Path) -> Result<(), String> {
    let faixa = abrir(b, pasta)?;
    let nome = faixa.to_string_lossy().into_owned();

    // achadas: a letra que está na tela passa a acender por palavra, e o `.lrc` da pessoa fica igual
    let guardado = com_palavras(LRC);
    b.com_casca(|me, _, cx| {
        let p = PalavrasGuardadas {
            palavras: guardado,
            estado: EstadoPalavras::Tem,
            quando: 1,
        };
        let _ = me.motor.com_banco(|x| x.gravar_palavras(&nome, &p));
        me.letra.atual = None;
        me.carregar_letra(cx);
    });
    ate(b, "a letra por palavra", |me| rica(me) == Some(true))?;
    let dito = i18n::tr!("palavra por palavra").to_string();
    if !super::fluxos_verif::texto_da_tela_tudo(b).contains(&dito) {
        return Err(format!("a tela devia dizer “{dito}”"));
    }

    // clicar numa linha vai até ela, para a frente e para trás; a pintura segue
    for (i, s) in [(1usize, 6.0f64), (2, 14.0), (3, 20.0), (4, 26.0), (1, 6.0), (0, 1.0)] {
        clicar_visivel(b, &format!("linha-{i}"))?;
        ate(b, "a posição da linha clicada", |me| {
            // a da pintura: ela chega à do player no aviso seguinte dele
            let p = me.posicao_agora();
            (s - 0.1..s + 3.0).contains(&p)
        })?;
        conferir_pintura(b, i)?;
        ate_a_vista(b, i, false)?;
    }
    // o clique na barra de tempo vale na hora (a letra e o relógio não voltam até o motor responder) e fica no registro
    let marca = super::ultima_marca();
    clicar_visivel(b, "busca")?;
    let mut em = 0.0;
    b.com_casca(|me, _, _| em = me.posicao_agora());
    if !(28.0..34.0).contains(&em) {
        return Err(format!("o clique no meio da barra devia ir a 30 s, está em {em:.1}"));
    }
    let r = engine::trilha::texto();
    if !r
        .lines()
        .rev()
        .take_while(|l| !l.contains(&format!("bancada.marca n={marca} ")))
        .any(|l| l.contains("BuscarPara"))
    {
        return Err("o pulo pela barra não ficou no registro".into());
    }
    clicar_visivel(b, "linha-0")?;
    ate(b, "de volta à primeira linha", |me| me.posicao_agora() < 5.0)?;

    let arv = b.arvore();
    let (curta, comprida) = (arv.achar("linha-0")?.area, arv.achar("linha-1")?.area);
    // numa janela larguíssima (4K) ela cabe inteira numa linha só, e o corte é do olhar geral da bancada
    if comprida[2] < 1800.0 && comprida[3] < curta[3] * 1.5 {
        return Err(format!(
            "a linha comprida devia quebrar: {comprida:?}, a curta {curta:?}"
        ));
    }

    // pausada no meio de uma linha: fica onde está, e pular pausada acerta a linha
    b.com_casca(|me, _, _| me.player.pausar());
    ate(b, "a pausa", |me| me.player.instantaneo().estado == Estado::Pausado)?;
    for (s, i, acesas) in [(7.0, 1, 4), (13.5, 1, 24), (26.65, 4, 3), (1.0, 0, 1)] {
        b.com_casca(|me, w, cx| me.executar(&Acao::BuscarPara(s), w, cx));
        // quem pula é a linha do som: com a máquina cheia, demora mais que uns quadros
        ate(b, "a posição pulada na pausa", |me| {
            (me.posicao_agora() - s).abs() < 0.1
        })?;
        conferir_pintura(b, i)?;
        let mut n = 0;
        b.com_casca(|me, _, _| n = cantadas(me, i));
        if n != acesas {
            return Err(format!(
                "em {s} s esperava {acesas} palavras acesas na linha {i}, achei {n}"
            ));
        }
        // cantada até o fim, é o fim da linha que tem de estar à vista
        ate_a_vista(b, i, s == 13.5)?;
    }

    // desfazer
    b.com_casca(|me, w, cx| me.executar(&Acao::LetraPorLinha(vec![nome.clone()]), w, cx));
    ate(b, "de volta ao tempo por linha", |me| rica(me) == Some(false))?;
    if std::fs::read_to_string(faixa.with_extension("lrc")).ok().as_deref() != Some(LRC) {
        return Err("o `.lrc` da pessoa mudou".into());
    }
    Ok(())
}

/// Quantas palavras da linha `i` a tela pinta como cantadas agora.
fn cantadas(me: &crate::app::Casca, i: usize) -> usize {
    let ms = (me.posicao_agora() * 1000.0) as u64;
    match me.letra.atual.as_ref().and_then(|l| l.1.as_ref()).map(|l| &l.0) {
        Some(Letra::Sincronizada(v)) => palavras_da_linha(v, i).iter().filter(|p| p.1 <= ms).count(),
        _ => 0,
    }
}

/// A linha acesa é a `i`, com alguma palavra já cantada.
fn conferir_pintura(b: &mut Bancada, i: usize) -> Result<(), String> {
    let mut agora = (None, 0);
    b.com_casca(|me, _, _| {
        let ms = (me.posicao_agora() * 1000.0) as u64;
        if let Some(Letra::Sincronizada(v)) = me.letra.atual.as_ref().and_then(|l| l.1.as_ref()).map(|l| &l.0) {
            agora = (linha_em(v, ms), cantadas(me, i));
        }
    });
    if agora.0 != Some(i) || agora.1 == 0 {
        return Err(format!("esperava a linha {i} acesa, está {agora:?}"));
    }
    Ok(())
}

/// A rolagem levou a linha para dentro do painel. A que não cabe nele (janela estreita, letra grande) mostra o começo
/// e, no `fim`, a última palavra.
fn ate_a_vista(b: &mut Bancada, i: usize, fim: bool) -> Result<(), String> {
    let t = std::time::Instant::now();
    loop {
        let e = b.arvore().achar(&format!("linha-{i}"))?.clone();
        let (a, v) = (e.area, e.visivel);
        // o começo pode já ter andado um pouco com as palavras: vale a primeira linha de texto quase inteira
        let ponta = if fim {
            v[1] + v[3] + 0.5 >= a[1] + a[3]
        } else {
            v[1] <= a[1] + 12.0
        };
        if v[3] > 0.0 && ponta {
            return Ok(());
        }
        if t.elapsed() > std::time::Duration::from_secs(5) {
            return Err(format!("a linha {i} não ficou à vista (fim: {fim}): {v:?} de {a:?}"));
        }
        b.quadro();
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
}
