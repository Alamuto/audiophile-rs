//! A rodada com plugins que demoram: o limite por plugin, a guarda do "só plugins" em cada linha, a memória (a
//! retomada e a invalidação), o plugin travado, o "espere", cancelar no meio e o estado gravado por várias mãos.
//! A velocidade é medida em chamadas e em simultâneas, não no relógio.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::fontes::Limites;
use super::medir::{Lentas, palco};
use super::*;

fn rapidas() -> Lentas {
    Lentas {
        divide: 10,
        ..Default::default()
    }
}

fn limites(por_plugin: usize, total: usize) -> Option<Limites> {
    Some(Limites {
        por_plugin,
        total,
        intervalo: Duration::ZERO,
        espera: Duration::from_millis(20),
        mesa: false,
        ..Limites::default()
    })
}

fn rodar(m: &Motor, faixas: &[Faixa]) -> Progresso {
    let p = Progresso::default();
    m.verificar_faixas(faixas, &Tipo::TODOS, &p);
    p
}

#[test]
fn paralelo_sem_passar_do_limite_de_cada_plugin_e_com_a_guarda_em_toda_linha() {
    let (_b, m, faixas) = palco("paralelo");
    let l = Arc::new(Lentas {
        limites: limites(2, 5),
        ..rapidas()
    });
    m.verificacoes_usar_fontes(Some(l.clone()));
    rodar(&m, &faixas);
    let c = m.verificacoes_contas().unwrap();
    let picos = l.pico.lock().unwrap().clone();
    assert!(
        picos.values().all(|n| *n <= 2),
        "um plugin passou de 2 juntas: {picos:?}"
    );
    assert!(c.pico_total <= 5, "passou do total: {}", c.pico_total);
    assert!(c.pico_total >= 3, "os plugins deviam andar juntos: {}", c.pico_total);
    assert!(
        picos.values().any(|n| *n == 2),
        "cada plugin pode ter 2 juntas: {picos:?}"
    );
    assert_eq!(
        l.sem_guarda.load(Ordering::Relaxed),
        0,
        "uma linha da rodada saiu da guarda do só plugins"
    );
    // a coletânea repete as procuras do primeiro álbum: a resposta é reaproveitada
    assert!(c.reaproveitadas > 0);
    assert!(c.chamadas < 24 * 6);
}

#[test]
fn retoma_de_onde_parou_e_a_memoria_vale_ate_algo_mudar() {
    let (_b, m, faixas) = palco("retomar");
    let l = Arc::new(Lentas {
        limites: limites(1, 6),
        ..rapidas()
    });
    m.verificacoes_usar_fontes(Some(l.clone()));
    // cancela no meio, já com alguma faixa pronta: com a máquina ocupada, 30 chamadas podem não acabar nenhuma
    let p = Progresso::default();
    std::thread::scope(|s| {
        s.spawn(|| {
            while l.chamadas.load(Ordering::Relaxed) < 30 || p.feitas.load(Ordering::Relaxed) == 0 {
                std::thread::sleep(Duration::from_millis(2));
            }
            p.cancelar.store(true, Ordering::Relaxed);
        });
        m.verificar_faixas(&faixas, &Tipo::TODOS, &p);
    });
    let antes = l.chamadas.swap(0, Ordering::Relaxed);
    // a segunda rodada só faz o que faltou
    let p = rodar(&m, &faixas);
    let segunda = l.chamadas.swap(0, Ordering::Relaxed);
    assert!(
        segunda > 0 && segunda + 10 < 24 * 6,
        "devia retomar: {antes} + {segunda}"
    );
    assert!(p.puladas.load(Ordering::Relaxed) > 0);
    // a terceira não pergunta nada
    rodar(&m, &faixas);
    assert_eq!(l.chamadas.swap(0, Ordering::Relaxed), 0);
    // o arquivo mudou: só ele volta (três tipos, dois plugins cada)
    let mut ed = core_pipeline::metadados::editor::Edicao::default();
    ed.campos
        .insert(core_pipeline::metadados::editor::Campo::Genero, "Jazz".into());
    std::thread::sleep(Duration::from_millis(20));
    core_pipeline::metadados::editor::aplicar(std::path::Path::new(&faixas[0].caminho), &ed).unwrap();
    rodar(&m, &faixas);
    assert_eq!(l.chamadas.swap(0, Ordering::Relaxed), 6);
    // "verificar tudo de novo"
    m.verificacoes_esquecer_feitas();
    rodar(&m, &faixas);
    assert!(l.chamadas.swap(0, Ordering::Relaxed) > 100);
}

