//! Configurações do Soulseek na interface (R3.8): as opções que faltavam, de forma genérica
//! (liga/desliga, número, texto), mais pessoas bloqueadas, estatísticas, imagem do perfil e o
//! ausente automático. Os textos gravam ao apertar Enter ou ao sair do campo.

use crate::registro_ui::Ouvir as _;
use std::time::{Duration, Instant};

use engine::soulseek::cliente::config::{ConfigSoulseek, Estatisticas, QuemBaixa};
use engine::soulseek::{Estado, Pedido};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{AppContext, Context, Entity, PathPromptOptions, Window};

use crate::app::Casca;
use crate::sons::Som;

/// Gera o enum e o acesso ao campo da configuração (só tipos `Copy`).
macro_rules! campos {
    ($(#[$m:meta])* $nome:ident: $tipo:ty { $($v:ident => $($c:ident).+),* $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $nome { $($v),* }
        impl $nome {
            pub fn ler(self, c: &ConfigSoulseek) -> $tipo {
                match self { $(Self::$v => c.$($c).+),* }
            }
            pub fn campo(self, c: &mut ConfigSoulseek) -> &mut $tipo {
                match self { $(Self::$v => &mut c.$($c).+),* }
            }
        }
    };
}

campos! {
    /// Opções liga/desliga.
    Op: bool {
        SalasPrivadas => salas_privadas,
        ReabrirPrivadas => conversas.reabrir_privadas,
        GuardarPrivadas => conversas.guardar_privadas,
        GuardarSalas => conversas.guardar_salas,
        RegistrarTransferencias => conversas.registrar_transferencias,
        VigiarPalavras => conversas.vigiar_palavras,
        AmigosSemLimite => transferencias.amigos_sem_limite,
        FilaEmOrdem => transferencias.fila_em_ordem,
        VagasPorBanda => transferencias.vagas_por_banda,
        LimitePorTransferencia => transferencias.limite_por_transferencia,
        UsarMotivoBanido => transferencias.usar_motivo_banido,
        EnvioRemoto => transferencias.envio_remoto,
        ReescanearDiario => transferencias.reescanear_diario,
        FiltrosDownload => transferencias.filtros_download_ligados,
        BloqueioPaises => transferencias.bloqueio_paises,
        HistoricoBusca => busca.historico_ligado,
        MostrarPrivados => busca.mostrar_privados,
        Som => notificacoes.som,
        ArquivoBaixado => notificacoes.arquivo_baixado,
        PastaBaixada => notificacoes.pasta_baixada,
        EnvioNaFila => notificacoes.envio_na_fila,
        MensagemPrivada => notificacoes.mensagem_privada,
        MencaoPrivada => notificacoes.mencao_privada,
        Sala => notificacoes.sala,
        MencaoSala => notificacoes.mencao_sala,
        DesejoEncontrado => notificacoes.desejo_encontrado,
        NotificarWindows => notificacoes.windows,
        UsarMotivoPais => transferencias.usar_motivo_pais,
    }
}

campos! {
    /// Opções numéricas (escolhidas entre poucos valores).
    Num: u32 {
        AusenteApos => ausente_apos,
        MaxResultados => busca.max_resultados,
        MinCaracteres => busca.min_caracteres,
        FilaArquivos => transferencias.fila_arquivos,
        FilaMb => transferencias.fila_mb,
        LinhasSalas => conversas.linhas_salas,
        LinhasPrivadas => conversas.linhas_privadas,
        BandaEnvio => transferencias.banda_envio,
        QuemEnvia => transferencias.quem_envia,
        ReescanearHora => transferencias.reescanear_hora,
        MaxMostrados => busca.max_mostrados,
        EnvioAlt => transferencias.envio_alt_kib,
        DownloadAlt => transferencias.download_alt_kib,
    }
}

/// Opções de texto. Listas são escritas separadas por vírgula.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Texto {
    RespostaAutomatica,
    PalavrasChave,
    Descricao,
    MotivoBanido,
    AoTerminar,
    AoTerminarPasta,
    FormatoNp,
    FiltrosDownload,
    PaisesBloqueados,
    Servidor,
    Interface,
    Portas,
    PastaIncompletos,
    PastaRecebidos,
    FiltrosCompartilhar,
    IpsIgnorados,
    IpsBloqueados,
    MotivoPais,
}

