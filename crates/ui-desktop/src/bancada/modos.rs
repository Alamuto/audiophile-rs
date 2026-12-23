//! Os modos da bancada sem janela: varrer (cada caso, com exploração), aleatório (sequência com semente) e
//! roteiro (passos dados).

use serde_json::json;

use super::mundo::Sorteio;
use super::sem_janela::{Bancada, CASO, Pedido, escrever, linha};
use super::{Acao, Problema};
use crate::app::Tela;

pub(super) fn varrer(b: &mut Bancada, p: &Pedido) {
    for (i, caso) in super::casos().into_iter().enumerate() {
        if i < p.desde || !p.filtro.split('|').any(|f| caso.contains(f)) || i % p.fatias.max(1) != p.fatia {
            continue;
        }
        *CASO.lock().unwrap_or_else(|p| p.into_inner()) = format!("{i}:{caso}");
        let preparar = |b: &mut Bancada| {
            b.ir(Tela::Inicio);
            if let Some(t) = caso.strip_prefix("tela:") {
                if let Some(t) = Tela::de_chave(t) {
                    b.ir(t);
                }
            } else if let Some(k) = caso.strip_prefix("abrir:") {
                b.abrir(k);
            }
        };
        // um fluxo com conferência: os cliques dele e a resposta "abriu o que devia?"
        if let Some(k) = caso.strip_prefix("fluxo:") {
            b.ir(Tela::Inicio);
            b.quadros_ms.clear();
            let r = super::fluxos::rodar(b, k);
            b.quadros(2);
            let arv = b.arvore();
            let extra = match r {
                Ok(None) => json!({"n": i}),
                Ok(Some(pulou)) => json!({"n": i, "pulou": pulou}),
                Err(e) => json!({"n": i, "falhou": e}),
            };
            linha(b, p, &caso, extra, &arv);
            continue;
        }
        preparar(b);
        b.quadros_ms.clear();
        b.quadros(p.quadros);
        // relógio acelerado (temporizadores, sessões, pedidos da esteira)
        b.saltar(p.relogio_s);
        b.quadros(2);
        let arv = b.arvore();
        linha(b, p, &caso, json!({"n": i}), &arv);
        if p.explorar == 0 {
            continue;
        }
        // explora: clica em elementos espalhados pela tela, um de cada vez, voltando ao estado do caso
        let alvos: Vec<String> = {
            let v: Vec<&super::Elemento> = arv
                .acionaveis()
                .filter(|e| e.acoes.iter().any(|a| a == "clicar"))
                .collect();
            let passo = (v.len() / p.explorar.max(1)).max(1);
            v.iter()
                .step_by(passo)
                .take(p.explorar)
                .map(|e| format!("#{}", e.n))
                .collect()
        };
        for alvo in alvos {
            preparar(b);
            b.quadros(2);
            let antes = b.arvore();
            let Ok(e) = antes.achar(&alvo) else { continue };
            let nome = if e.nome.is_empty() {
                alvo.clone()
            } else {
                e.nome.clone()
            };
            let texto = e.texto.clone();
            *CASO.lock().unwrap_or_else(|p| p.into_inner()) = format!("{i}:{caso} > {nome}");
            b.quadros_ms.clear();
            let r = b.acao(&Acao::Clicar {
                alvo: alvo.clone(),
                duplo: false,
            });
            b.quadros(p.quadros.min(4));
            let depois = b.arvore();
            let novos: Vec<Problema> = depois
                .problemas
                .iter()
                .filter(|x| !antes.problemas.contains(x))
                .cloned()
                .collect();
            let mut d = depois.clone();
            d.problemas = novos;
            linha(
                b,
                p,
                &format!("{caso} > clicar {nome}"),
                json!({"n": i, "clicou": nome, "texto": texto, "falhou": r.err()}),
                &d,
            );
        }
    }
}