#[test]
fn plugin_novo_ou_atualizado_pergunta_de_novo_e_a_memoria_envelhece() {
    let (_b, m, faixas) = palco("invalidar");
    m.verificacoes_usar_fontes(Some(Arc::new(Lentas {
        limites: limites(2, 6),
        ..rapidas()
    })));
    rodar(&m, &faixas);
    let l = Arc::new(Lentas {
        versao: "2".into(),
        limites: limites(2, 6),
        ..rapidas()
    });
    m.verificacoes_usar_fontes(Some(l.clone()));
    rodar(&m, &faixas);
    assert!(
        l.chamadas.load(Ordering::Relaxed) > 100,
        "a versão nova devia perguntar de novo"
    );
    // a idade
    let arq = m.locais().dados.join("verificacoes-feitas.jsonl");
    let mut mem = rodada::Memoria::abrir(arq);
    let c = &faixas[0].caminho;
    let sig = "aLetras@2,bLetras@2";
    assert!(mem.feita(Tipo::Letras, c, sig, agora()));
    assert!(!mem.feita(Tipo::Letras, c, sig, agora() + rodada::IDADE + 1));
    assert!(!mem.feita(Tipo::Letras, c, "aLetras@2", agora()), "um plugin a menos");
    mem.esquecer(Tipo::Letras, c);
    assert!(!mem.feita(Tipo::Letras, c, sig, agora()));
}

#[test]
fn plugin_travado_sai_da_rodada_e_o_erro_nao_conta_como_verificado() {
    let (_b, m, faixas) = palco("travado");
    let l = Arc::new(Lentas {
        quebrado: Some("aMetadados".into()),
        limites: limites(1, 6),
        ..rapidas()
    });
    m.verificacoes_usar_fontes(Some(l.clone()));
    let p = rodar(&m, &faixas);
    let r = p.resumo.lock().unwrap().clone().unwrap();
    assert_eq!(r.fora, vec!["aMetadados".to_owned()]);
    assert!(
        p.plugins
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.nome == "aMetadados" && e.fora)
    );
    // ele foi tentado poucas vezes, e os outros terminaram
    let picos = l.pico.lock().unwrap().clone();
    assert!(picos.contains_key("bMetadados") && picos.contains_key("aLetras"));
    // os metadados ficaram sem resposta: a próxima rodada pergunta de novo (só eles)
    l.chamadas.store(0, Ordering::Relaxed);
    rodar(&m, &faixas);
    let n = l.chamadas.load(Ordering::Relaxed);
    assert!(n > 0 && n <= 2 * 24, "só os metadados voltam: {n}");
}

#[test]
fn o_espere_do_servico_espera_e_tenta_de_novo() {
    let (_b, m, faixas) = palco("espere");
    let l = Arc::new(Lentas {
        espere: Some("aLetras".into()),
        limites: limites(1, 6),
        ..rapidas()
    });
    m.verificacoes_usar_fontes(Some(l.clone()));
    let p = rodar(&m, &faixas);
    assert_eq!(p.resumo.lock().unwrap().clone().unwrap().fora, Vec::<String>::new());
    // nada ficou sem resposta: a próxima rodada não pergunta nada
    l.chamadas.store(0, Ordering::Relaxed);
    rodar(&m, &faixas);
    assert_eq!(l.chamadas.load(Ordering::Relaxed), 0);
}

