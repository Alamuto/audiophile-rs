//! Pedidos de busca de ponta a ponta com uma rede falsa (porte do `test_hub_requests.py`): busca →
//! candidatos → escolha → download → esteira normal, troca de fonte, wishlist, discografia, cancelamento,
//! progresso, versão melhor e completar álbum.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use core_store::Banco;
use serde_json::{Value, json};

use super::*;
use crate::busca::{ArquivoFonte, Rede, Resposta, Situacao, Transf};
use crate::esteira::{Ajustes, Andamento, BuscarLetra, Direta, Encomenda, Faltou, espera_soulseek};
use crate::pedidos::Pedidos;
use crate::testes_comuns::{Tmp, flac, gravar_flac};

const PASTA: &str = r"@@share\Musica\Tower Of Power\(1993) T.O.P";

fn resposta(usuario: &str, pasta: &str, n: usize, vaga: bool, fila: u64, tamanho: u64) -> Resposta {
    let mut arquivos: Vec<ArquivoFonte> = (0..n)
        .map(|i| ArquivoFonte {
            caminho: format!("{pasta}\\{:02} - Faixa {}.flac", i + 1, i + 1),
            tamanho: tamanho + i as u64,
            ext: "flac".into(),
            segundos: Some(1),
            kbps: None,
            bits: Some(16),
            taxa: Some(44100),
        })
        .collect();
    arquivos.push(ArquivoFonte {
        caminho: format!("{pasta}\\rip.log"),
        tamanho: 100,
        ext: "log".into(),
        ..Default::default()
    });
    Resposta {
        usuario: usuario.into(),
        vaga_livre: vaga,
        velocidade: 3_000_000,
        fila,
        arquivos,
    }
}

fn r(usuario: &str) -> Resposta {
    resposta(usuario, PASTA, 2, true, 0, 30_000_000)
}

#[derive(Default)]
struct Mundo {
    respostas: Vec<Resposta>,
    buscas: Vec<String>,
    /// a vez das automáticas está fechada (o servidor só deixa uma por intervalo)
    sem_vez: bool,
    automaticas: usize,
    baixados: Vec<(String, Vec<String>, PathBuf)>,
    lista: Vec<Transf>,
    cancelados: Vec<(String, Vec<String>)>,
    falham: HashSet<String>,
    fora: bool,
    /// a conta do Soulseek não está configurada (desligada ou sem usuário)
    sem_conta: bool,
}

#[derive(Clone, Default)]
struct Falsa(Arc<Mutex<Mundo>>);

impl Falsa {
    fn m(&self) -> std::sync::MutexGuard<'_, Mundo> {
        self.0.lock().unwrap()
    }

    /// O cliente terminou de baixar de `usuario` (com `limpar`, tirou da lista os terminados).
    fn concluir(&self, usuario: &str, limpar: bool) {
        let mut m = self.m();
        for (i, t) in m.lista.iter_mut().enumerate().filter(|(_, t)| t.usuario == usuario) {
            let destino = t.pasta.join(nome_baixado(&t.caminho));
            if destino.extension().is_some_and(|e| e == "flac") {
                gravar_flac(
                    &destino,
                    &vec![0; 4410],
                    &[
                        ("TITLE", &format!("Faixa {}", i + 1)),
                        ("ARTIST", "Tower Of Power"),
                        ("ALBUM", "T.O.P"),
                    ],
                );
            } else {
                std::fs::create_dir_all(&t.pasta).unwrap();
                std::fs::write(&destino, b"log").unwrap();
            }
            t.situacao = Situacao::Concluida;
            t.feito = t.tamanho;
        }
        if limpar {
            m.lista.retain(|t| t.usuario != usuario);
        }
    }
}

impl Rede for Falsa {
    fn configurada(&self) -> bool {
        !self.m().sem_conta
    }
    fn buscar(&self, termo: &str) -> Result<u32, String> {
        let mut m = self.m();
        if m.fora {
            return Err("Soulseek desconectado".into());
        }
        m.buscas.push(termo.into());
        Ok(m.buscas.len() as u32)
    }
    fn buscar_automatica(&self, termo: &str) -> Result<u32, String> {
        if self.m().sem_vez {
            return Err("próxima busca automática em 12 min".into());
        }
        self.m().automaticas += 1;
        self.buscar(termo)
    }
    fn respostas(&self, _token: u32, desde: usize) -> Vec<Resposta> {
        self.m().respostas.iter().skip(desde).cloned().collect()
    }
    fn encerrar(&self, _token: u32) {}
    fn baixar(&self, usuario: &str, arquivos: &[ArquivoFonte], pasta: &Path) -> Result<(), String> {
        let mut m = self.m();
        if m.fora {
            return Err("Soulseek desconectado".into());
        }
        let falha = m.falham.contains(usuario);
        m.baixados.push((
            usuario.into(),
            arquivos.iter().map(|f| f.caminho.clone()).collect(),
            pasta.to_path_buf(),
        ));
        for f in arquivos {
            m.lista.push(Transf {
                usuario: usuario.into(),
                caminho: f.caminho.clone(),
                pasta: pasta.to_path_buf(),
                tamanho: f.tamanho,
                feito: 0,
                velocidade: 0,
                situacao: if falha {
                    Situacao::Falhou("Usuário saiu".into())
                } else {
                    Situacao::Fila
                },
            });
        }
        Ok(())
    }
    fn transferencias(&self, usuario: &str) -> Vec<Transf> {
        self.m()
            .lista
            .iter()
            .filter(|t| t.usuario == usuario)
            .cloned()
            .collect()
    }
    fn cancelar(&self, usuario: &str, caminhos: &[String]) {
        let mut m = self.m();
        m.cancelados.push((usuario.into(), caminhos.to_vec()));
        m.lista
            .retain(|t| !(t.usuario == usuario && caminhos.contains(&t.caminho)));
    }
}

struct Amb {
    _t: Tmp,
    e: Esteira,
    rede: Falsa,
    hora: Arc<AtomicU64>,
}

impl Amb {
    fn new(nome: &str, respostas: Vec<Resposta>) -> Self {
        let t = Tmp::new(nome);
        let colecao = t.0.join("flacs");
        let recebidos = t.0.join("recebidos");
        std::fs::create_dir_all(&colecao).unwrap();
        std::fs::create_dir_all(&recebidos).unwrap();
        let mut a = Ajustes::new(colecao);
        a.recebidos = Some(recebidos);
        a.espera_estavel = Duration::ZERO;
        a.buscar_letra = BuscarLetra(Arc::new(|_| Some(String::new())));
        let rede = Falsa::default();
        rede.m().respostas = respostas;
        let hora = Arc::new(AtomicU64::new(1_000_000f64.to_bits()));
        let h = hora.clone();
        let e = Esteira::new(Pedidos::new(Banco::abrir(&t.0.join("b.db")).unwrap()), a)
            .com_rede(Box::new(rede.clone()))
            .com_relogio(Arc::new(move || f64::from_bits(h.load(Ordering::Relaxed))));
        Amb { _t: t, e, rede, hora }
    }

