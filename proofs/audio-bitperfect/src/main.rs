//! Prova 2 da R0, linha de comando.
//!
//!   audio-bitperfect dispositivos
//!   audio-bitperfect verificar <arquivo>...
//!   audio-bitperfect tocar [--saida N] <arquivo>...

use std::path::PathBuf;
use std::process::ExitCode;

use audio_bitperfect::{Amostras, Faixa, decodificar, para_24_bits};

fn uso() -> ExitCode {
    eprintln!(
        "uso:\n  audio-bitperfect dispositivos\n  audio-bitperfect verificar <arquivo>...\n  \
         audio-bitperfect tocar [--saida N] <arquivo>...\n\n\
         'tocar' abre a saída em modo exclusivo, toca as faixas emendadas sem intervalo e confere que cada byte\n\
         entregue ao driver é o do arquivo (fontes sem perdas)."
    );
    ExitCode::from(2)
}

fn carregar(arquivos: &[PathBuf]) -> Result<Vec<Faixa>, String> {
    arquivos
        .iter()
        .map(|a| decodificar(a).map_err(|e| format!("{}: {e}", a.display())))
        .collect()
}

fn descrever(f: &Faixa) -> String {
    let tipo = match (&f.amostras, f.bits) {
        (Amostras::Inteiras(_), Some(b)) => format!("{b} bits, sem perdas"),
        _ => "Opus (com perdas)".to_string(),
    };
    format!(
        "{} Hz, {} canais, {tipo}, {:.3} s",
        f.taxa,
        f.canais,
        f.quadros() as f64 / f64::from(f.taxa)
    )
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else { return uso() };
    let resultado = match cmd.as_str() {
        "dispositivos" => dispositivos(),
        "verificar" if args.len() > 1 => verificar(&args[1..].iter().map(PathBuf::from).collect::<Vec<_>>()),
        "tocar" if args.len() > 1 => {
            let (saida, resto) = if args[1] == "--saida" && args.len() > 3 {
                match args[2].parse() {
                    Ok(n) => (Some(n), &args[3..]),
                    Err(_) => return uso(),
                }
            } else {
                (None, &args[1..])
            };
            tocar(saida, &resto.iter().map(PathBuf::from).collect::<Vec<_>>())
        }
        _ => return uso(),
    };
    match resultado {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::FAILURE
        }
    }
}

fn verificar(arquivos: &[PathBuf]) -> Result<(), String> {
    let faixas = carregar(arquivos)?;
    for (a, f) in arquivos.iter().zip(&faixas) {
        println!("{}: {}", a.display(), descrever(f));
    }
    if let Some(dif) = faixas.iter().position(|f| !faixas[0].mesmo_formato(f)) {
        println!(
            "a faixa {} muda de formato: o dispositivo seria reaberto ali (não é sem intervalo)",
            dif + 1
        );
    } else {
        println!("todas no mesmo formato: emendam sem intervalo");
    }
    #[cfg(windows)]
    {
        let f = &faixas[0];
        match audio_bitperfect::saida::negociar(None, f.taxa, f.canais, f.bits.unwrap_or(24)) {
            Ok((c, _)) => println!(
                "saída padrão em modo exclusivo: aceita, contêiner de {} bytes com {} bits válidos",
                c.bytes, c.bits_validos
            ),
            Err(e) => println!("saída padrão em modo exclusivo: {e}"),
        }
    }
    Ok(())
}

#[cfg(windows)]
fn dispositivos() -> Result<(), String> {
    use audio_bitperfect::saida;
    for d in saida::listar()? {
        print!(
            "[{}] {}{}\n     modo exclusivo:",
            d.indice,
            d.nome,
            if d.padrao { "  (padrão)" } else { "" }
        );
        for (taxa, bits) in [(44_100, 16), (44_100, 24), (48_000, 24), (96_000, 24), (192_000, 24)] {
            let ok = saida::negociar(Some(d.indice), taxa, 2, bits).is_ok();
            print!("  {}/{} {}", taxa as f64 / 1000.0, bits, if ok { "✓" } else { "✗" });
        }
        println!();
    }
    Ok(())
}

#[cfg(windows)]
fn tocar(saida_idx: Option<u32>, arquivos: &[PathBuf]) -> Result<(), String> {
    use std::io::Write;

    use audio_bitperfect::{impressao_esperada, saida};

    let faixas = carregar(arquivos)?;
    let sem_perdas = faixas.iter().all(|f| matches!(f.amostras, Amostras::Inteiras(_)));
    let faixas: Vec<Faixa> = if sem_perdas {
        faixas
    } else {
        faixas.iter().map(para_24_bits).collect()
    };
    let total: u64 = faixas.iter().map(|f| f.quadros() as u64).sum();
    for (a, f) in arquivos.iter().zip(&faixas) {
        println!("{}: {}", a.display(), descrever(f));
    }
    let rel = saida::tocar(&faixas, saida_idx, |q| {
        print!("\rtocando {:>5.1}%", q as f64 * 100.0 / total.max(1) as f64);
        let _ = std::io::stdout().flush();
    })?;
    println!("\r                    ");
    println!(
        "formato no driver: {} Hz, contêiner de {} bytes com {} bits válidos, modo exclusivo",
        rel.taxa, rel.conteiner.bytes, rel.conteiner.bits_validos
    );
    println!(
        "período: {:.2} ms; folga mínima: {:.2} ms; possíveis faltas: {}",
        rel.periodo_ms, rel.folga_min_ms, rel.faltas
    );
    println!("quadros entregues: {} de {}", rel.quadros, total);
    if sem_perdas {
        let esperada = impressao_esperada(&faixas, rel.conteiner)?;
        let ok = esperada == rel.impressao_entregue && rel.quadros == total;
        println!(
            "bit-perfect até o driver: {} (impressão entregue {:016x}, esperada {:016x})",
            if ok { "SIM" } else { "NÃO" },
            rel.impressao_entregue.0,
            esperada.0
        );
        if !ok {
            return Err("o que saiu não é o que estava no arquivo".into());
        }
    } else {
        println!("fonte com perdas: arredondada para 24 bits (não se aplica bit-perfect)");
    }
    Ok(())
}

#[cfg(not(windows))]
fn dispositivos() -> Result<(), String> {
    Err("a saída exclusiva desta prova é do Windows (WASAPI); macOS e Linux entram na R2".into())
}

#[cfg(not(windows))]
fn tocar(_: Option<u32>, _: &[PathBuf]) -> Result<(), String> {
    let _ = para_24_bits;
    dispositivos()
}
