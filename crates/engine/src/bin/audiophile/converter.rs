//! `audiophile converter`: a conversão em lote pela linha de comando, com as mesmas opções do conversor
//! do Audiophile em Python (os perfis salvos por ele guardam essas opções e continuam valendo).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

use core_model::trava::Trava as _;
use core_pipeline::conversao::arquivo::{self, Opcoes, Status};
use core_pipeline::conversao::lote::{self, Ajustes, Aviso, Orfaos, Resumo};
use core_pipeline::conversao::manifesto::Manifesto;
use core_pipeline::conversao::{capas, formatos, perfis, plano, vigia};
use core_pipeline::metadados;

pub const AJUDA: &str = "\
audiophile converter ORIGEM DESTINO --to FORMATO [opções]

  --to FORMATO            opus, mp3, m4a (aac), flac, ogg (vorbis), wav, alac
  --bitrate 160k          taxa fixa (sobrepõe o padrão do formato)
  --quality Q             qualidade VBR (mp3 0-9, ogg -1 a 10); ignorada com --bitrate e no Opus
  --workers N             conversões em paralelo (padrão: nº de núcleos)
  --ffmpeg-threads N      linhas de execução de cada ffmpeg (padrão: 1)
  --ext flac,wav          extensões de origem (padrão: conjunto amplo de áudio)
  --no-recursive          não descer em subpastas
  --overwrite             sobrescrever saídas que já existem
  --no-tags               não copiar as tags
  --no-cover-art          não copiar a capa embutida
  --rename-pattern P      renomear pelas tags: {artist} {albumartist} {album} {title} {track:02d}
                          {disc} {date} {year} {genre}; com / cria pastas a partir do destino
  --normalize             normalizar o volume (ganho, sem compressão)
  --target-lufs L         volume alvo da normalização (padrão: -16)
  --replaygain            gravar ReplayGain de faixa e de álbum (R128 no Opus), sem mexer no áudio
  --max-cover-size PX     reduzir a capa embutida para caber em PX×PX (0 = manter)
  --update                reconverter a saída cuja origem mudou
  --prune                 apagar as saídas cuja origem não existe mais (PERMANENTE; com --dry-run, só lista)
  --folder-cover          gravar cover.jpg em cada pasta de saída sem capa
  --always-reencode       sempre recodificar (sem a cópia inteligente)
  --playlists             converter também as playlists .m3u/.m3u8
  --fetch-missing-metadata
                          completar no MusicBrainz/Cover Art Archive as tags e a capa que faltarem
                          (nunca sobrescreve uma tag que já existe)
  --contact-info C        e-mail ou URL de contato (o MusicBrainz pede um no User-Agent)
  --acoustid-api-key K    chave do acoustid.org: identifica pelo som as faixas sem título/artista
  --review-uncertain      correspondências incertas (< 80%) não são gravadas: no fim, mostra e
                          pergunta uma a uma (só num terminal; senão, só lista)
  --no-lookup-cache       não usar o cache em disco das consultas ao MusicBrainz
  --dry-run               só mostrar o que seria feito (e, com --fetch-missing-metadata, o que seria
                          buscado online), sem gravar nada
  --watch                 depois de converter, vigiar a origem e converter o que chegar (Ctrl+C sai)
  --watch-interval S      segundos entre verificações no --watch (padrão: 30)
  --profile NOME          rodar os destinos salvos no perfil NOME
  --save-profile NOME     salvar esta origem/destino/opções como destino do perfil NOME
  --list-profiles         listar os perfis salvos
  --list-formats          listar os formatos de destino
";

#[derive(Debug, Default)]
struct Args {
    pastas: Vec<String>,
    to: Option<String>,
    bitrate: Option<String>,
    quality: Option<String>,
    workers: Option<i64>,
    ffmpeg_threads: Option<i64>,
    ext: Option<String>,
    no_recursive: bool,
    overwrite: bool,
    no_tags: bool,
    no_cover_art: bool,
    rename_pattern: String,
    normalize: bool,
    target_lufs: Option<f64>,
    replaygain: bool,
    max_cover_size: i64,
    update: bool,
    prune: bool,
    folder_cover: bool,
    always_reencode: bool,
    playlists: bool,
    dry_run: bool,
    watch: bool,
    watch_interval: Option<f64>,
    profile: Option<String>,
    save_profile: Option<String>,
    list_profiles: bool,
    list_formats: bool,
    fetch_missing: bool,
    contact_info: String,
    acoustid_api_key: String,
    review_uncertain: bool,
    no_lookup_cache: bool,
    /// Opções do Python que não existem aqui (ficam em perfis antigos): avisadas e ignoradas.
    ignoradas: Vec<String>,
}

