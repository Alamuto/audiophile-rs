//! Ouvir a coleção do PC no celular (R11.3): o proxy local que o player abre, a escolha da qualidade e os números do
//! "Diagnóstico da conexão".

use std::sync::Arc;

use sync::protocolo::{Operacao, Qualidade};
use sync::proxy::{Escolhidas, Preferencia, Proxy, escolher_qualidade};

use crate::{Aparelho, ErroAparelho, RT, invalido};

/// O que a pessoa escolheu nas configurações. Os nomes são os do fio (`original`, `opus160`...).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PreferenciaDeSom {
    pub em_casa: String,
    pub fora: String,
    /// "Economia de dados" ligada e o celular nos dados móveis.
    pub economizar: bool,
}

/// De onde o player tira uma faixa.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FluxoDeSom {
    /// Só vale neste aparelho e nesta sessão: não registrar.
    pub url: String,
    pub qualidade: String,
    /// "local", "direto", "relay" ou "" (ainda sem conexão).
    pub lugar: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct NumerosDeSom {
    /// kbit/s, suavizada; 0: ainda não se sabe.
    pub velocidade_kbps: u32,
    pub bytes_relay: u64,
    pub bytes_diretos: u64,
    pub retomadas: u32,
    pub falhas: u32,
    /// Do pedido do player ao primeiro byte, na última faixa.
    pub ultimo_inicio_ms: u32,
}

/// O proxy ligado (só em 127.0.0.1, com senha por sessão).
#[derive(uniffi::Object)]
pub struct Som {
    proxy: Proxy,
    cel: Arc<sync::celular::Celular>,
    escolhidas: Escolhidas,
}

#[uniffi::export]
impl Som {
    /// Onde tocar esta faixa. A qualidade é escolhida quando ela começa (`de_novo`) e fica até o fim: os pedidos de
    /// outros trechos têm de sair do mesmo arquivo. A exceção é o caminho cair para o
    /// relay, que só leva até 96k. `pausas`: quantas vezes o som parou para carregar há pouco.
    pub fn fluxo(&self, faixa: String, preferencia: PreferenciaDeSom, pausas: u32, de_novo: bool) -> FluxoDeSom {
        if de_novo {
            self.escolhidas.esquecer(&faixa);
        }
        let lugar = self.cel.cliente().lugar();
        let q = self
            .escolhidas
            .de(&faixa, lugar, || self.escolher(lugar, &preferencia, pausas));
        self.fluxo_em(&faixa, q, lugar)
    }

    /// Como [`Self::fluxo`] se a faixa começasse agora, sem mudar o que está decidido.
    pub fn fluxo_previsto(&self, faixa: String, preferencia: PreferenciaDeSom, pausas: u32) -> FluxoDeSom {
        let lugar = self.cel.cliente().lugar();
        self.fluxo_em(&faixa, self.escolher(lugar, &preferencia, pausas), lugar)
    }

    /// O caminho melhorou desde que esta faixa foi aberta, e reabri-la agora daria mais qualidade. `retomando`: ela está
    /// pausada e vai continuar; senão, é uma que ainda não começou.
    pub fn vale_refazer(&self, faixa: String, preferencia: PreferenciaDeSom, pausas: u32, retomando: bool) -> bool {
        let lugar = self.cel.cliente().lugar();
        let melhor = self.escolher(lugar, &preferencia, pausas);
        self.escolhidas
            .vale_refazer(&faixa, lugar, melhor, retomando, std::time::Instant::now())
    }

    pub fn numeros(&self) -> NumerosDeSom {
        let n = self.proxy.numeros();
        NumerosDeSom {
            velocidade_kbps: n.velocidade_kbps,
            bytes_relay: n.bytes_relay,
            bytes_diretos: n.bytes_diretos,
            retomadas: n.retomadas,
            falhas: n.falhas,
            ultimo_inicio_ms: n.ultimo_inicio_ms,
        }
    }

    /// A rede mudou: a velocidade medida na outra não vale mais.
    pub fn esquecer_velocidade(&self) {
        self.proxy.esquecer_velocidade();
    }
}