impl Texto {
    pub const TODOS: [Texto; 18] = [
        Texto::Servidor,
        Texto::Interface,
        Texto::Portas,
        Texto::PastaIncompletos,
        Texto::PastaRecebidos,
        Texto::FiltrosCompartilhar,
        Texto::IpsIgnorados,
        Texto::IpsBloqueados,
        Texto::MotivoPais,
        Texto::RespostaAutomatica,
        Texto::PalavrasChave,
        Texto::Descricao,
        Texto::MotivoBanido,
        Texto::AoTerminar,
        Texto::AoTerminarPasta,
        Texto::FormatoNp,
        Texto::FiltrosDownload,
        Texto::PaisesBloqueados,
    ];

    pub fn dica(self) -> &'static str {
        match self {
            Texto::RespostaAutomatica => tr!("Ex.: Estou longe, respondo depois"),
            Texto::PalavrasChave => tr!("jazz, coltrane, vinil"),
            Texto::Descricao => tr!("Quem é você, o que coleciona…"),
            Texto::MotivoBanido => tr!("Motivo mostrado a quem está banido"),
            Texto::AoTerminar => tr!("Comando ($ é o arquivo)"),
            Texto::AoTerminarPasta => tr!("Comando ($ é a pasta)"),
            Texto::FormatoNp => tr!("$a - $t"),
            Texto::FiltrosDownload => tr!("*.exe, *.msi, desktop.ini"),
            Texto::PaisesBloqueados => tr!("Códigos de duas letras: XX, YY"),
            Texto::Servidor => "server.slsknet.org:2242",
            Texto::Interface => tr!("Vazio: automático"),
            Texto::Portas => tr!("Ex.: 2234-2239"),
            Texto::PastaIncompletos => tr!("Pasta dos arquivos pela metade"),
            Texto::PastaRecebidos => tr!("Pasta do que mandam para você"),
            Texto::FiltrosCompartilhar => tr!("Ex.: *.cue, Thumbs.db, Rascunhos\\"),
            Texto::IpsIgnorados => tr!("Ex.: 203.0.113.7"),
            Texto::IpsBloqueados => tr!("Ex.: 198.51.100.*"),
            Texto::MotivoPais => tr!("Motivo mostrado a quem está num país bloqueado"),
        }
    }

    /// Por que o valor digitado não vale (o campo fica vermelho e nada é gravado).
    pub fn validar(self, valor: &str) -> Result<(), &'static str> {
        let v = valor.trim();
        match self {
            Texto::Servidor => {
                let (host, porta) = v.rsplit_once(':').map_or((v, None), |(h, p)| (h, Some(p)));
                if host.trim().is_empty() || host.contains(char::is_whitespace) {
                    return Err(tr!(
                        "Escreva o endereço do servidor, por exemplo server.slsknet.org:2242"
                    ));
                }
                match porta.map(|p| p.trim().parse::<u16>()) {
                    Some(Ok(0) | Err(_)) => Err(tr!("A porta do servidor vai de 1 a 65535")),
                    _ => Ok(()),
                }
            }
            Texto::Interface if !v.is_empty() && v.parse::<std::net::IpAddr>().is_err() => {
                Err(tr!("Escreva um IP deste computador (ou deixe vazio)"))
            }
            Texto::Portas => match faixa_portas(v) {
                Some(_) => Ok(()),
                None => Err(tr!(
                    "Escreva uma porta ou uma faixa entre 1024 e 65535, por exemplo 2234-2239"
                )),
            },
            Texto::PastaIncompletos | Texto::PastaRecebidos if v.is_empty() => Err(tr!("A pasta não pode ficar vazia")),
            Texto::IpsIgnorados | Texto::IpsBloqueados => {
                let ok = v.split(',').map(str::trim).filter(|p| !p.is_empty()).all(ip_ou_padrao);
                if ok {
                    Ok(())
                } else {
                    Err(tr!("Escreva IPs (IPv4), separados por vírgula; * vale qualquer número"))
                }
            }
            _ => Ok(()),
        }
    }

    pub fn ler(self, c: &ConfigSoulseek) -> String {
        match self {
            Texto::RespostaAutomatica => c.resposta_automatica.clone(),
            Texto::PalavrasChave => c.conversas.palavras_chave.join(", "),
            Texto::Descricao => c.perfil.descricao.clone(),
            Texto::MotivoBanido => c.transferencias.motivo_banido.clone(),
            Texto::AoTerminar => c.transferencias.ao_terminar.clone(),
            Texto::AoTerminarPasta => c.transferencias.ao_terminar_pasta.clone(),
            Texto::FormatoNp => c.tocando_agora.formato.clone(),
            Texto::FiltrosDownload => c
                .transferencias
                .filtros_download
                .iter()
                .map(|(p, _)| p.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            Texto::PaisesBloqueados => c.transferencias.paises_bloqueados.join(", "),
            Texto::Servidor => format!("{}:{}", c.servidor, c.porta_servidor),
            Texto::Interface => c.interface.clone(),
            Texto::Portas => {
                if c.porta_de == c.porta_ate {
                    c.porta_de.to_string()
                } else {
                    format!("{}-{}", c.porta_de, c.porta_ate)
                }
            }
            Texto::PastaIncompletos => c.transferencias.pasta_incompletos.display().to_string(),
            Texto::PastaRecebidos => c.transferencias.pasta_recebidos.display().to_string(),
            Texto::FiltrosCompartilhar => c.transferencias.filtros_compartilhar.join(", "),
            Texto::IpsIgnorados => c.ips_ignorados.keys().cloned().collect::<Vec<_>>().join(", "),
            Texto::IpsBloqueados => c.ips_bloqueados.keys().cloned().collect::<Vec<_>>().join(", "),
            Texto::MotivoPais => c.transferencias.motivo_pais.clone(),
        }
    }

    pub fn gravar(self, c: &mut ConfigSoulseek, valor: &str) {
        let lista = || -> Vec<String> {
            let mut v: Vec<String> = Vec::new();
            for p in valor.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                if !v.iter().any(|x| x == p) {
                    v.push(p.to_owned());
                }
            }
            v
        };
        let texto = valor.trim().to_owned();
        if self.validar(valor).is_err() {
            return;
        }
        // IP → nota: os que continuam guardam a nota que tinham
        let ips = |antigos: &std::collections::BTreeMap<String, String>| -> std::collections::BTreeMap<String, String> {
            lista()
                .into_iter()
                .map(|ip| {
                    let nota = antigos.get(&ip).cloned().unwrap_or_default();
                    (ip, nota)
                })
                .collect()
        };
        match self {
            Texto::Servidor => {
                let (host, porta) = texto
                    .rsplit_once(':')
                    .map_or((texto.as_str(), None), |(h, p)| (h, Some(p)));
                c.servidor = host.trim().to_owned();
                if let Some(Ok(p)) = porta.map(|p| p.trim().parse::<u16>()) {
                    c.porta_servidor = p;
                }
            }
            Texto::Interface => c.interface = texto,
            Texto::Portas => {
                if let Some((de, ate)) = faixa_portas(&texto) {
                    c.porta_de = de;
                    c.porta_ate = ate;
                }
            }
            Texto::PastaIncompletos => c.transferencias.pasta_incompletos = texto.into(),
            Texto::PastaRecebidos => c.transferencias.pasta_recebidos = texto.into(),
            Texto::FiltrosCompartilhar => c.transferencias.filtros_compartilhar = lista(),
            Texto::IpsIgnorados => c.ips_ignorados = ips(&c.ips_ignorados),
            Texto::IpsBloqueados => c.ips_bloqueados = ips(&c.ips_bloqueados),
            Texto::MotivoPais => c.transferencias.motivo_pais = texto,
            Texto::RespostaAutomatica => c.resposta_automatica = texto,
            Texto::PalavrasChave => c.conversas.palavras_chave = lista(),
            Texto::Descricao => c.perfil.descricao = valor.trim_end().to_owned(),
            Texto::MotivoBanido => c.transferencias.motivo_banido = texto,
            Texto::AoTerminar => c.transferencias.ao_terminar = texto,
            Texto::AoTerminarPasta => c.transferencias.ao_terminar_pasta = texto,
            Texto::FormatoNp => {
                let f = if texto.is_empty() {
                    tr!("$a - $t").to_owned()
                } else {
                    texto
                };
                let r = &mut c.tocando_agora.formatos_recentes;
                r.retain(|x| *x != f);
                r.insert(0, f.clone());
                r.truncate(8);
                c.tocando_agora.formato = f;
            }
            Texto::FiltrosDownload => {
                let antigos = std::mem::take(&mut c.transferencias.filtros_download);
                c.transferencias.filtros_download = lista()
                    .into_iter()
                    .map(|p| {
                        let ligado = antigos.iter().find(|(x, _)| *x == p).is_none_or(|(_, l)| *l);
                        (p, ligado)
                    })
                    .collect();
            }
            Texto::PaisesBloqueados => {
                c.transferencias.paises_bloqueados = lista()
                    .into_iter()
                    .map(|p| p.to_uppercase())
                    .filter(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic()))
                    .fold(Vec::new(), |mut v, p| {
                        if !v.contains(&p) {
                            v.push(p);
                        }
                        v
                    });
            }
        }
    }

    /// O valor digitado difere do gravado (depois de normalizar).
    pub fn sujo(self, c: &ConfigSoulseek, valor: &str) -> bool {
        let mut d = c.clone();
        self.gravar(&mut d, valor);
        d != *c
    }
}

