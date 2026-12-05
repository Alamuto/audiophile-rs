//! Saída WASAPI em modo exclusivo: o app fala direto com o driver, sem o mixer do Windows (que reamostra,
//! mistura e mexe no volume). O formato do dispositivo é o formato da fonte, ou o app recusa.

use std::time::Instant;

use wasapi::{DeviceEnumerator, DeviceState, Direction, SampleType, StreamMode, WaveFormat, initialize_mta};

use crate::{Conteiner, Faixa, Fila, Impressao, empacotar};

#[derive(Debug, Clone)]
pub struct Dispositivo {
    pub indice: u32,
    pub nome: String,
    pub padrao: bool,
}

fn erro(contexto: &str) -> impl Fn(wasapi::WasapiError) -> String + '_ {
    move |e| format!("{contexto}: {e}")
}

fn iniciar() {
    // Pode já estar iniciado nesta thread; o resultado não importa.
    let _ = initialize_mta();
}

pub fn listar() -> Result<Vec<Dispositivo>, String> {
    iniciar();
    let en = DeviceEnumerator::new().map_err(erro("enumerar dispositivos"))?;
    let padrao = en.get_default_device(Direction::Render).and_then(|d| d.get_id()).ok();
    let col = en
        .get_device_collection(Direction::Render)
        .map_err(erro("listar saídas"))?;
    let mut out = Vec::new();
    for i in 0..col.get_nbr_devices().map_err(erro("contar saídas"))? {
        let d = col.get_device_at_index(i).map_err(erro("abrir saída"))?;
        if !matches!(d.get_state(), Ok(DeviceState::Active)) {
            continue;
        }
        out.push(Dispositivo {
            indice: i,
            nome: d.get_friendlyname().unwrap_or_else(|_| format!("saída {i}")),
            padrao: d.get_id().ok() == padrao,
        });
    }
    Ok(out)
}

fn dispositivo(indice: Option<u32>) -> Result<wasapi::Device, String> {
    iniciar();
    let en = DeviceEnumerator::new().map_err(erro("enumerar dispositivos"))?;
    match indice {
        None => en.get_default_device(Direction::Render).map_err(erro("saída padrão")),
        Some(i) => en
            .get_device_collection(Direction::Render)
            .and_then(|c| c.get_device_at_index(i))
            .map_err(erro("saída escolhida")),
    }
}

fn formato(taxa: u32, canais: usize, c: Conteiner) -> WaveFormat {
    WaveFormat::new(
        usize::from(c.bytes) * 8,
        usize::from(c.bits_validos),
        SampleType::Int,
        taxa as usize,
        canais,
        None,
    )
}

/// Formato e contêiner que o dispositivo aceita em modo exclusivo para esta fonte, sem cortar bits.
pub fn negociar(indice: Option<u32>, taxa: u32, canais: usize, bits: u32) -> Result<(Conteiner, WaveFormat), String> {
    let dev = dispositivo(indice)?;
    let cliente = dev.get_iaudioclient().map_err(erro("abrir cliente de áudio"))?;
    for c in Conteiner::candidatos(bits) {
        if let Ok(f) = cliente.is_supported_exclusive_with_quirks(&formato(taxa, canais, *c)) {
            return Ok((*c, f));
        }
    }
    Err(format!(
        "a saída não aceita {taxa} Hz / {bits} bits / {canais} canais em modo exclusivo sem converter \
         (o motor real reabre no formato mais próximo e avisa que deixou de ser bit-perfect)"
    ))
}

/// O que aconteceu numa reprodução.
#[derive(Debug)]
pub struct Relatorio {
    pub conteiner: Conteiner,
    pub taxa: u32,
    pub periodo_ms: f64,
    pub quadros: u64,
    /// O menor tempo que sobrou entre escrever um bloco e o prazo do driver. Perto de zero = risco de falha.
    pub folga_min_ms: f64,
    /// Intervalos entre pedidos do driver maiores que 1,8 período: um bloco pode ter saído atrasado (estalo).
    pub faltas: u32,
    pub impressao_entregue: Impressao,
}