    fn passar(&self, s: f64) {
        let h = f64::from_bits(self.hora.load(Ordering::Relaxed)) + s;
        self.hora.store(h.to_bits(), Ordering::Relaxed);
    }

    /// A janela da busca passou: fecha e ranqueia.
    fn fim_da_busca(&mut self) {
        self.passar(JANELA_AUTO_S + 1.0);
        self.e.coletar(self.e.agora(), false).unwrap();
    }

    fn pedir(&mut self, consulta: &str, auto: bool) -> Pedido {
        self.pedir_com(PedidoDeBusca {
            consulta,
            auto,
            origem: "teste",
            ..Default::default()
        })
    }

    fn pedir_com(&mut self, b: PedidoDeBusca<'_>) -> Pedido {
        let p = self.e.pedir(&b).unwrap();
        self.fim_da_busca();
        self.p(&p.id)
    }

    fn p(&self, id: &str) -> Pedido {
        self.e.pedidos.obter(id).unwrap().unwrap()
    }

    fn linha(&self, id: &str) -> Vec<Estado> {
        self.e
            .pedidos
            .linha_do_tempo(id)
            .unwrap()
            .into_iter()
            .map(|e| e.para)
            .collect()
    }

    fn motivos(&self, id: &str) -> Vec<String> {
        self.e
            .pedidos
            .linha_do_tempo(id)
            .unwrap()
            .into_iter()
            .map(|e| e.motivo)
            .collect()
    }

    fn conferir(&mut self) {
        self.e.conferir_downloads().unwrap();
    }

    fn reputacao(&self, u: &str) -> (u32, u32) {
        let r = self.e.pedidos.banco().reputacao(u).unwrap();
        (r.entregas, r.falhas)
    }
}

#[test]
fn busca_ranqueia_e_espera_escolha() {
    let mut a = Amb::new(
        "pedir-busca",
        vec![r("a"), resposta("b", PASTA, 2, false, 20, 30_000_000)],
    );
    let p = a.pedir("tower of power t.o.p", false);
    assert_eq!(p.estado, Estado::Escolhendo);
    let c = a.e.candidatos(&p.id).unwrap();
    assert_eq!(c.len(), 1, "mesma pasta em 2 usuários = 1 candidato");
    assert_eq!(
        (c[0].fonte.usuario.as_str(), c[0].alternativas.len(), c[0].confianca),
        ("a", 1, Confianca::Alta)
    );
    assert_eq!(p.laudo["respostas"], 2);
    assert_eq!(a.rede.m().buscas, ["tower of power t.o.p"]);
}

#[test]
fn automatico_baixa_e_entra_na_esteira() {
    let mut a = Amb::new(
        "pedir-feliz",
        vec![r("a"), resposta("b", PASTA, 2, false, 20, 30_000_000)],
    );
    let p = a.pedir("tower of power t.o.p", true);
    assert_eq!(p.estado, Estado::NaFila);
    assert_eq!(p.titulo, "Tower Of Power - T.O.P");
    let (usuario, caminhos, pasta) = a.rede.m().baixados[0].clone();
    assert_eq!((usuario.as_str(), caminhos.len()), ("a", 3));
    assert_eq!(pasta, a.e.ajustes.recebidos.clone().unwrap().join("(1993) T.O.P"));
    a.rede.concluir("a", false);
    // = PastaConcluida do cliente
    let q = a.e.avisar(&pasta, "soulseek").unwrap().unwrap();
    assert_eq!(q.id, p.id, "o aviso da pasta não cria outro pedido");
    a.e.andar(&p.id);
    assert_eq!(
        a.linha(&p.id),
        [
            Estado::Novo,
            Estado::Buscando,
            Estado::Escolhendo,
            Estado::NaFila,
            Estado::Baixando,
            Estado::Verificando,
            Estado::Importando,
            Estado::Convertendo
        ]
    );
    let album = a.p(&p.id).pasta_album.unwrap();
    assert!(album.join("01 - Faixa 1.flac").exists() || std::fs::read_dir(&album).unwrap().count() >= 2);
    assert_eq!(a.reputacao("a"), (1, 0));
    assert_eq!(a.e.pedidos.listar(&Estado::TODOS, 50).unwrap().len(), 1);
}

#[test]
fn quem_espera_escolha_pode_ser_procurado_de_novo() {
    let mut a = Amb::new("pedir-rever", vec![r("a"), r("b")]);
    let p = a.pedir("tower of power t.o.p", false);
    assert_eq!(a.p(&p.id).estado, Estado::Escolhendo);
    assert_eq!(a.e.tentar_de_novo(&p.id).unwrap().estado, Estado::Buscando);
}

#[test]
fn conclusao_percebida_pelo_relogio() {
    let mut a = Amb::new("pedir-relogio", vec![r("a"), r("b")]);
    let p = a.pedir("tower of power t.o.p", true);
    a.rede.concluir("a", false);
    a.conferir();
    assert_eq!(a.p(&p.id).estado, Estado::Convertendo);
}

#[test]
fn nome_proibido_e_lista_limpa_nao_troca_de_fonte() {
    let mut x = r("a");
    x.arquivos[0].caminho = format!("{PASTA}\\01 - What? Is: This.flac");
    let y = Resposta {
        usuario: "b".into(),
        vaga_livre: false,
        fila: 20,
        ..x.clone()
    };
    let mut a = Amb::new("pedir-nome", vec![x, y]);
    let p = a.pedir("tower of power t.o.p", true);
    let esperados: Vec<String> = serde_json::from_value(p.laudo["download"]["esperados"].clone()).unwrap();
    assert!(
        esperados.iter().any(|e| e.ends_with("01 - What_ Is_ This.flac")),
        "{esperados:?}"
    );
    a.rede.concluir("a", true);
    a.passar(CARENCIA_SUMIU_S + 1.0);
    a.conferir();
    assert_eq!(a.p(&p.id).estado, Estado::Convertendo);
    assert_eq!(a.rede.m().baixados.len(), 1, "não baixou de novo de \"b\"");
}

