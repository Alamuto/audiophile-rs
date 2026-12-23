//! Tipos comuns: IDs, comandos e eventos.
//!
//! A interface do computador e o celular falam com o motor **só** por [`Command`] e [`Event`]
//! (plano, seção 6.1). Assim, tudo que o computador faz o celular pode pedir, com permissão.

pub mod arquivos;
pub mod chaves;
pub mod protecao;
pub mod texto;
pub mod trava;

use std::fmt;

/// Identificador estável de um aparelho pareado (chave pública do iroh, em texto).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DeviceId(pub String);

/// O que cada aparelho pode fazer (plano, seção 6.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    /// Buscar no Soulseek e pedir álbuns (executado pelo computador).
    Request,
    /// Controlar a reprodução do computador.
    RemoteControl,
    /// Receber músicas (as baixadas).
    Receive,
    /// Ouvir a coleção do computador por streaming (2.0).
    Listen,
    /// Mudar a conta do Soulseek, pastas e configurações. Só o próprio computador.
    Admin,
}

/// Estado de um pedido. Os mesmos estados do hub atual (contrato `hub-v1`), para portar as regras e testes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RequestState {
    Novo,
    Buscando,
    Escolhendo,
    NaFila,
    Baixando,
    Verificando,
    Quarentena,
    Importando,
    Convertendo,
    Sincronizando,
    NoCelular,
    SemCelular,
    Concluido,
    NaWishlist,
    SemResultado,
    Erro,
    Cancelado,
}

/// Tom visual do estado (design system: ok, atenção, erro, em andamento, cancelado).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Warn,
    Error,
    Busy,
    Off,
}

impl RequestState {
    /// O mesmo mapeamento do Dopamine e do Auxio Plus (DESIGN.md).
    pub fn tone(self) -> Tone {
        use RequestState::*;
        match self {
            Concluido | NoCelular | SemCelular => Tone::Ok,
            Escolhendo | Quarentena | NaWishlist | SemResultado => Tone::Warn,
            Erro => Tone::Error,
            Cancelado => Tone::Off,
            _ => Tone::Busy,
        }
    }

    /// Nome no contrato atual (`hub-v1`).
    pub fn wire_name(self) -> &'static str {
        use RequestState::*;
        match self {
            Novo => "novo",
            Buscando => "buscando",
            Escolhendo => "escolhendo",
            NaFila => "na_fila",
            Baixando => "baixando",
            Verificando => "verificando",
            Quarentena => "quarentena",
            Importando => "importando",
            Convertendo => "convertendo",
            Sincronizando => "sincronizando",
            NoCelular => "no_celular",
            SemCelular => "sem_celular",
            Concluido => "concluido",
            NaWishlist => "na_wishlist",
            SemResultado => "sem_resultado",
            Erro => "erro",
            Cancelado => "cancelado",
        }
    }

    pub const ALL: [RequestState; 17] = {
        use RequestState::*;
        [
            Novo,
            Buscando,
            Escolhendo,
            NaFila,
            Baixando,
            Verificando,
            Quarentena,
            Importando,
            Convertendo,
            Sincronizando,
            NoCelular,
            SemCelular,
            Concluido,
            NaWishlist,
            SemResultado,
            Erro,
            Cancelado,
        ]
    };
}

impl fmt::Display for RequestState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.wire_name())
    }
}

/// Pedido ao motor. Cresce fase a fase; cada variante exige uma [`Permission`].
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Play,
    Pause,
    Next,
    Previous,
    SetVolume(f32),
    Search { query: String, kind: SearchKind },
    CancelRequest { id: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchKind {
    Album,
    Track,
    Artist,
}

impl Command {
    pub fn required_permission(&self) -> Permission {
        match self {
            Command::Play | Command::Pause | Command::Next | Command::Previous | Command::SetVolume(_) => {
                Permission::RemoteControl
            }
            Command::Search { .. } | Command::CancelRequest { .. } => Permission::Request,
        }
    }
}

/// Do que trata um [`Event::Notice`]: diz à interface onde ele fica na lista de notificações e para onde leva.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeAbout {
    /// um pedido da esteira, que já anuncia cada estado em [`Event::RequestChanged`]
    Request,
    /// música que chegou com cara de FLAC falso
    FakeLossless,
    /// a coleção e as remoções dela
    Library,
    /// as saídas extras (conversões)
    Outputs,
    /// playlists que o celular mudou
    Devices,
    /// aparelho novo pedindo entrada, que já aparece em [`Event::DevicesChanged`]
    Pairing,
}

