//! `audiophile`: o motor sem janela.
//!
//!   audiophile indexar [PASTA...]    põe as pastas na coleção (se dadas) e revê tudo
//!   audiophile buscar TERMO...       busca na coleção
//!   audiophile estado                números da coleção e arquivos com erro
//!   audiophile pastas                pastas da coleção
//!   audiophile tirar PASTA           tira uma pasta da coleção (os arquivos ficam)
//!   audiophile observar              revê e fica olhando as pastas (Ctrl+C para sair)
//!   audiophile diagnostico [ZIP]     gera o pacote de diagnóstico
//!
//! Opção geral: `--dados PASTA` guarda configuração e dados nessa pasta.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use core_model::Event;
use core_model::trava::Trava as _;
use engine::{Locais, Motor, logs};

#[path = "audiophile/converter.rs"]
mod converter;

const AJUDA: &str = "\
audiophile — o motor do Audiophile, sem janela

uso:
  audiophile indexar [PASTA...]   põe as pastas na coleção (se dadas) e revê tudo
  audiophile buscar TERMO...      busca na coleção
  audiophile estado               números da coleção e arquivos com erro
  audiophile pastas               pastas da coleção
  audiophile tirar PASTA          tira uma pasta da coleção (os arquivos ficam)
  audiophile observar             revê e fica olhando as pastas (Ctrl+C para sair)
  audiophile diagnostico [ZIP]    gera o pacote de diagnóstico
  audiophile playlists            playlists e listas inteligentes
  audiophile importar ARQUIVO     importa uma playlist (.m3u8, .m3u, .xspf, .csv, .json, .txt)
  audiophile exportar ID DESTINO  exporta a playlist ID (o formato vem da extensão do destino)
  audiophile estrelas ARQ N       grava N estrelas (0 apaga) no próprio arquivo e relê
  audiophile baixar [SEGUNDOS]    roda os downloads em segundo plano (letras, MusicBrainz, capas,
                                  artistas) por um tempo (padrão 60 s) e conta o que chegou
  audiophile servicos             estado dos serviços (Last.fm, ListenBrainz, Discord, letras)
  audiophile saidas               saídas de áudio
  audiophile verificar ALVO...    decodifica tudo e confere a integridade (só lê; MD5 do FLAC)
  audiophile espectro ALVO...     procura FLAC falso (corte de MP3/AAC/Opus, falso 24 bits, amostragem falsa)
  audiophile tenho ARTISTA [ÁLBUM] [FAIXA]
                                  o que a coleção da esteira já tem (pela biblioteca)
  audiophile converter ORIGEM DESTINO --to FORMATO [opções]
                                  converte uma pasta (opus, mp3, m4a, flac, ogg, wav, alac);
                                  `audiophile converter --help` lista as opções
  audiophile esteira              pedidos da esteira, os mais recentes primeiro
  audiophile esteira avisar PASTA leva uma pasta (ou arquivo) pela esteira agora
  audiophile esteira ligar [COLEÇÃO [PRONTOS [RECEBIDOS]]]
                                  liga a esteira (e grava as pastas dadas); desligar desliga
  audiophile esteira rodar        roda a esteira sem janela até Ctrl+C (não junto com o app aberto)
  audiophile esteira ver ID       o pedido com a linha do tempo
  audiophile esteira tentar ID    tenta de novo (erro, quarentena)
  audiophile esteira aceitar ID   aceita o que está na quarentena e segue
  audiophile esteira cancelar ID  cancela
  audiophile esteira revisar ID [N... | todas | descartar]
                                  metadados incertos do pedido: sem mais nada lista; com números
                                  (ou todas) grava esses e descarta os outros; descartar joga fora
  audiophile esteira candidatos ID  os candidatos da busca (pedido feito pelo celular)
  audiophile esteira escolher ID CANDIDATO   baixa o candidato
  audiophile esteira trocar ID [CANDIDATO]   outra fonte (a mesma pasta em outro usuário)
  audiophile esteira wishlist ID  pedido sem resultado vai para a wishlist
  audiophile esteira melhorar PASTA [ÁLBUM] [--wishlist]   busca uma versão de qualidade maior
  audiophile esteira completar PASTA [ÁLBUM]  pede as faixas que faltam (MusicBrainz)
  audiophile esteira faltando ARTISTA  álbuns de estúdio que a coleção não tem (MusicBrainz)
  audiophile curadoria [confirmar] uma rodada: remoção propagada, biblioteca.json, estatísticas,
                                  playlists com o celular, limpeza das lixeiras (confirmar: tira a
                                  trava de muita coisa de uma vez)
  audiophile curadoria apagar PASTA|ARQUIVO...  apaga um álbum para a lixeira (30 dias)
  audiophile status               o estado da esteira e dos aparelhos (o --hub-status do Python)
  audiophile aparelhos            os aparelhos pareados (celular, outro PC)
  audiophile aparelhos ligar|desligar  aceitar aparelhos pelo canal iroh (vale ao abrir o app)
  audiophile aparelhos convite    o QR e o link para parear um aparelho
  audiophile aparelhos novo-codigo  troca o código (o QR anterior para de valer)
  audiophile aparelhos permitir|revogar|esquecer ID  (o começo do ID basta)
  audiophile aparelhos escolher ID [tudo|nada] [artista=X] [album=PASTA] [playlist=NOME] [mais=N]
                                  [musica=ARQUIVO] [playlist-musicas=NOME] [mais-musicas=N]
                                  [curtidas] [pedidos] (estas levam só a música, não o álbum)
                                  [limite=MB] [limpeza=MESES]   o que vai para o aparelho (sem mais
                                  nada mostra a escolha de agora); nada começa do zero
  audiophile aparelhos servir     o canal sem janela até Ctrl+C (com a esteira, se ligada)
  audiophile migrar [origens|simular|aplicar|trocar [confirmar]|desfazer [PONTO]|pontos] [--origens DIR]
                                  traz o Dopamine, o Nicotine+ e o Audiophile antigo (R8): origens
                                  mostra o que achou; simular lê tudo e mostra o relatório sem gravar;
                                  aplicar guarda um ponto de volta e aplica (com o app fechado);
                                  desfazer volta ao ponto (o mais novo, se nenhum for dado)
  audiophile atualizacoes | --check-updates
                                  procura uma versão nova no endereço de [atualizacoes] (R8.8); só
                                  mostra, nunca baixa (baixar e instalar é pelo app, em Configurações)
  audiophile credenciais [texto|cifrar]
                                  como as senhas dos serviços estão guardadas; texto as devolve ao
                                  texto puro (antes de voltar a uma versão antiga do app)
  audiophile aparelho [OPÇÕES] COMANDO   faz de celular (teste do canal, R5.6):
      --pasta DIR                 onde o aparelho guarda a identidade, o PC e a fila
                                  (padrão: DADOS/aparelho-teste)
      --relay                     só pelo relay (teste do caminho de reserva)
      --local --endereco IP:PORTA sem internet, direto no endereço (o servir mostra)
    id | parear LINK [nome=X] [tipo=X] | eu | estado | pedidos | tocando | fila | enviar-fila
    buscar TEXTO | pedir TEXTO | cancelar ID | tocar | pausar | proxima | anterior | volume 0-100
    seguir (os eventos até Ctrl+C) | sincronizar PASTA [--confirmar] | esquecer
  audiophile tocar ALVO...        toca arquivos, pastas ou --buscar TERMO
      --exclusivo                 modo exclusivo (bit-perfect quando possível)
      --manter-taxa               no exclusivo, reamostra para a taxa aberta em vez de reabrir
      --saida N                   saída N da lista de `saidas`
      --rg faixa|album            ReplayGain
      --eq NOME                   predefinição do equalizador (ex.: Rock)
      --crossfade S               crossfade de S segundos
      --volume P                  volume de 0 a 100
      --aleatorio                 ordem aleatória

opções:
  --dados PASTA                   configuração e dados nessa pasta
  --version                       a versão
";

/// 12345 → "12.345"
fn mil(n: u64) -> String {
    let s = n.to_string();
    let mut r = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            r.push('.');
        }
        r.push(c);
    }
    r
}

fn bytes(n: u64) -> String {
    let gb = n as f64 / 1e9;
    if gb >= 1.0 {
        format!("{gb:.1} GB").replace('.', ",")
    } else {
        format!("{:.0} MB", n as f64 / 1e6)
    }
}

fn duracao(ms: u64) -> String {
    let h = ms / 3_600_000;
    let m = ms / 60_000 % 60;
    if h >= 24 {
        format!("{} d {} h", h / 24, h % 24)
    } else {
        format!("{h} h {m:02} min")
    }
}

fn segundos(ms: u128) -> String {
    format!("{:.1} s", ms as f64 / 1000.0).replace('.', ",")
}

/// Mostra o progresso da varredura numa linha que se reescreve.
fn ouvir_progresso(m: &Motor) -> std::thread::JoinHandle<()> {
    let mut rx = m.assinar();
    // registro-direto: o programa de linha de comando só mostra o andamento
    std::thread::spawn(move || {
        let mut ultimo = Instant::now();
        while let Ok(e) = rx.blocking_recv() {
            match e {
                Event::LibraryScanProgress { done, total, .. } => {
                    if ultimo.elapsed().as_millis() < 100 && done < total {
                        continue;
                    }
                    ultimo = Instant::now();
                    let linha = if total == 0 {
                        "  listando arquivos…".to_owned()
                    } else {
                        let pct = done * 100 / total.max(1);
                        let cheio = (pct / 4) as usize;
                        format!(
                            "  lendo  [{}{}] {pct:>3}%  {} de {}",
                            "█".repeat(cheio),
                            "·".repeat(25 - cheio),
                            mil(done),
                            mil(total)
                        )
                    };
                    eprint!("\r{linha:<70}");
                    let _ = std::io::stderr().flush();
                }
                Event::LibraryScanFinished { .. } => eprint!("\r{:<70}\r", ""),
                Event::Problem { message } => eprintln!("\r  ! {message}"),
                _ => {}
            }
        }
    })
}

