//! Saída WASAPI, compartilhada e exclusiva. Base: `proofs/audio-bitperfect/src/saida.rs` (prova 2).
//!
//! - **Exclusivo**: o app fala direto com o driver, sem o mixer do Windows. Tenta o formato da fonte;
//!   se a placa recusa a taxa, usa a mais próxima que ela aceita e a fonte é reamostrada (e o evento
//!   de saída avisa que deixou de ser bit-perfect). Se a placa recusa o modo exclusivo de vez (outro
//!   app usando, ou proibido nas propriedades do dispositivo), cai para o compartilhado.
//! - **Compartilhado**: o formato do mixer (quase sempre `f32` em 48 kHz); a fonte é reamostrada aqui,
//!   com o nosso reamostrador, e não com o do Windows.

use wasapi::{
    AudioClient, AudioRenderClient, DeviceEnumerator, DeviceState, Direction, Handle, SampleType, StreamMode,
    WaveFormat, initialize_mta,
};

use crate::dsp::Ruido;
use crate::saida::{Abridor, Dispositivo, ErroSaida, FormatoSaida, Pedido, Saida, TipoAmostra, empacotar};

fn iniciar_com() {
    // pode já estar iniciado nesta linha de execução
    let _ = initialize_mta();
}

/// Põe a linha de execução atual no agendador multimídia do Windows (MMCSS, tarefa "Pro Audio"):
/// prioridade de áudio, para a placa não ficar sem dados quando o PC está ocupado. Devolve se deu
/// certo; sem o serviço (raro), segue com a prioridade normal.
pub fn prioridade_de_audio() -> bool {
    use windows_sys::Win32::System::Threading::AvSetMmThreadCharacteristicsW;
    let nome: Vec<u16> = "Pro Audio".encode_utf16().chain(Some(0)).collect();
    let mut indice = 0u32;
    // SAFETY: `nome` termina em zero e vive durante a chamada; `indice` é um u32 válido. O handle
    // devolvido não é revertido: vale enquanto a linha existir.
    let h = unsafe { AvSetMmThreadCharacteristicsW(nome.as_ptr(), &mut indice) };
    !h.is_null()
}

fn err(ctx: &str) -> impl Fn(wasapi::WasapiError) -> ErroSaida + '_ {
    move |e| ErroSaida::Abrir(format!("{ctx}: {e}"))
}

fn dispositivo(id: Option<&str>) -> Result<wasapi::Device, ErroSaida> {
    iniciar_com();
    let en = DeviceEnumerator::new().map_err(err("enumerar saídas"))?;
    match id {
        Some(id) => en
            .get_device(id)
            .or_else(|_| en.get_default_device(Direction::Render))
            .map_err(err("abrir a saída escolhida")),
        None => en
            .get_default_device(Direction::Render)
            .map_err(err("abrir a saída padrão")),
    }
}

fn formato_int(taxa: u32, canais: usize, bits: u8, bytes: u8) -> WaveFormat {
    WaveFormat::new(
        usize::from(bytes) * 8,
        usize::from(bits),
        SampleType::Int,
        taxa as usize,
        canais,
        None,
    )
}

/// Contêineres que guardam `bits` sem perder nada, do mais justo ao mais folgado.
fn conteineres(bits: Option<u32>) -> &'static [(u8, u8)] {
    match bits {
        Some(0..=16) => &[(16, 2), (24, 3), (24, 4), (32, 4)],
        Some(17..=24) | None => &[(24, 3), (24, 4), (32, 4), (16, 2)],
        Some(_) => &[(32, 4), (24, 4), (24, 3)],
    }
}