/// Ações das configurações do Soulseek.
#[derive(Debug, Clone, PartialEq)]
pub enum AcaoCfg {
    Op(Op),
    Num(Num, u32),
    QuemBaixa(QuemBaixa),
    /// grava o campo agora (botão de confirmar)
    Gravar(Texto),
    EscolherImagem,
    TirarImagem,
    ZerarEstatisticas,
    /// (nome, banir; senão ignorar, pôr; senão tirar)
    Bloquear(String, bool, bool),
    /// o nome do campo de bloqueio vai para banidos (`true`) ou ignorados
    BloquearDigitado(bool),
    AlternarAusente,
    /// muda a pasta compartilhada de nível: (nível atual, índice, nível novo); 0 todos, 1 amigos,
    /// 2 confiáveis
    NivelPasta(u8, usize, u8),
    /// liga ou desliga o limite alternativo de velocidade (envios e downloads)
    AlternarLimiteAlt,
    /// liga ou desliga um padrão do filtro de download
    AlternarFiltro(usize),
    /// abre ou fecha o bloco Avançado
    VerAvancado,
}

/// "2234-2239" ou "2234" (uma porta só), entre 1024 e 65535.
pub fn faixa_portas(s: &str) -> Option<(u16, u16)> {
    let (a, b) = s.split_once('-').unwrap_or((s, s));
    let (a, b) = (a.trim().parse::<u16>().ok()?, b.trim().parse::<u16>().ok()?);
    (a >= 1024 && a <= b).then_some((a, b))
}