const COM_VALOR: &[&str] = &[
    "--to",
    "--bitrate",
    "--quality",
    "--workers",
    "--ffmpeg-threads",
    "--ext",
    "--rename-pattern",
    "--target-lufs",
    "--max-cover-size",
    "--watch-interval",
    "--profile",
    "--save-profile",
    "--contact-info",
    "--acoustid-api-key",
    // do Python, ignorada
    "--export-log",
];

fn analisar(argv: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = argv.iter();
    while let Some(arg) = it.next() {
        if !arg.starts_with("--") || arg == "--" {
            if arg == "-v" {
                continue; // --verbose do Python: os detalhes vão para o log
            }
            a.pastas.push(arg.clone());
            continue;
        }
        let (nome, embutido) = match arg.split_once('=') {
            Some((n, v)) => (n, Some(v.to_owned())),
            None => (arg.as_str(), None),
        };
        let valor = if COM_VALOR.contains(&nome) {
            match embutido {
                Some(v) => Some(v),
                None => Some(
                    it.next()
                        .cloned()
                        .ok_or_else(|| format!("{nome} precisa de um valor"))?,
                ),
            }
        } else if embutido.is_some() {
            return Err(format!("{nome} não aceita valor"));
        } else {
            None
        };
        let v = || valor.clone().unwrap_or_default();
        let inteiro = |n: &str| {
            v().trim()
                .parse::<i64>()
                .map_err(|_| format!("{n}: número inteiro esperado, veio '{}'", v()))
        };
        let real = |n: &str| {
            v().trim()
                .parse::<f64>()
                .map_err(|_| format!("{n}: número esperado, veio '{}'", v()))
        };
        match nome {
            "--to" => a.to = Some(v()),
            "--bitrate" => a.bitrate = Some(v()),
            "--quality" => a.quality = Some(v()),
            "--workers" => a.workers = Some(inteiro(nome)?),
            "--ffmpeg-threads" => a.ffmpeg_threads = Some(inteiro(nome)?),
            "--ext" => a.ext = Some(v()),
            "--no-recursive" => a.no_recursive = true,
            "--overwrite" => a.overwrite = true,
            "--no-tags" => a.no_tags = true,
            "--no-cover-art" => a.no_cover_art = true,
            "--rename-pattern" => a.rename_pattern = v(),
            "--normalize" => a.normalize = true,
            "--target-lufs" => a.target_lufs = Some(real(nome)?),
            "--replaygain" => a.replaygain = true,
            "--max-cover-size" => a.max_cover_size = inteiro(nome)?,
            "--update" => a.update = true,
            "--prune" => a.prune = true,
            "--folder-cover" => a.folder_cover = true,
            "--always-reencode" => a.always_reencode = true,
            "--playlists" => a.playlists = true,
            "--dry-run" => a.dry_run = true,
            "--watch" => a.watch = true,
            "--watch-interval" => a.watch_interval = Some(real(nome)?),
            "--profile" => a.profile = Some(v()),
            "--save-profile" => a.save_profile = Some(v()),
            "--list-profiles" => a.list_profiles = true,
            "--list-formats" => a.list_formats = true,
            "--verbose" => {}
            "--fetch-missing-metadata" => a.fetch_missing = true,
            "--contact-info" => a.contact_info = v(),
            "--acoustid-api-key" => a.acoustid_api_key = v(),
            "--review-uncertain" => a.review_uncertain = true,
            "--no-lookup-cache" => a.no_lookup_cache = true,
            "--export-log" => a.ignoradas.push(nome.to_owned()),
            _ => return Err(format!("opção desconhecida: {nome}")),
        }
    }
    Ok(a)
}

fn erro(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("audiophile converter: {msg}");
    ExitCode::from(2)
}

fn listar_formatos() {
    println!("Formatos de destino (--to):\n");
    for f in formatos::FORMATOS {
        let padrao = f
            .taxa_padrao
            .map(str::to_owned)
            .or(f.qualidade_padrao.map(|q| format!("q={q}")))
            .unwrap_or("-".into());
        let quem = if f.gravador == formatos::Gravador::Ffmpeg {
            "ffmpeg"
        } else {
            "interno"
        };
        println!(
            "  {:<6} codec={:<12} padrão={:<8} capa={:<4} gravado por: {quem}",
            f.nome,
            f.codec,
            padrao,
            if f.aceita_capa { "sim" } else { "não" }
        );
    }
    println!("\nApelidos: aac -> m4a, vorbis -> ogg");
}