#[test]
fn cancelar_encerra_o_que_esta_em_voo() {
    let (_b, m, faixas) = palco("cancelar-voo");
    // cada chamada leva 2,5 a 12,5 s: sem encerrar o que está em voo, a rodada não acabaria logo
    let l = Arc::new(Lentas {
        escala: 50,
        limites: limites(1, 6),
        ..Default::default()
    });
    m.verificacoes_usar_fontes(Some(l.clone()));
    let p = Progresso::default();
    let t = Instant::now();
    std::thread::scope(|s| {
        s.spawn(|| {
            while l.chamadas.load(Ordering::Relaxed) < 3 {
                std::thread::sleep(Duration::from_millis(2));
            }
            p.cancelar.store(true, Ordering::Relaxed);
        });
        m.verificar_faixas(&faixas, &Tipo::TODOS, &p);
    });
    assert!(t.elapsed() < Duration::from_secs(2), "demorou {:?}", t.elapsed());
    assert!(p.resumo.lock().unwrap().clone().unwrap().cancelada);
    assert_eq!(p.trabalhos_feitos.load(Ordering::Relaxed), 0);
}

#[test]
fn pausar_para_tudo_e_continuar_termina() {
    let (_b, m, faixas) = palco("pausar-voo");
    let l = Arc::new(Lentas {
        limites: limites(1, 6),
        ..rapidas()
    });
    m.verificacoes_usar_fontes(Some(l.clone()));
    let p = Progresso::default();
    std::thread::scope(|s| {
        s.spawn(|| {
            while l.chamadas.load(Ordering::Relaxed) < 10 {
                std::thread::sleep(Duration::from_millis(1));
            }
            p.pausar.store(true, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(300));
            let n = l.chamadas.load(Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(300));
            assert_eq!(l.chamadas.load(Ordering::Relaxed), n, "pausado, nenhuma chamada nova");
            p.pausar.store(false, Ordering::Relaxed);
        });
        m.verificar_faixas(&faixas, &Tipo::TODOS, &p);
    });
    assert!(!p.resumo.lock().unwrap().clone().unwrap().cancelada);
    assert_eq!(p.feitas.load(Ordering::Relaxed), 24);
}

#[test]
fn o_estado_aguenta_varias_maos_ao_mesmo_tempo() {
    let (_b, m, faixas) = palco("varias-maos");
    // achados de verdade (as fontes falsas) com a pessoa mexendo ao mesmo tempo
    m.verificacoes_usar_fontes(Some(Arc::new(super::fontes::FontesFalsas)));
    std::thread::scope(|s| {
        s.spawn(|| {
            for i in 0..40 {
                m.verificacao_instrumental(&faixas[i % 24].caminho, i % 2 == 0);
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        rodar(&m, &faixas);
    });
    let t = std::fs::read_to_string(m.locais().dados.join("verificacoes.json")).unwrap();
    let e: Estado = serde_json::from_str(&t).expect("o estado continua inteiro");
    assert!(!e.pendentes.is_empty());
    let mem = std::fs::read_to_string(m.locais().dados.join("verificacoes-feitas.jsonl")).unwrap();
    assert!(
        mem.lines()
            .all(|l| serde_json::from_str::<serde_json::Value>(l).is_ok())
    );
}

#[test]
fn desfazer_ignorar_nunca_e_instrumental_devolve_como_estava() {
    let (_b, m, faixas) = palco("voltar");
    m.verificacoes_usar_fontes(Some(Arc::new(super::fontes::FontesFalsas)));
    rodar(&m, &faixas);
    let antes = m.verificacoes();
    let ids: Vec<String> = antes.pendentes.iter().take(3).map(|x| x.id.clone()).collect();
    let v = m.verificacao_ignorar(&ids);
    assert_eq!(v.pendentes.len(), 3);
    m.verificacao_voltar(&v);
    assert_eq!(m.verificacoes().pendentes.len(), antes.pendentes.len());
    let v = m.verificacao_nunca(&ids);
    assert!(!v.nunca.is_empty());
    m.verificacao_voltar(&v);
    let e = m.verificacoes();
    assert!(e.nunca.is_empty(), "as recusas saem");
    assert_eq!(e.pendentes.len(), antes.pendentes.len());
    let letra = antes.pendentes.iter().find(|x| x.tipo() == Tipo::Letras).unwrap();
    let v = m.verificacao_instrumental(&letra.caminho, true);
    assert_eq!(v.pendentes.len(), 1);
    m.verificacao_instrumental(&letra.caminho, false);
    m.verificacao_voltar(&v);
    let e = m.verificacoes();
    assert!(!e.instrumentais.contains(&letra.caminho));
    assert!(e.pendentes.iter().any(|x| x.id == letra.id));
}