/// IPv4 com `*` no lugar de qualquer parte (como nas listas do Nicotine+).
fn ip_ou_padrao(s: &str) -> bool {
    let partes: Vec<&str> = s.split('.').collect();
    partes.len() == 4 && partes.iter().all(|p| *p == "*" || p.parse::<u8>().is_ok())
}

/// "Tocando agora" com o modelo do Nicotine+: `$t` título, `$a` artista, `$b` álbum, `$y` ano,
/// `$l` duração. Campos vazios somem junto com o separador que sobra nas pontas.
pub fn tocando_agora(formato: &str, titulo: &str, artista: &str, album: &str, ano: &str, duracao: &str) -> String {
    let mut s = String::new();
    let mut it = formato.chars().peekable();
    while let Some(c) = it.next() {
        if c == '$'
            && let Some(&k) = it.peek()
        {
            let v = match k {
                't' => Some(titulo),
                'a' => Some(artista),
                'b' => Some(album),
                'y' => Some(ano),
                'l' => Some(duracao),
                _ => None,
            };
            if let Some(v) = v {
                s.push_str(v);
                it.next();
                continue;
            }
        }
        s.push(c);
    }
    // campos vazios deixam restos: "(, 1959)", "( )", "So What - "
    let mut t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    loop {
        let antes = t.len();
        for (de, para) in [
            ("(, ", "("),
            ("( ", "("),
            (", )", ")"),
            (" )", ")"),
            ("()", ""),
            (" ,", ","),
        ] {
            t = t.replace(de, para);
        }
        if t.len() == antes {
            break;
        }
    }
    let lixo: &[char] = &[' ', '-', '·', ',', '/', '|'];
    t.trim_matches(lixo).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// O `/np` da faixa: o modelo preenchido com os dados dela.
pub fn np_de(formato: &str, f: &core_store::ParaTocar) -> String {
    let ano = if f.ano > 0 { f.ano.to_string() } else { String::new() };
    let dur = if f.duracao_ms > 0 {
        crate::app::tempo(f.duracao_ms as f64 / 1000.0)
    } else {
        String::new()
    };
    tocando_agora(formato, &f.titulo, &f.artistas, &f.album, &ano, &dur)
}

impl Casca {
    /// Campos de texto das configurações, com o valor gravado. Enter ou sair do campo grava.
    pub fn slsk_criar_campos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let c = self.motor.config().soulseek.clone();
        for t in Texto::TODOS {
            let valor = t.ler(&c);
            let e = cx.new(|cx| {
                let mut s = InputState::new(window, cx).placeholder(t.dica());
                s.set_value(valor, window, cx);
                s
            });
            let sub = cx.escuta_texto(
                "config_do_soulseek",
                &e,
                window,
                move |me: &mut Self, _, ev: &InputEvent, _, cx| match ev {
                    InputEvent::PressEnter { .. } | InputEvent::Blur => {
                        me.slsk_gravar_texto(t, cx);
                        cx.notify();
                    }
                    InputEvent::Change => cx.notify(),
                    InputEvent::Focus => {}
                },
            );
            self.slsk.campos_cfg.push((t, e));
            self.slsk.assinaturas.push(sub);
        }
        for c in crate::telas::slsk::CampoFiltro::TODOS {
            let e = cx.new(|cx| InputState::new(window, cx).placeholder(c.dica()));
            let sub = cx.escuta_texto(
                "filtro_da_busca",
                &e,
                window,
                move |me: &mut Self, ent, ev: &InputEvent, _, cx| {
                    if let InputEvent::Change = ev {
                        let valor = ent.read(cx).value().to_string();
                        let sel = me.slsk.busca_sel;
                        if let Some(b) = me.slsk.buscas.get_mut(sel)
                            && c.ler(&b.filtros) != valor
                        {
                            *c.campo(&mut b.filtros) = valor;
                        }
                        cx.notify();
                    }
                },
            );
            self.slsk.campos_filtro.push((c, e));
            self.slsk.assinaturas.push(sub);
        }
        let e = self.slsk.campo_bloqueio.clone();
        let sub = cx.escuta_texto("bloqueio", &e, window, |me: &mut Self, _, ev: &InputEvent, w, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                me.executar(
                    &crate::app::Acao::Slsk(crate::telas::slsk::AcaoSlsk::Cfg(AcaoCfg::BloquearDigitado(false))),
                    w,
                    cx,
                );
            }
        });
        self.slsk.assinaturas.push(sub);
        let e = self.slsk.campo_desejo.clone();
        let sub = cx.escuta_texto("desejo", &e, window, |me: &mut Self, _, ev: &InputEvent, w, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                me.executar(
                    &crate::app::Acao::Slsk(crate::telas::slsk::AcaoSlsk::AdicionarDesejo),
                    w,
                    cx,
                );
            }
        });
        self.slsk.assinaturas.push(sub);
    }

    pub fn campo_cfg(&self, t: Texto) -> Option<Entity<InputState>> {
        self.slsk
            .campos_cfg
            .iter()
            .find(|(x, _)| *x == t)
            .map(|(_, e)| e.clone())
    }

    /// Grava o texto do campo, se mudou.
    pub fn slsk_gravar_texto(&mut self, t: Texto, cx: &mut Context<Self>) {
        let Some(e) = self.campo_cfg(t) else { return };
        let valor = e.read(cx).value().to_string();
        if let Err(e) = t.validar(&valor) {
            self.recusar(e);
            self.tocar_som(Som::Erro);
            return;
        }
        if !t.sujo(&self.motor.config().soulseek, &valor) {
            return;
        }
        self.cfg_slsk(|c| t.gravar(c, &valor));
    }

    fn cfg_slsk(&mut self, f: impl FnOnce(&mut ConfigSoulseek)) {
        match self.motor.soulseek_mudar(f) {
            Ok(()) => self.tocar_som(Som::Chegou),
            Err(e) => self.avisar(trf!("Não deu para gravar: {e}", e = e), true),
        }
    }

    pub fn executar_cfg(&mut self, a: &AcaoCfg, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoCfg::Op(o) => {
                let o = *o;
                self.cfg_slsk(|c| {
                    let v = o.campo(c);
                    *v = !*v;
                });
            }
            AcaoCfg::Num(n, x) => {
                let (n, x) = (*n, *x);
                self.cfg_slsk(|c| *n.campo(c) = x);
            }
            AcaoCfg::QuemBaixa(q) => {
                let q = *q;
                self.cfg_slsk(|c| c.transferencias.quem_baixa = q);
            }
            AcaoCfg::Gravar(t) => self.slsk_gravar_texto(*t, cx),
            AcaoCfg::EscolherImagem => {
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some(tr!("Imagem do perfil").into()),
                });
                cx.tarefa(async move |this, cx| {
                    let Ok(Ok(Some(mut v))) = rx.await else { return };
                    let Some(p) = v.pop() else { return };
                    let _ = this.update(cx, |me, cx| {
                        match std::fs::metadata(&p) {
                            Ok(m) if m.len() > 4 * 1024 * 1024 => {
                                me.recusar(tr!("A imagem passa de 4 MB; escolha uma menor."));
                            }
                            Ok(_) => me.cfg_slsk(|c| c.perfil.imagem = p),
                            Err(e) => me.avisar(trf!("Não deu para ler a imagem: {e}", e = e), true),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoCfg::TirarImagem => self.cfg_slsk(|c| c.perfil.imagem = Default::default()),
            AcaoCfg::AlternarLimiteAlt => self.cfg_slsk(|c| {
                use engine::soulseek::cliente::config::Limite;
                let t = &mut c.transferencias;
                let ligar = !(t.limite_envio == Limite::Alternativo || t.limite_download == Limite::Alternativo);
                let (de, para) = if ligar {
                    (Limite::Principal, Limite::Alternativo)
                } else {
                    (Limite::Alternativo, Limite::Principal)
                };
                // "sem limite" vira o alternativo também: é para isso que ele serve (horário, jogo...)
                for l in [&mut t.limite_envio, &mut t.limite_download] {
                    if *l == de || (ligar && *l == Limite::Sem) {
                        *l = para;
                    }
                }
            }),
            AcaoCfg::AlternarFiltro(i) => {
                let i = *i;
                self.cfg_slsk(|c| {
                    if let Some((_, l)) = c.transferencias.filtros_download.get_mut(i) {
                        *l = !*l;
                    }
                });
            }
            AcaoCfg::VerAvancado => {
                self.slsk.ver_avancado = !self.slsk.ver_avancado;
            }
            AcaoCfg::ZerarEstatisticas => {
                self.cfg_slsk(|c| {
                    c.estatisticas = Estatisticas {
                        desde: engine::soulseek::cliente::transferencia::agora(),
                        ..Estatisticas::default()
                    };
                });
            }
            AcaoCfg::Bloquear(nome, banir, por) => {
                let nome = nome.trim().to_owned();
                if nome.is_empty() {
                    return;
                }
                let (banir, por) = (*banir, *por);
                let n = nome.clone();
                self.cfg_slsk(move |c| {
                    let l = if banir { &mut c.banidos } else { &mut c.ignorados };
                    l.retain(|x| *x != n);
                    if por {
                        l.push(n);
                        l.sort_by_key(|x| x.to_lowercase());
                    }
                });
                let msg = match (banir, por) {
                    (true, true) => trf!("{nome} não baixa mais de você", nome = nome),
                    (true, false) => trf!("{nome} pode baixar de novo", nome = nome),
                    (false, true) => trf!("{nome} está ignorado: mensagens e buscas dele somem", nome = nome),
                    (false, false) => trf!("{nome} não está mais ignorado", nome = nome),
                };
                self.avisar(msg, false);
            }
            AcaoCfg::BloquearDigitado(banir) => {
                let nome = self.slsk.campo_bloqueio.read(cx).value().trim().to_owned();
                if nome.is_empty() {
                    return;
                }
                self.slsk.campo_bloqueio.update(cx, |s, cx| s.set_value("", window, cx));
                self.executar(
                    &crate::app::Acao::Slsk(crate::telas::slsk::AcaoSlsk::Cfg(AcaoCfg::Bloquear(nome, *banir, true))),
                    window,
                    cx,
                );
            }
            AcaoCfg::NivelPasta(de, i, para) => {
                let (de, i, para) = (*de, *i, *para);
                if de == para {
                    return;
                }
                self.cfg_slsk(|c| {
                    let t = &mut c.transferencias;
                    let tirada = match de {
                        1 if i < t.so_amigos.len() => Some(t.so_amigos.remove(i)),
                        2 if i < t.de_confianca.len() => Some(t.de_confianca.remove(i)),
                        0 if i < t.compartilhadas.len() => Some(t.compartilhadas.remove(i)),
                        _ => None,
                    };
                    if let Some(p) = tirada {
                        match para {
                            1 => t.so_amigos.push(p),
                            2 => t.de_confianca.push(p),
                            _ => t.compartilhadas.push(p),
                        }
                    }
                });
            }
            AcaoCfg::AlternarAusente => {
                let a = !self.motor.config().soulseek.ausente;
                self.slsk.ausente_auto = false;
                self.motor.soulseek_pedir(Pedido::Ausente(a));
                self.tocar_som(if a { Som::Atencao } else { Som::Pareado });
            }
        }
        cx.notify();
    }

    /// Mexeu no app: marca a hora e, se o ausente foi automático, volta.
    pub fn slsk_atividade(&mut self) {
        self.slsk.ultima_atividade = Instant::now();
        if self.slsk.ausente_auto {
            self.slsk.ausente_auto = false;
            self.motor.soulseek_pedir(Pedido::Ausente(false));
        }
    }

    /// Ausente automático depois de `ausente_apos` minutos sem mexer no app.
    pub fn slsk_ausente_auto(&mut self) -> bool {
        if !matches!(self.slsk.estado, Estado::Conectado { .. }) || self.slsk.ausente_auto {
            return false;
        }
        let c = self.motor.config().soulseek.clone();
        if c.ausente || c.ausente_apos == 0 {
            return false;
        }
        if self.slsk.ultima_atividade.elapsed() < Duration::from_secs(u64::from(c.ausente_apos) * 60) {
            return false;
        }
        self.slsk.ausente_auto = true;
        self.motor.soulseek_pedir(Pedido::Ausente(true));
        true
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn avancado_valida_e_grava() {
        let mut c = ConfigSoulseek::default();
        Texto::Servidor.gravar(&mut c, " exemplo.test:2300 ");
        assert_eq!((c.servidor.as_str(), c.porta_servidor), ("exemplo.test", 2300));
        assert!(Texto::Servidor.validar("exemplo.test:0").is_err());
        assert!(Texto::Servidor.validar("exemplo.test:porta").is_err());
        Texto::Servidor.gravar(&mut c, "outro.test");
        assert_eq!(
            (c.servidor.as_str(), c.porta_servidor),
            ("outro.test", 2300),
            "sem porta: mantém a de antes"
        );

        Texto::Portas.gravar(&mut c, "3000-3004");
        assert_eq!((c.porta_de, c.porta_ate), (3000, 3004));
        assert_eq!(Texto::Portas.ler(&c), "3000-3004");
        Texto::Portas.gravar(&mut c, "4000");
        assert_eq!(Texto::Portas.ler(&c), "4000");
        for ruim in ["80", "5000-4000", "a-b", "70000"] {
            assert!(Texto::Portas.validar(ruim).is_err(), "{ruim}");
        }
        Texto::Portas.gravar(&mut c, "5000-4000");
        assert_eq!((c.porta_de, c.porta_ate), (4000, 4000), "inválido não grava");

        assert!(Texto::Interface.validar("").is_ok());
        assert!(Texto::Interface.validar("192.0.2.10").is_ok());
        assert!(Texto::Interface.validar("minha rede").is_err());

        c.ips_bloqueados.insert("198.51.100.1".into(), "nota".into());
        Texto::IpsBloqueados.gravar(&mut c, "198.51.100.1, 203.0.113.*");
        assert_eq!(
            c.ips_bloqueados.get("198.51.100.1").map(String::as_str),
            Some("nota"),
            "a nota fica"
        );
        assert!(c.ips_bloqueados.contains_key("203.0.113.*"));
        assert!(Texto::IpsIgnorados.validar("1.2.3").is_err());
        assert!(Texto::IpsIgnorados.validar("1.2.3.999").is_err());

        assert!(Texto::PastaIncompletos.validar("  ").is_err());
        Texto::FiltrosCompartilhar.gravar(&mut c, r"*.cue, Rascunhos\, *.cue");
        assert_eq!(c.transferencias.filtros_compartilhar, vec!["*.cue", "Rascunhos\\"]);
    }

    #[test]
    fn opcoes_leem_e_mudam_o_campo_certo() {
        let mut c = ConfigSoulseek::default();
        assert!(Op::MencaoSala.ler(&c));
        *Op::MencaoSala.campo(&mut c) = false;
        assert!(!c.notificacoes.mencao_sala);
        *Num::FilaArquivos.campo(&mut c) = 7;
        assert_eq!(c.transferencias.fila_arquivos, 7);
        assert_eq!(Num::AusenteApos.ler(&c), 15);
    }

    #[test]
    fn textos_normalizam_listas() {
        let mut c = ConfigSoulseek::default();
        Texto::PalavrasChave.gravar(&mut c, " jazz,, coltrane , jazz ");
        assert_eq!(c.conversas.palavras_chave, vec!["jazz", "coltrane"]);
        assert_eq!(Texto::PalavrasChave.ler(&c), "jazz, coltrane");
        assert!(!Texto::PalavrasChave.sujo(&c, "jazz,coltrane"));
        assert!(Texto::PalavrasChave.sujo(&c, "jazz"));
        // filtros: quem já existia guarda o liga/desliga
        c.transferencias.filtros_download = vec![("*.exe".into(), false)];
        Texto::FiltrosDownload.gravar(&mut c, "*.exe, *.tmp");
        assert_eq!(
            c.transferencias.filtros_download,
            vec![("*.exe".to_owned(), false), ("*.tmp".to_owned(), true)]
        );
        Texto::FormatoNp.gravar(&mut c, "  ");
        assert_eq!(c.tocando_agora.formato, "$a - $t");
        Texto::FormatoNp.gravar(&mut c, "$t ($a)");
        assert_eq!(c.tocando_agora.formatos_recentes[0], "$t ($a)");
    }

    #[test]
    fn tocando_agora_no_modelo() {
        assert_eq!(
            tocando_agora("$a - $t", "So What", "Miles Davis", "", "", ""),
            "Miles Davis - So What"
        );
        assert_eq!(
            tocando_agora("$t ($a, $y)", "So What", "Miles Davis", "", "1959", ""),
            "So What (Miles Davis, 1959)"
        );
        assert_eq!(tocando_agora("$a - $t", "So What", "", "", "", ""), "So What");
        assert_eq!(tocando_agora("$t ($y)", "So What", "", "", "", ""), "So What");
        assert_eq!(tocando_agora("custa $5", "x", "", "", "", ""), "custa $5");
        assert_eq!(
            tocando_agora("$t ($a, $y)", "So What", "", "", "1959", ""),
            "So What (1959)"
        );
        assert_eq!(tocando_agora("$a - $t", "", "", "", "", ""), "");
    }
}
