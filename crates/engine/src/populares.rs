//! "Mais tocadas" da página do artista: as gravações mais ouvidas dele no ListenBrainz, guardadas no banco.
//! A consulta leva só o ID do artista no MusicBrainz (achado pelo nome, como a foto e o resumo), uma por
//! segundo no máximo; com o serviço desligado (Configurações › Serviços) fica só o que já está guardado.

use std::time::{SystemTime, UNIX_EPOCH};

use core_store::populares::Popular;

use crate::Motor;

/// Uma lista guardada vale uma semana; uma consulta que não achou nada, um dia.
const VALE_S: i64 = 7 * 24 * 3600;
const VAZIA_VALE_S: i64 = 24 * 3600;
/// Quantas se guardam por artista.
const GUARDAR: usize = 30;

fn agora_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Ainda vale (não precisa consultar de novo)?
pub fn ainda_vale(quando: i64, vazia: bool, agora: i64) -> bool {
    agora - quando < if vazia { VAZIA_VALE_S } else { VALE_S }
}

impl Motor {
    /// As gravações mais ouvidas do artista: do banco se ainda valem; senão do ListenBrainz (se o serviço
    /// estiver ligado). Sem rede, volta o que estiver guardado, mesmo velho. Roda fora da linha da interface.
    pub fn populares_do_artista(&self, nome: &str) -> Result<Vec<Popular>, String> {
        let chave = crate::fundo::chave_do_artista(nome);
        if chave.is_empty() {
            return Ok(Vec::new());
        }
        let guardada = self.com_banco(|b| b.populares(&chave)).map_err(|e| e.to_string())?;
        if let Some((quando, l)) = &guardada
            && ainda_vale(*quando, l.is_empty(), agora_s())
        {
            return Ok(l.clone());
        }
        let velha = guardada.map(|(_, l)| l).unwrap_or_default();
        if !self.config().servicos.mais_tocadas {
            return Ok(velha);
        }
        let mbid = match self.com_banco(|b| b.artista_info(&chave)).ok().flatten() {
            Some(i) if !i.mbid.is_empty() => i.mbid,
            _ => match core_meta::musicbrainz::buscar_artista(nome) {
                Ok(Some(a)) => a.mbid,
                Ok(None) => String::new(),
                Err(e) => {
                    return if velha.is_empty() {
                        Err(e.to_string())
                    } else {
                        Ok(velha)
                    };
                }
            },
        };
        let novas: Vec<Popular> = if mbid.is_empty() {
            Vec::new()
        } else {
            match core_meta::listenbrainz::populares_do_artista(&mbid) {
                Ok(l) => l
                    .into_iter()
                    .take(GUARDAR)
                    .map(|p| Popular {
                        mbid: p.mbid,
                        titulo: p.titulo,
                        album: p.album,
                        duracao_ms: p.duracao_ms,
                        escutas: p.escutas,
                    })
                    .collect(),
                // limite (429), fora do ar ou sem rede: o que já havia, e tenta de novo noutra abertura
                Err(e) => {
                    return if velha.is_empty() {
                        Err(e.to_string())
                    } else {
                        Ok(velha)
                    };
                }
            }
        };
        self.com_banco(|b| b.gravar_populares(&chave, agora_s(), &novas))
            .map_err(|e| e.to_string())?;
        Ok(novas)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn validade_do_cache() {
        assert!(ainda_vale(0, false, VALE_S - 1));
        assert!(!ainda_vale(0, false, VALE_S));
        assert!(ainda_vale(0, true, VAZIA_VALE_S - 1));
        assert!(!ainda_vale(0, true, VAZIA_VALE_S), "a vazia é consultada de novo antes");
    }
}