fn indexar(m: &Motor, novas: &[String]) -> engine::Res<()> {
    if !novas.is_empty() {
        let novas: Vec<PathBuf> = novas
            .iter()
            .map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.into()))
            .map(limpar)
            .collect();
        m.mudar_config(|c| {
            for p in novas {
                if !c.biblioteca.pastas.contains(&p) {
                    c.biblioteca.pastas.push(p);
                }
            }
        })?;
    }
    if m.config().biblioteca.pastas.is_empty() {
        println!("nenhuma pasta na coleção. use: audiophile indexar D:\\Música");
        return Ok(());
    }
    let ouvinte = ouvir_progresso(m);
    let t0 = Instant::now();
    let rels = m.indexar()?;
    let total_ms = t0.elapsed().as_millis();
    for (pasta, r) in &rels {
        println!("{}", pasta.display());
        println!(
            "  {} arquivos de áudio · {} novos · {} mudaram · {} sem mudança · {} saíram",
            mil(r.encontrados as u64),
            mil(r.novos as u64),
            mil(r.alterados as u64),
            mil(r.inalterados as u64),
            mil(r.removidos as u64)
        );
        let lidos = (r.novos + r.alterados) as u64;
        if lidos > 0 {
            println!(
                "  capas: {} embutidas · {} da pasta · {} sem capa   erros de leitura: {}",
                mil(r.capas_embutidas as u64),
                mil(r.capas_da_pasta as u64),
                mil(r.sem_capa as u64),
                mil(r.erros_leitura as u64)
            );
        }
        if r.ignorados > 0 || r.inacessiveis > 0 {
            println!(
                "  tirados da coleção: {}   inacessíveis: {}",
                mil(r.ignorados as u64),
                mil(r.inacessiveis as u64)
            );
        }
        let por_s = if r.duracao.as_secs_f64() > 0.0 {
            lidos as f64 / r.duracao.as_secs_f64()
        } else {
            0.0
        };
        println!(
            "  em {} ({:.0} arquivos lidos por segundo)",
            segundos(r.duracao.as_millis()),
            por_s
        );
    }
    drop(m.assinar());
    estado(m)?;
    println!("tempo total: {}", segundos(total_ms));
    drop(ouvinte);
    Ok(())
}

fn estado(m: &Motor) -> engine::Res<()> {
    let c = m.contagens()?;
    println!(
        "coleção: {} faixas · {} álbuns · {} artistas · {} · {}",
        mil(c.faixas),
        mil(c.albuns),
        mil(c.artistas),
        bytes(c.bytes),
        duracao(c.duracao_ms)
    );
    println!(
        "          {} capas · {} faixas sem capa · {} com erro",
        mil(c.capas),
        mil(c.sem_capa),
        mil(c.com_erro)
    );
    Ok(())
}

fn buscar(m: &Motor, termos: &[String]) -> engine::Res<()> {
    let q = termos.join(" ");
    let t0 = Instant::now();
    let r = m.buscar(&q, 25)?;
    let us = t0.elapsed().as_micros();
    for a in &r {
        let artistas = core_library::delimitado::de_delimitado(&a.artistas).join(", ");
        let titulo = if a.titulo.is_empty() {
            "(sem título)"
        } else {
            &a.titulo
        };
        let ano = if a.ano > 0 {
            format!(" ({})", a.ano)
        } else {
            String::new()
        };
        println!("  {titulo} — {artistas} · {}{ano}", a.album);
    }
    let tempo = if us >= 1000 {
        format!("{:.1} ms", us as f64 / 1000.0).replace('.', ",")
    } else {
        format!("{us} µs")
    };
    println!(
        "{} resultado{} para \"{q}\" em {tempo}",
        r.len(),
        if r.len() == 1 { "" } else { "s" }
    );
    Ok(())
}

/// Tira o prefixo `\\?\` que o `canonicalize` põe no Windows.
fn limpar(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(r) if !r.starts_with("UNC") => PathBuf::from(r),
        _ => p,
    }
}

