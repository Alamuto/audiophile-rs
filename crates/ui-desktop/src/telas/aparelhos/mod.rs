//! A tela Aparelhos (R5.5): parear pelo QR, permitir os pendentes, as permissões de cada aparelho, o que
//! vai para ele e quanto já chegou. O canal dos aparelhos liga e desliga daqui.

pub(crate) mod desenho;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::collections::HashMap;
use std::time::{Duration, Instant};

use core_model::Permission;
use engine::escolha::{NaoGravou, Previa};
use engine::sincronia::{Andamento, MudarAparelho};
use gpui_kit::{ClipboardItem, Context, Window};
use sync::aparelhos::{Aparelho, EstadoAparelho};
use sync::selecao::Selecao;

use crate::app::{Acao, Casca, Tela};
use crate::telas::slsk::plural;

/// De quanto em quanto a tela relê com ela aberta (visto por último, conectados, andamento).
const RELER: Duration = Duration::from_secs(5);

/// O convite de agora: o link (que vai no QR), o código e quando ele vence.
#[derive(Debug, Clone)]
pub struct Convite {
    pub link: String,
    pub codigo: String,
    pub vence: i64,
    pub qr: Option<std::sync::Arc<Vec<Vec<bool>>>>,
}

#[derive(Default)]
pub struct AparelhosUi {
    pub lista: Vec<Aparelho>,
    pub andamento: HashMap<String, Andamento>,
    /// Quem está conectado agora: id → "direto" ou "relay".
    pub conectados: HashMap<String, &'static str>,
    pub convite: Option<Convite>,
    /// Quem ouve a coleção agora (R11): id → o quê.
    pub ouvindo: HashMap<String, engine::streaming::Ouvinte>,
    /// O que cada aparelho ouviu por último: id → (título, artistas, quando).
    pub ultimas: HashMap<String, (String, String, i64)>,
    /// Permitidos que já conectaram com um app de antes da 2.0.
    pub antigos: std::collections::HashSet<String>,
    /// Artistas (pastas dos prontos) e playlists, para a escolha.
    pub opcoes: (Vec<String>, Vec<String>),
    pub carregando: bool,
    pub sujo: bool,
    pub lido: Option<Instant>,
    /// Revogados à mostra (ficam recolhidos).
    pub ver_revogados: bool,
    /// Captura de tela (`--abrir aparelhos`): dados de exemplo, sem canal nem releitura.
    pub demo: bool,
}