fn listar_perfis(caminho: &Path) -> ExitCode {
    let p = perfis::carregar(caminho);
    if p.is_empty() {
        println!(
            "Nenhum perfil salvo ({}). Crie um com --save-profile NOME.",
            caminho.display()
        );
        return ExitCode::SUCCESS;
    }
    for (nome, ds) in &p {
        println!("{nome}:");
        for d in ds {
            let fora = if perfis::unidade_presente(d.saida()) {
                ""
            } else {
                "   [unidade desconectada]"
            };
            println!("  - {}{fora}", d.rotulo());
        }
    }
    ExitCode::SUCCESS
}

fn rodar_perfil(nome: &str, extra: &[String], caminho: &Path) -> ExitCode {
    let p = perfis::carregar(caminho);
    let Some(ds) = p.get(nome) else {
        println!("Perfil não encontrado: {nome}. Use --list-profiles para ver os perfis salvos.");
        return ExitCode::from(2);
    };
    if extra.iter().any(|a| a == "--watch") {
        return erro("--watch não combina com --profile.");
    }
    let mut pior = 0u8;
    for (i, d) in ds.iter().enumerate() {
        println!(
            "\n=== Perfil '{nome}' — destino {}/{}: {} ===",
            i + 1,
            ds.len(),
            d.rotulo()
        );
        if let Some(fora) = [d.origem(), d.saida()]
            .into_iter()
            .find(|p| !perfis::unidade_presente(p))
        {
            let raiz: PathBuf = fora.components().take(1).collect();
            println!("Pulado: unidade desconectada ({}).", raiz.display());
            continue;
        }
        let mut args = d.args.clone();
        args.extend(extra.iter().cloned());
        let rc = codigo(rodar(&args));
        if rc == 130 {
            return ExitCode::from(130);
        }
        pior = pior.max(rc);
    }
    ExitCode::from(pior)
}

/// O número de um `ExitCode` (o tipo não expõe).
fn codigo(c: ExitCode) -> u8 {
    for n in [0u8, 1, 2, 130] {
        if c == ExitCode::from(n) {
            return n;
        }
    }
    1
}

fn absoluto(p: &str) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| PathBuf::from(p))
}