fn rodar(args: Vec<String>) -> engine::Res<ExitCode> {
    let mut args = args.into_iter().peekable();
    let mut locais = Locais::padrao();
    let mut resto = Vec::new();
    while let Some(a) = args.next() {
        if a == "--dados" {
            let Some(d) = args.next() else {
                eprintln!("--dados precisa de uma pasta");
                return Ok(ExitCode::from(2));
            };
            locais = Locais::em(&PathBuf::from(d));
        } else {
            resto.push(a);
        }
    }
    let Some(cmd) = resto.first().cloned() else {
        print!("{AJUDA}");
        return Ok(ExitCode::SUCCESS);
    };
    let params = &resto[1..];
    // o aparelho de teste não abre o motor (é o outro lado do canal)
    if cmd == "aparelho" {
        return aparelho_de_teste(&locais, params);
    }
    // a migração mexe no perfil inteiro: não abre o motor (que gravaria a configuração por cima)
    if cmd == "migrar" {
        return Ok(migrar(&locais, params));
    }
    // R8.8: só lê a configuração (o app pode estar aberto)
    if cmd == "atualizacoes" || cmd == "--check-updates" {
        return Ok(atualizacoes(&locais));
    }
    // só o arquivo das senhas (o app pode estar aberto)
    if cmd == "credenciais" {
        return Ok(credenciais(&locais, params));
    }
    // a ajuda e as opções desconhecidas não abrem o motor: abrir migra o banco, e um app instalado mais antigo
    // não o abre mais (19/12)
    if cmd.starts_with('-') || cmd == "ajuda" {
        print!("{AJUDA}");
        return Ok(ExitCode::from(if matches!(cmd.as_str(), "--help" | "-h" | "ajuda") {
            0
        } else {
            2
        }));
    }
    let m = Motor::abrir(locais)?;
    let c = m.config();
    let _guarda = logs::ligar(&m.locais().logs(), c.filtro_de_log(), c.logs.dias, false)?;
    tracing::info!(comando = %cmd, "audiophile {}", env!("CARGO_PKG_VERSION"));
    match cmd.as_str() {
        "indexar" => indexar(&m, params)?,
        "buscar" if !params.is_empty() => buscar(&m, params)?,
        "estado" => {
            estado(&m)?;
            let erros = m.com_banco(|b| b.erros(10))?;
            if !erros.is_empty() {
                println!("arquivos que não consegui ler:");
                for (c, e) in erros {
                    println!("  {c}\n    {e}");
                }
            }
        }
        "playlists" => {
            for p in m.com_banco(|b| b.playlists())? {
                let tipo = if p.regras.is_empty() {
                    format!("{} faixas", p.faixas)
                } else {
                    "inteligente".into()
                };
                println!("  {:>4}  {}  ({tipo})", p.id, p.nome);
            }
        }
        "importar" if params.len() == 1 => {
            let col = m.colecao()?;
            let (id, r) = m.importar_playlist(std::path::Path::new(&params[0]), &col, None)?;
            println!(
                "playlist {id}: {} faixas achadas, {} faltando",
                r.caminhos.len(),
                r.faltando.len()
            );
            for f in r.faltando.iter().take(20) {
                println!("  falta: {f}");
            }
        }
        "exportar" if params.len() == 2 => {
            let Ok(id) = params[0].parse::<i64>() else {
                eprintln!("ID inválido");
                return Ok(ExitCode::from(2));
            };
            let col = m.colecao()?;
            let por: std::collections::HashMap<&str, &core_library::colecao::Faixa> =
                col.faixas.iter().map(|f| (f.caminho.as_str(), f)).collect();
            let ps = m.com_banco(|b| b.playlists())?;
            let Some(p) = ps.iter().find(|p| p.id == id) else {
                eprintln!("não há playlist {id}");
                return Ok(ExitCode::from(1));
            };
            let caminhos = if p.regras.is_empty() {
                m.com_banco(|b| b.faixas_da_playlist(id))?
            } else {
                let r = core_library::inteligente::Regras::de_json(&p.regras).unwrap_or_default();
                let agora = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs() as i64);
                core_library::inteligente::avaliar(&r, &col.faixas, agora, 1)
                    .into_iter()
                    .map(|i| col.faixas[i].caminho.clone())
                    .collect()
            };
            let entradas: Vec<core_library::playlist_io::Entrada> = caminhos
                .iter()
                .map(|c| match por.get(c.as_str()) {
                    Some(f) => core_library::playlist_io::Entrada {
                        caminho: c.clone(),
                        titulo: f.titulo_ou_arquivo().to_owned(),
                        artista: f.artistas.join(", "),
                        album: f.album.clone(),
                        duracao_ms: f.duracao_ms,
                    },
                    None => core_library::playlist_io::Entrada {
                        caminho: c.clone(),
                        ..Default::default()
                    },
                })
                .collect();
            m.exportar_playlist(&p.nome, &entradas, std::path::Path::new(&params[1]))?;
            println!("{} faixas em {}", entradas.len(), params[1]);
        }
        "estrelas" if params.len() == 2 => {
            let arq = std::path::Path::new(&params[0]);
            let n: u32 = params[1].parse().unwrap_or(0);
            if let Err(e) = core_library::avaliacao::gravar_estrelas(arq, n) {
                eprintln!("{e}");
                return Ok(ExitCode::from(1));
            }
            let lido = core_library::tags::ler(arq);
            println!("gravado; relido: {} estrelas", lido.faixa.nota);
        }
        "opcoes" if !params.is_empty() => {
            // `opcoes ÁLBUM` ou `opcoes @ARTISTA`: o que "Trocar capa" e "Trocar foto" achariam na internet
            let q = params.join(" ");
            let achadas = match q.strip_prefix('@') {
                Some(nome) => m.fotos_da_internet(nome),
                None => {
                    let col = m.colecao()?;
                    let Some(a) = col.albuns.iter().find(|a| a.titulo == q) else {
                        eprintln!("álbum não encontrado: {q}");
                        return Ok(ExitCode::from(1));
                    };
                    m.capas_da_internet(&engine::imagens::Disco::de(&col, a))
                }
            };
            match achadas {
                Ok(v) => {
                    for c in &v {
                        println!("{:?} · {}", c.origem, c.detalhe);
                    }
                    println!("{} opções", v.len());
                    for c in v.iter().take(2) {
                        match m.baixar_opcao(c) {
                            Ok(Some(o)) => println!("baixada: {}", o.imagem.display()),
                            Ok(None) => println!("não abre: {:?}", c.origem),
                            Err(e) => println!("erro ao baixar: {e}"),
                        }
                    }
                }
                Err(e) => {
                    eprintln!("erro: {e}");
                    return Ok(ExitCode::from(1));
                }
            }
        }
        "capas" => {
            let r = m.resumo_das_capas()?;
            println!("{} álbuns, {} sem capa", r.albuns, r.sem_capa.len());
            for a in &r.sem_capa {
                println!("  sem capa: {a}");
            }
            println!("{} sem uma capa certa (o app procura a oficial)", r.incertas.len());
            for a in &r.incertas {
                println!("  incerta: {a}");
            }
        }
        "baixar" => {
            let segs: u64 = params.first().and_then(|x| x.parse().ok()).unwrap_or(60);
            let rx = m.assinar();
            m.iniciar_fundo();
            println!("baixando por {segs} s (a primeira espera é de 8 s)…");
            let fim = std::time::Instant::now() + std::time::Duration::from_secs(segs);
            let (mut letras, mut artistas, mut capas) = (0u64, 0u64, 0u64);
            let mut rx = rx;
            while std::time::Instant::now() < fim {
                match rx.try_recv() {
                    Ok(core_model::Event::LyricsFound { path }) => {
                        letras += 1;
                        println!(
                            "  letra: {}",
                            std::path::Path::new(&path)
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or(path)
                        );
                    }
                    Ok(core_model::Event::ArtistInfoFound { key }) => {
                        artistas += 1;
                        println!("  artista: {key}");
                    }
                    Ok(core_model::Event::CoversChanged { tracks }) => {
                        capas += tracks;
                        println!("  capa em {tracks} faixas");
                    }
                    Ok(_) => {}
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(200)),
                }
            }
            println!("{letras} letras, {artistas} artistas, capas em {capas} faixas");
        }
        "servicos" => {
            let c = m.config();
            let cred = m.credenciais();
            let (tags, online, total) = m.com_banco(|b| b.contar_letras())?;
            let n = |s| m.com_banco(|b| b.contar_pendentes(s)).unwrap_or(0);
            println!(
                "Last.fm:       {}{}",
                if c.lastfm.ligado && !cred.lastfm.sessao.is_empty() {
                    "conectado"
                } else {
                    "desligado"
                },
                if c.lastfm.usuario.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", c.lastfm.usuario)
                }
            );
            println!("  na fila: {}", n(core_store::servicos::Servico::Lastfm));
            println!(
                "ListenBrainz:  {}{}",
                if c.listenbrainz.ligado && !cred.listenbrainz.token.is_empty() {
                    "conectado"
                } else {
                    "desligado"
                },
                if c.listenbrainz.usuario.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", c.listenbrainz.usuario)
                }
            );
            println!("  na fila: {}", n(core_store::servicos::Servico::ListenBrainz));
            println!(
                "Discord:       {}",
                if c.discord.ligado && !c.discord.id_aplicativo.is_empty() {
                    "ligado"
                } else {
                    "desligado"
                }
            );
            println!("Letras:        {tags} nas tags, {online} baixadas, de {total} faixas");
            let artistas = m.com_banco(|b| b.artistas_info())?;
            println!(
                "Artistas:      {} consultados, {} com foto, {} com resumo",
                artistas.len(),
                artistas.iter().filter(|a| !a.imagem.is_empty()).count(),
                artistas.iter().filter(|a| !a.bio.is_empty()).count()
            );
        }
        "pastas" => {
            for p in m.config().biblioteca.pastas.clone() {
                println!("  {}{}", p.display(), if p.is_dir() { "" } else { "  (inacessível)" });
            }
        }
        "tirar" if params.len() == 1 => {
            let alvo = limpar(std::fs::canonicalize(&params[0]).unwrap_or_else(|_| params[0].clone().into()));
            let antes = m.config().biblioteca.pastas.len();
            m.mudar_config(|c| {
                c.biblioteca
                    .pastas
                    .retain(|p| *p != alvo && p.to_string_lossy() != params[0])
            })?;
            if m.config().biblioteca.pastas.len() == antes {
                eprintln!("essa pasta não está na coleção");
                return Ok(ExitCode::from(1));
            }
            m.indexar()?;
            println!("tirada. os arquivos continuam no disco.");
        }
        "observar" => {
            indexar(&m, &[])?;
            let _obs = m.observar()?;
            let mut rx = m.assinar();
            println!("olhando as pastas. Ctrl+C para sair.");
            while let Ok(e) = rx.blocking_recv() {
                match e {
                    Event::LibraryScanFinished {
                        folder,
                        added,
                        changed,
                        removed,
                        errors,
                        millis,
                    } => {
                        if added + changed + removed + errors > 0 {
                            println!("  {folder}: +{added} ~{changed} −{removed} ({errors} erros) em {millis} ms");
                        }
                    }
                    Event::Problem { message } => println!("  ! {message}"),
                    _ => {}
                }
            }
        }
        "saidas" | "saídas" => {
            for (i, d) in engine::audio::abridor_padrao().dispositivos().iter().enumerate() {
                println!("  {i}  {}{}", d.nome, if d.padrao { "  (padrão)" } else { "" });
            }
        }
        "tocar" => return tocar(&m, params),
        "converter" if params.is_empty() || params.iter().any(|p| p == "--help" || p == "-h") => {
            print!("{}", converter::AJUDA);
        }
        "converter" => return Ok(converter::rodar(params)),
        "verificar" if !params.is_empty() => return Ok(verificar(params, c.esteira.tarefas)),
        "espectro" if !params.is_empty() => return Ok(espectro(params, c.esteira.tarefas)),
        "tenho" if !params.is_empty() => {
            let campo = |i: usize| params.get(i).map_or("", String::as_str);
            let r = m.ja_tenho(campo(0), campo(1), campo(2))?;
            if r.na_colecao {
                println!(
                    "  já tem: {} ({} faixa(s), {}){}",
                    r.pasta.unwrap_or_default(),
                    r.faixas,
                    r.qualidade.unwrap_or_default(),
                    if r.nos_prontos { ", já convertido" } else { "" }
                );
            } else {
                println!("  não tem");
                return Ok(ExitCode::from(1));
            }
        }
        "esteira" => {
            return esteira(&m, params).or_else(|e| {
                eprintln!("{e}");
                Ok(ExitCode::from(1))
            });
        }
        "curadoria" => return curadoria(&m, params),
        "aparelhos" => return aparelhos(&m, params),
        "status" => return status(&m),
        "diagnostico" | "diagnóstico" => {
            let saida = params
                .first()
                .map(PathBuf::from)
                .unwrap_or_else(|| m.locais().dados.join("diagnostico.zip"));
            match engine::diagnostico::gerar(&m, &saida) {
                Ok(p) => println!("pacote gerado: {}", p.display()),
                Err(e) => {
                    eprintln!("não consegui gerar o pacote: {e}");
                    return Ok(ExitCode::from(1));
                }
            }
        }
        _ => {
            eprint!("{AJUDA}");
            return Ok(ExitCode::from(2));
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn atualizacoes(locais: &Locais) -> ExitCode {
    use engine::atualizacoes::{self as at, Estado};
    let cfg = engine::config::Config::ler(&locais.config)
        .unwrap_or_default()
        .atualizacoes;
    println!("versão atual: {}", at::VERSAO);
    match at::verificar(&cfg.endereco, cfg.pre_lancamentos) {
        Ok(Estado::Desligado) => {
            println!("sem endereço de atualizações: configure [atualizacoes] endereco");
            ExitCode::SUCCESS
        }
        Ok(Estado::EmDia) => {
            println!("você já tem a versão mais nova");
            ExitCode::SUCCESS
        }
        Ok(Estado::Nova(l)) => {
            println!(
                "versão nova: {}{}",
                l.versao,
                if l.pre { " (pré-lançamento)" } else { "" }
            );
            if !l.pagina.is_empty() {
                println!("  {}", l.pagina);
            }
            for linha in l.notas.lines().take(20) {
                println!("  {linha}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("não deu para procurar: {e}");
            ExitCode::from(1)
        }
    }
}

/// Diz como as senhas estão guardadas, nunca quais são.
fn credenciais(locais: &Locais, params: &[String]) -> ExitCode {
    use engine::credenciais::Forma;
    let cofre = locais.cofre();
    let feito = match params {
        [] => Ok(true),
        [p] if p == "texto" => cofre.trocar_forma(Forma::TextoPedido),
        [p] if p == "cifrar" => cofre.trocar_forma(Forma::Cifrado),
        _ => {
            eprint!("{AJUDA}");
            return ExitCode::from(2);
        }
    };
    match feito.and_then(|_| cofre.forma()) {
        Ok(None) => println!("nenhuma senha guardada"),
        Ok(Some(Forma::Cifrado)) => println!("senhas cifradas para esta conta do Windows"),
        Ok(Some(Forma::Texto)) => println!("senhas em texto puro"),
        Ok(Some(Forma::TextoPedido)) => println!(
            "senhas em texto puro, a seu pedido: qualquer versão do app as lê, e quem copiar o arquivo também\n\
             para cifrar de novo: audiophile credenciais cifrar"
        ),
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    }
    ExitCode::SUCCESS
}

fn migrar(locais: &Locais, params: &[String]) -> ExitCode {
    use engine::migracao::{self, Origens};
    let mut origens = Origens::achar();
    let mut resto = Vec::new();
    let mut it = params.iter();
    while let Some(a) = it.next() {
        if a == "--origens" {
            match it.next() {
                Some(d) => origens = Origens::em(&PathBuf::from(d)),
                None => {
                    eprintln!("--origens precisa de uma pasta");
                    return ExitCode::from(2);
                }
            }
        } else {
            resto.push(a.as_str());
        }
    }
    let r = match resto.first().copied().unwrap_or("origens") {
        "origens" => {
            let v = migracao::descrever(&origens);
            if v.is_empty() {
                println!("nenhum app antigo encontrado");
            }
            for o in v {
                println!("{} — {} ({})", o.origem, o.onde, o.resumo);
            }
            return ExitCode::SUCCESS;
        }
        "pontos" => {
            for p in migracao::pontos(locais) {
                println!("{}", p.display());
            }
            return ExitCode::SUCCESS;
        }
        "simular" => migracao::simular(locais, &origens),
        "aplicar" => migracao::aplicar(locais, &origens),
        // R8.6: `trocar` só simula; `trocar confirmar` muda o registro e o Nicotine+ de verdade
        "trocar" => {
            let exe = std::env::current_exe()
                .map(|e| e.with_file_name("audiophile-desktop.exe"))
                .unwrap_or_else(|_| PathBuf::from("audiophile-desktop.exe"));
            let confirmar = resto.get(1) == Some(&"confirmar");
            migracao::trocar(
                locais,
                &origens,
                &exe,
                &mut migracao::troca::RegistroWindows,
                !confirmar,
            )
        }
        "desfazer" => {
            return match migracao::desfazer(locais, resto.get(1).map(std::path::Path::new)) {
                Ok(p) => {
                    println!("perfil devolvido ao ponto de volta; o ponto ficou em {}", p.display());
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("erro: {e}");
                    ExitCode::from(1)
                }
            };
        }
        outro => {
            eprintln!("migrar: comando desconhecido: {outro}");
            return ExitCode::from(2);
        }
    };
    match r {
        Ok(r) => {
            print!("{}", r.texto());
            if r.falhas() > 0 {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::from(1)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `--version` vale sozinho e no `converter` (como no Audiophile em Python)
    if args.iter().any(|a| a == "--version") {
        println!("audiophile {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    match rodar(args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::from(1)
        }
    }
}

fn tempo(seg: f64) -> String {
    let s = seg.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn descrever_saida(s: &core_audio::player::InfoSaida) -> String {
    use core_audio::saida::TipoAmostra;
    let f = &s.formato;
    let khz = format!("{:.1}", f.taxa as f64 / 1000.0)
        .replace(".0", "")
        .replace('.', ",");
    let amostra = match f.amostra {
        TipoAmostra::F32 => "32 bits flutuante".to_owned(),
        TipoAmostra::Int { bits, .. } => format!("{bits} bits"),
    };
    let modo = if f.exclusivo { "exclusivo" } else { "compartilhado" };
    let bp = if s.bitperfect { " · bit-perfect" } else { "" };
    format!("{modo} {khz} kHz {amostra}{bp}")
}

fn tocar(m: &Motor, params: &[String]) -> engine::Res<ExitCode> {
    use core_audio::dsp::{AjusteRg, ModoRg, PREDEFINICOES};
    use core_audio::player::{Estado, EventoAudio, Player};

    let mut alvos = Vec::new();
    let mut busca = None;
    let (mut exclusivo, mut saida_n, mut rg, mut eq, mut xf, mut vol, mut aleatorio) =
        (false, None, None, None, 0.0f32, 1.0f32, false);
    let mut manter_taxa = false;
    let mut it = params.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--exclusivo" => exclusivo = true,
            "--manter-taxa" => manter_taxa = true,
            "--aleatorio" => aleatorio = true,
            "--saida" => saida_n = it.next().and_then(|v| v.parse::<usize>().ok()),
            "--rg" => rg = it.next().cloned(),
            "--eq" => eq = it.next().cloned(),
            "--crossfade" => xf = it.next().and_then(|v| v.replace(',', ".").parse().ok()).unwrap_or(0.0),
            "--volume" => vol = it.next().and_then(|v| v.parse::<f32>().ok()).map_or(1.0, |v| v / 100.0),
            "--buscar" => busca = Some(it.by_ref().cloned().collect::<Vec<_>>().join(" ")),
            _ => alvos.push(PathBuf::from(a)),
        }
    }
    let itens = match busca {
        Some(q) => {
            let achados = m.buscar(&q, 200)?;
            achados
                .iter()
                .map(|a| engine::audio::item_do_arquivo(std::path::Path::new(&a.caminho)))
                .collect()
        }
        None => engine::audio::itens_de(&alvos),
    };
    if itens.is_empty() {
        eprintln!("nada para tocar");
        return Ok(ExitCode::from(1));
    }
    let abridor = engine::audio::abridor_padrao();
    let dispositivo = match saida_n {
        Some(i) => match abridor.dispositivos().get(i) {
            Some(d) => Some(d.id.clone()),
            None => {
                eprintln!("não há saída {i}; veja `audiophile saidas`");
                return Ok(ExitCode::from(1));
            }
        },
        None => None,
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let player = Player::novo(abridor, move |e| {
        let _ = tx.send(e);
    });
    player.definir_dispositivo(dispositivo);
    player.definir_exclusivo(exclusivo);
    player.definir_manter_taxa(manter_taxa);
    player.definir_volume(vol);
    player.definir_crossfade(xf);
    player.definir_aleatorio(aleatorio);
    if let Some(modo) = rg {
        let modo = if modo.starts_with('a') {
            ModoRg::Album
        } else {
            ModoRg::Faixa
        };
        player.definir_replaygain(AjusteRg {
            modo,
            ..AjusteRg::default()
        });
    }
    if let Some(nome) = eq {
        match PREDEFINICOES.iter().find(|(n, _)| n.eq_ignore_ascii_case(&nome)) {
            Some((_, g)) => player.definir_equalizador(*g),
            None => {
                let nomes: Vec<&str> = PREDEFINICOES.iter().map(|p| p.0).collect();
                eprintln!("predefinição desconhecida; as que existem: {}", nomes.join(", "));
                return Ok(ExitCode::from(2));
            }
        }
    }
    let total = itens.len();
    player.tocar_fila(itens, 0);
    let mut saida_txt = String::new();
    loop {
        match rx.recv_timeout(std::time::Duration::from_millis(250)) {
            Ok(EventoAudio::Faixa(Some(f))) => {
                let t = core_library::tags::ler(&f.item.caminho).faixa;
                let titulo = if t.titulo.is_empty() {
                    t.nome_arquivo.clone()
                } else {
                    t.titulo.clone()
                };
                let artistas = core_library::delimitado::de_delimitado(&t.artistas).join(", ");
                let fonte = format!(
                    "{} {}{} kHz",
                    t.formato.to_uppercase(),
                    f.bits.map(|b| format!("{b}/")).unwrap_or_default(),
                    format!("{:.1}", f.taxa as f64 / 1000.0)
                        .replace(".0", "")
                        .replace('.', ",")
                );
                eprint!("\r{:<100}\r", "");
                println!("[{}/{total}] {titulo} — {artistas}  ({fonte})", f.pos_fila + 1);
            }
            Ok(EventoAudio::Saida(s)) => {
                saida_txt = descrever_saida(&s);
                let txt: Vec<String> = s.caminho.iter().map(|e| e.rotulo()).collect();
                eprint!("\r{:<100}\r", "");
                eprintln!("  caminho: {}", txt.join(" → "));
            }
            Ok(EventoAudio::Erro { caminho, mensagem }) => {
                eprint!("\r{:<100}\r", "");
                match caminho {
                    Some(c) => eprintln!("  ! {}: {mensagem}", c.display()),
                    None => eprintln!("  ! {mensagem}"),
                }
            }
            Ok(EventoAudio::FimDaFila) => break,
            Ok(_) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
        let i = player.instantaneo();
        if i.estado == Estado::Tocando {
            let dur = i
                .faixa
                .as_ref()
                .and_then(|f| f.duracao)
                .map(tempo)
                .unwrap_or_else(|| "?".into());
            eprint!("\r  {} / {dur}   {saida_txt}   ", tempo(i.posicao));
            let _ = std::io::stderr().flush();
        }
    }
    eprint!("\r{:<100}\r", "");
    let falhas = player.instantaneo().falhas;
    if falhas > 0 {
        println!("{falhas} falha(s) durante a reprodução");
    }
    Ok(ExitCode::SUCCESS)
}

/// `audiophile espectro`: o laudo de FLAC falso de arquivos e pastas (só lê).
fn espectro(params: &[String], tarefas: usize) -> ExitCode {
    use core_pipeline::espectro;
    let niveis = params.iter().any(|p| p == "--niveis");
    let mut arquivos = Vec::new();
    for p in params.iter().filter(|p| *p != "--niveis").map(PathBuf::from) {
        if p.is_dir() {
            arquivos.extend(core_pipeline::arquivos::audio_em(&p));
        } else {
            arquivos.push(p);
        }
    }
    if niveis {
        let mapa: serde_json::Map<String, serde_json::Value> = arquivos
            .iter()
            .map(|a| {
                (
                    a.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                    serde_json::json!(espectro::niveis_do_arquivo(a)),
                )
            })
            .collect();
        println!("{}", serde_json::Value::Object(mapa));
        return ExitCode::SUCCESS;
    }
    let inicio = std::time::Instant::now();
    let l = espectro::analisar(&arquivos, tarefas.max(1), &std::sync::atomic::AtomicBool::new(false));
    for f in &l.arquivos {
        let corte = f.corte_hz.map(|c| format!(" corte {c} Hz")).unwrap_or_default();
        println!(
            "  {:<13} {}{corte} {}",
            f.veredito.chave(),
            f.caminho.display(),
            f.rotulo
        );
        for n in &f.notas {
            println!("      {n}");
        }
    }
    println!(
        "{} — {} ({:.1} s)",
        l.veredito().chave(),
        l.rotulo(),
        inicio.elapsed().as_secs_f64()
    );
    ExitCode::SUCCESS
}

/// `audiophile verificar`: confere arquivos e pastas sem mexer em nada.
fn verificar(params: &[String], tarefas: usize) -> ExitCode {
    let mut arquivos = Vec::new();
    for p in params.iter().map(PathBuf::from) {
        if p.is_dir() {
            arquivos.extend(core_pipeline::arquivos::audio_em(&p));
        } else if core_pipeline::arquivos::e_fonte(&p) {
            arquivos.push(p);
        } else {
            eprintln!("  ignorado (não é áudio): {}", p.display());
        }
    }
    let inicio = std::time::Instant::now();
    let nada = std::sync::atomic::AtomicBool::new(false);
    let r = core_pipeline::verificar::conferir_todos(&arquivos, tarefas.max(1), &nada);
    let s = inicio.elapsed().as_secs_f64();
    for c in r.reprovados() {
        println!(
            "  ✗ {}
      {}",
            c.caminho.display(),
            c.problema
        );
    }
    let sem = r.sem_verificar();
    println!(
        "{} arquivo(s) em {s:.1} s: {} íntegro(s), {} com problema{}",
        r.conferidos.len(),
        r.conferidos.len() - r.reprovados().count() - sem,
        r.reprovados().count(),
        if sem > 0 {
            format!(", {sem} sem verificar (formato que só o ffmpeg lê)")
        } else {
            String::new()
        }
    );
    if r.ok() { ExitCode::SUCCESS } else { ExitCode::from(1) }
}

fn quando(ms: i64) -> String {
    let t = jiff::Timestamp::from_millisecond(ms).unwrap_or_default();
    t.to_zoned_datetime(jiff::tz::TimeZone::system())
        .strftime("%d/%m %H:%M:%S")
        .to_string()
}

/// `audiophile esteira`: os pedidos e as ações sobre eles, sem a linha de execução do app.
fn esteira(m: &Motor, params: &[String]) -> Result<ExitCode, Box<dyn std::error::Error>> {
    use core_pipeline::esteira::Esteira;
    use core_pipeline::pedidos::Pedidos;
    let sub = params.first().map(String::as_str).unwrap_or("");
    if sub.is_empty() || sub == "listar" {
        let c = m.config().esteira.clone();
        let pasta = |p: &std::path::Path| {
            if p.as_os_str().is_empty() {
                "?".to_owned()
            } else {
                p.display().to_string()
            }
        };
        println!(
            "esteira {}; coleção {} → prontos {}",
            if c.ligada { "ligada" } else { "desligada" },
            pasta(&c.colecao),
            pasta(&c.prontos)
        );
        let ps = m.pedidos(50)?;
        if ps.is_empty() {
            println!("nenhum pedido");
        }
        for p in ps {
            let erro = if p.erro.is_empty() {
                String::new()
            } else {
                format!("  — {}", p.erro)
            };
            println!(
                "  {}  {:<20} {}  {}{erro}",
                p.id,
                p.estado.rotulo(),
                quando(p.atualizado),
                p.titulo
            );
        }
        return Ok(ExitCode::SUCCESS);
    }
    if sub == "ver" {
        let Some(id) = params.get(1) else {
            return Ok(ExitCode::from(2));
        };
        let Some(p) = m.pedido(id)? else {
            eprintln!("pedido não encontrado: {id}");
            return Ok(ExitCode::from(1));
        };
        println!("{} — {} ({})", p.titulo, p.estado.rotulo(), p.origem);
        if let Some(f) = &p.pasta_fonte {
            println!("  de:   {}", f.display());
        }
        if let Some(a) = &p.pasta_album {
            println!("  para: {}", a.display());
        }
        for e in m.linha_do_tempo(id)? {
            println!("  {}  {:<20} {}", quando(e.quando), e.para.rotulo(), e.motivo);
        }
        if !p.laudo.is_null() && p.laudo != serde_json::json!({}) {
            // os níveis do espectro (512 números por faixa) são para a tela desenhar
            let mut laudo = p.laudo.clone();
            if let Some(arqs) = laudo.pointer_mut("/espectro/arquivos").and_then(|v| v.as_array_mut()) {
                for a in arqs {
                    if let Some(n) = a.get_mut("niveis") {
                        *n = serde_json::json!(format!("[{} níveis]", n.as_array().map_or(0, Vec::len)));
                    }
                }
            }
            println!("  laudo: {}", serde_json::to_string_pretty(&laudo)?);
        }
        return Ok(ExitCode::SUCCESS);
    }
    if sub == "ligar" || sub == "desligar" {
        let ligar = sub == "ligar";
        let pastas: Vec<PathBuf> = params[1..]
            .iter()
            .map(|p| std::path::absolute(p).unwrap_or_else(|_| PathBuf::from(p)))
            .collect();
        m.mudar_config(|c| {
            c.esteira.ligada = ligar;
            if let Some(p) = pastas.first() {
                c.esteira.colecao = p.clone();
            }
            if let Some(p) = pastas.get(1) {
                c.esteira.prontos = p.clone();
            }
            if let Some(p) = pastas.get(2) {
                c.esteira.recebidos = p.clone();
            }
        })?;
        let c = m.config().esteira.clone();
        if ligar && c.colecao.as_os_str().is_empty() {
            eprintln!("ligada, mas sem coleção: audiophile esteira ligar PASTA");
            return Ok(ExitCode::from(2));
        }
        return esteira(m, &[]);
    }
    if sub == "rodar" {
        return rodar_esteira(m);
    }
    if sub == "faltando" && params.len() > 1 {
        return faltando(m, &params[1..]);
    }
    let c = m.config();
    let Some(mut a) = engine::esteira::ajustes(&c) else {
        eprintln!("escolha a coleção da esteira em [esteira] colecao, no config.toml");
        return Ok(ExitCode::from(2));
    };
    engine::esteira::ligar_metadados(&mut a, &c, &m.locais().dados, &m.credenciais().acoustid.chave);
    let mut e = Esteira::new(Pedidos::new(core_store::Banco::abrir(&m.locais().banco())?), a);
    let alvo = params.get(1).cloned().unwrap_or_default();
    let id = match sub {
        "avisar" if !alvo.is_empty() => {
            let caminho = std::path::absolute(PathBuf::from(&alvo))?;
            match e.avisar(&caminho, "manual")? {
                Some(p) => p.id,
                None => {
                    eprintln!("ignorado: fora da coleção e dos recebidos, raiz ou pasta de trabalho");
                    return Ok(ExitCode::from(1));
                }
            }
        }
        "tentar" if !alvo.is_empty() => e.tentar_de_novo(&alvo)?.id,
        "aceitar" if !alvo.is_empty() => e.aceitar_quarentena(&alvo)?.id,
        "revisar" if !alvo.is_empty() => return revisar(&mut e, &alvo, &params[2..]),
        "candidatos" if !alvo.is_empty() => return candidatos(&e, &alvo),
        "wishlist" if !alvo.is_empty() => e.para_wishlist(&alvo)?.id,
        "escolher" | "trocar" | "melhorar" | "completar" if !alvo.is_empty() => {
            return na_rede(m, e, sub, &params[1..]);
        }
        "cancelar" if !alvo.is_empty() => {
            e.cancelar(&alvo)?;
            println!("cancelado");
            return Ok(ExitCode::SUCCESS);
        }
        _ => {
            eprint!("{AJUDA}");
            return Ok(ExitCode::from(2));
        }
    };
    e.andar(&id);
    for l in &e.registro {
        println!("  {l}");
    }
    esteira(m, &["ver".into(), id])
}

/// `audiophile esteira rodar`: a esteira sem janela (o `--hub` do Python). Conecta ao Soulseek se houver
/// conta, mostra cada mudança de pedido e sai no Ctrl+C; o que estava andando é retomado na próxima vez.
fn rodar_esteira(m: &Motor) -> Result<ExitCode, Box<dyn std::error::Error>> {
    if !m.config().esteira.ligada {
        eprintln!("a esteira está desligada: audiophile esteira ligar [COLEÇÃO]");
        return Ok(ExitCode::from(2));
    }
    let mut eventos = m.assinar();
    let _slsk = m.soulseek_ligar()?;
    if m.soulseek_conectar() {
        println!("conectando ao Soulseek…");
    } else {
        println!("sem conta do Soulseek: só o que chega aos recebidos anda");
    }
    if !m.esteira_ligar()? {
        eprintln!("escolha a coleção: audiophile esteira ligar PASTA");
        return Ok(ExitCode::from(2));
    }
    let (tx, parar) = std::sync::mpsc::channel();
    ctrlc::set_handler(move || {
        let _ = tx.send(());
    })?;
    println!("esteira rodando (Ctrl+C para sair)");
    loop {
        if parar.try_recv().is_ok() {
            break;
        }
        match eventos.try_recv() {
            Ok(core_model::Event::RequestChanged { id, .. }) => {
                let achado = m
                    .pedidos(200)
                    .ok()
                    .and_then(|v| v.into_iter().find(|p| p.id_numerico() == id));
                if let Some(p) = achado {
                    let erro = if p.erro.is_empty() {
                        String::new()
                    } else {
                        format!("  — {}", p.erro)
                    };
                    println!("  {}  {:<20} {}{erro}", p.id, p.estado.rotulo(), p.titulo);
                }
            }
            Ok(core_model::Event::Notice { title, message, .. }) => println!("* {title}: {message}"),
            Ok(_) | Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => {}
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(200)),
        }
    }
    m.esteira_desligar();
    m.soulseek_desligar();
    println!("esteira parada");
    Ok(ExitCode::SUCCESS)
}

/// `audiophile curadoria`: uma rodada agora, ou apagar um álbum para a lixeira.
fn curadoria(m: &Motor, params: &[String]) -> engine::Res<ExitCode> {
    if m.config().esteira.colecao.as_os_str().is_empty() {
        eprintln!("escolha a coleção da esteira em [esteira] colecao, no config.toml");
        return Ok(ExitCode::from(2));
    }
    match params.first().map(String::as_str) {
        Some("apagar") if params.len() > 1 => {
            let mut faixas = Vec::new();
            for a in &params[1..] {
                let p = std::path::absolute(a)?;
                if p.is_dir() {
                    faixas.extend(core_pipeline::arquivos::audio_em(&p));
                } else {
                    faixas.push(p);
                }
            }
            let para = m.apagar_album(&faixas)?;
            println!("{} faixa(s) na lixeira: {}", faixas.len(), para.display());
            println!("os Opus saem dos prontos na próxima rodada (audiophile curadoria)");
        }
        None | Some("confirmar") | Some("rodar") => {
            let r = m.curar(params.first().is_some_and(|p| p == "confirmar"))?;
            if m.config().esteira.prontos.as_os_str().is_empty() {
                println!("sem pasta de prontos ([esteira] prontos): só a limpeza das lixeiras");
            }
            if let Some(x) = &r.remocao {
                if !x.bloqueio.is_empty() {
                    println!("remoção: {}", x.bloqueio);
                }
                println!(
                    "remoção: {} tirado(s), {} esperando a segunda rodada",
                    x.removidos.len(),
                    x.esperando
                );
                for p in x.pastas().iter().take(10) {
                    println!("    {}", p.display());
                }
                for err in &x.erros {
                    println!("  ! {err}");
                }
            }
            println!(
                "biblioteca.json: {}",
                if r.biblioteca_gravada {
                    "gravado"
                } else {
                    "sem mudança"
                }
            );
            println!(
                "estatisticas-pc.json: {}",
                if r.estatisticas_gravadas {
                    "gravado"
                } else {
                    "sem mudança"
                }
            );
            if let Some(p) = &r.playlists {
                println!(
                    "playlists: {} gravada(s), {} igual(is), {} removida(s), {} faixa(s) ainda sem Opus",
                    p.gravadas.len(),
                    p.iguais,
                    p.removidas.len(),
                    p.faltando
                );
                for x in &p.importadas {
                    println!("    do celular para o arquivo: {x}");
                }
                for x in &p.para_o_app {
                    println!("    do celular para o app: {} ({} faixas)", x.nome, x.faixas.len());
                }
                for err in &p.erros {
                    println!("  ! {err}");
                }
            }
            if r.limpos > 0 {
                println!("lixeiras: {} item(ns) com mais de 30 dias apagado(s)", r.limpos);
            }
            for err in &r.erros {
                println!("  ! {err}");
            }
        }
        _ => {
            eprint!("{AJUDA}");
            return Ok(ExitCode::from(2));
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Os candidatos de uma busca, o melhor primeiro.
fn candidatos(e: &core_pipeline::esteira::Esteira, id: &str) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let lista = e.candidatos(id)?;
    if lista.is_empty() {
        println!("nenhum candidato");
    }
    for (i, c) in lista.iter().enumerate() {
        let ja = if c.na_colecao { "  [já na coleção]" } else { "" };
        println!(
            "  {}. {}  nota {:.2} ({:?})  {} · {}/{} faixas · {:.0} MB{ja}",
            i + 1,
            c.titulo(),
            c.nota,
            c.confianca,
            c.formato,
            c.faixas,
            if c.faixas_esperadas == 0 {
                "?".into()
            } else {
                c.faixas_esperadas.to_string()
            },
            c.tamanho_mb
        );
        println!(
            "     {}  de {} (+{} alternativa(s))",
            c.id,
            c.fonte.usuario,
            c.alternativas.len()
        );
        for a in &c.avisos {
            println!("     ! {a}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// `audiophile esteira faltando ARTISTA`: os álbuns de estúdio (MusicBrainz) que a coleção não tem.
fn faltando(m: &Motor, nome: &[String]) -> Result<ExitCode, Box<dyn std::error::Error>> {
    use core_pipeline::busca::faltando::{MusicBrainz, albuns_que_faltam};
    let artista = nome.join(" ");
    core_meta::musicbrainz::definir_contato(&m.config().esteira.contato_musicbrainz);
    let tenho = |a: &str, b: &str| m.ja_tenho(a, b, "").is_ok_and(|j| j.na_colecao);
    let lista = albuns_que_faltam(&MusicBrainz, &artista, &tenho)?;
    if lista.is_empty() {
        println!("nada faltando (ou artista não encontrado)");
    }
    for a in lista {
        let ano = a.ano.map_or("    ".into(), |x| x.to_string());
        println!("  {ano}  {}", a.titulo);
    }
    Ok(ExitCode::SUCCESS)
}

/// Pedidos que precisam do Soulseek: entra na rede, faz a ação e acompanha até o pedido parar de andar
/// (escolha, sem resultado, wishlist, convertido, erro). Ctrl+C deixa tudo como está: o app retoma.
fn na_rede(
    m: &Motor,
    e: core_pipeline::esteira::Esteira,
    sub: &str,
    args: &[String],
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    use core_pipeline::esteira::album_da_pasta;
    let mut e = m.com_soulseek(e);
    let _rx = m.soulseek_ligar()?;
    if !m.soulseek_conectar() {
        eprintln!("falta o usuário do Soulseek ([soulseek] usuario) ou a senha (guarde pela tela do Soulseek)");
        return Ok(ExitCode::from(2));
    }
    let t0 = Instant::now();
    while !m.soulseek_conectado() {
        if t0.elapsed() > std::time::Duration::from_secs(30) {
            eprintln!("não conectou ao Soulseek em 30 s");
            m.soulseek_desligar();
            return Ok(ExitCode::from(1));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let tem = |f: &str| args.iter().any(|a| a == f);
    let livres: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let pasta_de = |i: usize| -> Option<(PathBuf, Option<String>)> {
        let p = std::path::absolute(livres.get(i)?.as_str()).ok()?;
        Some((p, livres.get(i + 1).map(|s| s.to_string())))
    };
    let ids: Vec<String> = match sub {
        "escolher" if livres.len() >= 2 => vec![e.escolher(livres[0], livres[1])?.id],
        "trocar" => vec![e.trocar_fonte(livres[0], livres.get(1).map(|s| s.as_str()))?.id],
        "melhorar" | "completar" => {
            let Some((pasta, album)) = pasta_de(0) else {
                return Ok(ExitCode::from(2));
            };
            let Some(a) = album_da_pasta(&pasta, album.as_deref()) else {
                eprintln!("sem faixas legíveis em {}", pasta.display());
                m.soulseek_desligar();
                return Ok(ExitCode::from(1));
            };
            if sub == "melhorar" {
                vec![e.melhorar(&a, "manual", tem("--wishlist"))?.id]
            } else {
                core_meta::musicbrainz::definir_contato(&m.config().esteira.contato_musicbrainz);
                let c = e.completar_album(&a, "manual", &core_pipeline::busca::faltando::MusicBrainz)?;
                println!(
                    "{} - {}: tem {}, faltam {}",
                    c.artista,
                    c.album,
                    c.tem,
                    c.faltando.len()
                );
                for f in &c.faltando {
                    println!("  {}-{}  {}", f.disco, f.numero, f.titulo);
                }
                c.pedidos
            }
        }
        _ => {
            eprint!("{AJUDA}");
            m.soulseek_desligar();
            return Ok(ExitCode::from(2));
        }
    };
    let rc = acompanhar(&mut e, ids.clone());
    m.soulseek_desligar();
    for id in &ids {
        let _ = esteira(m, &["ver".into(), id.clone()])?;
        if e.pedidos
            .obter(id)?
            .is_some_and(|p| p.estado == core_pipeline::estados::Estado::Escolhendo)
        {
            let _ = candidatos(&e, id)?;
            println!("Escolher: audiophile esteira escolher {id} CANDIDATO");
        }
    }
    Ok(rc)
}

/// Faz o relógio da esteira andar até nenhum dos pedidos (nem os filhos de uma discografia) estar
/// buscando ou baixando.
fn acompanhar(e: &mut core_pipeline::esteira::Esteira, mut ids: Vec<String>) -> ExitCode {
    use core_pipeline::estados::Estado;
    let mut vistos: std::collections::HashMap<String, Estado> = Default::default();
    loop {
        e.tique();
        let mut andando = false;
        let mut i = 0;
        while i < ids.len() {
            let id = ids[i].clone();
            i += 1;
            let Ok(Some(p)) = e.pedidos.obter(&id) else { continue };
            if vistos.get(&id) != Some(&p.estado) {
                println!("  {id}  {:<20} {}", p.estado.rotulo(), p.titulo);
                vistos.insert(id.clone(), p.estado);
            }
            for f in p.laudo["filhos"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str())
            {
                if !ids.iter().any(|x| x == f) {
                    ids.push(f.to_owned());
                }
            }
            match p.estado {
                Estado::Novo | Estado::Buscando | Estado::Verificando | Estado::Importando => andando = true,
                Estado::NaFila | Estado::Baixando => {
                    andando = true;
                    if let Ok(Some(g)) = e.progresso(&id)
                        && g.total > 0
                    {
                        print!(
                            "\r    {:>3}%  {}/{} arquivos  {}/s   ",
                            g.bytes * 100 / g.total,
                            g.arquivos_feitos,
                            g.arquivos,
                            bytes(g.velocidade)
                        );
                        let _ = std::io::Write::flush(&mut std::io::stdout());
                    }
                }
                _ => {}
            }
        }
        if !andando {
            println!();
            return ExitCode::SUCCESS;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

/// `audiophile esteira revisar`: as correspondências incertas guardadas no laudo do pedido.
fn revisar(
    e: &mut core_pipeline::esteira::Esteira,
    id: &str,
    escolha: &[String],
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let lista = e.revisoes(id)?;
    if lista.is_empty() {
        println!("nada esperando revisão");
        return Ok(ExitCode::SUCCESS);
    }
    if escolha.is_empty() {
        for (i, p) in lista.iter().enumerate() {
            println!(
                "  {}. {}  (confiança {:.0}%, fonte: {})",
                i + 1,
                p.caminho.display(),
                p.confianca * 100.0,
                p.origem.nome()
            );
            for l in p.descrever() {
                println!("       {l}");
            }
        }
        println!(
            "
Gravar: audiophile esteira revisar {id} 1 3 ...  (ou todas; descartar joga fora)"
        );
        return Ok(ExitCode::SUCCESS);
    }
    let aprovar: Vec<usize> = match escolha[0].as_str() {
        "todas" => (0..lista.len()).collect(),
        "descartar" => Vec::new(),
        _ => {
            let mut v = Vec::new();
            for x in escolha {
                match x.parse::<usize>() {
                    Ok(n) if (1..=lista.len()).contains(&n) => v.push(n - 1),
                    _ => {
                        eprintln!("número fora da lista (1 a {}): {x}", lista.len());
                        return Ok(ExitCode::from(2));
                    }
                }
            }
            v
        }
    };
    let mut rc = ExitCode::SUCCESS;
    for (i, r) in e.revisar(id, &aprovar, true)? {
        let nome = lista[i].caminho.file_name().unwrap_or_default().to_string_lossy();
        match r {
            Ok(f) if f.is_empty() => println!("  {}. {nome}: nada (os campos já estavam preenchidos)", i + 1),
            Ok(f) => println!("  {}. {nome}: gravado {}", i + 1, f.join(", ")),
            Err(err) => {
                println!("  {}. {nome}: [ERRO] {err}", i + 1);
                rc = ExitCode::from(1);
            }
        }
    }
    let descartadas = lista.len() - aprovar.len();
    if descartadas > 0 {
        println!("  {descartadas} descartada(s)");
    }
    Ok(rc)
}

/// Um aparelho pelo começo do ID.
fn achar_aparelho(m: &Motor, prefixo: &str) -> engine::Res<Option<core_store::aparelhos::AparelhoSalvo>> {
    let todos = m.com_banco(|b| b.aparelhos())?;
    let achados: Vec<_> = todos.into_iter().filter(|a| a.id.starts_with(prefixo.trim())).collect();
    Ok(match achados.len() {
        1 => achados.into_iter().next(),
        0 => {
            eprintln!("nenhum aparelho com o ID {prefixo}");
            None
        }
        _ => {
            eprintln!("mais de um aparelho começa com {prefixo}; mande mais letras");
            None
        }
    })
}

fn visto(t: Option<i64>) -> String {
    match t.and_then(|s| jiff::Timestamp::from_second(s).ok()) {
        Some(t) => t
            .to_zoned_datetime(jiff::tz::TimeZone::system())
            .strftime("%d/%m %H:%M")
            .to_string(),
        None => "nunca".into(),
    }
}

/// `audiophile aparelhos ...`: lista, convite (QR), permitir, revogar, esquecer, ligar, servir.
fn aparelhos(m: &Motor, params: &[String]) -> engine::Res<ExitCode> {
    let sub = params.first().map(String::as_str).unwrap_or("");
    let alvo = params.get(1).map(String::as_str).unwrap_or("");
    match sub {
        "" | "listar" => {
            let c = m.config().rede.clone();
            println!(
                "canal dos aparelhos: {}{}",
                if c.ligada {
                    "ligado"
                } else {
                    "desligado (audiophile aparelhos ligar)"
                },
                if c.ligada && !c.aceitar_pareamento {
                    ", sem pareamentos novos"
                } else {
                    ""
                }
            );
            let lista = m.com_banco(|b| b.aparelhos())?;
            if lista.is_empty() {
                println!("nenhum aparelho pareado: audiophile aparelhos convite");
            }
            for a in lista {
                println!(
                    "  {}  {:<10} {:<24} {:<8} visto {}{}  [{}]",
                    &a.id[..a.id.len().min(10)],
                    a.estado,
                    a.nome,
                    a.tipo,
                    visto(a.visto),
                    if a.caminho.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", a.caminho)
                    },
                    a.permissoes
                );
            }
        }
        "ligar" | "desligar" => {
            let sim = sub == "ligar";
            m.mudar_config(|c| c.rede.ligada = sim)?;
            println!(
                "canal dos aparelhos {} (vale na próxima vez que o app abrir)",
                if sim { "ligado" } else { "desligado" }
            );
        }
        "convite" | "novo-codigo" => {
            let (chave, arq) = engine::remoto::arquivos(&m.locais().dados);
            let k = sync::ponto::chave(&chave)?;
            let agora = jiff::Timestamp::now().as_second();
            let mut p = sync::pareamento::Pareamento::abrir(Some(&arq), agora);
            if sub == "novo-codigo" {
                p.trocar(agora);
                println!("código trocado; o QR anterior não vale mais");
            }
            let (codigo, vence) = p.codigo(agora);
            let conv = sync::pareamento::Convite {
                pc: k.public().to_string(),
                codigo: codigo.clone(),
                nome: engine::remoto::nome_do_pc(&m.config().rede.nome),
            };
            if let Some(q) = sync::qr::terminal(&conv.link()) {
                println!("{q}");
            }
            println!("link:   {}", conv.link());
            println!("código: {codigo} (vale até {}; troca a cada uso)", visto(Some(vence)));
            if !m.config().rede.ligada {
                println!("o canal está desligado: audiophile aparelhos ligar");
            }
        }
        "permitir" | "revogar" | "esquecer" if !alvo.is_empty() => {
            let Some(a) = achar_aparelho(m, alvo)? else {
                return Ok(ExitCode::from(1));
            };
            match sub {
                "permitir" => {
                    m.com_banco(|b| b.aparelho_estado(&a.id, "permitido"))?;
                }
                "revogar" => {
                    m.com_banco(|b| b.aparelho_estado(&a.id, "revogado"))?;
                }
                _ => {
                    m.com_banco(|b| b.aparelho_esquecer(&a.id))?;
                }
            }
            println!(
                "{}: {}",
                a.nome,
                match sub {
                    "permitir" => "permitido",
                    "revogar" => "revogado (a próxima chamada dele é recusada)",
                    _ => "esquecido",
                }
            );
        }
        "escolher" if !alvo.is_empty() => {
            let Some(a) = achar_aparelho(m, alvo)? else {
                return Ok(ExitCode::from(1));
            };
            let atual = sync::selecao::Selecao::de(&serde_json::from_str(&a.selecao).unwrap_or_default());
            let args = &params[2..];
            if args.is_empty() {
                println!(
                    "{}: {}",
                    a.nome,
                    serde_json::to_string_pretty(&atual.para_json()).unwrap_or_default()
                );
                return Ok(ExitCode::SUCCESS);
            }
            let mut s = atual;
            for x in args {
                let (k, v) = x.split_once('=').unwrap_or((x.as_str(), ""));
                let n = || v.trim().parse::<u64>().ok();
                match k {
                    "tudo" => s.tudo = true,
                    "nada" => {
                        s = sync::selecao::Selecao {
                            tudo: false,
                            ..Default::default()
                        }
                    }
                    "artista" => s.artistas.push(v.into()),
                    "album" => s.albuns.push(v.into()),
                    "playlist" => s.playlists.push(v.into()),
                    "musica" => s.musicas.push(v.into()),
                    "playlist-musicas" => s.playlists_musicas.push(v.into()),
                    "mais-musicas" if n().is_some() => s.mais_musicas = n().unwrap_or(0) as u32,
                    "curtidas" => s.curtidas = true,
                    "pedidos" => s.pedidos = true,
                    "mais" if n().is_some() => s.mais_tocadas = n().unwrap_or(0) as u32,
                    "limite" if n().is_some() => s.limite_mb = n().unwrap_or(0),
                    "limpeza" if n().is_some() => s.limpeza_meses = n().unwrap_or(0) as u32,
                    _ => {
                        eprintln!("não entendi {x}");
                        return Ok(ExitCode::from(2));
                    }
                }
            }
            let s = m.aparelho_escolher(&a.id, s)?;
            println!(
                "{}: {}",
                a.nome,
                serde_json::to_string_pretty(&s.para_json()).unwrap_or_default()
            );
        }
        "servir" => return servir(m),
        _ => {
            eprint!("{AJUDA}");
            return Ok(ExitCode::from(2));
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// `audiophile aparelhos servir`: o canal sem janela (com a esteira e o Soulseek, se ligados).
fn servir(m: &Motor) -> engine::Res<ExitCode> {
    if !m.config().rede.ligada {
        m.mudar_config(|c| c.rede.ligada = true)?;
        println!("canal dos aparelhos ligado");
    }
    let mut eventos = m.assinar();
    let _slsk = m.soulseek_ligar().ok();
    if m.config().esteira.ligada {
        m.soulseek_conectar();
        if let Err(e) = m.esteira_ligar() {
            eprintln!("esteira: {e}");
        }
    }
    m.remoto_ligar()?;
    let r = m
        .remoto()
        .ok_or_else(|| engine::Erro::Arquivo("o canal não ligou".into()))?;
    println!("PC: {}", r.servidor().id());
    for a in r.servidor().endereco().ip_addrs() {
        println!("endereço: {a}");
    }
    println!("convite: {}", r.servidor().convite().link());
    r.bloquear(r.servidor().online());
    println!("na internet (descoberta e relay prontos); aparelhos pareados já podem chamar");
    let (tx, parar) = std::sync::mpsc::channel();
    let _ = ctrlc::set_handler(move || {
        let _ = tx.send(());
    });
    println!("esperando aparelhos (Ctrl+C para sair)");
    let mut conectados = Vec::new();
    loop {
        if parar.try_recv().is_ok() {
            break;
        }
        match eventos.try_recv() {
            Ok(core_model::Event::Notice { title, message, .. }) => println!("* {title}: {message}"),
            Ok(core_model::Event::DevicesChanged) => {
                let agora = r.servidor().conectados();
                if agora != conectados {
                    let nomes = r.servidor().aparelhos();
                    for (id, caminho) in &agora {
                        let nome = nomes
                            .iter()
                            .find(|a| &a.id == id)
                            .map_or(id.as_str(), |a| a.nome.as_str());
                        println!("  conectado: {nome} ({caminho})");
                    }
                    if agora.is_empty() {
                        println!("  nenhum aparelho conectado");
                    }
                    conectados = agora;
                }
            }
            Ok(_) | Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => {}
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(200)),
        }
    }
    drop(r);
    m.remoto_desligar();
    m.esteira_desligar();
    m.soulseek_desligar();
    println!("canal parado");
    Ok(ExitCode::SUCCESS)
}

/// `audiophile status`: o `--hub-status` do Python (esteira, Soulseek, pedidos por estado, aparelhos).
fn status(m: &Motor) -> engine::Res<ExitCode> {
    let c = m.config();
    println!("audiophile {}", env!("CARGO_PKG_VERSION"));
    println!(
        "esteira: {}",
        if c.esteira.ligada {
            format!("ligada, coleção {}", c.esteira.colecao.display())
        } else {
            "desligada".into()
        }
    );
    let pedidos = m.pedidos(1000)?;
    let mut por: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for p in &pedidos {
        *por.entry(p.estado.rotulo()).or_default() += 1;
    }
    if por.is_empty() {
        println!("pedidos: nenhum");
    } else {
        let partes: Vec<String> = por.iter().map(|(k, v)| format!("{k}: {v}")).collect();
        println!("pedidos: {}", partes.join(" · "));
    }
    let lista = m.com_banco(|b| b.aparelhos())?;
    println!(
        "aparelhos: canal {}; {} pareado(s), {} pendente(s)",
        if c.rede.ligada { "ligado" } else { "desligado" },
        lista.iter().filter(|a| a.estado == "permitido").count(),
        lista.iter().filter(|a| a.estado == "pendente").count()
    );
    for a in lista.iter().filter(|a| a.estado != "revogado") {
        println!("  {:<24} {:<10} visto {}", a.nome, a.estado, visto(a.visto));
    }
    Ok(ExitCode::SUCCESS)
}

/// `audiophile aparelho`: um aparelho de teste com estado numa pasta, pelo mesmo caminho do app do
/// celular (`sync::celular`).
fn aparelho_de_teste(locais: &Locais, params: &[String]) -> engine::Res<ExitCode> {
    use serde_json::Value;
    use sync::celular::Celular;
    use sync::ponto::Rede;
    use sync::protocolo::{Operacao, TipoBusca};

    let mut pasta = locais.dados.join("aparelho-teste");
    let mut rede = Rede::Internet;
    let mut enderecos = Vec::new();
    let mut confirmar = false;
    let mut resto = Vec::new();
    let mut it = params.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--pasta" => pasta = it.next().map(PathBuf::from).unwrap_or(pasta),
            "--relay" => rede = Rede::SoRelay,
            "--local" => rede = Rede::Local,
            "--confirmar" => confirmar = true,
            "--endereco" | "--endereço" => match it.next().and_then(|e| e.parse().ok()) {
                Some(e) => enderecos.push(e),
                None => {
                    eprintln!("--endereco precisa de IP:PORTA");
                    return Ok(ExitCode::from(2));
                }
            },
            _ => resto.push(a.clone()),
        }
    }
    let Some(cmd) = resto.first().cloned() else {
        eprint!("{AJUDA}");
        return Ok(ExitCode::from(2));
    };
    let args = &resto[1..];
    let texto = args.join(" ");
    let erro = |e: sync::protocolo::ErroRemoto| engine::Erro::Arquivo(format!("{}: {}", e.codigo, e.mensagem));
    let mostrar = |v: &Value| println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
    match cmd.as_str() {
        "id" => {
            println!("{}", Celular::id(&pasta).map_err(erro)?);
            if let Some(pc) = Celular::pareado(&pasta) {
                println!("pareado com {} ({})", pc.nome, pc.pc);
            }
            return Ok(ExitCode::SUCCESS);
        }
        "esquecer" => {
            println!(
                "{}",
                if Celular::esquecer(&pasta) {
                    "PC esquecido"
                } else {
                    "não havia PC pareado"
                }
            );
            return Ok(ExitCode::SUCCESS);
        }
        _ => {}
    }
    if Celular::pareado(&pasta).is_none() && cmd != "parear" {
        eprintln!("este aparelho ainda não pareou: audiophile aparelho parear LINK");
        return Ok(ExitCode::from(2));
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| engine::Erro::Arquivo(e.to_string()))?;
    rt.block_on(async move {
        let cel = if cmd == "parear" {
            let Some(link) = args.first() else {
                eprintln!("parear precisa do link do QR (audiophile aparelhos convite)");
                return Ok(ExitCode::from(2));
            };
            let campo = |k: &str| {
                args.iter()
                    .find_map(|a| a.strip_prefix(&format!("{k}=")).map(str::to_owned))
            };
            let nome = campo("nome").unwrap_or_else(|| "Aparelho de teste".into());
            let tipo = campo("tipo").unwrap_or_else(|| "celular".into());
            let (cel, v) = Celular::parear(&pasta, rede, link, &nome, &tipo, enderecos)
                .await
                .map_err(erro)?;
            println!("pareado com {}: {}", cel.pc().nome, v["estado"].as_str().unwrap_or("?"));
            if v["estado"] == "pendente" {
                println!("permita no PC (tela Aparelhos ou audiophile aparelhos permitir {})", cel.cliente().id());
            }
            cel.fechar().await;
            return Ok(ExitCode::SUCCESS);
        } else {
            Celular::abrir(&pasta, rede).await.map_err(erro)?
        };
        let op = match cmd.as_str() {
            "eu" => Some(Operacao::Eu),
            "estado" => Some(Operacao::Estado),
            "pedidos" => Some(Operacao::Pedidos {
                estados: Vec::new(),
                limite: None,
                desde: None,
            }),
            "tocando" => Some(Operacao::Tocando),
            "tocar" => Some(Operacao::Tocar),
            "pausar" => Some(Operacao::Pausar),
            "proxima" | "próxima" => Some(Operacao::Proxima),
            "anterior" => Some(Operacao::Anterior),
            "volume" => match texto.parse::<f32>() {
                Ok(v) => Some(Operacao::Volume {
                    volume: (v / 100.0).clamp(0.0, 1.0),
                }),
                Err(_) => {
                    eprintln!("volume de 0 a 100");
                    return Ok(ExitCode::from(2));
                }
            },
            "buscar" if !texto.is_empty() => Some(Operacao::Buscar {
                consulta: texto.clone(),
                tipo: TipoBusca::Album,
                permitir_perdas: false,
            }),
            "cancelar" if !texto.is_empty() => Some(Operacao::Cancelar { id: texto.clone() }),
            _ => None,
        };
        let codigo = match (cmd.as_str(), op) {
            (_, Some(op)) => {
                mostrar(&cel.chamar(op).await.map_err(erro)?);
                ExitCode::SUCCESS
            }
            ("pedir", None) if !texto.is_empty() => {
                let op = Operacao::Pedir {
                    candidato: None,
                    consulta: Some(texto.clone()),
                    tipo: TipoBusca::Album,
                    auto: Some(true),
                    wishlist: false,
                    permitir_perdas: false,
                    no_celular: false,
                    chave: None,
                };
                match cel.chamar_ou_enfileirar(op).await.map_err(erro)? {
                    Ok(v) => mostrar(&v),
                    Err(id) => println!("sem rede: ficou na fila ({id}); sai sozinho quando o PC voltar"),
                }
                ExitCode::SUCCESS
            }
            ("fila", None) => {
                for i in cel.cliente().fila() {
                    println!(
                        "{} {}{}",
                        i.chamada.fila.clone().unwrap_or_default(),
                        i.chamada.op.nome(),
                        i.erro.map(|e| format!(" ({e})")).unwrap_or_default()
                    );
                }
                ExitCode::SUCCESS
            }
            ("enviar-fila", None) => {
                for e in cel.esvaziar_fila().await {
                    match e.resultado {
                        Ok(_) => println!("{} {}: feito", e.fila, e.op.nome()),
                        Err(x) => println!("{} {}: {} {}", e.fila, e.op.nome(), x.codigo, x.mensagem),
                    }
                }
                for i in cel.cliente().fila() {
                    println!(
                        "{} {}: continua na fila{}",
                        i.chamada.fila.clone().unwrap_or_default(),
                        i.chamada.op.nome(),
                        i.erro.map(|e| format!(" ({e})")).unwrap_or_default()
                    );
                }
                ExitCode::SUCCESS
            }
            ("seguir", None) => {
                println!("seguindo os eventos do PC ({}); Ctrl+C para sair", cel.pc().nome);
                let (tx, mut parar) = tokio::sync::oneshot::channel::<()>();
                let tx = std::sync::Mutex::new(Some(tx));
                let _ = ctrlc::set_handler(move || {
                    if let Some(t) = tx.trava().take() {
                        let _ = t.send(());
                    }
                });
                let r = tokio::select! {
                    r = cel.eventos(
                        |ini| {
                            if ini.recarregar {
                                println!("(perdi eventos antigos: recarregar tudo)");
                            }
                        },
                        |e| {
                            println!("#{} {}", e.seq, e.dados);
                            true
                        },
                    ) => Some(r),
                    _ = &mut parar => None,
                };
                if let Some(r) = r {
                    r.map_err(erro)?;
                    println!("o PC fechou o fluxo");
                }
                ExitCode::SUCCESS
            }
            ("sincronizar", None) if !texto.is_empty() => {
                let destino = PathBuf::from(&texto);
                let mut ultimo = std::time::Instant::now();
                let r = cel
                    .sincronizar(&destino, confirmar, &mut |p: &sync::recepcao::Progresso| {
                        if ultimo.elapsed().as_millis() > 500 {
                            ultimo = std::time::Instant::now();
                            println!(
                                "{}/{} arquivos, {:.1}/{:.1} MB  {}",
                                p.arquivos_feitos,
                                p.arquivos,
                                p.bytes_feitos as f64 / 1e6,
                                p.bytes as f64 / 1e6,
                                p.atual
                            );
                        }
                    })
                    .await
                    .map_err(erro)?;
                println!(
                    "pelo {}: {} baixados, {} iguais, {} adotados, {:.1} MB pela rede, {} álbuns novos, {} versões guardadas, {} removidos",
                    cel.caminho().await,
                    r.baixados,
                    r.iguais,
                    r.adotados,
                    r.bytes as f64 / 1e6,
                    r.albuns_novos,
                    r.versionados,
                    r.removidos
                );
                if r.retidos > 0 {
                    println!("{} arquivos para remover esperam confirmação: repita com --confirmar", r.retidos);
                }
                for e in &r.erros {
                    eprintln!("erro: {e}");
                }
                if r.erros.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(1) }
            }
            _ => {
                eprint!("{AJUDA}");
                ExitCode::from(2)
            }
        };
        let caminho = cel.caminho().await;
        if !caminho.is_empty() {
            eprintln!("(conexão: {caminho})");
        }
        cel.fechar().await;
        Ok(codigo)
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn numeros_em_portugues() {
        assert_eq!(mil(0), "0");
        assert_eq!(mil(999), "999");
        assert_eq!(mil(4826), "4.826");
        assert_eq!(mil(1234567), "1.234.567");
        assert_eq!(bytes(120_400_000_000), "120,4 GB");
        assert_eq!(duracao(90 * 60_000), "1 h 30 min");
        assert_eq!(segundos(1234), "1,2 s");
        assert_eq!(limpar(PathBuf::from(r"\\?\D:\m")), PathBuf::from(r"D:\m"));
    }
}
