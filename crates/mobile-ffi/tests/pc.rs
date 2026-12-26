//! O celular inteiro (a biblioteca e o aparelho do app Android) com um motor de verdade do outro lado: lê a coleção,
//! casa com os arquivos daqui, ouve pelo proxy, e o uso vai e volta sem se perder.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use audiophile_nucleo::biblioteca::{Biblioteca, FaixaInfo, FaseVarredura, OuvinteVarredura, abrir_biblioteca};
use audiophile_nucleo::ouvir::PreferenciaDeSom;
use audiophile_nucleo::{Aparelho, RedeAparelho, parear_aparelho};
use engine::{Locais, Motor};

fn ruido(segundos: usize) -> Vec<i32> {
    let mut s = 0x9e37_79b9_7f4a_7c15u64;
    (0..segundos * 44_100 * 2)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 52) as i32 - 2048
        })
        .collect()
}

fn tags(titulo: &str, n: usize) -> Vec<(String, String)> {
    [
        ("ARTIST", "Ágata"),
        ("ALBUMARTIST", "Ágata"),
        ("ALBUM", "Disco"),
        ("TITLE", titulo),
        ("TRACKNUMBER", &n.to_string()),
    ]
    .iter()
    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
    .collect()
}

fn flac(p: &Path, titulo: &str, n: usize) {
    flac_de(p, titulo, n, 3);
}

fn flac_de(p: &Path, titulo: &str, n: usize, segundos: usize) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let mut w = core_pipeline::flac::EscritorFlac::novo(p, 44_100, 2, 16, &tags(titulo, n), &[]).unwrap();
    w.escrever(&ruido(segundos)).unwrap();
    w.terminar().unwrap();
}

struct Mudo;
impl OuvinteVarredura for Mudo {
    fn andamento(&self, _: FaseVarredura, _: u32, _: u32) {}
}

struct Palco {
    dir: PathBuf,
    m: Motor,
    rt: tokio::runtime::Runtime,
    ap: Arc<Aparelho>,
    bib: Arc<Biblioteca>,
    musica: PathBuf,
}