pub fn rodar(argv: &[String]) -> ExitCode {
    let a = match analisar(argv) {
        Ok(a) => a,
        Err(e) => return erro(e),
    };
    let caminho_perfis = perfis::caminho_padrao();
    if a.list_formats {
        listar_formatos();
        return ExitCode::SUCCESS;
    }
    if a.list_profiles {
        return listar_perfis(&caminho_perfis);
    }
    if let Some(nome) = &a.profile {
        let resto = perfis::sem_args_de_perfil(argv);
        if !a.pastas.is_empty() {
            return erro("com --profile, a origem e o destino vêm do perfil (não passe pastas).");
        }
        return rodar_perfil(nome, &resto, &caminho_perfis);
    }
    for i in &a.ignoradas {
        println!("[AVISO] {i} não existe nesta versão (os detalhes vão para o log do Audiophile); ignorado.");
    }
    let (Ok([origem, saida]), Some(to)) = (<[String; 2]>::try_from(a.pastas.clone()), a.to.clone()) else {
        return erro("ORIGEM, DESTINO e --to são obrigatórios (ou use --list-formats)");
    };
    let formato = match formatos::resolver(&to) {
        Ok(f) => f,
        Err(e) => return erro(e),
    };
    if a.watch && a.dry_run {
        return erro("--watch e --dry-run não combinam (o --watch converte de verdade).");
    }
    let intervalo = a.watch_interval.unwrap_or(vigia::INTERVALO.as_secs_f64());
    if intervalo < 1.0 {
        return erro("--watch-interval precisa ser pelo menos 1 segundo.");
    }
    let (origem, saida) = (absoluto(&origem), absoluto(&saida));
    if !origem.is_dir() {
        return erro(format!("Pasta de origem não existe: {}", origem.display()));
    }
    if core_pipeline::arquivos::mesmo_lugar(&origem, &saida) {
        return erro("A pasta de destino precisa ser diferente da pasta de origem.");
    }
    let nucleos = std::thread::available_parallelism().map_or(4, |n| n.get());
    let workers = a.workers.unwrap_or(nucleos as i64);
    if workers < 1 {
        return erro("--workers precisa ser pelo menos 1.");
    }
    if let Some(e) = formatos::validar(a.bitrate.as_deref(), a.quality.as_deref()) {
        return erro(e);
    }
    if a.normalize && a.replaygain {
        return erro("--normalize e --replaygain são alternativas: escolha um dos dois.");
    }
    if let Some(e) = capas::validar_max(a.max_cover_size) {
        return erro(e);
    }
    let lufs = a.target_lufs.unwrap_or(arquivo::LUFS_PADRAO);
    if a.normalize
        && let Some(e) = arquivo::validar_lufs(lufs)
    {
        return erro(e);
    }
    let mut op = Opcoes::new(formato);
    if op.ffmpeg.is_none() && formato.gravador == formatos::Gravador::Ffmpeg {
        return erro(format!(
            "o formato {} precisa do ffmpeg, que não foi encontrado (PATH ou %LOCALAPPDATA%\\Audiophile\\ferramentas).",
            formato.nome
        ));
    }

    if let Some(nome) = &a.save_profile {
        let resto = perfis::sem_args_de_perfil(argv);
        let e_pasta = |x: &String| {
            !x.starts_with('-') && {
                let p = absoluto(x);
                core_pipeline::arquivos::mesmo_lugar(&p, &origem) || core_pipeline::arquivos::mesmo_lugar(&p, &saida)
            }
        };
        let mut args = vec![origem.display().to_string(), saida.display().to_string()];
        args.extend(resto.into_iter().filter(|x| !e_pasta(x)));
        return match perfis::salvar_destino(
            nome,
            perfis::Destino {
                args,
                nome: String::new(),
            },
            &caminho_perfis,
        ) {
            Ok(n) => {
                println!(
                    "Perfil '{nome}' salvo com {n} destino(s) em {}.",
                    caminho_perfis.display()
                );
                println!("Para rodar:  audiophile converter --profile \"{nome}\"");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("não consegui salvar o perfil: {e}");
                ExitCode::from(1)
            }
        };
    }

    op.taxa = a.bitrate.clone();
    op.qualidade = a.quality.clone();
    op.copiar_tags = !a.no_tags;
    op.copiar_capa = !a.no_cover_art;
    op.sobrescrever = a.overwrite;
    op.atualizar = a.update;
    op.padrao_nomes = a.rename_pattern.clone();
    op.normalizar = a.normalize;
    op.lufs_alvo = lufs;
    op.sempre_recodificar = a.always_reencode;
    op.replaygain = a.replaygain;
    op.capa_max = a.max_cover_size as u32;
    op.fios_ffmpeg = a.ffmpeg_threads.unwrap_or(1).max(1) as usize;
    if a.fetch_missing {
        if a.contact_info.trim().is_empty() {
            println!("[AVISO] O MusicBrainz pede um contato (e-mail ou URL) no User-Agent das requisições.");
            println!("        Use --contact-info seuemail@exemplo.com para seguir a política deles corretamente.\n");
        }
        op.completar = Some(Arc::new(completar(&a, op.capa_max)));
    }
    let aj = Ajustes {
        tarefas: workers as usize,
        capa_de_pasta: a.folder_cover,
        playlists: a.playlists,
        recursivo: !a.no_recursive,
        orfaos: if a.prune { Orfaos::Apagar } else { Orfaos::Ignorar },
        ..Ajustes::default()
    };
    let extensoes: Vec<String> = match &a.ext {
        Some(e) => e
            .split(',')
            .map(|x| x.trim().trim_start_matches('.').to_lowercase())
            .filter(|x| !x.is_empty())
            .collect(),
        None => formatos::EXTENSOES_ORIGEM.iter().map(|e| (*e).to_owned()).collect(),
    };
    let ext: Vec<&str> = extensoes.iter().map(String::as_str).collect();

    let arquivos = plano::arquivos(&origem, &ext, aj.recursivo, Some(&saida));
    if arquivos.is_empty() && !a.watch {
        println!("Nenhum arquivo de áudio encontrado com essas extensões.");
        return ExitCode::SUCCESS;
    }
    let (pares, ajustados) = plano::pares(&origem, &saida, &arquivos, formato.ext);
    println!("Encontrados {} arquivo(s) em '{}'.", pares.len(), origem.display());
    if ajustados > 0 {
        println!(
            "[AVISO] {ajustados} arquivo(s) teriam o mesmo nome de saída (ex: a.flac e a.wav); os repetidos ganham ' (2)', ' (3)'... no nome."
        );
    }
    println!(
        "Destino: '{}'  |  formato: {}  |  tarefas: {workers}",
        saida.display(),
        formato.nome
    );
    if let Some(b) = &a.bitrate {
        println!("Bitrate: {b}");
    } else if let Some(q) = a.quality.as_deref().filter(|_| formato.nome != "opus") {
        println!("Qualidade (VBR): {q}");
    } else {
        println!(
            "Usando o padrão do formato ({})",
            formato.taxa_padrao.or(formato.qualidade_padrao).unwrap_or("-")
        );
    }
    let mut extras = Vec::new();
    if a.normalize {
        extras.push(format!("normalizar para {lufs} LUFS"));
    }
    if a.update {
        extras.push("sincronizar (reconverter o que mudou)".into());
    }
    if a.prune {
        extras.push("remover órfãos".into());
    }
    if a.folder_cover {
        extras.push("capa de pasta".into());
    }
    if a.always_reencode {
        extras.push("sempre recodificar".into());
    }
    if a.replaygain {
        extras.push("ReplayGain (etiquetas)".into());
    }
    if a.max_cover_size > 0 {
        extras.push(format!("capa embutida até {}px", a.max_cover_size));
    }
    if !a.rename_pattern.is_empty() {
        extras.push(format!("renomear: {}", a.rename_pattern));
    }
    if a.playlists {
        extras.push("playlists".into());
    }
    if a.fetch_missing {
        extras.push(if a.review_uncertain {
            "completar metadados (incertas para revisão)".into()
        } else {
            "completar metadados".into()
        });
    }
    if !extras.is_empty() {
        println!("Opções: {}", extras.join("; "));
    }

    if a.dry_run {
        return simular(&pares, &op, &origem, &saida, &a);
    }

    let cancelar = Arc::new(AtomicBool::new(false));
    {
        let c = Arc::clone(&cancelar);
        let _ = ctrlc::set_handler(move || {
            if !c.swap(true, Ordering::Relaxed) {
                println!("\nInterrompido pelo usuário — cancelando conversões em andamento...");
            }
        });
    }
    let m = Manifesto::abrir(&saida);
    let a_converter: Vec<(PathBuf, u64)> = plano::planejar(&pares, op.sobrescrever, Some(&m), op.atualizar)
        .into_iter()
        .filter(|i| i.acao == plano::Acao::Converter)
        .map(|i| (i.origem, i.tamanho))
        .collect();
    drop(m);
    if let Some(av) = plano::aviso_de_espaco(&a_converter, formato, &saida) {
        println!("[AVISO] Pouco espaço: {av}");
    }
    if a.watch {
        return vigiar(&a, &op, &aj, &origem, &saida, &ext, intervalo, &cancelar);
    }
    if pares.is_empty() {
        return ExitCode::SUCCESS;
    }
    lote_e_resumo(&pares, &op, &aj, &origem, &saida, &cancelar, &a).0
}