pub(super) fn aleatorio(b: &mut Bancada, p: &Pedido) {
    let mut s = Sorteio::new(p.cenario.semente);
    const TECLAS: &[&str] = &[
        "escape",
        "enter",
        "tab",
        "down",
        "up",
        "left",
        "right",
        "space",
        "ctrl-k",
        "ctrl-1",
        "ctrl-2",
        "ctrl-3",
        "ctrl-4",
        "ctrl-5",
        "ctrl-6",
        "ctrl-7",
        "ctrl-8",
        "ctrl-9",
        "ctrl-0",
        "ctrl-f",
        "ctrl-z",
        "backspace",
        "pageup",
        "pagedown",
        "home",
        "end",
        "ctrl-w",
        "ctrl-t",
    ];
    let digitos = [
        "rock",
        "Ǹ̷o̵",
        "東京事変",
        "🔥🔥",
        "'; DROP TABLE faixas; --",
        "a\\b/c:d*e?",
    ];
    b.quadros_ms.clear();
    for passo in 0..p.passos {
        let arv = b.arvore();
        let el: Vec<&super::Elemento> = arv.acionaveis().collect();
        let r = s.ate(100);
        let acao = if r < 62 && !el.is_empty() {
            let e = s.de(&el);
            Acao::Clicar {
                alvo: format!("#{}", e.n),
                duplo: s.chance(50),
            }
        } else if r < 70 {
            let rol: Vec<_> = el.iter().filter(|e| e.acoes.iter().any(|a| a == "rolar")).collect();
            match rol.is_empty() {
                true => Acao::Teclas {
                    teclas: "pagedown".into(),
                },
                false => Acao::Rolar {
                    alvo: format!("#{}", s.de(&rol).n),
                    dy: (s.ate(4000) as f32) - 1000.0,
                },
            }
        } else if r < 75 {
            Acao::Digitar {
                alvo: None,
                texto: s.de(&digitos).to_string(),
            }
        } else if r < 79 && !el.is_empty() {
            Acao::ClicarDireito {
                alvo: format!("#{}", s.de(&el).n),
            }
        } else if r < 81 && !el.is_empty() {
            Acao::Arrastar {
                alvo: format!("#{}", s.de(&el).n),
                ate: None,
                dx: s.ate(400) as f32 - 200.0,
                dy: s.ate(400) as f32 - 200.0,
            }
        } else {
            Acao::Teclas {
                teclas: s.de(TECLAS).to_string(),
            }
        };
        // o nome interno do alvo, para o relatório ser legível
        let nome = acao
            .alvo()
            .and_then(|a| arv.achar(a).ok())
            .map(|e| (e.nome.clone(), e.texto.clone()));
        *CASO.lock().unwrap_or_else(|p| p.into_inner()) = format!("passo {passo}: {acao:?}");
        // cada passo fica no relatório: com a semente, é o roteiro para repetir o que quebrou
        escrever(json!({"cenario": p.cenario.nome, "passo": passo, "acao": acao, "alvo": nome}));
        let r = b.acao(&acao);
        if s.chance(30) {
            // relógio acelerado de vez em quando
            b.saltar(1 + s.ate(p.relogio_s.max(1) as usize) as u64);
        }
        b.quadro();
        if passo % 20 == 19 || passo + 1 == p.passos {
            let arv = b.arvore();
            linha(
                b,
                p,
                &format!("aleatorio {}", passo + 1),
                json!({"passo": passo + 1, "semente": p.cenario.semente, "ultima": format!("{acao:?}"),
                       "alvo": nome, "falhou": r.err()}),
                &arv,
            );
        }
    }
}

pub(super) fn roteiro(b: &mut Bancada, p: &Pedido) {
    for (i, a) in p.roteiro.iter().enumerate() {
        *CASO.lock().unwrap_or_else(|p| p.into_inner()) = format!("roteiro {i}: {a:?}");
        let r = b.acao(a);
        b.quadros(p.quadros);
        let arv = b.arvore();
        linha(
            b,
            p,
            &format!("roteiro {i}"),
            json!({"acao": a, "falhou": r.err()}),
            &arv,
        );
    }
}