/// Toca as faixas em sequência, sem intervalo, em modo exclusivo, e devolve a impressão de cada byte
/// entregue ao driver. As faixas precisam ter o mesmo formato e ser inteiras (sem perdas ou já convertidas).
pub fn tocar(faixas: &[Faixa], indice: Option<u32>, mut ao_avancar: impl FnMut(u64)) -> Result<Relatorio, String> {
    let primeira = faixas.first().ok_or("nada para tocar")?;
    let bits = primeira.bits.ok_or("a fonte precisa ser inteira")?;
    let (conteiner, fmt) = negociar(indice, primeira.taxa, primeira.canais, bits)?;
    let dev = dispositivo(indice)?;
    let mut cliente = dev.get_iaudioclient().map_err(erro("abrir cliente de áudio"))?;
    let (_, minimo) = cliente.get_device_period().map_err(erro("período do dispositivo"))?;
    // 10 ms (ou o mínimo do driver), alinhado a 128 bytes por causa dos controladores Intel HDA.
    let periodo = cliente
        .calculate_aligned_period_near(minimo.max(100_000), Some(128), &fmt)
        .map_err(erro("calcular período"))?;
    cliente
        .initialize_client(&fmt, Direction::Render, StreamMode::EventsExclusive { period_hns: periodo }, None)
        .map_err(erro("abrir em modo exclusivo (outro app pode estar usando a saída, ou o modo exclusivo está proibido nas propriedades do dispositivo)"))?;
    let evento = cliente.set_get_eventhandle().map_err(erro("evento"))?;
    let render = cliente.get_audiorenderclient().map_err(erro("cliente de render"))?;
    let tamanho = cliente.get_buffer_size().map_err(erro("tamanho do buffer"))? as usize;
    let periodo_ms = tamanho as f64 * 1000.0 / f64::from(primeira.taxa);

    let mut fila = Fila::nova(faixas)?;
    let canais = fila.canais();
    let mut amostras = Vec::new();
    let mut bytes = Vec::new();
    let mut impressao = Impressao::default();
    let mut quadros = 0u64;
    let mut faltas = 0u32;
    let mut folga_min = f64::INFINITY;
    let bloco = |fila: &mut Fila, n: usize, amostras: &mut Vec<i32>, bytes: &mut Vec<u8>| -> Result<usize, String> {
        let lidos = fila.proximos_inteiros(n, amostras);
        amostras.resize(n * canais, 0); // fim da fila: completa o bloco com silêncio digital
        empacotar(amostras, conteiner, bytes)?;
        Ok(lidos)
    };

    // Encher antes de começar, para não abrir com silêncio.
    let livre = cliente.get_available_space_in_frames().map_err(erro("espaço"))? as usize;
    let mut lidos = bloco(&mut fila, livre, &mut amostras, &mut bytes)?;
    impressao.somar(&bytes[..lidos * canais * usize::from(conteiner.bytes)]);
    quadros += lidos as u64;
    render.write_to_device(&bytes, None).map_err(erro("escrever"))?;
    cliente.start_stream().map_err(erro("iniciar"))?;

    let mut silencio_final = 0;
    let mut ultimo: Option<Instant> = None;
    loop {
        evento.wait_for_event(1000).map_err(erro("esperar o driver"))?;
        let t = Instant::now();
        if let Some(u) = ultimo
            && lidos > 0
            && t.duration_since(u).as_secs_f64() * 1000.0 > periodo_ms * 1.8
        {
            faltas += 1;
        }
        ultimo = Some(t);
        let livre = cliente.get_available_space_in_frames().map_err(erro("espaço"))? as usize;
        if livre == 0 {
            continue;
        }
        lidos = bloco(&mut fila, livre, &mut amostras, &mut bytes)?;
        impressao.somar(&bytes[..lidos * canais * usize::from(conteiner.bytes)]);
        quadros += lidos as u64;
        render.write_to_device(&bytes, None).map_err(erro("escrever"))?;
        folga_min = folga_min.min(periodo_ms - t.elapsed().as_secs_f64() * 1000.0);
        ao_avancar(quadros);
        if lidos == 0 {
            silencio_final += 1;
            if silencio_final > 3 {
                break; // deixa o último bloco real sair do buffer
            }
        }
    }
    cliente.stop_stream().map_err(erro("parar"))?;
    Ok(Relatorio {
        conteiner,
        taxa: primeira.taxa,
        periodo_ms,
        quadros,
        folga_min_ms: folga_min,
        faltas,
        impressao_entregue: impressao,
    })
}