fn simular(pares: &[(PathBuf, PathBuf)], op: &Opcoes, origem: &Path, saida: &Path, a: &Args) -> ExitCode {
    let itens = lote::simular(pares, op, saida);
    for it in &itens {
        let (mostrado, nota) = if it.acao == plano::Acao::Pular {
            (
                it.existente.as_ref().unwrap_or(&it.destino),
                "   [já existe — seria pulado]".to_owned(),
            )
        } else if !it.nota.is_empty() {
            (&it.destino, format!("   [{}]", it.nota))
        } else {
            (&it.destino, String::new())
        };
        println!("  {}  ->  {}{nota}", it.origem.display(), mostrado.display());
        if let Some(c) = op.completar.as_deref().filter(|_| it.acao == plano::Acao::Converter) {
            let pedido = metadados::Pedido {
                aceita_capa: op.formato.aceita_capa,
                dica_nome: None,
                origem: None,
                simular: true,
            };
            println!(
                "      [preview metadados] {}",
                metadados::enriquecer(&it.origem, pedido, c).nota
            );
        }
    }
    if !a.rename_pattern.is_empty() {
        println!("\n(Com --rename-pattern o nome final só é conhecido depois da conversão, pelas tags.)");
    }
    let pulos = itens.iter().filter(|i| i.acao == plano::Acao::Pular).count();
    println!(
        "\nSimulação: {} para converter, {pulos} já existem (seriam pulados).",
        itens.len() - pulos
    );
    if a.prune {
        let m = Manifesto::abrir(saida);
        let orfas = lote::orfaos(&m, origem, saida);
        for (_, d) in &orfas {
            println!("  [seria removido — origem não existe mais] {}", d.display());
        }
        println!("Simulação: {} saída(s) órfã(s) seriam removidas.", orfas.len());
    }
    ExitCode::SUCCESS
}