/// O PC tem "Um", "Dois" e "Três"; o celular já tinha "Dois" (do usuário), com uso.
fn palco(nome: &str) -> Palco {
    let dir = std::env::temp_dir().join(format!("celular-pc-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let col = dir.join("col");
    for (n, t) in ["Um", "Dois", "Três"].iter().enumerate() {
        flac(&col.join(format!("Ágata/Disco/0{} {t}.flac", n + 1)), t, n + 1);
    }
    let musica = dir.join("celular/Musica");
    flac(&musica.join("solta.flac"), "Dois", 2);
    let m = Motor::abrir(Locais::em(&dir.join("dados"))).unwrap();
    m.mudar_config(|c| {
        c.rede.ligada = true;
        c.esteira.colecao = col.clone();
        c.esteira.prontos = dir.join("prontos");
        c.biblioteca.pastas = vec![col.clone()];
    })
    .unwrap();
    m.indexar().unwrap();
    assert!(m.remoto_ligar_com(sync::ponto::Rede::Loopback).unwrap());
    let rt = tokio::runtime::Runtime::new().unwrap();
    let r = m.remoto().unwrap();
    let ends = r.servidor().endereco().ip_addrs().map(ToString::to_string).collect();
    let p = rt
        .block_on(parear_aparelho(
            dir.join("celular/aparelho").to_string_lossy().into_owned(),
            RedeAparelho::Loopback,
            r.servidor().convite().link(),
            "Pixel".into(),
            "celular".into(),
            ends,
            0,
        ))
        .unwrap();
    assert!(r.servidor().permitir(&p.aparelho.id()));
    let bib = abrir_biblioteca(dir.join("celular/dados").to_string_lossy().into_owned()).unwrap();
    Palco {
        dir,
        m,
        rt,
        ap: p.aparelho,
        bib,
        musica,
    }
}

impl Palco {
    fn varrer(&self) {
        let p = self.musica.to_string_lossy().into_owned();
        self.bib.varrer(vec![p], false, Arc::new(Mudo)).unwrap();
    }
    fn faixa(&self, titulo: &str) -> FaixaInfo {
        let c = self.bib.colecao().unwrap();
        let v: Vec<_> = c.faixas.into_iter().filter(|f| f.titulo == titulo).collect();
        assert_eq!(v.len(), 1, "{titulo}: {v:?}");
        v[0].clone()
    }
    fn ler(&self) -> audiophile_nucleo::biblioteca::LeituraDoPc {
        self.rt
            .block_on(self.bib.clone().atualizar_do_pc(self.ap.clone(), 0))
            .unwrap()
    }
}

#[test]
fn a_colecao_do_pc_no_celular() {
    let p = palco("colecao");
    p.bib
        .definir_pasta_sync(p.musica.to_string_lossy().into_owned())
        .unwrap();
    p.varrer();
    let antes = p.faixa("Dois");
    p.bib.tocou(antes.caminho.clone(), 3000).unwrap();
    p.bib.amar(vec![antes.caminho.clone()], true).unwrap();
    p.bib.criar_playlist("L".into(), vec![antes.caminho.clone()]).unwrap();

    let r = p.ler();
    assert!(r.suportado && r.mudou, "{r:?}");
    assert_eq!((r.recebidas, r.total, r.sairam), (3, 3, 0));
    let c = p.bib.colecao().unwrap();
    assert_eq!(
        (c.faixas.len(), c.albuns.len()),
        (3, 1),
        "a do usuário não aparece duas vezes"
    );
    let a = p.bib.buscar("Ágata".into(), 10).unwrap();
    assert_eq!(a.artistas, ["Ágata"]);
    let primeira = &c.faixas[c.albuns[0].faixas[0] as usize].caminho;
    assert_eq!(
        p.bib.buscar("Disco".into(), 10).unwrap().albuns,
        std::slice::from_ref(primeira)
    );
    let pg = p.bib.pagina_artista("Ágata".into()).unwrap();
    let grupos = [&pg.albuns, &pg.singles, &pg.coletaneas, &pg.participacoes];
    assert_eq!(grupos.into_iter().flatten().collect::<Vec<_>>(), [primeira]);
    assert_eq!(pg.ordem_tocar.len(), 3);
    let dois = p.faixa("Dois");
    let parecidas = p.bib.parecidas(dois.caminho.clone(), 5, 7, vec![]).unwrap();
    assert!(parecidas.iter().all(|x| c.faixas.iter().any(|f| f.caminho == *x)) && !parecidas.contains(&dois.caminho));
    assert!(dois.do_pc && dois.propria && dois.tocadas == 1 && dois.amada);
    assert_eq!(dois.local.as_deref(), Some(antes.caminho.as_str()));
    assert!(p.faixa("Um").local.is_none());
    assert_eq!(p.bib.playlists().unwrap()[0].faixas, vec![dois.caminho.clone()]);
    assert_eq!(p.bib.canonizar(vec![antes.caminho.clone()]), vec![dois.caminho.clone()]);
    let s = p.bib.situacao_do_pc();
    assert_eq!((s.lida, s.faixas, s.no_celular, s.proprias), (true, 3, 1, 1));

    // o que tocou e o "Amei" chegam ao PC uma vez só, e não voltam mudados
    let mandar = || p.rt.block_on(p.bib.clone().mandar_ao_pc(p.ap.clone(), 0)).unwrap();
    assert_eq!(mandar(), 2);
    assert_eq!(mandar(), 0);
    let no_pc =
        p.m.com_banco(|b| b.linhas_colecao())
            .unwrap()
            .into_iter()
            .find(|l| l.titulo == "Dois")
            .unwrap();
    assert!(no_pc.amada);
    assert_eq!(p.m.com_banco(|b| b.historico(10)).unwrap().len(), 1);
    p.ler();
    let r = p.ler();
    assert!(r.suportado && !r.mudou, "{r:?}");
    assert!(p.faixa("Dois").amada);

    // ouvir "Um", que só o PC tem
    let um = p.faixa("Um");
    let info = p.bib.faixa_do_pc(um.caminho.clone()).unwrap();
    assert!(info.local.is_none() && !info.rev.is_empty());
    let som = p.rt.block_on(p.ap.ligar_som()).unwrap();
    let pref = PreferenciaDeSom {
        em_casa: "original".into(),
        fora: "opus160".into(),
        economizar: false,
    };
    let f = som.fluxo(info.id.clone(), pref.clone(), 0, true);
    assert_eq!((f.qualidade.as_str(), f.lugar.as_str()), ("original", "local"));
    let b = buscar(&f.url);
    assert_eq!(b, std::fs::read(p.dir.join("col/Ágata/Disco/01 Um.flac")).unwrap());
    assert!(som.numeros().bytes_diretos >= b.len() as u64);
    // prever a qualidade não mexe na que está decidida
    let baixa = PreferenciaDeSom {
        em_casa: "opus96".into(),
        ..pref.clone()
    };
    assert_eq!(
        som.fluxo_previsto(info.id.clone(), baixa.clone(), 0).qualidade,
        "opus96"
    );
    assert!(
        !som.vale_refazer(info.id.clone(), pref.clone(), 0, true),
        "o caminho é o mesmo"
    );
    // a qualidade não muda no meio da faixa, mesmo que a preferência mude
    let leve = PreferenciaDeSom {
        economizar: true,
        ..pref
    };
    assert_eq!(som.fluxo(info.id.clone(), leve.clone(), 0, false).qualidade, "original");
    assert_eq!(som.fluxo(info.id, leve, 0, true).qualidade, "opus64");
    let d: serde_json::Value = serde_json::from_str(&p.rt.block_on(p.ap.diagnostico(0))).unwrap();
    assert!(
        d["lugar"] == "local" && d["pc"].is_object() && d["erro"].is_null(),
        "{d}"
    );

    // o arquivo do usuário sai do celular: a faixa fica, com o uso
    std::fs::remove_file(&antes.caminho).unwrap();
    p.varrer();
    let dois = p.faixa("Dois");
    assert!(dois.local.is_none() && dois.tocadas == 1 && dois.amada);
    // "Três" sai da coleção do PC
    std::fs::remove_file(p.dir.join("col/Ágata/Disco/03 Três.flac")).unwrap();
    p.m.indexar().unwrap();
    p.m.catalogo_do_celular().unwrap();
    let r = p.ler();
    assert_eq!((r.sairam, r.total), (1, 2), "{r:?}");
    assert_eq!(p.bib.colecao().unwrap().faixas.len(), 2);

    p.bib.esquecer_pc().unwrap();
    assert!(p.bib.colecao().unwrap().faixas.is_empty());
    p.m.remoto_desligar();
    let _ = std::fs::remove_dir_all(&p.dir);
}

/// O arquivo no lugar de uma faixa do PC só toca no lugar dela se for a mesma música: aqui o PC trocou o que havia no
/// "01", e o celular ainda tem o de antes, com o mesmo nome de arquivo.
#[test]
fn o_arquivo_de_outra_musica_no_mesmo_lugar_nao_toca_no_lugar_dela() {
    let p = palco("lugar");
    for (n, t) in ["Um", "Dois"].iter().enumerate() {
        flac(
            &p.dir.join(format!("prontos/Ágata/Disco/0{} {t}.flac", n + 1)),
            t,
            n + 1,
        );
    }
    let aqui = |nome: &str| p.musica.join("Ágata/Disco").join(nome);
    flac_de(&aqui("01 Um.flac"), "Outra", 1, 5);
    flac(&aqui("02 Dois.flac"), "Dois", 2);
    std::fs::remove_file(p.musica.join("solta.flac")).unwrap();
    p.bib
        .definir_pasta_sync(p.musica.to_string_lossy().into_owned())
        .unwrap();
    p.varrer();
    p.ler();
    let (um, dois) = (p.faixa("Um"), p.faixa("Dois"));
    assert!(dois.local.is_some(), "a que é a mesma continua no celular");
    assert_eq!(um.local, None);
    assert!(
        p.faixa("Outra").local.is_none() && !p.faixa("Outra").do_pc,
        "a da pessoa segue na coleção"
    );
    assert!(aqui("01 Um.flac").is_file());
    let som = p.rt.block_on(p.ap.ligar_som()).unwrap();
    let pref = PreferenciaDeSom {
        em_casa: "original".into(),
        fora: "opus160".into(),
        economizar: false,
    };
    let id = p.bib.faixa_do_pc(um.caminho).unwrap().id;
    let b = buscar(&som.fluxo(id, pref, 0, true).url);
    assert_eq!(b, std::fs::read(p.dir.join("col/Ágata/Disco/01 Um.flac")).unwrap());
    p.m.remoto_desligar();
    let _ = std::fs::remove_dir_all(&p.dir);
}

/// Um GET simples, como o do player.
fn buscar(url: &str) -> Vec<u8> {
    use std::io::{Read, Write};
    let resto = url.strip_prefix("http://").unwrap();
    let (host, caminho) = resto.split_once('/').unwrap();
    let mut s = std::net::TcpStream::connect(host).unwrap();
    write!(
        s,
        "GET /{caminho} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut b = Vec::new();
    s.read_to_end(&mut b).unwrap();
    let i = b.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    b.split_off(i + 4)
}