/// Taxas a tentar no exclusivo quando a placa recusa a da fonte: as da mesma família primeiro.
fn taxas_alternativas(taxa: u32) -> Vec<u32> {
    let familia44 = [44_100, 88_200, 176_400, 352_800];
    let familia48 = [48_000, 96_000, 192_000, 384_000];
    let (mesma, outra) = if taxa.is_multiple_of(11_025) {
        (familia44, familia48)
    } else {
        (familia48, familia44)
    };
    let mut v: Vec<u32> = mesma
        .iter()
        .chain(outra.iter())
        .copied()
        .filter(|&t| t != taxa)
        .collect();
    // as maiores que a fonte primeiro (reamostrar para cima perde menos)
    v.sort_by_key(|&t| (mesma.contains(&t) as u8 ^ 1, t < taxa, t.abs_diff(taxa)));
    v
}

#[derive(Default)]
pub struct AbridorWasapi;

impl AbridorWasapi {
    fn exclusivo(cliente: &AudioClient, p: &Pedido) -> Option<(FormatoSaida, WaveFormat)> {
        let mut taxas = vec![p.taxa];
        taxas.extend(taxas_alternativas(p.taxa));
        for taxa in taxas {
            for &(bits, bytes) in conteineres(p.bits) {
                let f = formato_int(taxa, p.canais, bits, bytes);
                if let Ok(aceito) = cliente.is_supported_exclusive_with_quirks(&f) {
                    let fs = FormatoSaida {
                        taxa,
                        canais: p.canais,
                        amostra: TipoAmostra::Int { bits, bytes },
                        exclusivo: true,
                    };
                    return Some((fs, aceito));
                }
            }
        }
        None
    }

    fn compartilhado(cliente: &AudioClient) -> Result<(FormatoSaida, WaveFormat), ErroSaida> {
        let mix = cliente.get_mixformat().map_err(err("formato do mixer"))?;
        let taxa = mix.get_samplespersec();
        let canais = usize::from(mix.get_nchannels());
        // pede f32 no formato do mixer (é o que o Windows usa por dentro)
        let f = WaveFormat::new(32, 32, SampleType::Float, taxa as usize, canais, None);
        Ok((
            FormatoSaida {
                taxa,
                canais,
                amostra: TipoAmostra::F32,
                exclusivo: false,
            },
            f,
        ))
    }

    fn resolver(&self, p: &Pedido) -> Result<(FormatoSaida, WaveFormat), ErroSaida> {
        let dev = dispositivo(p.dispositivo.as_deref())?;
        let cliente = dev.get_iaudioclient().map_err(err("abrir o cliente de áudio"))?;
        if p.exclusivo
            && let Some(r) = Self::exclusivo(&cliente, p)
        {
            return Ok(r);
        }
        Self::compartilhado(&cliente)
    }
}

impl Abridor for AbridorWasapi {
    fn dispositivos(&self) -> Vec<Dispositivo> {
        iniciar_com();
        let Ok(en) = DeviceEnumerator::new() else {
            return Vec::new();
        };
        let padrao = en.get_default_device(Direction::Render).and_then(|d| d.get_id()).ok();
        let Ok(col) = en.get_device_collection(Direction::Render) else {
            return Vec::new();
        };
        let n = col.get_nbr_devices().unwrap_or(0);
        (0..n)
            .filter_map(|i| col.get_device_at_index(i).ok())
            .filter(|d| matches!(d.get_state(), Ok(DeviceState::Active)))
            .filter_map(|d| {
                let id = d.get_id().ok()?;
                Some(Dispositivo {
                    padrao: Some(&id) == padrao.as_ref(),
                    nome: d.get_friendlyname().unwrap_or_else(|_| id.clone()),
                    id,
                })
            })
            .collect()
    }

    fn negociar(&self, p: &Pedido) -> Result<FormatoSaida, ErroSaida> {
        self.resolver(p).map(|r| r.0)
    }

