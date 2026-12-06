//! Configurações do Soulseek na interface (R3.8): as opções que faltavam, de forma genérica
//! (liga/desliga, número, texto), mais pessoas bloqueadas, estatísticas, imagem do perfil e o
//! ausente automático. Os textos gravam ao apertar Enter ou ao sair do campo.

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
}

impl Texto {
    pub const TODOS: [Texto; 9] = [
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
            Texto::RespostaAutomatica => "Ex.: Estou longe, respondo depois",
            Texto::PalavrasChave => "jazz, coltrane, vinil",
            Texto::Descricao => "Quem é você, o que coleciona…",
            Texto::MotivoBanido => "Motivo mostrado a quem está banido",
            Texto::AoTerminar => "Comando ($ é o arquivo)",
            Texto::AoTerminarPasta => "Comando ($ é a pasta)",
            Texto::FormatoNp => "$a - $t",
            Texto::FiltrosDownload => "*.exe, *.msi, desktop.ini",
            Texto::PaisesBloqueados => "Códigos de duas letras: XX, YY",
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
        match self {
            Texto::RespostaAutomatica => c.resposta_automatica = texto,
            Texto::PalavrasChave => c.conversas.palavras_chave = lista(),
            Texto::Descricao => c.perfil.descricao = valor.trim_end().to_owned(),
            Texto::MotivoBanido => c.transferencias.motivo_banido = texto,
            Texto::AoTerminar => c.transferencias.ao_terminar = texto,
            Texto::AoTerminarPasta => c.transferencias.ao_terminar_pasta = texto,
            Texto::FormatoNp => {
                let f = if texto.is_empty() { "$a - $t".to_owned() } else { texto };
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
        for (de, para) in [("(, ", "("), ("( ", "("), (", )", ")"), (" )", ")"), ("()", ""), (" ,", ",")] {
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
    let dur = if f.duracao_ms > 0 { crate::app::tempo(f.duracao_ms as f64 / 1000.0) } else { String::new() };
    tocando_agora(formato, &f.titulo, &f.artistas, &f.album, &ano, &dur)
}

impl Casca {
    /// Campos de texto das configurações, com o valor gravado. Enter ou sair do campo grava.
    pub fn slsk_criar_campos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let c = self.motor.config().soulseek;
        for t in Texto::TODOS {
            let valor = t.ler(&c);
            let e = cx.new(|cx| {
                let mut s = InputState::new(window, cx).placeholder(t.dica());
                s.set_value(valor, window, cx);
                s
            });
            let sub = cx.subscribe_in(&e, window, move |me: &mut Self, _, ev: &InputEvent, _, cx| match ev {
                InputEvent::PressEnter { .. } | InputEvent::Blur => {
                    me.slsk_gravar_texto(t, cx);
                    cx.notify();
                }
                InputEvent::Change => cx.notify(),
                InputEvent::Focus => {}
            });
            self.slsk.campos_cfg.push((t, e));
            self.slsk.assinaturas.push(sub);
        }
        for c in crate::slsk_ui::CampoFiltro::TODOS {
            let e = cx.new(|cx| InputState::new(window, cx).placeholder(c.dica()));
            let sub = cx.subscribe_in(&e, window, move |me: &mut Self, ent, ev: &InputEvent, _, cx| {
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
            });
            self.slsk.campos_filtro.push((c, e));
            self.slsk.assinaturas.push(sub);
        }
        let e = self.slsk.campo_bloqueio.clone();
        let sub = cx.subscribe_in(&e, window, |me: &mut Self, _, ev: &InputEvent, w, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                me.executar_cfg(&AcaoCfg::BloquearDigitado(false), w, cx);
            }
        });
        self.slsk.assinaturas.push(sub);
        let e = self.slsk.campo_desejo.clone();
        let sub = cx.subscribe_in(&e, window, |me: &mut Self, _, ev: &InputEvent, w, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                me.executar(&crate::app::Acao::Slsk(crate::slsk_ui::AcaoSlsk::AdicionarDesejo), w, cx);
            }
        });
        self.slsk.assinaturas.push(sub);
    }

    pub fn campo_cfg(&self, t: Texto) -> Option<Entity<InputState>> {
        self.slsk.campos_cfg.iter().find(|(x, _)| *x == t).map(|(_, e)| e.clone())
    }

    /// Grava o texto do campo, se mudou.
    pub fn slsk_gravar_texto(&mut self, t: Texto, cx: &mut Context<Self>) {
        let Some(e) = self.campo_cfg(t) else { return };
        let valor = e.read(cx).value().to_string();
        if !t.sujo(&self.motor.config().soulseek, &valor) {
            return;
        }
        self.cfg_slsk(|c| t.gravar(c, &valor));
    }

    fn cfg_slsk(&mut self, f: impl FnOnce(&mut ConfigSoulseek)) {
        match self.motor.soulseek_mudar(f) {
            Ok(()) => self.tocar_som(Som::Chegou),
            Err(e) => self.avisar(format!("Não deu para gravar: {e}"), true),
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
                    prompt: Some("Imagem do perfil".into()),
                });
                cx.spawn(async move |this, cx| {
                    let Ok(Ok(Some(mut v))) = rx.await else { return };
                    let Some(p) = v.pop() else { return };
                    let _ = this.update(cx, |me, cx| {
                        match std::fs::metadata(&p) {
                            Ok(m) if m.len() > 4 * 1024 * 1024 => {
                                me.avisar("A imagem passa de 4 MB; escolha uma menor.", true);
                            }
                            Ok(_) => me.cfg_slsk(|c| c.perfil.imagem = p),
                            Err(e) => me.avisar(format!("Não deu para ler a imagem: {e}"), true),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoCfg::TirarImagem => self.cfg_slsk(|c| c.perfil.imagem = Default::default()),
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
                    (true, true) => format!("{nome} não baixa mais de você"),
                    (true, false) => format!("{nome} pode baixar de novo"),
                    (false, true) => format!("{nome} está ignorado: mensagens e buscas dele somem"),
                    (false, false) => format!("{nome} não está mais ignorado"),
                };
                self.avisar(msg, false);
            }
            AcaoCfg::BloquearDigitado(banir) => {
                let nome = self.slsk.campo_bloqueio.read(cx).value().trim().to_owned();
                if nome.is_empty() {
                    return;
                }
                self.slsk.campo_bloqueio.update(cx, |s, cx| s.set_value("", window, cx));
                self.executar_cfg(&AcaoCfg::Bloquear(nome, *banir, true), window, cx);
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
        let c = self.motor.config().soulseek;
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
        assert_eq!(tocando_agora("$a - $t", "So What", "Miles Davis", "", "", ""), "Miles Davis - So What");
        assert_eq!(tocando_agora("$t ($a, $y)", "So What", "Miles Davis", "", "1959", ""), "So What (Miles Davis, 1959)");
        assert_eq!(tocando_agora("$a - $t", "So What", "", "", "", ""), "So What");
        assert_eq!(tocando_agora("$t ($y)", "So What", "", "", "", ""), "So What");
        assert_eq!(tocando_agora("custa $5", "x", "", "", "", ""), "custa $5");
        assert_eq!(tocando_agora("$t ($a, $y)", "So What", "", "", "1959", ""), "So What (1959)");
        assert_eq!(tocando_agora("$a - $t", "", "", "", "", ""), "");
    }
}