/// O diálogo "O que vai para ...".
#[derive(Debug, Clone, PartialEq)]
pub struct EditorEscolha {
    pub id: String,
    pub nome: String,
    pub s: Selecao,
    /// A escolha de onde a edição partiu: se o celular a mudar no meio, as duas se juntam em vez de uma
    /// apagar a outra.
    pub base: Selecao,
    /// A conta do que sai do aparelho está sendo feita.
    pub conferindo: bool,
    /// Há música que sai do aparelho: o diálogo mostra quais e só grava com o "sim".
    pub saida: Option<Previa>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoAparelhos {
    LigarCanal(bool),
    NovoCodigo,
    CopiarLink,
    Permitir(String),
    /// Pendente recusado: some da lista (pode parear de novo com outro código).
    Recusar(String),
    Revogar(String),
    /// Some da lista de vez: pergunta antes (a escolha dele vai junto).
    Esquecer(String),
    EsquecerJa(Vec<String>),
    /// Todos os revogados, com uma pergunta só.
    EsquecerRevogados,
    Permissao(String, Permission, bool),
    VerRevogados,
    /// Abre o diálogo da escolha.
    Escolher(String),
    EscTudo(bool),
    EscArtista(String),
    EscPlaylist(String),
    EscAlbum(String),
    EscMusica(String),
    EscPlaylistMusicas(String),
    EscCurtidas,
    EscPedidos,
    EscMais(u32),
    EscMaisMusicas(u32),
    EscLimite(u64),
    EscLimpeza(u32),
    EscSalvar,
    /// Depois de ver o que sai do aparelho: grava, ou volta a editar.
    EscConfirmar,
    EscVoltar,
}

pub fn ordem(e: EstadoAparelho) -> u8 {
    match e {
        EstadoAparelho::Pendente => 0,
        EstadoAparelho::Permitido => 1,
        EstadoAparelho::Revogado => 2,
    }
}

/// "Tudo", "2 artistas, 1 playlist e as 50 músicas mais ouvidas", com o limite.
pub fn resumo(s: &Selecao) -> String {
    use crate::telas::slsk::plural;
    let mut partes = Vec::new();
    if s.tudo {
        partes.push(tr!("Tudo o que a Esteira preparou").to_owned());
    }
    if !s.artistas.is_empty() {
        partes.push(plural(s.artistas.len(), tr!("artista"), tr!("artistas")));
    }
    if !s.albuns.is_empty() {
        partes.push(plural(s.albuns.len(), tr!("álbum"), tr!("álbuns")));
    }
    if !s.musicas.is_empty() {
        partes.push(plural(s.musicas.len(), tr!("música"), tr!("músicas")));
    }
    // a mesma playlist pode estar nos dois modos
    let mut playlists: Vec<String> = s
        .playlists
        .iter()
        .chain(&s.playlists_musicas)
        .map(|x| x.to_lowercase())
        .collect();
    playlists.sort();
    playlists.dedup();
    if !playlists.is_empty() {
        partes.push(plural(playlists.len(), tr!("playlist"), tr!("playlists")));
    }
    if s.curtidas {
        partes.push(tr!("as “Amei”").to_owned());
    }
    if s.pedidos {
        partes.push(tr!("os pedidos do celular").to_owned());
    }
    if s.mais_musicas > 0 {
        partes.push(trf!("as {a0} músicas mais ouvidas", a0 = s.mais_musicas));
    }
    if s.mais_tocadas > 0 {
        partes.push(trf!("os {a0} álbuns mais tocados", a0 = s.mais_tocadas));
    }
    let mut t = match partes.len() {
        0 => tr!("Nada").to_owned(),
        1 => partes.remove(0),
        _ => {
            let ultimo = partes.pop().unwrap_or_default();
            trf!("{a0} e {ultimo}", a0 = partes.join(", "), ultimo = ultimo)
        }
    };
    if s.limite_mb > 0 {
        t.push_str(&trf!(" · até {a0}", a0 = gb(s.limite_mb)));
    }
    if s.limpeza_meses > 0 {
        t.push_str(&trf!(" · tira o que não toca há {a0} meses", a0 = s.limpeza_meses));
    }
    t
}

pub fn gb(mb: u64) -> String {
    if mb >= 1024 && mb.is_multiple_of(1024) {
        format!("{} GB", mb / 1024)
    } else if mb >= 1024 {
        format!("{:.1} GB", mb as f64 / 1024.0).replace('.', i18n::virgula())
    } else {
        format!("{mb} MB")
    }
}

impl Casca {
    /// Relê aparelhos, convite e andamento fora da linha da interface.
    pub fn aparelhos_recarregar(&mut self, cx: &mut Context<Self>) {
        if self.aparelhos.demo {
            return;
        }
        if self.aparelhos.carregando {
            self.aparelhos.sujo = true;
            return;
        }
        self.aparelhos.carregando = true;
        self.aparelhos.sujo = false;
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move {
                    let mut lista = motor.aparelhos_lista();
                    lista.sort_by(|a, b| ordem(a.estado).cmp(&ordem(b.estado)).then(b.visto.cmp(&a.visto)));
                    let andamento: HashMap<String, Andamento> =
                        lista.iter().map(|a| (a.id.clone(), motor.andamento(a))).collect();
                    let (conectados, convite) = match motor.remoto() {
                        Some(r) => {
                            let s = r.servidor();
                            let c = s.convite();
                            let link = c.link();
                            let qr = sync::qr::matriz(&link).map(std::sync::Arc::new);
                            (
                                s.conectados().into_iter().collect::<HashMap<_, _>>(),
                                Some((link, c.codigo, s.convite_vence(), qr)),
                            )
                        }
                        None => (HashMap::new(), None),
                    };
                    let opcoes = motor.opcoes_de_escolha();
                    let ouvindo: HashMap<_, _> =
                        motor.ouvintes().into_iter().map(|o| (o.aparelho.clone(), o)).collect();
                    let ultimas: HashMap<_, _> = lista
                        .iter()
                        .filter_map(|a| {
                            let r = motor.com_banco(|b| b.historico_ultima_de(&a.nome)).ok().flatten()?;
                            let vozes: Vec<_> = r.artistas.split(';').filter(|x| !x.trim().is_empty()).collect();
                            Some((a.id.clone(), (r.titulo.clone(), vozes.join(", "), r.quando)))
                        })
                        .collect();
                    let antigos = lista
                        .iter()
                        .filter(|a| a.tipo == "android" && a.visto.is_some() && motor.app_do_aparelho(&a.id).is_none())
                        .map(|a| a.id.clone())
                        .collect();
                    (
                        lista,
                        andamento,
                        conectados,
                        convite,
                        opcoes,
                        (ouvindo, ultimas, antigos),
                    )
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                let (lista, andamento, conectados, convite, opcoes, escuta) = r;
                // um aparelho novo pedindo para parear: avisa onde quer que esteja (a primeira leitura
                // só conta, não avisa)
                let pendentes = |l: &[Aparelho]| -> Vec<String> {
                    l.iter()
                        .filter(|x| x.estado == EstadoAparelho::Pendente)
                        .map(|x| x.id.clone())
                        .collect()
                };
                if me.aparelhos.lido.is_some() && me.tela != Tela::Aparelhos {
                    let antes = pendentes(&me.aparelhos.lista);
                    if let Some(novo) = lista
                        .iter()
                        .find(|x| x.estado == EstadoAparelho::Pendente && !antes.contains(&x.id))
                    {
                        me.avisar(
                            trf!(
                                "{a0} quer parear: abra Aparelhos (Ctrl D) para permitir",
                                a0 = novo.nome
                            ),
                            false,
                        );
                    }
                }
                if me.aparelhos.lido.is_some() {
                    let antes = std::mem::take(&mut me.aparelhos.lista);
                    me.notificar_aparelhos(&antes, &lista);
                }
                let a = &mut me.aparelhos;
                a.carregando = false;
                a.lido = Some(Instant::now());
                a.lista = lista;
                a.andamento = andamento;
                a.conectados = conectados;
                a.convite = convite.map(|(link, codigo, vence, qr)| Convite {
                    link,
                    codigo,
                    vence,
                    qr,
                });
                a.opcoes = opcoes;
                (a.ouvindo, a.ultimas, a.antigos) = escuta;
                if me.aparelhos.sujo && me.tela == Tela::Aparelhos {
                    me.aparelhos_recarregar(cx);
                } else if me.tela == Tela::Aparelhos {
                    me.aparelhos_reler_depois(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn aparelhos_reler_depois(&mut self, cx: &mut Context<Self>) {
        cx.tarefa(async move |this, cx| {
            cx.background_executor().timer(RELER).await;
            let _ = this.update(cx, |me, cx| {
                if me.tela == Tela::Aparelhos && !me.aparelhos.carregando {
                    me.aparelhos_recarregar(cx);
                }
            });
        })
        .detach();
    }

    /// A tela abriu (ou um evento chegou com ela aberta).
    pub fn aparelhos_ao_mostrar(&mut self, cx: &mut Context<Self>) {
        let velho = self.aparelhos.lido.is_none_or(|l| l.elapsed() > RELER);
        if (self.aparelhos.sujo || velho) && !self.aparelhos.carregando {
            self.aparelhos_recarregar(cx);
        }
    }

    fn mudar_aparelho(&mut self, id: &str, m: MudarAparelho, aviso: Option<String>, cx: &mut Context<Self>) {
        match self.motor.aparelho_mudar(id, m) {
            Ok(()) => {
                if let Some(a) = aviso {
                    self.avisar(a, false);
                }
            }
            Err(e) => self.avisar(trf!("Não deu: {e}", e = e), true),
        }
        self.aparelhos_recarregar(cx);
    }

    fn perguntar_esquecer(&mut self, titulo: String, v: Vec<String>) {
        self.abrir_dialogo_simples(crate::dialogos::Dialogo::Fazer {
            icone: "trash-2",
            titulo,
            texto: tr!("A escolha do que vai para ele some junto, e isto não dá para desfazer. Para voltar, só pareando de novo.").into(),
            botao: tr!("Esquecer").into(),
            acao: Box::new(Acao::Aparelhos(AcaoAparelhos::EsquecerJa(v))),
        });
    }

    fn nome_do_aparelho(&self, id: &str) -> String {
        self.aparelhos
            .lista
            .iter()
            .find(|a| a.id == id)
            .map_or_else(|| tr!("o aparelho").to_owned(), |a| a.nome.clone())
    }

    /// Liga o canal dos aparelhos ao abrir o app (se ligado nas configurações) e avisa o motor que há
    /// janela para o controle remoto.
    pub fn aparelhos_iniciar(&mut self) {
        self.motor.definir_controle_remoto(true);
        if self.motor.config().rede.ligada
            && let Err(e) = self.motor.remoto_ligar()
        {
            tracing::warn!("canal dos aparelhos: {e}");
        }
    }

    /// Dados de exemplo para a captura (`--abrir aparelhos`): um pendente, dois permitidos (um
    /// conectado), um revogado e um convite. Não liga o canal.
    #[cfg(feature = "bancada")]
    pub fn aparelhos_demo(&mut self) {
        let agora = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let ap =
            |id: &str, nome: &str, tipo: &str, estado, perms: &[&str], visto: Option<i64>, sel: Selecao| Aparelho {
                id: id.into(),
                nome: nome.into(),
                tipo: tipo.into(),
                estado,
                permissoes: perms.iter().map(|s| (*s).to_owned()).collect(),
                criado: agora - 300,
                visto,
                caminho: "direto".into(),
                selecao: sel.para_json(),
                cursor: 0,
            };
        let escolha = Selecao {
            tudo: false,
            artistas: vec![tr!("Portishead").into(), tr!("Massive Attack").into()],
            albuns: vec!["Björk/Homogenic".into()],
            musicas: vec![
                "Radiohead/OK Computer/02 Paranoid Android.opus".into(),
                "Radiohead/OK Computer/06 Karma Police.opus".into(),
                "Titãs/Cabeça Dinossauro/05 Polícia.opus".into(),
            ],
            playlists_musicas: vec![tr!("Domingo").into()],
            curtidas: true,
            mais_musicas: 200,
            limite_mb: 32 * 1024,
            ..Default::default()
        };
        let a = &mut self.aparelhos;
        a.demo = true;
        a.lista = vec![
            ap(
                "a",
                "Pixel 8 da sala",
                "android",
                EstadoAparelho::Pendente,
                &[],
                None,
                Selecao::default(),
            ),
            ap(
                "b",
                "Meu celular",
                "android",
                EstadoAparelho::Permitido,
                &["pedir", "controlar", "receber", "ouvir"],
                Some(agora - 20),
                escolha,
            ),
            ap(
                "c",
                "Notebook",
                "pc",
                EstadoAparelho::Permitido,
                &["receber"],
                Some(agora - 3 * 86_400),
                Selecao::default(),
            ),
            ap(
                "d",
                "Celular antigo",
                "android",
                EstadoAparelho::Revogado,
                &[],
                Some(agora - 40 * 86_400),
                Selecao::default(),
            ),
        ];
        a.conectados = [("b".to_owned(), "direto")].into_iter().collect();
        a.ouvindo = [(
            "b".to_owned(),
            engine::streaming::Ouvinte {
                aparelho: "b".into(),
                nome: "Meu celular".into(),
                faixa: String::new(),
                titulo: "Roads".into(),
                artistas: "Portishead".into(),
                capa: String::new(),
                qualidade: Some(sync::protocolo::Qualidade::Opus160),
                caminho: "direto".into(),
            },
        )]
        .into_iter()
        .collect();
        a.antigos = ["c".to_owned()].into_iter().collect();
        a.andamento = [
            (
                "b".to_owned(),
                Andamento {
                    escolhidos: 64,
                    no_aparelho: 41,
                    bytes_escolhidos: 9_800 * 1024 * 1024,
                    fora_por_espaco: 3,
                    musicas: 712,
                    musicas_no_aparelho: 455,
                    parciais: 21,
                    musicas_fora_por_espaco: 34,
                    ..Default::default()
                },
            ),
            (
                "c".to_owned(),
                Andamento {
                    escolhidos: 212,
                    no_aparelho: 212,
                    bytes_escolhidos: 31_200 * 1024 * 1024,
                    musicas: 2_480,
                    musicas_no_aparelho: 2_480,
                    ..Default::default()
                },
            ),
        ]
        .into_iter()
        .collect();
        let link = "audiophile://parear?pc=demo&codigo=482915".to_owned();
        a.convite = Some(Convite {
            qr: sync::qr::matriz(&link).map(std::sync::Arc::new),
            link,
            codigo: "482915".into(),
            vence: agora + 540,
        });
        a.opcoes = (
            [
                tr!("Arctic Monkeys"),
                tr!("Björk"),
                tr!("Massive Attack"),
                tr!("Portishead"),
                tr!("Radiohead"),
                tr!("Legião Urbana"),
                tr!("Titãs"),
            ]
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
            [tr!("Domingo"), tr!("Para correr"), tr!("Favoritas")]
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
        );
        a.lido = Some(Instant::now());
    }

    pub fn executar_aparelhos(&mut self, a: &AcaoAparelhos, window: &mut Window, cx: &mut Context<Self>) {
        use crate::dialogos::Dialogo;
        match a {
            AcaoAparelhos::LigarCanal(sim) => {
                let r = self.motor.mudar_config(|c| c.rede.ligada = *sim);
                if let Err(e) = r {
                    self.avisar(trf!("Não gravei a configuração: {e}", e = e), true);
                    return;
                }
                if *sim {
                    match self.motor.remoto_ligar() {
                        Ok(true) => {
                            self.avisar(tr!("Conexão com o celular ligada: leia o QR no app do celular"), false)
                        }
                        Ok(false) => {}
                        Err(e) => self.avisar(trf!("O canal não ligou: {e}", e = e), true),
                    }
                } else {
                    self.motor.remoto_desligar();
                    self.avisar(
                        tr!("Conexão desligada: o celular não toca nem pede nada ao PC até você ligar de novo"),
                        false,
                    );
                }
                self.aparelhos_recarregar(cx);
            }
            AcaoAparelhos::NovoCodigo => {
                if let Some(r) = self.motor.remoto() {
                    r.servidor().trocar_codigo();
                    self.avisar(tr!("Código novo: o QR anterior parou de valer"), false);
                }
                self.aparelhos_recarregar(cx);
            }
            AcaoAparelhos::CopiarLink => {
                if let Some(c) = &self.aparelhos.convite {
                    cx.write_to_clipboard(ClipboardItem::new_string(c.link.clone()));
                    self.avisar(tr!("Link do convite copiado"), false);
                }
            }
            AcaoAparelhos::Permitir(id) => {
                let aviso = trf!("{a0} permitido", a0 = self.nome_do_aparelho(id));
                self.mudar_aparelho(id, MudarAparelho::Permitir, Some(aviso), cx);
            }
            AcaoAparelhos::Recusar(id) => {
                let aviso = trf!("{a0} recusado", a0 = self.nome_do_aparelho(id));
                self.mudar_aparelho(id, MudarAparelho::Esquecer, Some(aviso), cx);
            }
            AcaoAparelhos::Revogar(id) => {
                let aviso = trf!(
                    "{a0} revogado: a conexão caiu e nada mais passa",
                    a0 = self.nome_do_aparelho(id)
                );
                match self.motor.aparelho_mudar(id, MudarAparelho::Revogar) {
                    // as permissões e a escolha ficam: permitir de novo volta tudo
                    Ok(()) => self.avisar_com_desfazer(aviso, Acao::Aparelhos(AcaoAparelhos::Permitir(id.clone()))),
                    Err(e) => self.avisar(trf!("Não deu: {e}", e = e), true),
                }
                self.aparelhos_recarregar(cx);
            }
            AcaoAparelhos::Esquecer(id) => {
                let nome = self.nome_do_aparelho(id);
                self.perguntar_esquecer(trf!("Esquecer {nome}?", nome = nome), vec![id.clone()]);
            }
            AcaoAparelhos::EsquecerRevogados => {
                let v: Vec<String> = self
                    .aparelhos
                    .lista
                    .iter()
                    .filter(|a| a.estado == EstadoAparelho::Revogado)
                    .map(|a| a.id.clone())
                    .collect();
                if !v.is_empty() {
                    let n = plural(v.len(), tr!("aparelho revogado"), tr!("aparelhos revogados"));
                    self.perguntar_esquecer(trf!("Esquecer {nome}?", nome = n), v);
                }
            }
            AcaoAparelhos::EsquecerJa(v) => {
                let aviso = match v.as_slice() {
                    [id] => self.nome_do_aparelho(id),
                    _ => plural(v.len(), tr!("aparelho"), tr!("aparelhos")),
                };
                let mut erro = None;
                for id in v {
                    if let Err(e) = self.motor.aparelho_mudar(id, MudarAparelho::Esquecer) {
                        erro = Some(e);
                    }
                }
                match erro {
                    None => self.avisar(trf!("{a0} fora da lista", a0 = aviso), false),
                    Some(e) => self.avisar(trf!("Não deu: {e}", e = e), true),
                }
                self.aparelhos_recarregar(cx);
            }
            AcaoAparelhos::Permissao(id, p, sim) => {
                let Some(ap) = self.aparelhos.lista.iter().find(|a| a.id == *id) else {
                    return;
                };
                let mut ps: Vec<Permission> = sync::aparelhos::ler_permissoes(&ap.permissoes.join(","));
                ps.retain(|x| x != p);
                if *sim {
                    ps.push(*p);
                }
                self.mudar_aparelho(id, MudarAparelho::Permissoes(ps), None, cx);
            }
            AcaoAparelhos::VerRevogados => self.aparelhos.ver_revogados = !self.aparelhos.ver_revogados,
            AcaoAparelhos::Escolher(id) => {
                let Some(ap) = self.aparelhos.lista.iter().find(|a| a.id == *id) else {
                    return;
                };
                self.dialogos.mostrar(Dialogo::Escolha(Box::new(EditorEscolha {
                    id: id.clone(),
                    nome: ap.nome.clone(),
                    s: Selecao::de(&ap.selecao),
                    base: Selecao::de(&ap.selecao),
                    conferindo: false,
                    saida: None,
                })));
                self.alvo("dialogo", "smooth", 1.0);
            }
            AcaoAparelhos::EscSalvar => {
                let ed = match self.dialogos.dialogo.as_mut() {
                    Some(Dialogo::Escolha(ed)) if !ed.conferindo && ed.saida.is_none() => ed,
                    _ => return,
                };
                let Some(ap) = self.aparelhos.lista.iter().find(|a| a.id == ed.id).cloned() else {
                    return;
                };
                // o que sai do aparelho é contado antes, fora da linha da interface (lê a pasta dos prontos)
                ed.conferindo = true;
                let (motor, s) = (self.motor.clone(), ed.s.clone());
                cx.tarefa_em(window, async move |this, cx| {
                    let previa = cx
                        .background_executor()
                        .rodar(async move { motor.previa_da_escolha(&ap, &s) })
                        .await;
                    let _ = this.update_in(cx, |me, window, cx| {
                        let Some(Dialogo::Escolha(ed)) = me.dialogos.dialogo.as_mut() else {
                            return;
                        };
                        ed.conferindo = false;
                        match previa {
                            Ok(p) if p.sair_musicas > 0 => ed.saida = Some(p),
                            // sem a pasta dos prontos não há o que conferir (nem o que sair)
                            _ => me.gravar_escolha(None, window, cx),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoAparelhos::EscConfirmar => {
                let max = match self.dialogos.dialogo.as_ref() {
                    Some(Dialogo::Escolha(ed)) => ed.saida.as_ref().map(|p| p.sair_arquivos),
                    _ => return,
                };
                self.gravar_escolha(max, window, cx);
            }
            outra => {
                let Some(Dialogo::Escolha(ed)) = self.dialogos.dialogo.as_mut() else {
                    return;
                };
                let s = &mut ed.s;
                let alternar = |v: &mut Vec<String>, x: &str| {
                    if let Some(i) = v.iter().position(|y| y.eq_ignore_ascii_case(x)) {
                        v.remove(i);
                    } else {
                        v.push(x.to_owned());
                    }
                };
                match outra {
                    AcaoAparelhos::EscTudo(t) => s.tudo = *t,
                    AcaoAparelhos::EscArtista(x) => alternar(&mut s.artistas, x),
                    AcaoAparelhos::EscPlaylist(x) => alternar(&mut s.playlists, x),
                    AcaoAparelhos::EscAlbum(x) => alternar(&mut s.albuns, x),
                    AcaoAparelhos::EscMusica(x) => alternar(&mut s.musicas, x),
                    AcaoAparelhos::EscPlaylistMusicas(x) => alternar(&mut s.playlists_musicas, x),
                    AcaoAparelhos::EscCurtidas => s.curtidas = !s.curtidas,
                    AcaoAparelhos::EscPedidos => s.pedidos = !s.pedidos,
                    AcaoAparelhos::EscVoltar => ed.saida = None,
                    AcaoAparelhos::EscMais(n) => s.mais_tocadas = *n,
                    AcaoAparelhos::EscMaisMusicas(n) => s.mais_musicas = *n,
                    AcaoAparelhos::EscLimite(mb) => s.limite_mb = *mb,
                    AcaoAparelhos::EscLimpeza(m) => s.limpeza_meses = *m,
                    _ => {}
                }
            }
        }
    }
}

impl Casca {
    /// Grava a escolha do diálogo. Se o celular a mudou no meio, junta as duas e deixa o diálogo aberto para
    /// a pessoa ver e salvar de novo.
    fn gravar_escolha(&mut self, sair: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        use crate::dialogos::Dialogo;
        let ed = match self.dialogos.dialogo.as_ref() {
            Some(Dialogo::Escolha(ed)) => ed.clone(),
            _ => return,
        };
        let r = self
            .motor
            .aparelho_escolher_de(&ed.id, ed.s.clone(), Some(&ed.base), sair);
        let aberto = match self.dialogos.dialogo.as_mut() {
            Some(Dialogo::Escolha(ed)) => ed,
            _ => return,
        };
        aberto.saida = None;
        match r {
            Ok(_) => {
                self.fechar_dialogo(window, cx);
                self.avisar(format!("{}: {}", ed.nome, resumo(&ed.s)), false);
            }
            Err(NaoGravou::Mudou(atual)) => {
                aberto.s = Selecao::juntar(&ed.base, &ed.s, &atual);
                aberto.base = *atual;
                self.recusar(tr!(
                    "A escolha mudou no celular enquanto você editava. Juntei as duas: confira e salve de novo."
                ));
            }
            Err(NaoGravou::SaiMais(_)) => self.recusar(tr!(
                "O que sai do aparelho mudou agora há pouco. Salve de novo para conferir."
            )),
            Err(NaoGravou::Erro(e)) => self.avisar(trf!("Não gravei: {e}", e = e), true),
        }
        self.aparelhos_recarregar(cx);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn resumo_da_escolha() {
        assert_eq!(resumo(&Selecao::default()), "Tudo o que a Esteira preparou");
        let s = Selecao {
            tudo: false,
            artistas: vec!["A".into(), "B".into()],
            playlists: vec!["P".into()],
            mais_tocadas: 50,
            limite_mb: 32 * 1024,
            ..Default::default()
        };
        assert_eq!(
            resumo(&s),
            "2 artistas, 1 playlist e os 50 álbuns mais tocados · até 32 GB"
        );
        let s = Selecao {
            tudo: false,
            musicas: vec!["A/B/1.opus".into()],
            playlists: vec!["P".into()],
            playlists_musicas: vec!["p".into(), "Q".into()],
            curtidas: true,
            mais_musicas: 200,
            ..Default::default()
        };
        assert_eq!(
            resumo(&s),
            "1 música, 2 playlists, as “Amei” e as 200 músicas mais ouvidas"
        );
        let nada = Selecao {
            tudo: false,
            ..Default::default()
        };
        assert_eq!(resumo(&nada), "Nada");
        assert_eq!(gb(1536), "1,5 GB");
    }
}