impl Som {
    fn escolher(&self, lugar: &str, p: &PreferenciaDeSom, pausas: u32) -> Qualidade {
        let pref = Preferencia {
            em_casa: Qualidade::de(&p.em_casa).unwrap_or(Qualidade::Original),
            fora: Qualidade::de(&p.fora).unwrap_or(Qualidade::Opus160),
            economizar: p.economizar,
        };
        escolher_qualidade(lugar, self.proxy.velocidade_por(lugar), pausas, &pref)
    }

    fn fluxo_em(&self, faixa: &str, q: Qualidade, lugar: &str) -> FluxoDeSom {
        FluxoDeSom {
            url: format!("{}/{faixa}?q={}", self.proxy.base(), q.nome()),
            qualidade: q.nome().into(),
            lugar: lugar.into(),
        }
    }
}

#[uniffi::export]
impl Aparelho {
    /// Liga o proxy de som deste aparelho. Vale até o objeto sair de uso.
    pub async fn ligar_som(&self) -> Result<Arc<Som>, ErroAparelho> {
        let cel = self.cel.clone();
        RT.spawn(async move {
            Ok(Arc::new(Som {
                proxy: Proxy::iniciar(cel.clone()).await.map_err(invalido)?,
                cel,
                escolhidas: Escolhidas::default(),
            }))
        })
        .await
        .map_err(invalido)?
    }

    /// "local" (mesma rede), "direto" (pela internet), "relay" ou "" (sem conexão), sem esperar.
    pub fn lugar(&self) -> String {
        self.cel.cliente().lugar().into()
    }

    /// Há quantos ms a conexão está aberta; 0: não há conexão.
    pub fn idade_da_conexao_ms(&self) -> u64 {
        self.cel.cliente().idade().map_or(0, |d| d.as_millis() as u64)
    }

    /// A capa de uma faixa do PC, em JPEG. `lado`: o tamanho pedido, em pixels.
    pub async fn capa_do_pc(&self, hash: String, lado: u32) -> Result<Vec<u8>, ErroAparelho> {
        let cel = self.cel.clone();
        RT.spawn(async move {
            let (_, b) = cel
                .cliente()
                .baixar_corpo(Operacao::Capa { hash, lado }, 4 << 20)
                .await?;
            Ok(b)
        })
        .await
        .map_err(invalido)?
    }

    /// Está no relay: tenta de novo o caminho direto, sem derrubar o que está tocando.
    pub async fn tentar_direto(&self) {
        let cel = self.cel.clone();
        let _ = RT.spawn(async move { cel.tentar_direto().await }).await;
    }

    /// Baixa `bytes` quaisquer do PC e mede: kbit/s.
    pub async fn medir_velocidade(&self, bytes: u64, acao: u32) -> Result<u32, ErroAparelho> {
        let cel = self.cel.clone();
        RT.spawn(crate::na_acao(
            acao,
            async move { Ok(cel.cliente().medir(bytes).await?) },
        ))
        .await
        .map_err(invalido)?
    }

    /// Os dois lados da conexão, para a tela de diagnóstico: `{lugar, atraso_ms, aqui, pc}` em JSON. Sem o PC (ou com
    /// um PC antigo), `pc` vem nulo e `erro` diz por quê.
    pub async fn diagnostico(&self, acao: u32) -> String {
        let cel = self.cel.clone();
        RT.spawn(crate::na_acao(acao, async move {
            let pc = cel.chamar(Operacao::Diagnostico).await;
            let c = cel.cliente();
            let aqui = serde_json::to_value(c.retrato()).unwrap_or_default();
            serde_json::json!({
                "lugar": c.lugar(),
                "atraso_ms": c.atraso_ms(),
                "ip": c.versao_ip(),
                "aqui": aqui,
                "erro": pc.as_ref().err().map(|e| e.codigo.clone()),
                "pc": pc.ok(),
            })
            .to_string()
        }))
        .await
        .unwrap_or_default()
    }
}