/// Roda um lote e imprime o resumo. Devolve o código de saída e as origens que falharam.
fn lote_e_resumo(
    pares: &[(PathBuf, PathBuf)],
    op: &Opcoes,
    aj: &Ajustes,
    origem: &Path,
    saida: &Path,
    cancelar: &AtomicBool,
    a: &Args,
) -> (ExitCode, Vec<PathBuf>) {
    let contas = [
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    ];
    let total = pares.len();
    let tela = std::sync::Mutex::new(());
    let avisar = |av: Aviso<'_>| {
        if let Aviso::Terminou { resultado, .. } = av {
            let i = match resultado.status {
                Status::Ok => 0,
                Status::Pulado => 1,
                Status::Falhou => 2,
                Status::Cancelado => 3,
            };
            contas[i].fetch_add(1, Ordering::Relaxed);
            let _vez = tela.trava();
            let n: Vec<usize> = contas.iter().map(|c| c.load(Ordering::Relaxed)).collect();
            let canc = if n[3] > 0 {
                format!(" cancelados={}", n[3])
            } else {
                String::new()
            };
            print!(
                "\r[{}/{total}] ok={} pulados={} falhas={}{canc}   ",
                n.iter().sum::<usize>(),
                n[0],
                n[1],
                n[2]
            );
            let _ = std::io::stdout().flush();
        }
    };
    let s = lote::rodar(pares, op, aj, origem, saida, cancelar, &avisar);
    resumo(&s, a, op);
    let falhas: Vec<PathBuf> = s.falhas().map(|r| r.origem.clone()).collect();
    let rc = if cancelar.load(Ordering::Relaxed) {
        ExitCode::from(130)
    } else if s.falhas > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    };
    (rc, falhas)
}

fn resumo(s: &Resumo, a: &Args, op: &Opcoes) {
    println!("\n\n--- Resumo ---");
    println!("Convertidos: {}", s.ok);
    println!("Pulados (já existiam): {}", s.pulados);
    println!("Falharam: {}", s.falhas);
    if s.cancelados > 0 {
        println!("Cancelados: {}", s.cancelados);
    }
    println!("Tempo total: {:.1}s", s.segundos);
    if s.ok > 0 && s.bytes_origem > 0 {
        println!(
            "Tamanho original: {}  ->  Tamanho final: {}  ({})",
            plano::tamanho_humano(s.bytes_origem),
            plano::tamanho_humano(s.bytes_saida),
            plano::mudanca_de_tamanho(s.bytes_origem, s.bytes_saida)
        );
    }
    if s.substituidos > 0 {
        println!("Reconvertidos por mudança na origem: {}", s.substituidos);
    }
    if a.normalize {
        println!("Volume normalizado em {} arquivo(s).", s.normalizados);
    }
    if a.folder_cover {
        println!("Capas de pasta criadas: {}", s.capas);
    }
    if a.replaygain {
        println!(
            "ReplayGain gravado em {} faixa(s); ganho de álbum em {} álbum(ns).",
            s.faixas_replaygain, s.albuns_replaygain
        );
    }
    if s.copiados > 0 {
        println!("Copiados sem recodificar (já estavam no codec certo): {}", s.copiados);
    }
    if s.mantidos > 0 {
        println!(
            "Mantidos como estavam (origem com perdas; o formato sem perdas só aumentaria): {}",
            s.mantidos
        );
    }
    if s.avisos_com_perdas > 0 {
        println!(
            "Aviso: {} arquivo(s) recomprimidos de um formato com perdas para outro (a qualidade pode cair um pouco).",
            s.avisos_com_perdas
        );
    }
    if a.prune {
        println!("Saídas órfãs removidas: {}", s.apagados);
        for e in &s.erros_ao_apagar {
            println!("  [ERRO ao remover] {e}");
        }
    }
    for w in &s.avisos {
        println!("[AVISO] {w}");
    }
    let capas: Vec<_> = s.resultados.iter().filter(|r| !r.nota_capa.is_empty()).collect();
    if !capas.is_empty() {
        println!("\nAvisos de capa em {} arquivo(s):", capas.len());
        for r in capas {
            println!("  {}: {}", nome(&r.destino), r.nota_capa);
        }
    }
    if let Some(c) = op.completar.as_deref() {
        let feitos: Vec<_> = s.completados().collect();
        println!(
            "\nMetadados/capa completados via internet em {} arquivo(s).",
            feitos.len()
        );
        for r in feitos {
            let k = r.completar.as_ref().expect("filtrado");
            println!(
                "  {}: {} (fonte: {}, confiança {:.0}%)",
                nome(&r.destino),
                k.preenchidos.join(", "),
                k.origem.map_or("-", metadados::Origem::nome),
                k.confianca * 100.0
            );
        }
        println!(
            "Cache de álbum: {} reaproveitado(s), {} nova(s) busca(s).",
            c.cache.acertos.load(Ordering::Relaxed),
            c.cache.faltas.load(Ordering::Relaxed)
        );
        let reaproveitadas = CACHE_DISCO.get().map_or(0, |d| d.acertos.load(Ordering::Relaxed));
        if reaproveitadas > 0 {
            println!(
                "Cache em disco: {reaproveitadas} consulta(s) ao MusicBrainz reaproveitada(s) de execuções anteriores."
            );
        }
    }
    if let Some(pl) = &s.playlists {
        let falta = if pl.faltando > 0 {
            format!("; {} sem arquivo convertido, retiradas", pl.faltando)
        } else {
            String::new()
        };
        println!(
            "Playlists convertidas: {} ({} faixa(s){falta})",
            pl.gravadas, pl.entradas
        );
        for e in &pl.erros {
            println!("  [ERRO] {e}");
        }
    }
    let pendentes: Vec<_> = s.pendentes().collect();
    if let Some(c) = op.completar.as_deref().filter(|_| !pendentes.is_empty()) {
        use std::io::IsTerminal;
        let mut ler = |p: &str| -> Option<String> {
            print!("{p}");
            let _ = std::io::stdout().flush();
            let mut l = String::new();
            (std::io::stdin().read_line(&mut l).ok()? > 0).then_some(l)
        };
        revisar_pendentes(&pendentes, std::io::stdin().is_terminal(), &mut ler, |p| {
            metadados::aplicar(p, Some(c.fonte.as_ref()))
        });
    }
    let mut renomeados: Vec<_> = s.resultados.iter().filter(|r| r.renomeado_para.is_some()).collect();
    renomeados.sort_by(|x, y| x.origem.cmp(&y.origem));
    if !renomeados.is_empty() {
        println!("\nRenomeados com base nas tags em {} arquivo(s):", renomeados.len());
        for r in renomeados {
            println!(
                "  {}  ->  {}",
                nome(&r.origem),
                nome(r.renomeado_para.as_ref().expect("filtrado"))
            );
        }
    }
    let mut falhas: Vec<_> = s.falhas().collect();
    falhas.sort_by(|x, y| x.origem.cmp(&y.origem));
    if !falhas.is_empty() {
        println!("\nArquivos que falharam:");
        for r in falhas {
            println!("  {}: {}", r.origem.display(), r.mensagem);
        }
    }
}