    fn abrir(&self, p: &Pedido, f: FormatoSaida) -> Result<Box<dyn Saida>, ErroSaida> {
        let dev = dispositivo(p.dispositivo.as_deref())?;
        let mut cliente = dev.get_iaudioclient().map_err(err("abrir o cliente de áudio"))?;
        let wf = if f.exclusivo {
            let TipoAmostra::Int { bits, bytes } = f.amostra else {
                return Err(ErroSaida::Abrir("exclusivo sem formato inteiro".into()));
            };
            let pedido = formato_int(f.taxa, f.canais, bits, bytes);
            let aceito = cliente
                .is_supported_exclusive_with_quirks(&pedido)
                .map_err(err("a saída recusou o formato"))?;
            let (_, minimo) = cliente.get_device_period().map_err(err("período do dispositivo"))?;
            // 10 ms (ou o mínimo do driver), alinhado a 128 bytes por causa dos controladores Intel HDA
            let periodo = cliente
                .calculate_aligned_period_near(minimo.max(100_000), Some(128), &aceito)
                .map_err(err("calcular o período"))?;
            cliente
                .initialize_client(&aceito, Direction::Render, StreamMode::EventsExclusive { period_hns: periodo }, None)
                .map_err(err("abrir em modo exclusivo (outro app pode estar usando a saída, ou o modo exclusivo está proibido nas propriedades do dispositivo)"))?;
            aceito
        } else {
            let (_, wf) = Self::compartilhado(&cliente)?;
            cliente
                .initialize_client(
                    &wf,
                    Direction::Render,
                    StreamMode::EventsShared {
                        autoconvert: false,
                        buffer_duration_hns: 400_000,
                    },
                    None,
                )
                .map_err(err("abrir no modo compartilhado"))?;
            wf
        };
        let evento = cliente.set_get_eventhandle().map_err(err("evento"))?;
        let render = cliente.get_audiorenderclient().map_err(err("cliente de render"))?;
        let _ = wf;
        Ok(Box::new(SaidaWasapi {
            f,
            cliente,
            render,
            evento,
            ints: Vec::new(),
            bytes: Vec::new(),
            ruido: Ruido::default(),
            rodando: false,
        }))
    }
}

struct SaidaWasapi {
    f: FormatoSaida,
    cliente: AudioClient,
    render: AudioRenderClient,
    evento: Handle,
    ints: Vec<i32>,
    bytes: Vec<u8>,
    ruido: Ruido,
    rodando: bool,
}

impl Saida for SaidaWasapi {
    fn formato(&self) -> FormatoSaida {
        self.f
    }

    fn esperar_espaco(&mut self) -> Result<usize, ErroSaida> {
        if self.rodando {
            self.evento
                .wait_for_event(1000)
                .map_err(|e| ErroSaida::Perdida(e.to_string()))?;
        }
        let livre = self
            .cliente
            .get_available_space_in_frames()
            .map_err(|e| ErroSaida::Perdida(e.to_string()))?;
        Ok(livre as usize)
    }

    fn escrever(&mut self, amostras: &[f32], dither: bool) -> Result<(), ErroSaida> {
        empacotar(
            amostras,
            self.f.amostra,
            dither.then_some(&mut self.ruido),
            &mut self.ints,
            &mut self.bytes,
        );
        self.render
            .write_to_device(&self.bytes, None)
            .map_err(|e| ErroSaida::Perdida(e.to_string()))?;
        if !self.rodando {
            // começa depois do primeiro bloco, para não abrir com silêncio
            self.iniciar()?;
        }
        Ok(())
    }

    fn iniciar(&mut self) -> Result<(), ErroSaida> {
        if !self.rodando {
            self.cliente
                .start_stream()
                .map_err(|e| ErroSaida::Perdida(e.to_string()))?;
            self.rodando = true;
        }
        Ok(())
    }

    fn parar(&mut self) -> Result<(), ErroSaida> {
        if self.rodando {
            self.cliente
                .stop_stream()
                .map_err(|e| ErroSaida::Perdida(e.to_string()))?;
            self.rodando = false;
        }
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn taxas_alternativas_da_mesma_familia_primeiro() {
        let v = taxas_alternativas(44_100);
        assert_eq!(&v[..3], &[88_200, 176_400, 352_800]);
        let v = taxas_alternativas(96_000);
        assert_eq!(v[0], 192_000);
        assert!(v.iter().position(|&t| t == 48_000) < v.iter().position(|&t| t == 44_100));
    }
}