#[test]
fn nome_baixado_igual_ao_clean_file() {
    assert_eq!(nome_baixado(r#"a?b:c*d"e<f>g|h"#), "a_b_c_d_e_f_g_h");
    assert_eq!(nome_baixado(r"pasta\x_y.flac"), "x_y.flac");
    assert_eq!(nome_baixado("  faixa. . "), "faixa");
    assert_eq!(nome_baixado(".."), "__");
    assert_eq!(nome_baixado("a\u{1}b"), "a_b");
    // o cliente põe `_` nos nomes que o Windows reserva: a esteira tem de procurar com ele
    assert_eq!(nome_baixado(r"disco\Aux.flac"), "_Aux.flac");
}

#[test]
fn sem_confianca_alta_espera_escolha() {
    let mut a = Amb::new("pedir-media", vec![r("a")]);
    let p = a.pedir("tower of power t.o.p", true);
    assert_eq!(p.estado, Estado::Escolhendo);
    assert!(a.motivos(&p.id).last().unwrap().contains("escolha um"));
    assert!(a.rede.m().baixados.is_empty());
    let c = a.e.candidatos(&p.id).unwrap()[0].id.clone();
    a.e.escolher(&p.id, &c).unwrap();
    assert_eq!(a.rede.m().baixados.len(), 1);
    assert!(a.e.escolher(&p.id, "c_inexistente").is_err());
}

#[test]
fn sem_resultado_e_tentar_de_novo() {
    let mut a = Amb::new("pedir-nada", vec![]);
    let p = a.pedir("nada disso existe", false);
    assert_eq!(p.estado, Estado::SemResultado);
    a.rede.m().respostas = vec![r("a")];
    a.e.tentar_de_novo(&p.id).unwrap();
    a.e.andar(&p.id);
    a.fim_da_busca();
    assert_eq!(a.p(&p.id).estado, Estado::Escolhendo);
    assert_eq!(a.rede.m().buscas.len(), 2);
}

#[test]
fn troca_de_fonte_quando_a_primeira_falha() {
    let mut a = Amb::new("pedir-falha", vec![r("a"), r("b")]);
    a.rede.m().falham.insert("a".into());
    let p = a.pedir("tower of power t.o.p", true);
    a.conferir(); // começa a contar
    a.passar(CARENCIA_FALHA_S + 1.0);
    a.conferir();
    let m = a.rede.m().baixados.iter().map(|b| b.0.clone()).collect::<Vec<_>>();
    assert_eq!(m, ["a", "b"]);
    assert_eq!(a.rede.m().cancelados[0].0, "a");
    assert_eq!(a.reputacao("a"), (0, 1));
    assert_eq!(a.p(&p.id).laudo["download"]["usuario"], "b");
    a.rede.concluir("b", false);
    a.conferir();
    assert_eq!(a.p(&p.id).estado, Estado::Convertendo);
    assert_eq!(a.reputacao("b"), (1, 0));
}

#[test]
fn trocar_fonte_a_mao_para_a_alternativa() {
    let mut a = Amb::new("pedir-trocar", vec![r("a"), r("b")]);
    let p = a.pedir("tower of power t.o.p", true);
    let q = a.e.trocar_fonte(&p.id, None).unwrap();
    assert_eq!(q.estado, Estado::NaFila);
    assert_eq!(a.rede.m().baixados[1].0, "b");
    assert_eq!(a.rede.m().cancelados[0].0, "a");
    assert_eq!(a.reputacao("a"), (0, 0), "sem castigo");
    assert!(a.motivos(&p.id).iter().any(|m| m == "trocado pelo usuário"));
}

#[test]
fn trocar_sem_alternativa_pede_escolha_e_aceita_candidato() {
    let mut a = Amb::new(
        "pedir-sem-alt",
        vec![r("a"), resposta("c", r"@@x\Outra\(1993) T.O.P", 2, true, 0, 10_000_000)],
    );
    let p = a.pedir("tower of power t.o.p", false);
    let c = a.e.candidatos(&p.id).unwrap();
    assert_eq!(c.len(), 2);
    a.e.escolher(&p.id, &c[0].id).unwrap();
    let q = a.e.trocar_fonte(&p.id, None).unwrap();
    assert_eq!(q.estado, Estado::Escolhendo);
    assert!(q.erro.contains("escolha outra fonte"), "{}", q.erro);
    a.e.escolher(&p.id, &c[1].id).unwrap();
    assert_eq!(a.rede.m().baixados.len(), 2);
    // direto para um candidato, durante o download
    assert_eq!(a.e.trocar_fonte(&p.id, Some(&c[0].id)).unwrap().estado, Estado::NaFila);
    a.e.cancelar(&p.id).unwrap();
    assert!(a.e.trocar_fonte(&p.id, None).is_err());
}

#[test]
fn wishlist_busca_de_novo_e_acha() {
    let mut a = Amb::new("pedir-wish", vec![]);
    let avisos = Arc::new(Mutex::new(Vec::new()));
    let av = avisos.clone();
    a.e.ao_avisar(Box::new(move |t, _, _| av.lock().unwrap().push(t.to_owned())));
    let p = a.pedir_com(PedidoDeBusca {
        consulta: "tower of power t.o.p",
        wishlist: true,
        origem: "auxio",
        ..Default::default()
    });
    assert_eq!(p.estado, Estado::NaWishlist);
    assert!(p.laudo["wishlist_proxima"].as_f64().unwrap() > a.e.agora() + 3600.0);
    a.e.conferir_wishlist().unwrap();
    assert_eq!(a.rede.m().buscas.len(), 1, "ainda não venceu");
    a.rede.m().respostas = vec![r("a")];
    a.passar(6.0 * 3600.0 + 1.0);
    a.e.conferir_wishlist().unwrap();
    a.fim_da_busca();
    let q = a.p(&p.id);
    assert_eq!(q.estado, Estado::Escolhendo);
    assert_eq!(q.laudo["wishlist_tentativas"], 1);
    assert!(
        avisos
            .lock()
            .unwrap()
            .contains(&"Achei um pedido da wishlist".to_owned())
    );
}

#[test]
fn wishlist_sem_resultado_volta_e_usuario_pode_por() {
    let mut a = Amb::new("pedir-wish2", vec![]);
    let p = a.pedir_com(PedidoDeBusca {
        consulta: "nada mesmo",
        wishlist: true,
        origem: "teste",
        ..Default::default()
    });
    let desde = p.laudo["wishlist_desde"].clone();
    a.passar(7.0 * 3600.0);
    a.e.conferir_wishlist().unwrap();
    a.fim_da_busca();
    let q = a.p(&p.id);
    assert_eq!((q.estado, a.rede.m().buscas.len()), (Estado::NaWishlist, 2));
    assert_eq!(q.laudo["wishlist_desde"], desde);
    a.passar(10.0);
    let outro = a.pedir("outra coisa", false);
    assert_eq!(outro.estado, Estado::SemResultado);
    assert_eq!(a.e.para_wishlist(&outro.id).unwrap().estado, Estado::NaWishlist);
    let d = a.e.ajustes.recebidos.clone().unwrap().join("x");
    flac(&d.join("01.flac"), 0.1);
    let ocupado = a.e.avisar(&d, "teste").unwrap().unwrap();
    assert!(
        a.e.para_wishlist(&ocupado.id).is_err(),
        "só pedido sem resultado vai para a wishlist"
    );
}

#[test]
fn discografia_vira_um_pedido_por_album() {
    let base = r"@@share\Musica\Tower Of Power";
    let a_ = |u: &str, p: &str, n: usize, t: u64| resposta(u, &format!("{base}\\{p}"), n, true, 0, t);
    let mut a = Amb::new(
        "pedir-disco",
        vec![
            a_("a", "(1993) T.O.P", 5, 30_000_000),
            a_("b", "(1993) T.O.P", 5, 30_000_000),
            a_("a", "(1974) Back to Oakland", 4, 20_000_000),
            a_("c", "Back To Oakland (Remastered)", 2, 10_000_000),
            a_("a", "(1973) Tower of Power", 3, 25_000_000),
            a_("d", "Tower of Power - Discography", 50, 5_000_000),
            resposta(
                "e",
                r"@@x\Earth Wind & Fire\(1975) That's the Way",
                4,
                true,
                0,
                15_000_000,
            ),
        ],
    );
    let p = a.pedir_com(PedidoDeBusca {
        consulta: "tower of power",
        tipo: Tipo::Artista,
        auto: true,
        origem: "dopamine",
        ..Default::default()
    });
    assert_eq!(p.estado, Estado::Concluido, "{}", p.erro);
    assert_eq!(p.titulo, "Discografia: tower of power");
    let albuns: Vec<&str> = p.laudo["albuns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["album"].as_str().unwrap())
        .collect();
    assert_eq!(albuns, ["Tower of Power", "Back to Oakland", "T.O.P"]);
    let filhos: Vec<Pedido> = p.laudo["filhos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| a.p(id.as_str().unwrap()))
        .collect();
    assert_eq!(filhos.len(), 3);
    assert!(
        filhos
            .iter()
            .all(|k| k.laudo["pai"] == json!(p.id) && k.origem == "dopamine")
    );
    let oak = filhos.iter().find(|k| k.titulo.contains("Oakland")).unwrap();
    assert_eq!(oak.candidato["faixas"], 4, "a cópia completa, não a de 2 faixas");
    assert!(filhos.iter().all(|k| k.estado == Estado::NaFila));
    assert_eq!(a.e.pedidos.listar(&Estado::TODOS, 50).unwrap().len(), 4);
}

#[test]
fn todas_as_fontes_falham_pede_escolha() {
    let mut a = Amb::new("pedir-todas", vec![r("a"), r("b")]);
    a.rede.m().falham = ["a".to_owned(), "b".to_owned()].into();
    let p = a.pedir("tower of power t.o.p", true);
    for _ in 0..2 {
        a.conferir();
        a.passar(CARENCIA_FALHA_S + 1.0);
        a.conferir();
    }
    let q = a.p(&p.id);
    assert_eq!(q.estado, Estado::Escolhendo);
    assert!(q.erro.contains("todas as fontes falharam"), "{}", q.erro);
}

#[test]
fn cancelar_durante_o_download() {
    let mut a = Amb::new("pedir-cancelar", vec![r("a"), r("b")]);
    let p = a.pedir("tower of power t.o.p", true);
    assert_eq!(a.e.cancelar(&p.id).unwrap().estado, Estado::Cancelado);
    assert!(a.rede.m().lista.is_empty());
}

#[test]
fn progresso_usa_o_tamanho_do_album_inteiro() {
    let mut a = Amb::new("pedir-progresso", vec![r("a"), r("b")]);
    let p = a.pedir("tower of power t.o.p", true);
    let total = p.laudo["download"]["total"].as_u64().unwrap();
    {
        let mut m = a.rede.m();
        m.lista.truncate(1); // o cliente só abriu a primeira
        let t = &mut m.lista[0];
        t.feito = t.tamanho / 2;
        t.situacao = Situacao::Ativa;
    }
    let g = a.e.progresso(&p.id).unwrap().unwrap();
    assert_eq!(g.total, total);
    assert!(g.total > a.rede.m().lista[0].tamanho);
    assert!((g.bytes as f64) / (g.total as f64) < 0.5);
    assert_eq!(g.arquivos, 3);
    a.conferir();
    assert_eq!(a.p(&p.id).estado, Estado::Baixando);
}

#[test]
fn rede_fora_na_criacao_retoma_depois() {
    let mut a = Amb::new("pedir-fora", vec![r("a"), r("b")]);
    a.rede.m().fora = true;
    let p =
        a.e.pedir(&PedidoDeBusca {
            consulta: "tower of power t.o.p",
            origem: "teste",
            ..Default::default()
        })
        .unwrap();
    assert_eq!(p.estado, Estado::Buscando);
    assert!(a.motivos(&p.id).last().unwrap().contains("Soulseek desconectado"));
    a.rede.m().fora = false;
    a.conferir();
    a.fim_da_busca();
    assert_eq!(a.p(&p.id).estado, Estado::Escolhendo);
}

#[test]
fn limites_de_busca_e_idempotencia() {
    let mut a = Amb::new("pedir-limites", vec![r("a")]);
    a.rede.m().sem_vez = true;
    let pedir = |a: &mut Amb, consulta: &str, idem: Option<&str>| {
        a.e.pedir(&PedidoDeBusca {
            consulta,
            origem: "app",
            chave_idem: idem,
            ..Default::default()
        })
        .unwrap()
    };
    let p = pedir(&mut a, "primeira", Some("k1"));
    let q = pedir(&mut a, "segunda", None);
    // a da pessoa logo em seguida espera o intervalo; a vez das automáticas está fechada
    assert!(a.motivos(&q.id).last().unwrap().contains("próxima busca automática"));
    assert_eq!(a.rede.m().buscas.len(), 1);
    assert_eq!(pedir(&mut a, "primeira", Some("k1")).id, p.id);
    // passado o intervalo, o relógio busca a que esperava
    a.passar(INTERVALO_MIN_S + 1.0);
    a.conferir();
    assert_eq!(a.rede.m().buscas.len(), 2);
    assert_eq!(a.rede.m().automaticas, 0, "as duas foram da pessoa");
}

/// Muitos pedidos da pessoa de uma vez: cada busca que esperava começa assim que o intervalo deixa
/// (no tique de segundo em segundo), do mais antigo para o mais novo.
#[test]
fn buscas_esperando_comecam_logo() {
    let mut a = Amb::new("pedir-fila-buscas", vec![r("a")]);
    a.rede.m().sem_vez = true;
    let ids: Vec<String> = (0..4)
        .map(|i| {
            a.e.pedir(&PedidoDeBusca {
                consulta: &format!("album {i}"),
                origem: "app",
                ..Default::default()
            })
            .unwrap()
            .id
        })
        .collect();
    assert_eq!(a.rede.m().buscas, ["album 0"]);
    for n in 2..=4 {
        a.passar(INTERVALO_MIN_S + 0.5);
        a.e.tique();
        assert_eq!(
            a.rede.m().buscas.len(),
            n,
            "a {n}ª busca começou {INTERVALO_MIN_S} s depois"
        );
    }
    assert_eq!(
        a.rede.m().buscas,
        ["album 0", "album 1", "album 2", "album 3"],
        "na ordem dos pedidos"
    );
    assert_eq!(ids.len(), 4);
}

/// Pedidos automáticos (Spotify) nunca usam a busca comum: esperam a vez que o servidor dá para isso,
/// e quando ela abre vai antes o que tem mais chance de achar (álbum antes de faixa solta).
#[test]
fn automaticas_so_na_vez_do_servidor_e_album_primeiro() {
    let mut a = Amb::new("pedir-automaticas", vec![r("a")]);
    a.rede.m().sem_vez = true;
    let pedir = |a: &mut Amb, consulta: &str, tipo: Tipo| {
        a.e.pedir(&PedidoDeBusca {
            consulta,
            tipo,
            origem: "spotify",
            auto: true,
            ..Default::default()
        })
        .unwrap()
    };
    let f = pedir(&mut a, "faixa solta", Tipo::Faixa);
    pedir(&mut a, "um album", Tipo::Album);
    assert!(a.rede.m().buscas.is_empty(), "nada pela busca comum");
    assert!(a.motivos(&f.id).last().unwrap().contains("próxima busca automática"));
    a.rede.m().sem_vez = false;
    a.passar(TENTAR_VEZ_S + 1.0);
    a.e.tique();
    assert_eq!(a.rede.m().buscas, ["um album", "faixa solta"]);
    assert_eq!(a.rede.m().automaticas, 2);
}

#[test]
fn ja_tenho_marca_o_candidato() {
    let mut a = Amb::new("pedir-tenho", vec![r("a")]);
    a.e = std::mem::replace(
        &mut a.e,
        Esteira::new(
            Pedidos::new(Banco::em_memoria().unwrap()),
            Ajustes::new(PathBuf::from("x")),
        ),
    )
    .com_ja_tenho(Box::new(|artista, album| {
        artista == "Tower Of Power" && album == "T.O.P"
    }));
    let p = a.pedir("tower of power t.o.p", false);
    assert!(a.e.candidatos(&p.id).unwrap()[0].na_colecao);
}

fn album_na_colecao(a: &Amb, bits: u32) -> PathBuf {
    let d = a.e.ajustes.colecao.join("Tower Of Power").join("(1993) T.O.P");
    for (i, t) in ["Soul With A Capital S", "Dirty Water"].iter().enumerate() {
        let n = format!("{}", i + 1);
        gravar_flac(
            &d.join(format!("0{} - {t}.flac", i + 1)),
            &vec![0; 4410],
            &[
                ("TITLE", t),
                ("ARTIST", "Tower Of Power"),
                ("ALBUM", "T.O.P"),
                ("TRACKNUMBER", &n),
            ],
        );
    }
    assert_eq!(bits, 16, "o gravador de teste grava 16 bits");
    d
}

#[test]
fn versao_melhor_so_aceita_qualidade_maior() {
    let mut hi = resposta("hi", r"@@x\Tower Of Power\(1993) T.O.P [24-96]", 2, true, 0, 90_000_000);
    for f in hi.arquivos.iter_mut().filter(|f| f.ext == "flac") {
        f.bits = Some(24);
        f.taxa = Some(96000);
    }
    let mut a = Amb::new("pedir-melhor", vec![r("a"), hi]);
    let d = album_na_colecao(&a, 16);
    let alb = album_da_pasta(&d, None).unwrap();
    assert_eq!(
        (alb.artista.as_str(), alb.album.as_str(), alb.faixas.len()),
        ("Tower Of Power", "T.O.P", 2)
    );
    let p = a.e.melhorar(&alb, "teste", false).unwrap();
    assert_eq!(p.consulta.as_deref(), Some("Tower Of Power T.O.P"));
    a.fim_da_busca();
    let c = a.e.candidatos(&p.id).unwrap();
    assert_eq!(c.len(), 1, "a cópia 16/44,1 não é melhor que a que já existe");
    assert_eq!(c[0].fonte.usuario, "hi");
    let q = a.p(&p.id);
    assert_eq!(
        q.laudo["substitui"],
        json!(format!("Tower Of Power{}(1993) T.O.P", std::path::MAIN_SEPARATOR))
    );
    assert_eq!(q.laudo["qualidade_atual"], json!([true, 16, 44100]));
    // nenhuma melhor: sem resultado, com a qualidade atual no motivo
    a.rede.m().respostas = vec![r("a")];
    a.passar(10.0);
    let p2 = a.e.melhorar(&alb, "teste", false).unwrap();
    a.fim_da_busca();
    assert_eq!(a.p(&p2.id).estado, Estado::SemResultado);
    assert!(
        a.motivos(&p2.id)
            .last()
            .unwrap()
            .contains("sem perdas 16 bits/44.1 kHz")
    );
}

struct Catalogo1;

impl faltando::Catalogo for Catalogo1 {
    fn lancamento(&self, _: &str) -> Result<Option<Value>, String> {
        Ok(Some(json!({"id": "r1", "media": [{"position": 1, "tracks": [
            {"number": "1", "title": "Soul With a Capital S"},
            {"number": "2", "title": "Dirty Water"},
            {"number": "3", "title": "Real Love"}]}]})))
    }
    fn buscar_lancamentos(&self, _: &str, _: &str) -> Result<Value, String> {
        Ok(
            json!({"releases": [{"id": "r1", "title": "T.O.P.", "score": 100, "status": "Official",
            "media": [{"track-count": 3}]}]}),
        )
    }
    fn buscar_artistas(&self, _: &str) -> Result<Value, String> {
        Ok(json!({"artists": []}))
    }
    fn grupos(&self, _: &str) -> Result<Value, String> {
        Ok(json!({"release-groups": []}))
    }
}

#[test]
fn completar_album_pede_o_album_e_baixa_so_o_que_falta() {
    // retorno R9, item 18: uma busca do álbum; da pasta, só a faixa que falta
    let arq = |nome: &str| ArquivoFonte {
        caminho: format!(r"@@x\Tower Of Power\Tower Of Power - T.O.P\{nome}.flac"),
        tamanho: 20_000_000,
        ext: "flac".into(),
        bits: Some(16),
        taxa: Some(44100),
        ..Default::default()
    };
    let faixa = Resposta {
        usuario: "a".into(),
        vaga_livre: true,
        velocidade: 3_000_000,
        fila: 0,
        arquivos: vec![arq("Soul With a Capital S"), arq("Dirty Water"), arq("Real Love")],
    };
    let mut a = Amb::new("pedir-completar", vec![faixa]);
    let d = album_na_colecao(&a, 16);
    let alb = album_da_pasta(&d, None).unwrap();
    let c = a.e.completar_album(&alb, "teste", &Catalogo1).unwrap();
    assert_eq!(c.faltando.len(), 1);
    assert_eq!(c.faltando[0].titulo, "Real Love");
    let id = c.pedidos[0].clone();
    // repetir não duplica
    a.passar(10.0);
    assert_eq!(
        a.e.completar_album(&alb, "teste", &Catalogo1).unwrap().pedidos,
        std::slice::from_ref(&id)
    );
    a.fim_da_busca();
    assert_eq!(
        a.p(&id).estado,
        Estado::Escolhendo,
        "uma fonte só, sem alternativa: não é confiança alta"
    );
    let cand = a.e.candidatos(&id).unwrap()[0].id.clone();
    assert_eq!(a.e.escolher(&id, &cand).unwrap().estado, Estado::NaFila);
    a.rede.concluir("a", false);
    a.conferir();
    let p = a.p(&id);
    assert_eq!(p.estado, Estado::Convertendo, "{}", p.erro);
    assert!(
        d.join("03 - Real Love.flac").exists(),
        "{:?}",
        std::fs::read_dir(&d).unwrap().collect::<Vec<_>>()
    );
    assert_eq!(p.pasta_album.as_deref(), Some(d.as_path()));
    let flacs = std::fs::read_dir(&d)
        .unwrap()
        .filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|x| x == "flac"))
        .count();
    assert_eq!(flacs, 3, "só a faixa que faltava veio");
}

/// Conferência de qualidade: o FLAC falso pede uma versão sem perdas (mesmo 16/44,1, que já serve) e troca só o
/// que está ruim. As duas faixas ruins viram o álbum inteiro; uma só vira a faixa.
#[test]
fn flac_falso_pede_versao_sem_perdas_e_troca_so_o_que_esta_ruim() {
    let mut faixa = resposta("f", r"@@y\Musica\Singles", 1, true, 0, 30_000_000);
    faixa.arquivos[0].caminho = r"@@y\Musica\Singles\Tower Of Power - Dirty Water.flac".into();
    let mut a = Amb::new("pedir-falso", vec![r("a"), faixa]);
    let d = album_na_colecao(&a, 16);
    let f1 = d.join("01 - Soul With A Capital S.flac");
    let f2 = d.join("02 - Dirty Water.flac");
    let alvos = alvos_de_melhoria(&[f1.clone(), f2.clone()]);
    assert!(
        matches!(&alvos[..], [AlvoMelhoria::Album(x)] if x.faixas.len() == 2),
        "{alvos:?}"
    );
    let alvos = alvos_de_melhoria(std::slice::from_ref(&f2));
    let [AlvoMelhoria::Faixa(f)] = &alvos[..] else {
        panic!("{alvos:?}")
    };
    assert_eq!(
        (f.titulo.as_str(), f.artista_faixa.as_str()),
        ("Dirty Water", "Tower Of Power")
    );
    let p = a.e.melhorar_com_perdas(&alvos[0], "teste", false).unwrap();
    assert_eq!(p.consulta.as_deref(), Some("Tower Of Power Dirty Water"));
    let q = a.p(&p.id);
    let s = std::path::MAIN_SEPARATOR;
    assert_eq!(
        q.laudo["substitui_arquivos"],
        json!([format!("Tower Of Power{s}(1993) T.O.P{s}02 - Dirty Water.flac")])
    );
    assert_eq!(q.laudo["qualidade_atual"], json!([false, 0, 0]));
    a.fim_da_busca();
    assert!(
        a.e.candidatos(&p.id).unwrap().iter().any(|c| c.fonte.usuario == "f"),
        "o 16/44,1 serve: o que existe só parece sem perdas"
    );
    // as duas ruins: o álbum inteiro, e o 16/44,1 do "a" também serve
    a.passar(10.0);
    let alvos = alvos_de_melhoria(&[f1, f2]);
    let p2 = a.e.melhorar_com_perdas(&alvos[0], "teste", false).unwrap();
    assert_eq!(p2.consulta.as_deref(), Some("Tower Of Power T.O.P"));
    a.fim_da_busca();
    assert!(a.e.candidatos(&p2.id).unwrap().iter().any(|c| c.fonte.usuario == "a"));
}

#[test]
fn resultados_parciais_e_escolha_durante_a_busca() {
    let mut a = Amb::new("pedir-parcial", vec![r("a")]);
    let p =
        a.e.pedir(&PedidoDeBusca {
            consulta: "tower of power t.o.p",
            origem: "teste",
            ..Default::default()
        })
        .unwrap();
    // antes da janela fechar, os candidatos até ali já estão no pedido, que segue buscando
    a.passar(PARCIAL_S + 0.5);
    a.e.coletar(a.e.agora(), false).unwrap();
    assert_eq!(a.p(&p.id).estado, Estado::Buscando);
    let c = a.e.candidatos(&p.id).unwrap();
    assert_eq!(c.len(), 1);
    // escolher um deles para a busca e segue o caminho normal
    let escolhido = a.e.escolher(&p.id, &c[0].id).unwrap();
    assert_ne!(escolhido.estado, Estado::Buscando);
    assert!(a.e.buscas.de(&p.id).is_none(), "a busca aberta foi encerrada");
    a.fim_da_busca();
    assert_ne!(a.p(&p.id).estado, Estado::Buscando);
}

/// Um plugin de mentira: responde o que o teste mandar.
#[derive(Clone, Default)]
struct Plugin(Arc<Mutex<(Vec<Encomenda>, Option<Andamento>)>>);

impl Plugin {
    fn diz(&self, a: Andamento) {
        self.0.lock().unwrap().1 = Some(a);
    }
}

impl Direta for Plugin {
    fn comecar(&self, e: Encomenda) -> bool {
        let mut m = self.0.lock().unwrap();
        m.0.push(e);
        m.1 = Some(Andamento::Procurando);
        true
    }
    fn ver(&self, _: &str) -> Option<Andamento> {
        self.0.lock().unwrap().1.clone()
    }
    fn cancelar(&self, _: &str) {
        self.0.lock().unwrap().1 = None;
    }
}

fn com_plugin(nome: &str) -> (Amb, Plugin) {
    let mut a = Amb::new(nome, vec![r("a"), r("b")]);
    let p = Plugin::default();
    a.e = std::mem::replace(
        &mut a.e,
        Esteira::new(Pedidos::new(Banco::em_memoria().unwrap()), Ajustes::new(PathBuf::new())),
    )
    .com_direta(Box::new(p.clone()));
    (a, p)
}

#[test]
fn o_plugin_vem_primeiro_e_o_que_ele_traz_segue_na_esteira() {
    let (mut a, plugin) = com_plugin("direta-traz");
    let p = a.pedir("tower of power t.o.p", true);
    assert_eq!(p.estado, Estado::Buscando);
    a.e.tique();
    assert!(a.rede.m().buscas.is_empty(), "a rede espera o plugin");
    plugin.diz(Andamento::Baixando("Rede".into(), 0.4));
    a.e.tique();
    let q = a.p(&p.id);
    assert_eq!(q.estado, Estado::Baixando);
    assert!(vem_direto(&q));
    let pasta = a.e.ajustes.recebidos.clone().unwrap().join("tower of power t.o.p");
    for i in 1..=2 {
        gravar_flac(
            &pasta.join(format!("{i}.flac")),
            &vec![0; 4410],
            &[
                ("TITLE", &format!("Faixa {i}")),
                ("ARTIST", "Tower Of Power"),
                ("ALBUM", "T.O.P"),
            ],
        );
    }
    plugin.diz(Andamento::Chegou("Rede".into(), pasta));
    a.e.tique();
    let linha = a.linha(&p.id);
    assert_eq!(
        linha[..5],
        [
            Estado::Novo,
            Estado::Buscando,
            Estado::Baixando,
            Estado::Verificando,
            Estado::Importando
        ]
    );
    assert!(a.rede.m().buscas.is_empty());
}

#[test]
fn o_plugin_que_nao_tem_deixa_para_o_soulseek_e_uma_vez_so() {
    let (mut a, plugin) = com_plugin("direta-nao");
    let p = a.pedir("tower of power t.o.p", true);
    plugin.diz(Andamento::Baixando("Rede".into(), 0.4));
    a.e.tique();
    plugin.diz(Andamento::Nada("fora do ar".into()));
    a.e.tique();
    assert_eq!(a.rede.m().buscas, ["tower of power t.o.p"]);
    assert!(a.motivos(&p.id).iter().any(|m| m.contains("fora do ar")));
    a.fim_da_busca();
    assert_eq!(a.p(&p.id).estado, Estado::NaFila);
    assert_eq!(plugin.0.lock().unwrap().0.len(), 1);
}

#[test]
fn o_link_identificado_vira_palavras_e_o_desconhecido_nao_e_buscado() {
    let (mut a, plugin) = com_plugin("direta-link");
    let p = a.pedir("https://loja.example/album/1", true);
    plugin.diz(Andamento::Identificou {
        consulta: "tower of power t.o.p".into(),
        incerto: false,
    });
    a.e.tique();
    let q = a.p(&p.id);
    assert_eq!(
        (q.titulo.as_str(), q.consulta.as_deref()),
        ("tower of power t.o.p", Some("tower of power t.o.p"))
    );
    plugin.diz(Andamento::Nada("não tem".into()));
    a.e.tique();
    assert_eq!(a.rede.m().buscas, ["tower of power t.o.p"]);
    // a linha do tempo conta que saiu dos plugins, e onde está agora
    let m = a.motivos(&p.id);
    assert!(
        m.iter()
            .any(|m| m.contains("não tem") && m.contains("buscando no Soulseek")),
        "{m:?}"
    );

    let p = a.pedir("https://loja.example/album/2", true);
    plugin.diz(Andamento::Nada("não sei que música é".into()));
    a.e.tique();
    assert_eq!(a.p(&p.id).estado, Estado::SemResultado);
    assert_eq!(a.rede.m().buscas.len(), 1);
}

#[test]
fn trocar_a_fonte_larga_o_plugin_e_cancelar_o_encerra() {
    let (mut a, plugin) = com_plugin("direta-troca");
    let p = a.pedir("tower of power t.o.p", true);
    plugin.diz(Andamento::Baixando("Rede".into(), 0.1));
    a.e.tique();
    a.e.trocar_fonte(&p.id, None).unwrap();
    assert_eq!(a.p(&p.id).estado, Estado::Buscando);
    assert_eq!(a.rede.m().buscas.len(), 1);
    let q = a.pedir("outra coisa", false);
    a.e.cancelar(&q.id).unwrap();
    assert!(plugin.0.lock().unwrap().1.is_none());
}

fn avisos_de(a: &mut Amb) -> Arc<Mutex<Vec<(String, String)>>> {
    let avisos = Arc::new(Mutex::new(Vec::new()));
    let av = avisos.clone();
    a.e.ao_avisar(Box::new(move |t, x, _| {
        av.lock().unwrap().push((t.to_owned(), x.to_owned()))
    }));
    avisos
}

#[test]
fn sem_conta_o_pedido_espera_o_soulseek_avisa_uma_vez_e_retoma_sozinho() {
    let mut a = Amb::new("sem-conta", vec![r("a")]);
    a.rede.m().sem_conta = true;
    let avisos = avisos_de(&mut a);
    let p =
        a.e.pedir(&PedidoDeBusca {
            consulta: "tower of power t.o.p",
            auto: true,
            origem: "app",
            ..Default::default()
        })
        .unwrap();
    assert_eq!(p.estado, Estado::Buscando);
    assert!(espera_soulseek(&p), "{:?}", p.laudo);
    for _ in 0..5 {
        a.passar(TENTAR_VEZ_S + 1.0);
        a.e.tique();
    }
    assert!(a.rede.m().buscas.is_empty(), "nenhuma busca sai sem conta");
    let av = avisos.lock().unwrap().clone();
    assert_eq!(av.len(), 1, "um aviso só: {av:?}");
    assert!(av[0].1.contains("Soulseek não está configurado"), "{av:?}");
    let m = a.motivos(&p.id);
    assert_eq!(
        m.iter().filter(|m| m.contains("esperando o Soulseek")).count(),
        1,
        "{m:?}"
    );
    assert!(!m.iter().any(|m| m.contains("buscando no Soulseek")), "{m:?}");
    // a pessoa liga a conta: o relógio retoma, sem clique nenhum
    a.rede.m().sem_conta = false;
    a.passar(TENTAR_VEZ_S + 1.0);
    a.e.tique();
    assert_eq!(a.rede.m().buscas, ["tower of power t.o.p"]);
    assert!(!espera_soulseek(&a.p(&p.id)));
    a.fim_da_busca();
    assert_eq!(
        a.p(&p.id).estado,
        Estado::Escolhendo,
        "a busca rodou e trouxe candidatos"
    );
}

#[test]
fn plugin_que_nao_traz_sem_conta_diz_os_dois_motivos_e_nao_vai_para_o_soulseek() {
    let (mut a, plugin) = com_plugin("direta-sem-conta");
    a.rede.m().sem_conta = true;
    let avisos = avisos_de(&mut a);
    let p =
        a.e.pedir(&PedidoDeBusca {
            consulta: "https://open.spotify.com/album/x",
            auto: true,
            origem: "app",
            tipo: crate::busca::Tipo::Album,
            ..Default::default()
        })
        .unwrap();
    plugin.diz(Andamento::Identificou {
        consulta: "keane hopes and fears".into(),
        incerto: false,
    });
    a.e.tique();
    plugin.diz(Andamento::Nada("o site não oferece o arquivo para baixar".into()));
    a.e.tique();
    let q = a.p(&p.id);
    assert_eq!(q.estado, Estado::Buscando);
    assert!(espera_soulseek(&q));
    assert_eq!(q.laudo["espera_soulseek"]["plugins"], true);
    let m = a.motivos(&p.id);
    let ultimo = m.last().unwrap();
    assert!(
        ultimo.contains("não deu pelos plugins")
            && ultimo.contains("o site não oferece")
            && ultimo.contains("esperando o Soulseek"),
        "{m:?}"
    );
    assert!(
        !m.iter()
            .any(|m| m.contains("vai para o Soulseek") || m.contains("buscando no Soulseek")),
        "{m:?}"
    );
    assert!(avisos.lock().unwrap()[0].1.contains("Não deu pelos plugins"));
    assert!(a.rede.m().buscas.is_empty());
    // com a conta, segue como pedido de álbum normal pelas palavras do link
    a.rede.m().sem_conta = false;
    a.passar(TENTAR_VEZ_S + 1.0);
    a.e.tique();
    assert_eq!(a.rede.m().buscas, ["keane hopes and fears"]);
    assert_eq!(
        plugin.0.lock().unwrap().0.len(),
        1,
        "os plugins não são tentados de novo"
    );
}

#[test]
fn wishlist_sem_conta_espera_quieta() {
    let mut a = Amb::new("wish-sem-conta", vec![]);
    let p = a.pedir_com(PedidoDeBusca {
        consulta: "tower of power t.o.p",
        wishlist: true,
        origem: "celular",
        ..Default::default()
    });
    assert_eq!(p.estado, Estado::NaWishlist);
    a.rede.m().sem_conta = true;
    a.passar(7.0 * 3600.0);
    a.e.conferir_wishlist().unwrap();
    let q = a.p(&p.id);
    assert_eq!(q.estado, Estado::NaWishlist, "não sai da wishlist sem conta");
    assert!(q.laudo.get("wishlist_tentativas").is_none(), "nenhuma tentativa gasta");
    assert_eq!(a.rede.m().buscas.len(), 1);
    a.rede.m().sem_conta = false;
    a.e.conferir_wishlist().unwrap();
    assert_eq!(a.rede.m().buscas.len(), 2);
}

#[test]
fn pedido_do_celular_sem_conta_tambem_espera() {
    let mut a = Amb::new("celular-sem-conta", vec![r("a")]);
    a.rede.m().sem_conta = true;
    let p =
        a.e.pedir(&PedidoDeBusca {
            consulta: "tower of power t.o.p",
            origem: "celular",
            ..Default::default()
        })
        .unwrap();
    assert!(espera_soulseek(&p));
    assert!(a.motivos(&p.id).iter().any(|m| m.contains("esperando o Soulseek")));
    assert!(a.rede.m().buscas.is_empty());
}

#[test]
fn album_que_veio_em_parte_entra_e_o_resto_vira_completar() {
    let (mut a, plugin) = com_plugin("direta-parte");
    let p =
        a.e.pedir(&PedidoDeBusca {
            consulta: "https://open.spotify.com/album/x",
            auto: true,
            origem: "app",
            tipo: crate::busca::Tipo::Album,
            ..Default::default()
        })
        .unwrap();
    plugin.diz(Andamento::Identificou {
        consulta: "tower of power t.o.p".into(),
        incerto: false,
    });
    a.e.tique();
    let pasta = a.e.ajustes.recebidos.clone().unwrap().join("Tower Of Power - T.O.P");
    for i in 1..=2 {
        gravar_flac(
            &pasta.join(format!("0{i} - Faixa {i}.flac")),
            &vec![0; 4410],
            &[
                ("TITLE", &format!("Faixa {i}")),
                ("ARTIST", "Tower Of Power"),
                ("ALBUM", "T.O.P"),
                ("TRACKNUMBER", &i.to_string()),
            ],
        );
    }
    plugin.diz(Andamento::ChegouParte {
        fonte: "Rede".into(),
        pasta,
        faltam: vec![Faltou {
            titulo: "Faixa 3".into(),
            numero: 3,
        }],
    });
    a.e.tique();
    let q = a.p(&p.id);
    assert!(
        q.pasta_album.as_ref().is_some_and(|x| x.is_dir()),
        "{:?}",
        a.linha(&p.id)
    );
    assert!(q.laudo.get("faltam_depois").is_none(), "anotado uma vez só");
    let filhos: Vec<Pedido> =
        a.e.pedidos
            .listar(&[Estado::Buscando], 50)
            .unwrap()
            .into_iter()
            .filter(|x| x.id != p.id)
            .collect();
    assert_eq!(filhos.len(), 1, "um pedido para as que faltam");
    let c = &filhos[0];
    assert!(
        c.titulo.starts_with("Completar:") && c.titulo.contains("Faixa 3"),
        "{}",
        c.titulo
    );
    assert_eq!(c.laudo["faltam"][0]["numero"], "3");
    assert_eq!(c.consulta.as_deref(), Some("tower of power t.o.p"));
    let album = c.laudo["no_album"].as_str().unwrap();
    assert!(a.e.ajustes.colecao.join(album).is_dir(), "{album}");
    // o completar vai ao Soulseek (os plugins já não trouxeram)
    assert_eq!(a.rede.m().buscas, ["tower of power t.o.p"]);
}

#[test]
fn playlist_vira_um_pedido_por_faixa_e_o_dela_conclui() {
    let (mut a, plugin) = com_plugin("direta-playlist");
    let p =
        a.e.pedir(&PedidoDeBusca {
            consulta: "https://open.spotify.com/playlist/x",
            auto: true,
            origem: "celular",
            tipo: crate::busca::Tipo::Album,
            ..Default::default()
        })
        .unwrap();
    plugin.diz(Andamento::Lista(vec![
        "https://open.spotify.com/track/1".into(),
        "https://open.spotify.com/track/2".into(),
    ]));
    a.e.tique();
    assert_eq!(a.p(&p.id).estado, Estado::Concluido);
    let todos = a.e.pedidos.listar(&[Estado::Buscando], 50).unwrap();
    let mut filhos: Vec<&Pedido> = todos.iter().filter(|x| x.laudo["de_lista"] == p.id.as_str()).collect();
    filhos.sort_by_key(|x| x.consulta.clone());
    assert_eq!(filhos.len(), 2);
    assert_eq!(filhos[0].consulta.as_deref(), Some("https://open.spotify.com/track/1"));
    assert_eq!(filhos[0].origem, "celular");
    assert_eq!(filhos[0].laudo["busca"]["tipo"], "faixa");
    // cada faixa vai aos plugins pelo link dela
    let encomendas = plugin.0.lock().unwrap().0.clone();
    assert!(encomendas.iter().any(|e| e.consulta.ends_with("/track/2") && e.faixa));
}

/// A troca de versão das verificações da biblioteca (`so_plugins`): o plugin que não traz deixa sem resultado, e
/// o Soulseek nunca é procurado, nem identificado o link virando palavras; sem a fonte direta, também não.
#[test]
fn so_plugins_nunca_vai_ao_soulseek() {
    let pedido_troca = |a: &mut Amb, link: &str| {
        let mut extra = serde_json::Map::new();
        extra.insert("so_plugins".into(), json!(true));
        extra.insert("substitui".into(), json!("Banda - Disco"));
        a.pedir_com(PedidoDeBusca {
            consulta: link,
            tipo: crate::busca::Tipo::Faixa,
            auto: true,
            origem: "verificacao",
            extra,
            ..Default::default()
        })
    };
    let (mut a, plugin) = com_plugin("so-plugins");
    let p = pedido_troca(&mut a, "https://loja.example/faixa/1");
    assert_eq!(p.estado, Estado::Buscando);
    assert!(
        plugin.0.lock().unwrap().0.iter().all(|e| e.so_plugins),
        "a fonte sabe que é só plugins"
    );
    plugin.diz(Andamento::Identificou {
        consulta: "banda primeira".into(),
        incerto: false,
    });
    a.e.tique();
    plugin.diz(Andamento::Nada("não tem".into()));
    a.e.tique();
    a.fim_da_busca();
    assert_eq!(a.p(&p.id).estado, Estado::SemResultado);
    assert!(a.rede.m().buscas.is_empty(), "o Soulseek não foi procurado");

    // sem fonte direta nenhuma: também para aí
    let mut b = Amb::new("so-plugins-sem", vec![r("a")]);
    let p = pedido_troca(&mut b, "https://loja.example/faixa/2");
    assert_eq!(b.p(&p.id).estado, Estado::SemResultado);
    assert!(b.rede.m().buscas.is_empty());
}
