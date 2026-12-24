//! Os testes das verificações com o motor de verdade: o "só plugins", a troca e o desfazer, os pendentes (aceitar
//! por campo, ignorar, nunca mais sugerir) e o instrumental.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use core_meta::http::sentinela;
use core_pipeline::metadados::editor::{self, Campo, Edicao};

use super::fontes::FontesFalsas;
use super::*;
use crate::{Locais, Motor};

/// Um WAV de verdade, curto, 16 bits/44,1 kHz.
pub(super) fn wav(caminho: &Path) {
    let amostras = 4410u32;
    let dados = amostras * 2 * 2;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + dados).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&44_100u32.to_le_bytes());
    b.extend_from_slice(&(44_100u32 * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&dados.to_le_bytes());
    b.resize(b.len() + dados as usize, 0);
    std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
    std::fs::write(caminho, b).unwrap();
}

struct Palco {
    base: PathBuf,
    motor: Motor,
    faixas: Vec<Faixa>,
}

impl Drop for Palco {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// Um motor num perfil novo, com três faixas de verdade (números 1, 2 e 3) e as fontes falsas.
fn palco(nome: &str) -> Palco {
    let base = std::env::temp_dir().join(format!("verif-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let musica = base.join("musica");
    let mut caminhos = Vec::new();
    for (i, t) in ["primeira", "segunda", "terceira"].iter().enumerate() {
        let c = musica.join("Banda - Disco").join(format!("0{} {t}.wav", i + 1));
        wav(&c);
        let mut ed = Edicao::default();
        ed.campos.insert(Campo::Titulo, (*t).to_owned());
        ed.campos.insert(Campo::Artista, "Banda".into());
        ed.campos.insert(Campo::Album, "Disco".into());
        ed.campos.insert(Campo::Data, "2000".into());
        ed.campos.insert(Campo::Faixa, (i + 1).to_string());
        editor::aplicar(&c, &ed).unwrap();
        caminhos.push(c);
    }
    let motor = Motor::abrir(Locais::em(&base.join("dados"))).unwrap();
    motor
        .mudar_config(|c| {
            c.biblioteca.pastas = vec![musica.clone()];
            c.esteira.colecao = musica.clone();
            // as fontes abertas ligadas: mesmo assim, as verificações não as usam
            c.servicos.baixar_letras = true;
            c.servicos.metadados_musicbrainz = true;
        })
        .unwrap();
    motor.indexar().unwrap();
    motor.verificacoes_usar_fontes(Some(Arc::new(FontesFalsas)));
    let col = motor.colecao().unwrap();
    let mut faixas: Vec<Faixa> = col.faixas.iter().map(Faixa::da_colecao).collect();
    faixas.sort_by_key(|f| f.numero);
    assert_eq!(faixas.len(), 3, "as três faixas na coleção");
    Palco { base, motor, faixas }
}

#[test]
fn so_plugins_nunca_toca_o_soulseek_nem_as_fontes_abertas() {
    let p = palco("so-plugins");
    // os modos automáticos ligados também: aplicar não pode ir às fontes abertas
    p.motor
        .mudar_config(|c| {
            c.verificacoes.letras_sozinho = true;
            c.verificacoes.versoes_sozinho = true;
        })
        .unwrap();
    let antes = sentinela::toques_aqui();
    let pr = Progresso::default();
    p.motor.verificar(&pr);
    assert!(pr.fim.load(Ordering::Relaxed));
    assert_eq!(pr.feitas.load(Ordering::Relaxed), 3);
    assert_eq!(
        sentinela::toques_aqui(),
        antes,
        "a verificação automática tentou usar o Soulseek ou uma fonte aberta"
    );
    assert!(!sentinela::ativa(), "a guarda sai junto com a verificação");
}

#[test]
fn a_guarda_pega_quem_sai_dos_plugins() {
    // a prova de que o teste acima mede alguma coisa: dentro da guarda, o LRCLIB e o Soulseek são recusados
    let p = palco("guarda");
    let antes = sentinela::toques_aqui();
    {
        let _so = core_meta::http::sentinela::SoPlugins::entrar();
        assert!(core_meta::lrclib::buscar("Banda", "primeira", "Disco", 1).is_err());
        assert_eq!(
            p.motor.soulseek_buscar("Banda primeira", crate::soulseek::Modo::Global),
            None
        );
        // a busca de letras de sempre (que usa o LRCLIB) também é pega
        let f = core_store::servicos::FaixaSemLetra {
            caminho: p.faixas[0].caminho.clone(),
            titulo: "primeira".into(),
            artistas: "Banda".into(),
            album: "Disco".into(),
            duracao_ms: 100,
        };
        let _ = p.motor.letra_melhor(&f, &AtomicBool::new(false));
    }
    assert!(sentinela::toques_aqui() >= antes + 3, "a guarda contou as três");
    assert!(!sentinela::ativa());
}

#[test]
fn pendentes_aceitar_por_campo_ignorar_e_nunca_mais() {
    let p = palco("pendentes");
    let pr = Progresso::default();
    p.motor.verificar(&pr);
    let e = p.motor.verificacoes();
    let resumo = e.resumo.clone().unwrap();
    assert_eq!(resumo.faixas, 3);
    // versões: WAV 16/44,1 → FLAC 24/96, a do mesmo álbum
    let v: Vec<&Pendente> = e.pendentes.iter().filter(|x| x.tipo() == Tipo::Versoes).collect();
    assert_eq!(v.len(), 3);
    match &v[0].achado {
        Achado::Versao {
            antes,
            depois,
            album,
            tamanho_antes,
            tamanho_depois,
            ..
        } => {
            assert_eq!(antes.descrever(), "WAV 16/44.1");
            assert_eq!(depois.descrever(), "FLAC 24/96");
            assert_eq!(album, "Disco", "no empate de qualidade, o mesmo master");
            assert!(*tamanho_antes > 0 && *tamanho_depois > 0);
        }
        a => panic!("{a:?}"),
    }
    // metadados: título com maiúscula, ano e gênero diferentes
    let d = e
        .pendentes
        .iter()
        .find(|x| x.tipo() == Tipo::Metadados && x.caminho == p.faixas[0].caminho)
        .unwrap();
    let Achado::Dados { diferencas, .. } = &d.achado else {
        panic!()
    };
    let campos: Vec<CampoV> = diferencas.iter().map(|x| x.campo).collect();
    assert_eq!(campos, vec![CampoV::Titulo, CampoV::Ano, CampoV::Genero]);
    // letras: 1 → simples, 2 → instrumental (ok, não pendente), 3 → sincronizada
    let l: Vec<&Pendente> = e.pendentes.iter().filter(|x| x.tipo() == Tipo::Letras).collect();
    assert_eq!(l.len(), 2);
    assert_eq!(resumo.instrumentais, 1);
    assert!(
        p.motor
            .letra_online(&p.faixas[1].caminho)
            .is_some_and(|g| g.instrumental),
        "o plugin disse instrumental: a faixa fica ok"
    );

    // aceitar só o título: o arquivo muda nesse campo e o resto continua pendente
    p.motor
        .verificacao_aceitar(&d.id, &Parte::Campos(vec![CampoV::Titulo]))
        .unwrap();
    let tags = editor::ler(Path::new(&p.faixas[0].caminho));
    assert_eq!(tags[&Campo::Titulo], "Primeira");
    assert_eq!(tags[&Campo::Data], "2000", "o ano não foi aceito");
    let e = p.motor.verificacoes();
    let d = e.pendentes.iter().find(|x| x.id == d.id).unwrap();
    let Achado::Dados { diferencas, .. } = &d.achado else {
        panic!()
    };
    assert_eq!(diferencas.len(), 2);

    // aceitar a letra sincronizada: guardada no banco, nunca no arquivo
    let sinc = e
        .pendentes
        .iter()
        .find(|x| matches!(x.achado, Achado::Letra { sincronizada: true, .. }))
        .unwrap()
        .clone();
    p.motor.verificacao_aceitar(&sinc.id, &Parte::Tudo).unwrap();
    assert!(p.motor.letra_online(&sinc.caminho).unwrap().sincronizada.is_some());

    // nunca mais sugerir a versão da primeira; ignorar a da segunda
    let v1 = id_de(Tipo::Versoes, &p.faixas[0].caminho);
    let v2 = id_de(Tipo::Versoes, &p.faixas[1].caminho);
    p.motor.verificacao_nunca(std::slice::from_ref(&v1));
    p.motor.verificacao_ignorar(std::slice::from_ref(&v2));
    let pr = Progresso::default();
    p.motor.verificar(&pr);
    let e = p.motor.verificacoes();
    assert!(!e.pendentes.iter().any(|x| x.id == v1), "nunca mais");
    assert!(e.pendentes.iter().any(|x| x.id == v2), "ignorada volta na próxima");
    // o ano e o gênero recusados também não voltam
    let d = e.pendentes.iter().find(|x| x.id == d.id).unwrap().clone();
    p.motor.verificacao_nunca(std::slice::from_ref(&d.id));
    p.motor.verificar(&Progresso::default());
    assert!(!p.motor.verificacoes().pendentes.iter().any(|x| x.id == d.id));
    assert!(p.motor.verificacao_esquecer_nunca() >= 3);
}

#[test]
fn instrumental_marcado_a_mao_e_ok() {
    let p = palco("instrumental");
    let primeira = p.faixas[0].caminho.clone();
    p.motor.verificacao_instrumental(&primeira, true);
    let pr = Progresso::default();
    p.motor.verificar(&pr);
    let e = p.motor.verificacoes();
    assert!(
        !e.pendentes
            .iter()
            .any(|x| x.caminho == primeira && x.tipo() == Tipo::Letras)
    );
    // a primeira (marcada) e a segunda (o plugin disse instrumental)
    assert_eq!(e.resumo.unwrap().instrumentais, 2);
    // desmarcar volta a procurar
    p.motor.verificacao_instrumental(&primeira, false);
    p.motor.verificar(&Progresso::default());
    assert!(
        p.motor
            .verificacoes()
            .pendentes
            .iter()
            .any(|x| x.caminho == primeira && x.tipo() == Tipo::Letras)
    );
}

#[test]
fn cancelar_e_pausar() {
    let p = palco("cancelar");
    let pr = Progresso::default();
    pr.cancelar.store(true, Ordering::Relaxed);
    p.motor.verificar(&pr);
    assert_eq!(pr.feitas.load(Ordering::Relaxed), 0);
    assert!(p.motor.verificacoes().resumo.unwrap().cancelada);
    // pausada, não anda; solta, termina
    let pr = Arc::new(Progresso::default());
    pr.pausar.store(true, Ordering::Relaxed);
    let (m, p2) = (p.motor.clone(), pr.clone());
    let t = std::thread::spawn(move || m.verificar(&p2));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(pr.feitas.load(Ordering::Relaxed), 0);
    pr.pausar.store(false, Ordering::Relaxed);
    t.join().unwrap();
    assert_eq!(pr.feitas.load(Ordering::Relaxed), 3);
}

#[test]
fn trocar_sem_esteira_diz_por_que_e_desfazer_devolve_a_antiga() {
    let p = palco("troca");
    p.motor.verificar(&Progresso::default());
    let v = id_de(Tipo::Versoes, &p.faixas[0].caminho);
    let err = p.motor.verificacao_aceitar(&v, &Parte::Tudo).unwrap_err();
    assert!(err.contains("esteira"), "{err}");
    assert!(
        p.motor.verificacoes().pendentes.iter().any(|x| x.id == v),
        "continua pendente"
    );

    // o desfazer, com os arquivos: a velha foi para _substituidos ao chegar a nova
    let colecao = p.base.join("musica");
    let velha = PathBuf::from(&p.faixas[0].caminho);
    let agora: jiff::Timestamp = "2026-12-22T10:00:00Z".parse().unwrap();
    let guardada = core_pipeline::substituir::aposentar_arquivos(
        std::slice::from_ref(&velha),
        &colecao,
        "Banda - primeira",
        agora,
    )
    .unwrap()
    .unwrap();
    assert!(!velha.exists());
    let nova = colecao.join("Banda - Disco [24-96]").join("01 primeira.flac");
    std::fs::create_dir_all(nova.parent().unwrap()).unwrap();
    std::fs::write(&nova, b"nova").unwrap();
    let laudo = serde_json::json!({
        "substitui": "Banda - Disco",
        "substitui_nome": "Banda - primeira",
        "substituido_em": guardada.to_string_lossy(),
    });
    let r = desfazer_troca(&colecao, &laudo, std::slice::from_ref(&nova), agora).unwrap();
    assert_eq!(r, Desfeito::Voltou(vec![velha.clone()]));
    assert!(velha.is_file(), "a antiga voltou para onde estava");
    assert!(!nova.exists(), "a nova saiu da coleção");
    let guardadas = arquivos_em(&colecao.join(core_pipeline::organizar::SUBSTITUIDOS));
    assert_eq!(
        guardadas.len(),
        1,
        "e está em _substituidos, não apagada: {guardadas:?}"
    );
    assert_eq!(std::fs::read(&guardadas[0]).unwrap(), b"nova");
    // antes de chegar, desfazer só cancela
    assert_eq!(
        desfazer_troca(&colecao, &serde_json::json!({"substitui": "x"}), &[], agora).unwrap(),
        Desfeito::SoCancelou
    );
}

#[test]
fn um_flac_falso_ganha_ate_de_um_mp3_melhor() {
    let f = Faixa {
        caminho: "a.flac".into(),
        formato: "flac".into(),
        bits: 16,
        taxa: 44_100,
        kbps: 900,
        ..Faixa::default()
    };
    assert!(f.nivel().sem_perdas);
    let falso = Faixa { fonte_kbps: 128, ..f };
    assert!(!falso.nivel().sem_perdas);
    assert_eq!(falso.nivel().kbps, 128);
}

const MINHA: &str = "[00:01.00]O barco foi\n[00:05.00]volta já\n";

/// O tempo das palavras de [`MINHA`], com as linhas começando `atraso` ms depois.
fn palavras_da_minha(atraso: u64) -> String {
    use core_meta::letras::{Letra, Palavra, interpretar};
    let Some(Letra::Sincronizada(minha)) = interpretar(MINHA) else {
        panic!()
    };
    let mut novas = minha.clone();
    for (l, ps) in novas.iter_mut().zip([
        &[("O ", 0), ("barco ", 300), ("foi", 900)][..],
        &[("volta ", 0), ("já", 400)][..],
    ]) {
        l.inicio_ms += atraso;
        l.palavras = ps
            .iter()
            .map(|(t, d)| Palavra {
                inicio_ms: l.inicio_ms + d,
                texto: (*t).into(),
            })
            .collect();
    }
    core_meta::letra_palavras::escrever(&minha, &novas)
}

fn da_faixa(f: &Faixa) -> core_store::servicos::FaixaSemLetra {
    core_store::servicos::FaixaSemLetra {
        caminho: f.caminho.clone(),
        titulo: f.titulo.clone(),
        artistas: format!(";{};", f.artista),
        album: f.album.clone(),
        duracao_ms: f.duracao_ms,
    }
}

fn linhas_de(p: &Palco, f: &Faixa) -> Vec<core_meta::letras::Linha> {
    match p.motor.letra_da_faixa(&f.caminho) {
        Some((core_meta::letras::Letra::Sincronizada(v), _)) => v,
        x => panic!("{x:?}"),
    }
}

/// O tempo das palavras entra sem trocar a letra da pessoa (o `.lrc` fica igual, byte a byte), e dá para desfazer.
#[test]
fn as_palavras_entram_sem_trocar_a_letra() {
    use core_meta::lrclib::Palavras;
    let p = palco("palavras");
    let f = &p.faixas[0];
    let lrc = Path::new(&f.caminho).with_extension("lrc");
    std::fs::write(&lrc, MINHA).unwrap();
    assert!(p.motor.palavras_devidas(&f.caminho));
    let certas = || Some(Palavras::Certas(palavras_da_minha(0)));
    let r = p.motor.receber_palavras(&da_faixa(f), &linhas_de(&p, f), certas());
    assert_eq!(r, crate::letras::Resultado::Palavras);
    let l = linhas_de(&p, f);
    assert_eq!(l[0].palavras[1].inicio_ms, 1300);
    assert_eq!((l[0].texto.as_str(), l[0].inicio_ms), ("O barco foi", 1000));
    assert_eq!(std::fs::read_to_string(&lrc).unwrap(), MINHA);
    assert!(
        p.motor.letra_online(&f.caminho).is_none(),
        "a letra dela não foi trocada"
    );
    // já tem: não procura outra vez (sem rede no teste, um pedido daria erro)
    let nada = AtomicBool::new(false);
    let r = p.motor.melhorar_letra(&da_faixa(f), false, &nada).unwrap();
    assert_eq!(r, crate::letras::Resultado::JaTinha);

    // desfazer: por linha de novo, e o app não volta a procurar sozinho
    p.motor.letra_por_linha(std::slice::from_ref(&f.caminho));
    assert!(linhas_de(&p, f).iter().all(|l| l.palavras.is_empty()));
    assert!(!p.motor.palavras_devidas(&f.caminho));

    // outra letra no lugar: o tempo guardado da de antes não serve para ela
    p.motor.receber_palavras(&da_faixa(f), &linhas_de(&p, f), certas());
    std::fs::write(&lrc, "[00:01.00]Outra letra\n[00:05.00]daqui\n").unwrap();
    assert!(linhas_de(&p, f).iter().all(|l| l.palavras.is_empty()));
}

/// O tempo que mudaria a hora das linhas só é sugerido: fica em Verificações, a rodada dos plugins não o tira, e só
/// vale depois de a pessoa aceitar.
#[test]
fn o_tempo_que_muda_as_linhas_e_so_sugestao() {
    use core_meta::lrclib::Palavras;
    let p = palco("palavras-sugeridas");
    let f = &p.faixas[0];
    std::fs::write(Path::new(&f.caminho).with_extension("lrc"), MINHA).unwrap();
    let mudam = || Some(Palavras::MudamLinhas(palavras_da_minha(1500)));
    let r = p.motor.receber_palavras(&da_faixa(f), &linhas_de(&p, f), mudam());
    assert_eq!(r, crate::letras::Resultado::Sugerida);
    assert_eq!(linhas_de(&p, f)[0].inicio_ms, 1000, "nada muda sem a pessoa");
    let id = id_de(Tipo::Letras, &f.caminho);
    p.motor.verificar(&Progresso::default());
    let pend = p.motor.verificacoes().pendentes.into_iter().find(|x| x.id == id);
    let Some(Achado::Letra { texto, antes: 2, .. }) = pend.map(|x| x.achado) else {
        panic!("a sugestão sumiu")
    };
    // a 2.5.1 lê este arquivo e guardaria `texto` como letra: é um `.lrc` inteiro
    assert!(core_meta::letras::interpretar(&texto).is_some_and(|l| l.rica()));

    p.motor.verificacao_aceitar(&id, &Parte::Tudo).unwrap();
    let l = linhas_de(&p, f);
    assert_eq!((l[0].inicio_ms, l[0].palavras[2].inicio_ms), (2500, 3400));
    p.motor.letra_por_linha(std::slice::from_ref(&f.caminho));
    assert_eq!(linhas_de(&p, f)[0].inicio_ms, 1000);

    // "nunca mais" vale também para esta sugestão
    p.motor.receber_palavras(&da_faixa(f), &linhas_de(&p, f), mudam());
    p.motor.verificacao_nunca(std::slice::from_ref(&id));
    let r = p.motor.receber_palavras(&da_faixa(f), &linhas_de(&p, f), mudam());
    assert_eq!(r, crate::letras::Resultado::Nada);
    assert!(!p.motor.verificacoes().pendentes.iter().any(|x| x.id == id));
}

/// Letra nova com as palavras: as duas ficam guardadas, e a letra é a mesma que a 2.5.1 guardaria.
#[test]
fn letra_nova_chega_com_as_palavras() {
    let p = palco("palavras-nova");
    let f = &p.faixas[1];
    let g = LetraGuardada {
        sincronizada: Some(MINHA.into()),
        achou: true,
        quando: agora(),
        ..Default::default()
    };
    p.motor.com_banco(|b| b.gravar_letra_online(&f.caminho, &g)).unwrap();
    p.motor.guardar_palavras(&f.caminho, Some(palavras_da_minha(0)), false);
    assert_eq!(linhas_de(&p, f)[0].palavras.len(), 3);
    assert_eq!(p.motor.letra_online(&f.caminho).unwrap(), g);
    // a procura em massa não volta a esta, mas olha as que não têm letra
    let v = p
        .motor
        .com_banco(|b| b.faixas_para_letras(false, agora() - 10))
        .unwrap();
    assert_eq!(v.len(), 2);
    // com a busca desligada, nada é procurado
    p.motor.mudar_config(|c| c.servicos.baixar_letras = false).unwrap();
    assert!(!p.motor.palavras_devidas(&p.faixas[2].caminho));
}
