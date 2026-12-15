//! Depois do login aceito, o cliente confere a própria conta (WatchUser do próprio nome).

mod comum;

use comum::*;
use slsk_client::Evento;
use slsk_net::falso::ServidorFalso;

#[tokio::test]
async fn conta_nova_fica_ativa() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (c, _p) = cliente(&fs, "recem_criada").await;
    let e = esperar(&c, |e| matches!(e, Evento::Conta { .. })).await;
    assert!(matches!(e, Evento::Conta { ativa: true }));
}

#[tokio::test]
async fn login_aceito_sem_conta_avisa() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    fs.sem_registro(true);
    let (c, _p) = cliente(&fs, "fantasma").await;
    let e = esperar(&c, |e| matches!(e, Evento::Conta { .. })).await;
    assert!(matches!(e, Evento::Conta { ativa: false }));
}