/// O cache em disco do completar, para o resumo contar o que foi reaproveitado.
static CACHE_DISCO: std::sync::OnceLock<Arc<core_store::consultas::Consultas>> = std::sync::OnceLock::new();

/// O completar da linha de comando: caches na pasta de dados do Audiophile (os mesmos da esteira).
fn completar(a: &Args, capa_max: u32) -> metadados::Completar {
    core_meta::musicbrainz::definir_contato(&a.contact_info);
    let fonte = if a.no_lookup_cache {
        metadados::Internet::sem_cache()
    } else {
        metadados::Internet::em(&engine::Locais::padrao().dados.join("metadados"))
    };
    let disco = fonte.consultas.ligado().then(|| fonte.consultas.clone());
    let _ = CACHE_DISCO.set(fonte.consultas.clone());
    let mut c = metadados::Completar::novo(Box::new(fonte), disco);
    a.acoustid_api_key.trim().clone_into(&mut c.chave_acoustid);
    c.revisar = a.review_uncertain;
    c.capa_max = capa_max;
    c
}

/// Mostra as correspondências incertas e, num terminal, pergunta uma a uma (`review_pending`).
/// Devolve quantas gravou.
fn revisar_pendentes(
    itens: &[&metadados::Pendente],
    mut interativo: bool,
    perguntar: &mut dyn FnMut(&str) -> Option<String>,
    aplicar: impl Fn(&metadados::Pendente) -> Result<Vec<String>, String>,
) -> usize {
    println!("\n{} correspondência(s) incerta(s) não foram gravadas:", itens.len());
    let mut feitas = 0;
    for p in itens {
        println!(
            "\n  {}  (confiança {:.0}%, fonte: {})",
            nome(&p.caminho),
            p.confianca * 100.0,
            p.origem.nome()
        );
        for l in p.descrever() {
            println!("    {l}");
        }
        if !interativo {
            continue;
        }
        let Some(resp) = perguntar("  Gravar? [s/N] ") else {
            interativo = false;
            continue;
        };
        if matches!(resp.trim().to_lowercase().as_str(), "s" | "sim" | "y" | "yes") {
            match aplicar(p) {
                Ok(f) => {
                    feitas += usize::from(!f.is_empty());
                    let o = if f.is_empty() {
                        "nada (os campos já estavam preenchidos)".to_owned()
                    } else {
                        f.join(", ")
                    };
                    println!("    gravado: {o}");
                }
                Err(e) => println!("    [ERRO] {e}"),
            }
        }
    }
    if !interativo {
        println!("\n(Rode num terminal interativo para aprovar uma a uma.)");
    }
    feitas
}