/// Notícia do motor para quem estiver ouvindo (interface, celular).
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    RequestChanged {
        id: u64,
        state: RequestState,
    },
    PlaybackPosition {
        seconds: f64,
    },
    /// Varredura de uma pasta da coleção andando. `total` é 0 enquanto lista os arquivos.
    LibraryScanProgress {
        folder: String,
        done: u64,
        total: u64,
    },
    /// Varredura terminada; a coleção mudou se `added + changed + removed > 0`.
    LibraryScanFinished {
        folder: String,
        added: u64,
        changed: u64,
        removed: u64,
        errors: u64,
        millis: u64,
    },
    /// Algo deu errado fora de uma ação do usuário (pasta sumiu, observador caiu).
    Problem {
        message: String,
    },
    /// Letra baixada para uma faixa (caminho do arquivo).
    /// (Também quando procurou e não achou: quem espera para de esperar.)
    LyricsFound {
        path: String,
    },
    /// Foto ou resumo de um artista chegou (chave = nome dobrado).
    ArtistInfoFound {
        key: String,
    },
    /// Capas baixadas entraram na coleção.
    CoversChanged {
        tracks: u64,
    },
    /// Um serviço externo mudou de estado (`lastfm`, `listenbrainz`, `discord`, `fundo`).
    ServiceStatus {
        service: String,
        ok: bool,
        message: String,
    },
    /// Algo que o usuário deve saber (ex.: "Possível FLAC falso"); `warn` pede o tom de atenção.
    Notice {
        title: String,
        message: String,
        warn: bool,
        about: NoticeAbout,
    },
    /// O aparelho confirmou músicas novas (só as que ele não tinha).
    DeviceSynced {
        id: String,
        name: String,
        tracks: u64,
    },
    /// Algo trazido do Spotify mudou (chegou, foi conferido, a fila andou).
    SpotifyChanged {
        /// playlists ou "Amei" mudaram (e não só a fila)
        library: bool,
    },
    /// O streaming para os aparelhos mudou (alguém começou ou parou de ouvir, chegou histórico). R11.
    StreamingChanged,
    /// A lista de aparelhos mudou (pareou, conectou, desconectou, permitido, revogado). R5.
    DevicesChanged,
    /// Um aparelho pediu para a reprodução do PC fazer algo (controle remoto, R5.2). Quem toca (a
    /// interface) executa.
    RemoteCommand {
        device: String,
        command: Command,
    },
    /// A sincronização com um aparelho andou (R5.3): arquivos e bytes feitos e o total.
    SyncProgress {
        device: String,
        files_done: u64,
        files: u64,
        bytes_done: u64,
        bytes: u64,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tons_iguais_ao_design_system_atual() {
        // DESIGN.md (Fase 6): ok, atenção, erro, cancelado; o resto é "em andamento"
        let ok: Vec<_> = RequestState::ALL
            .iter()
            .filter(|s| s.tone() == Tone::Ok)
            .map(|s| s.wire_name())
            .collect();
        assert_eq!(ok, ["no_celular", "sem_celular", "concluido"]);
        let warn: Vec<_> = RequestState::ALL
            .iter()
            .filter(|s| s.tone() == Tone::Warn)
            .map(|s| s.wire_name())
            .collect();
        assert_eq!(warn, ["escolhendo", "quarentena", "na_wishlist", "sem_resultado"]);
        assert_eq!(RequestState::Erro.tone(), Tone::Error);
        assert_eq!(RequestState::Cancelado.tone(), Tone::Off);
        assert_eq!(RequestState::Baixando.tone(), Tone::Busy);
    }

    #[test]
    fn nomes_unicos_no_contrato() {
        let mut names: Vec<_> = RequestState::ALL.iter().map(|s| s.wire_name()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 17);
    }

    #[test]
    fn celular_nao_mexe_na_conta() {
        assert_eq!(Command::Pause.required_permission(), Permission::RemoteControl);
        assert_eq!(
            Command::CancelRequest { id: 1 }.required_permission(),
            Permission::Request
        );
    }
}