fn nome(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[allow(clippy::too_many_arguments)]
fn vigiar(
    a: &Args,
    op: &Opcoes,
    aj: &Ajustes,
    origem: &Path,
    saida: &Path,
    ext: &[&str],
    intervalo: f64,
    cancelar: &AtomicBool,
) -> ExitCode {
    let mut v = vigia::Vigia::novo(origem, saida, op.formato.ext, ext);
    v.recursivo = aj.recursivo;
    v.atualizar = op.atualizar;
    v.varrer(SystemTime::now()); // primeira foto: a partir dela, as mudanças são vistas
    println!(
        "\nVigiando '{}' a cada {intervalo}s (Ctrl+C para sair). O que já está na pasta e falta converter entra na próxima verificação.",
        origem.display()
    );
    let mut rc = 0u8;
    // como no Python: cada rodada com novidade faz o pós-processamento inteiro (com --prune e
    // --playlists, poda os órfãos e regrava as playlists)
    loop {
        let fim = Instant::now() + Duration::from_secs_f64(intervalo);
        while Instant::now() < fim && !cancelar.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
        }
        if cancelar.load(Ordering::Relaxed) {
            break;
        }
        let itens = v.varrer(SystemTime::now());
        if itens.is_empty() {
            continue;
        }
        let hora = core_pipeline::substituir::carimbo(jiff::Timestamp::now())
            .split('-')
            .nth(1)
            .map(|h| format!("{}:{}:{}", &h[0..2], &h[2..4], &h[4..6]))
            .unwrap_or_default();
        println!(
            "\n[{hora}] {} música(s) nova(s) ou alterada(s) — convertendo...",
            itens.len()
        );
        let pares: Vec<(PathBuf, PathBuf)> = itens.into_iter().map(|i| (i.origem, i.destino)).collect();
        let (c, falhas) = lote_e_resumo(&pares, op, aj, origem, saida, cancelar, a);
        rc = codigo(c);
        for f in falhas {
            v.marcar_falha(&f);
        }
        if !cancelar.load(Ordering::Relaxed) {
            println!("\nVigiando de novo (Ctrl+C para sair)...");
        }
    }
    println!("\nVigia encerrada.");
    ExitCode::from(if rc == 0 || rc == 130 { 130 } else { rc })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    #[test]
    fn analisa_como_o_python() {
        let a = analisar(&s(&[
            "D:/M",
            "E:/C",
            "--to",
            "mp3",
            "--bitrate=320k",
            "--update",
            "--prune",
            "-v",
            "--contact-info",
            "x@y",
            "--export-log",
            "log.txt",
            "--fetch-missing-metadata",
            "--review-uncertain",
        ]))
        .unwrap();
        assert_eq!(a.pastas, vec!["D:/M", "E:/C"]);
        assert_eq!(
            (a.to.as_deref(), a.bitrate.as_deref(), a.update, a.prune),
            (Some("mp3"), Some("320k"), true, true)
        );
        assert_eq!(a.ignoradas, vec!["--export-log"]);
        assert!(a.fetch_missing && a.review_uncertain && a.contact_info == "x@y");
        assert!(analisar(&s(&["--workers", "x"])).unwrap_err().contains("inteiro"));
        assert!(analisar(&s(&["--to"])).unwrap_err().contains("precisa de um valor"));
        assert!(analisar(&s(&["--nada"])).unwrap_err().contains("desconhecida"));
        assert!(analisar(&s(&["--overwrite=1"])).is_err());
    }

    #[test]
    fn revisao_pergunta_uma_a_uma() {
        let p = |n: &str| metadados::Pendente {
            caminho: PathBuf::from(n),
            campos: vec![("title".into(), "T".into())],
            confianca: 0.7,
            ..Default::default()
        };
        let (a, b, c) = (p("a.opus"), p("b.opus"), p("c.opus"));
        let gravados = std::cell::RefCell::new(Vec::new());
        let aplicar = |x: &metadados::Pendente| {
            gravados.borrow_mut().push(nome(&x.caminho));
            Ok(vec!["title".to_owned()])
        };
        let mut respostas = vec![Some("s\n".to_owned()), Some("\n".to_owned()), Some("SIM".to_owned())].into_iter();
        let n = revisar_pendentes(&[&a, &b, &c], true, &mut |_| respostas.next().flatten(), aplicar);
        assert_eq!(n, 2);
        assert_eq!(*gravados.borrow(), ["a.opus", "c.opus"]);
        // fora de um terminal (ou com a entrada fechada) só lista
        gravados.borrow_mut().clear();
        assert_eq!(revisar_pendentes(&[&a], false, &mut |_| Some("s".into()), aplicar), 0);
        assert_eq!(revisar_pendentes(&[&a, &b], true, &mut |_| None, aplicar), 0);
        assert!(gravados.borrow().is_empty());
    }
}
