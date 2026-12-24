//! Configurações do Soulseek, parte 2 (R3.8): as peças genéricas (liga/desliga, escolha de
//! número, texto que grava sozinho) e os blocos novos: perfil, busca, conversas, notificações,
//! pessoas bloqueadas e estatísticas, mais as linhas extras dos blocos de antes.

use engine::soulseek::cliente::config::{ConfigSoulseek, QuemBaixa};

use crate::render::*;
use crate::telas::config::desenho::{Bloco, Linha};
use crate::telas::slsk::cfg::{AcaoCfg, Num, Op, Texto, np_de};
use crate::telas::slsk::{AcaoSlsk, bytes, plural};
use crate::telas::social::ha_quanto;

fn cf(a: AcaoCfg) -> Acao {
    Acao::Slsk(AcaoSlsk::Cfg(a))
}

/// Linhas que entram nos blocos que já existiam.
pub(crate) struct ExtrasSlsk {
    pub(crate) conta: Vec<Linha>,
    pub(crate) compartilhamento: Vec<Linha>,
    pub(crate) downloads: Vec<Linha>,
    pub(crate) envios: Vec<Linha>,
}

impl Casca {
    /// Liga/desliga de uma opção.
    fn op_sk(&mut self, r: Rotulo, o: Op, c: &ConfigSoulseek, ds: &mut Desenho) -> Linha {
        let Rotulo { id, icone, titulo, sub } = r;
        let v = ds.v;
        let sw = self.chave_liga(id, o.ler(c), true, v).into_any_element();
        self.linha_cfg(
            Rotulo::novo(id, icone, titulo, sub),
            Some(sw),
            Some(cf(AcaoCfg::Op(o))),
            ds,
        )
    }

    /// Escolha entre poucos valores; um valor fora da lista marca o mais próximo.
    fn num_sk(
        &mut self,
        r: Rotulo,
        n: Num,
        opcoes: &[(u32, &'static str)],
        largura: f32,
        c: &ConfigSoulseek,
        ds: &mut Desenho,
    ) -> Linha {
        let Rotulo { id, icone, titulo, sub } = r;
        let atual = n.ler(c);
        let i = opcoes
            .iter()
            .enumerate()
            .min_by_key(|(_, (x, _))| x.abs_diff(atual))
            .map_or(0, |(i, _)| i);
        let nomes: Vec<(&'static str, &'static str)> = opcoes.iter().map(|(_, r)| ("", *r)).collect();
        let acoes = opcoes.iter().map(|(x, _)| cf(AcaoCfg::Num(n, *x))).collect();
        let seg = self.segmentos(id, &nomes, i, largura, acoes, ds).into_any_element();
        self.linha_cfg(Rotulo::novo(id, icone, titulo, sub), Some(seg), None, ds)
    }

    /// Campo de texto com o botão de confirmar, que aparece (em mola) quando há o que gravar.
    fn campo_texto_cfg(
        &mut self,
        id: &'static str,
        t: Texto,
        icone: &'static str,
        c: &ConfigSoulseek,
        ds: &mut Desenho,
    ) -> Div {
        let v = ds.v;
        let Some(e) = self.campo_cfg(t) else { return div() };
        let sujo = t.sujo(c, &e.read(ds.cx).value());
        let chave = format!("sujo_{id}");
        self.alvo(&chave, "snappy", if sujo { 1.0 } else { 0.0 });
        let k = self.v(&chave, 0.0).clamp(0.0, 1.0);
        let gravar = self.mini_botao(
            (id, 1),
            "check",
            tr!("Gravar (Enter)"),
            true,
            ds,
            cf(AcaoCfg::Gravar(t)),
        );
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Self::campo_slsk(&e, icone, v).border_color(if sujo { v.ac_a(0.55) } else { v.borda() })),
            )
            .child(div().w(px(30.0 * k)).opacity(k).overflow_hidden().child(gravar))
    }

    /// Linha com texto: o campo fica embaixo do título, na largura toda.
    fn texto_sk(&mut self, r: Rotulo, t: Texto, c: &ConfigSoulseek, ds: &mut Desenho) -> Linha {
        let Rotulo { id, icone, titulo, sub } = r;
        let topo = self.linha_cfg(Rotulo::novo(id, icone, titulo, sub), None, None, ds);
        let campo = self.campo_texto_cfg(id, t, "pencil", c, ds);
        let el = div()
            .flex()
            .flex_col()
            .child(topo.el)
            .child(div().pl(px(54.0)).pr(px(10.0)).pb(px(10.0)).child(campo))
            .into_any_element();
        Linha {
            titulo: titulo.to_owned(),
            sub: sub.to_owned(),
            el,
        }
    }

    pub(crate) fn extras_slsk(&mut self, c: &ConfigSoulseek, ds: &mut Desenho) -> ExtrasSlsk {
        let v = ds.v;
        let t_ = &c.transferencias;

        // conta: ausente
        let sw = self
            .chave_liga("cfg_slsk_ausente", c.ausente, true, v)
            .into_any_element();
        let ausente = self.linha_cfg(
            Rotulo::novo(
                "cfg_slsk_ausente",
                "moon-star",
                tr!("Ausente"),
                if self.slsk.ausente_auto {
                    tr!("Ausente porque ficou parado; volta sozinho quando você mexer no app")
                } else {
                    tr!("Os outros veem que você saiu; mensagens recebem a resposta automática")
                },
            ),
            Some(sw),
            Some(cf(AcaoCfg::AlternarAusente)),
            ds,
        );
        let ausente_apos = self.num_sk(
            Rotulo::novo(
                "cfg_slsk_ausente_apos",
                "timer",
                tr!("Ficar ausente sozinho"),
                tr!("Depois de um tempo sem mexer no Audiophile"),
            ),
            Num::AusenteApos,
            &[
                (0, tr!("Nunca")),
                (5, tr!("5 min")),
                (15, tr!("15 min")),
                (30, tr!("30 min")),
                (60, tr!("1 h")),
            ],
            62.0,
            c,
            ds,
        );
        let resposta = self.texto_sk(
            Rotulo::novo(
                "cfg_slsk_resposta",
                "message-circle",
                tr!("Resposta automática"),
                tr!("Mandada uma vez para cada pessoa que escrever enquanto você está ausente (vazio: nenhuma)"),
            ),
            Texto::RespostaAutomatica,
            c,
            ds,
        );

        // compartilhamento: quem baixa
        let quem = [
            (QuemBaixa::Todos, tr!("Todos")),
            (QuemBaixa::Amigos, tr!("Amigos")),
            (QuemBaixa::Confiaveis, tr!("Confiáveis")),
            (QuemBaixa::Ninguem, tr!("Ninguém")),
        ];
        let i = quem.iter().position(|(q, _)| *q == t_.quem_baixa).unwrap_or(0);
        let nomes: Vec<(&'static str, &'static str)> = quem.iter().map(|(_, r)| ("", *r)).collect();
        let acoes = quem.iter().map(|(q, _)| cf(AcaoCfg::QuemBaixa(*q))).collect();
        let seg = self
            .segmentos("cfg_slsk_quem", &nomes, i, 84.0, acoes, ds)
            .into_any_element();
        let quem_baixa = self.linha_cfg(
            Rotulo::novo(
                "cfg_slsk_quem",
                "users",
                tr!("Quem pode baixar de você"),
                tr!("Fora dessa turma, os pedidos são recusados com um aviso"),
            ),
            Some(seg),
            None,
            ds,
        );
        let reescanear = self.op_sk(
            Rotulo::novo(
                "cfg_slsk_reescanear",
                "refresh-cw",
                tr!("Ler as pastas todo dia"),
                tr!("Arquivos novos aparecem para os outros sem você pedir"),
            ),
            Op::ReescanearDiario,
            c,
            ds,
        );
        let mut compartilhamento = vec![quem_baixa, reescanear];
        if t_.reescanear_diario {
            compartilhamento.push(self.num_sk(
                Rotulo::novo(
                    "cfg_slsk_reescanear_hora",
                    "clock",
                    tr!("Hora da leitura"),
                    tr!("No horário do computador"),
                ),
                Num::ReescanearHora,
                &[
                    (0, tr!("0 h")),
                    (3, tr!("3 h")),
                    (6, tr!("6 h")),
                    (12, tr!("12 h")),
                    (18, tr!("18 h")),
                ],
                52.0,
                c,
                ds,
            ));
        }

        // downloads: filtros e comandos
        let filtros = self.op_sk(
            Rotulo::novo(
                "cfg_slsk_filtros",
                "list-filter",
                tr!("Não baixar certos arquivos"),
                tr!("Pastas inteiras chegam sem o que casar com os padrões abaixo"),
            ),
            Op::FiltrosDownload,
            c,
            ds,
        );
        let mut downloads = vec![filtros];
        if t_.filtros_download_ligados {
            downloads.push(self.texto_sk(
                Rotulo::novo(
                    "cfg_slsk_filtros_txt",
                    "list-filter",
                    tr!("Padrões"),
                    tr!("Separados por vírgula; * casa qualquer coisa"),
                ),
                Texto::FiltrosDownload,
                c,
                ds,
            ));
        }
        downloads.push(self.texto_sk(
            Rotulo::novo(
                "cfg_slsk_ao_terminar",
                "terminal",
                tr!("Ao terminar um arquivo"),
                tr!("Roda este programa; $ vira o caminho do arquivo. Sem shell: só o programa e os argumentos"),
            ),
            Texto::AoTerminar,
            c,
            ds,
        ));
        downloads.push(self.texto_sk(
            Rotulo::novo(
                "cfg_slsk_ao_terminar_pasta",
                "terminal",
                tr!("Ao terminar uma pasta"),
                tr!("O mesmo, com $ sendo a pasta"),
            ),
            Texto::AoTerminarPasta,
            c,
            ds,
        ));

        // envios
        let mut envios = vec![
            self.op_sk(
                Rotulo::novo(
                    "cfg_slsk_fila_ordem",
                    "list-start",
                    tr!("Fila em ordem de chegada"),
                    tr!("Desligado, cada pessoa recebe um arquivo por vez, em rodízio (mais justo)"),
                ),
                Op::FilaEmOrdem,
                c,
                ds,
            ),
            self.op_sk(
                Rotulo::novo(
                    "cfg_slsk_amigos_livres",
                    "zap",
                    tr!("Amigos sem limite de velocidade"),
                    tr!("O limite de envio não vale para eles"),
                ),
                Op::AmigosSemLimite,
                c,
                ds,
            ),
            self.op_sk(
                Rotulo::novo(
                    "cfg_slsk_por_transf",
                    "gauge",
                    tr!("Limite por envio"),
                    tr!("O limite vale para cada envio, não para a soma deles"),
                ),
                Op::LimitePorTransferencia,
                c,
                ds,
            ),
            self.op_sk(
                Rotulo::novo(
                    "cfg_slsk_por_banda",
                    "activity",
                    tr!("Vagas pela banda"),
                    tr!("Em vez de um número fixo, abre vagas enquanto o envio total estiver abaixo do valor"),
                ),
                Op::VagasPorBanda,
                c,
                ds,
            ),
        ];
        if t_.vagas_por_banda {
            envios.push(self.num_sk(
                Rotulo::novo(
                    "cfg_slsk_banda",
                    "gauge",
                    tr!("Banda para novas vagas"),
                    tr!("Envio total abaixo disto abre mais uma vaga"),
                ),
                Num::BandaEnvio,
                &[
                    (25, tr!("25 KiB/s")),
                    (50, tr!("50 KiB/s")),
                    (150, tr!("150 KiB/s")),
                    (500, tr!("500 KiB/s")),
                    (2000, tr!("2 MiB/s")),
                ],
                78.0,
                c,
                ds,
            ));
        }
        envios.push(self.num_sk(
            Rotulo::novo(
                "cfg_slsk_fila_arq",
                "list",
                tr!("Fila por pessoa: arquivos"),
                tr!("Pedidos acima disto são recusados (amigos não têm limite)"),
            ),
            Num::FilaArquivos,
            &[(20, "20"), (50, "50"), (100, "100"), (500, "500"), (2000, "2000")],
            52.0,
            c,
            ds,
        ));
        envios.push(self.num_sk(
            Rotulo::novo(
                "cfg_slsk_fila_mb",
                "hard-drive",
                tr!("Fila por pessoa: tamanho"),
                tr!("O total que uma pessoa pode deixar esperando"),
            ),
            Num::FilaMb,
            &[
                (500, tr!("500 MB")),
                (2000, tr!("2 GB")),
                (10_000, tr!("10 GB")),
                (50_000, tr!("50 GB")),
            ],
            66.0,
            c,
            ds,
        ));
        envios.push(self.op_sk(
            Rotulo::novo(
                "cfg_slsk_recebidos",
                "inbox",
                tr!("Aceitar arquivos mandados"),
                tr!("Outros podem mandar arquivos direto para a pasta de recebidos"),
            ),
            Op::EnvioRemoto,
            c,
            ds,
        ));
        if t_.envio_remoto {
            envios.push(self.num_sk(
                Rotulo::novo(
                    "cfg_slsk_quem_envia",
                    "user-round",
                    tr!("Quem pode mandar"),
                    tr!("Arquivos de fora dessa turma são recusados"),
                ),
                Num::QuemEnvia,
                &[(1, tr!("Todos")), (2, tr!("Amigos")), (3, tr!("Confiáveis"))],
                84.0,
                c,
                ds,
            ));
        }

        ExtrasSlsk {
            conta: vec![ausente, ausente_apos, resposta],
            compartilhamento,
            downloads,
            envios,
        }
    }

    /// Os blocos novos, depois de Envios.
    pub(crate) fn blocos_slsk_extra(&mut self, c: &ConfigSoulseek, ds: &mut Desenho) -> Vec<Bloco> {
        vec![
            Bloco {
                titulo: tr!("Perfil"),
                linhas: self.linhas_perfil(c, ds),
            },
            Bloco {
                titulo: tr!("Busca"),
                linhas: self.linhas_busca(c, ds),
            },
            Bloco {
                titulo: tr!("Conversas"),
                linhas: self.linhas_conversas(c, ds),
            },
            Bloco {
                titulo: tr!("Notificações"),
                linhas: self.linhas_notificacoes(c, ds),
            },
            Bloco {
                titulo: tr!("Pessoas bloqueadas"),
                linhas: self.linhas_bloqueio(c, ds),
            },
            Bloco {
                titulo: tr!("Estatísticas"),
                linhas: self.linhas_estatisticas(c, ds),
            },
            Bloco {
                titulo: tr!("Avançado"),
                linhas: self.linhas_avancado(c, ds),
            },
        ]
    }

    /// Opções que quase ninguém mexe: fechadas por padrão, mas a busca das configurações acha todas.
    #[allow(clippy::vec_init_then_push)] // uma linha por vez: cada uma pede o self mutável
    fn linhas_avancado(&mut self, c: &ConfigSoulseek, ds: &mut Desenho) -> Vec<Linha> {
        let v = ds.v;
        let buscando = !self.config.busca.read(ds.cx).value().trim().is_empty();
        let aberto = self.slsk.ver_avancado || buscando;
        self.alvo("slsk_avancado", "smooth", if aberto { 1.0 } else { 0.0 });
        let k = self.v("slsk_avancado", 0.0).clamp(0.0, 1.0);
        let rotulo = if self.slsk.ver_avancado {
            tr!("Esconder")
        } else {
            tr!("Mostrar")
        };
        let icone = if self.slsk.ver_avancado {
            "chevron-up"
        } else {
            "chevron-down"
        };
        let botao = self.botao(
            "cfg_slsk_avancado_b",
            Some(icone),
            rotulo,
            false,
            ds,
            cf(AcaoCfg::VerAvancado),
        );
        let topo = self.linha_cfg(
            Rotulo::novo(
                "cfg_slsk_avancado",
                "sliders-horizontal",
                tr!("Opções avançadas"),
                tr!("Rede, pastas internas, listas de IPs e limites alternativos. Quase ninguém precisa mexer aqui."),
            ),
            Some(botao.into_any_element()),
            Some(cf(AcaoCfg::VerAvancado)),
            ds,
        );
        if !aberto && k < 0.01 {
            return vec![topo];
        }
        let mut l = Vec::new();
        l.push(self.texto_sk(
            Rotulo::novo(
                "cfg_slsk_av_servidor",
                "server",
                tr!("Servidor"),
                tr!("Endereço e porta. Vale na próxima conexão"),
            ),
            Texto::Servidor,
            c,
            ds,
        ));
        l.push(self.texto_sk(
            Rotulo::novo(
                "cfg_slsk_av_portas",
                "plug",
                tr!("Portas de escuta"),
                tr!("Uma porta ou uma faixa; a primeira livre é usada. Vale na próxima conexão"),
            ),
            Texto::Portas,
            c,
            ds,
        ));
        l.push(self.texto_sk(
            Rotulo::novo(
                "cfg_slsk_av_interface",
                "network",
                tr!("IP local"),
                tr!("Para quem tem mais de uma rede (VPN, cabo e Wi-Fi). Vazio: o Windows escolhe"),
            ),
            Texto::Interface,
            c,
            ds,
        ));
        l.push(self.texto_sk(
            Rotulo::novo(
                "cfg_slsk_av_incompletos",
                "folder-clock",
                tr!("Pasta dos incompletos"),
                tr!("Onde os downloads ficam enquanto não terminam"),
            ),
            Texto::PastaIncompletos,
            c,
            ds,
        ));
        l.push(self.texto_sk(
            Rotulo::novo(
                "cfg_slsk_av_recebidos",
                "inbox",
                tr!("Pasta dos recebidos"),
                tr!("Arquivos que outras pessoas mandam para você"),
            ),
            Texto::PastaRecebidos,
            c,
            ds,
        ));
        l.push(self.texto_sk(Rotulo::novo("cfg_slsk_av_filtros_comp", "eye-off", tr!("Não compartilhar"), tr!("Só saem as músicas e o que acompanha o disco (letras, capas, encarte, .cue, .log). Aqui, os nomes que também ficam de fora; * e ? valem qualquer coisa, terminado em \\ é pasta. Vale na próxima leitura das pastas")),
            Texto::FiltrosCompartilhar,
            c,
            ds));
        l.push(self.linha_filtros_download(c, ds));
        l.push(self.texto_sk(
            Rotulo::novo(
                "cfg_slsk_av_ips_ign",
                "user-x",
                tr!("IPs ignorados"),
                tr!("Mensagens e buscas destes IPs não chegam"),
            ),
            Texto::IpsIgnorados,
            c,
            ds,
        ));
        l.push(self.texto_sk(
            Rotulo::novo(
                "cfg_slsk_av_ips_bloq",
                "ban",
                tr!("IPs bloqueados"),
                tr!("Nenhuma conexão com estes IPs"),
            ),
            Texto::IpsBloqueados,
            c,
            ds,
        ));
        l.push(self.op_sk(
            Rotulo::novo(
                "cfg_slsk_av_motivo_pais",
                "globe",
                tr!("Explicar o bloqueio por país"),
                tr!("Quem está num país bloqueado recebe o motivo abaixo"),
            ),
            Op::UsarMotivoPais,
            c,
            ds,
        ));
        l.push(self.texto_sk(
            Rotulo::novo(
                "cfg_slsk_av_motivo_pais_t",
                "message-square",
                tr!("Motivo do bloqueio por país"),
                tr!("Mandado a quem tenta baixar"),
            ),
            Texto::MotivoPais,
            c,
            ds,
        ));
        {
            use engine::soulseek::cliente::config::Limite;
            let t_ = &c.transferencias;
            let ligado = t_.limite_envio == Limite::Alternativo || t_.limite_download == Limite::Alternativo;
            let sw = self.chave_liga("cfg_slsk_av_alt", ligado, true, v).into_any_element();
            l.push(self.linha_cfg(
                Rotulo::novo(
                    "cfg_slsk_av_alt",
                    "gauge",
                    tr!("Usar o limite alternativo"),
                    tr!("Troca os limites de velocidade pelos de baixo, por exemplo enquanto você joga"),
                ),
                Some(sw),
                Some(cf(AcaoCfg::AlternarLimiteAlt)),
                ds,
            ));
        }
        let vel: [(u32, &'static str); 5] = [(50, "50"), (100, "100"), (250, "250"), (500, "500"), (1000, "1000")];
        l.push(self.num_sk(
            Rotulo::novo(
                "cfg_slsk_av_alt_up",
                "upload",
                tr!("Envios no limite alternativo"),
                tr!("KiB/s, somando todos os envios"),
            ),
            Num::EnvioAlt,
            &vel,
            50.0,
            c,
            ds,
        ));
        l.push(self.num_sk(
            Rotulo::novo(
                "cfg_slsk_av_alt_dl",
                "download",
                tr!("Downloads no limite alternativo"),
                tr!("KiB/s, somando todos os downloads"),
            ),
            Num::DownloadAlt,
            &vel,
            50.0,
            c,
            ds,
        ));
        l.push(self.num_sk(
            Rotulo::novo(
                "cfg_slsk_av_mostrados",
                "list",
                tr!("Resultados guardados por busca"),
                tr!("Depois disso, os que chegam são descartados"),
            ),
            Num::MaxMostrados,
            &[(500, "500"), (1000, "1000"), (2500, "2500"), (5000, "5000")],
            50.0,
            c,
            ds,
        ));
        // as linhas entram em cascata quando o bloco abre
        let n = l.len() as f32;
        let mut todas = vec![topo];
        for (i, mut x) in l.into_iter().enumerate() {
            let ki = suave(i as f32 / (n + 4.0), (i as f32 + 5.0) / (n + 4.0), k);
            x.el = div()
                .opacity(ki)
                .top(px(8.0 * (1.0 - ki)))
                .relative()
                .child(x.el)
                .into_any_element();
            todas.push(x);
        }
        todas
    }

    /// Cada padrão do filtro de download, ligado ou desligado sem apagar.
    fn linha_filtros_download(&mut self, c: &ConfigSoulseek, ds: &mut Desenho) -> Linha {
        const IDS: [&str; 24] = [
            "cfg_fd_0",
            "cfg_fd_1",
            "cfg_fd_2",
            "cfg_fd_3",
            "cfg_fd_4",
            "cfg_fd_5",
            "cfg_fd_6",
            "cfg_fd_7",
            "cfg_fd_8",
            "cfg_fd_9",
            "cfg_fd_10",
            "cfg_fd_11",
            "cfg_fd_12",
            "cfg_fd_13",
            "cfg_fd_14",
            "cfg_fd_15",
            "cfg_fd_16",
            "cfg_fd_17",
            "cfg_fd_18",
            "cfg_fd_19",
            "cfg_fd_20",
            "cfg_fd_21",
            "cfg_fd_22",
            "cfg_fd_23",
        ];
        let titulo = tr!("Padrões do filtro de download");
        let filtros = c.transferencias.filtros_download.clone();
        let sub = if filtros.is_empty() {
            tr!("Nenhum padrão ainda: ligue os filtros em Downloads e escreva os padrões").to_owned()
        } else {
            let ligados = filtros.iter().filter(|(_, l)| *l).count();
            trf!(
                "{ligados} de {a0} valendo; clique para ligar ou desligar sem apagar",
                ligados = ligados,
                a0 = filtros.len()
            )
        };
        let topo = self.linha_cfg(
            Rotulo::novo("cfg_slsk_av_fd", "list-filter", titulo, &sub),
            None,
            None,
            ds,
        );
        let mut fichas = div().flex().flex_wrap().gap(px(6.0));
        for (i, (p, ligado)) in filtros.iter().enumerate().take(IDS.len()) {
            let icone = if *ligado { "check" } else { "x" };
            fichas = fichas.child(self.ficha_slsk(IDS[i], icone, p, *ligado, ds, cf(AcaoCfg::AlternarFiltro(i))));
        }
        let el = div()
            .flex()
            .flex_col()
            .child(topo.el)
            .when(!filtros.is_empty(), |d| {
                d.child(div().pl(px(54.0)).pr(px(10.0)).pb(px(10.0)).child(fichas))
            })
            .into_any_element();
        Linha {
            titulo: titulo.to_owned(),
            sub,
            el,
        }
    }

    fn linhas_perfil(&mut self, c: &ConfigSoulseek, ds: &mut Desenho) -> Vec<Linha> {
        let descricao = self.texto_sk(
            Rotulo::novo(
                "cfg_slsk_descricao",
                "file-text",
                tr!("Descrição"),
                tr!("Aparece para quem abre o seu perfil. Enter ou sair do campo grava"),
            ),
            Texto::Descricao,
            c,
            ds,
        );
        let tem = !c.perfil.imagem.as_os_str().is_empty();
        let sub = if tem {
            let nome = c
                .perfil
                .imagem
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if c.perfil.imagem.exists() {
                trf!("{nome} · mandada a quem abre o seu perfil", nome = nome)
            } else {
                trf!(
                    "{nome} sumiu do disco; ninguém vê imagem até você escolher outra",
                    nome = nome
                )
            }
        } else {
            tr!("Nenhuma. PNG, JPG, GIF ou WebP de até 4 MB").to_owned()
        };
        let mut ctl = div().flex().items_center().gap(px(8.0)).child(self.botao(
            "cfg_slsk_img",
            Some("image-plus"),
            if tem { tr!("Trocar") } else { tr!("Escolher") },
            false,
            ds,
            cf(AcaoCfg::EscolherImagem),
        ));
        if tem {
            ctl = ctl.child(self.mini_botao(
                ("cfg_slsk_img_x", 0),
                "x",
                tr!("Tirar a imagem"),
                false,
                ds,
                cf(AcaoCfg::TirarImagem),
            ));
        }
        let imagem = self.linha_cfg(
            Rotulo::novo("cfg_slsk_img_l", "image", tr!("Imagem"), &sub),
            Some(ctl.into_any_element()),
            None,
            ds,
        );
        vec![descricao, imagem]
    }

    fn linhas_busca(&mut self, c: &ConfigSoulseek, ds: &mut Desenho) -> Vec<Linha> {
        let n = c.busca.desejos.len();
        let intervalo = self.slsk.intervalo_desejos;
        let sub_w = match (n, intervalo) {
            (0, _) => tr!("Vazia. Guarde uma busca com a estrela para ela rodar sozinha").to_owned(),
            (_, 0) => trf!(
                "{a0}; o intervalo chega do servidor ao conectar",
                a0 = plural(n, tr!("item"), tr!("itens"))
            ),
            _ => trf!(
                "{a0}, um buscado a cada {intervalo} min",
                a0 = plural(n, tr!("item"), tr!("itens")),
                intervalo = intervalo
            ),
        };
        let abrir = self.botao(
            "cfg_slsk_wish",
            Some("star"),
            tr!("Abrir"),
            false,
            ds,
            Acao::Slsk(AcaoSlsk::AbrirWishlist),
        );
        let wishlist = self.linha_cfg(
            Rotulo::novo("cfg_slsk_wish_l", "star", tr!("Wishlist"), &sub_w),
            Some(abrir.into_any_element()),
            None,
            ds,
        );
        vec![
            wishlist,
            self.op_sk(
                Rotulo::novo(
                    "cfg_slsk_hist",
                    "history",
                    tr!("Guardar as buscas recentes"),
                    tr!("Aparecem quando a busca está vazia"),
                ),
                Op::HistoricoBusca,
                c,
                ds,
            ),
            self.op_sk(
                Rotulo::novo(
                    "cfg_slsk_privados",
                    "lock",
                    tr!("Mostrar resultados privados"),
                    tr!("Arquivos que o dono só libera para amigos dele aparecem com um cadeado"),
                ),
                Op::MostrarPrivados,
                c,
                ds,
            ),
            self.num_sk(
                Rotulo::novo(
                    "cfg_slsk_max_res",
                    "list",
                    tr!("Resultados que você manda"),
                    tr!("Máximo de arquivos por resposta a uma busca dos outros"),
                ),
                Num::MaxResultados,
                &[(50, "50"), (100, "100"), (300, "300"), (1000, "1000")],
                52.0,
                c,
                ds,
            ),
            self.num_sk(
                Rotulo::novo(
                    "cfg_slsk_min_car",
                    "type",
                    tr!("Buscas curtas demais"),
                    tr!("Buscas dos outros com menos letras que isto são ignoradas"),
                ),
                Num::MinCaracteres,
                &[(1, "1"), (2, "2"), (3, "3"), (4, "4"), (5, "5")],
                40.0,
                c,
                ds,
            ),
        ]
    }

    fn linhas_conversas(&mut self, c: &ConfigSoulseek, ds: &mut Desenho) -> Vec<Linha> {
        let mut l = vec![
            self.op_sk(
                Rotulo::novo(
                    "cfg_slsk_convites",
                    "door-open",
                    tr!("Aceitar convites para salas privadas"),
                    tr!("Desligado, convites são recusados sem aviso"),
                ),
                Op::SalasPrivadas,
                c,
                ds,
            ),
            self.op_sk(
                Rotulo::novo(
                    "cfg_slsk_reabrir",
                    "messages-square",
                    tr!("Reabrir as conversas privadas"),
                    tr!("As que estavam abertas voltam no próximo login"),
                ),
                Op::ReabrirPrivadas,
                c,
                ds,
            ),
            self.op_sk(
                Rotulo::novo(
                    "cfg_slsk_hist_priv",
                    "scroll-text",
                    tr!("Guardar as conversas privadas"),
                    tr!("Num arquivo por pessoa, na pasta de dados (o formato do Nicotine+)"),
                ),
                Op::GuardarPrivadas,
                c,
                ds,
            ),
            self.op_sk(
                Rotulo::novo(
                    "cfg_slsk_hist_salas",
                    "scroll-text",
                    tr!("Guardar as salas"),
                    tr!("Num arquivo por sala"),
                ),
                Op::GuardarSalas,
                c,
                ds,
            ),
            self.num_sk(
                Rotulo::novo(
                    "cfg_slsk_linhas",
                    "history",
                    tr!("Histórico ao abrir uma sala"),
                    tr!("Linhas lidas do arquivo"),
                ),
                Num::LinhasSalas,
                &[(0, "0"), (50, "50"), (200, "200"), (500, "500")],
                52.0,
                c,
                ds,
            ),
            self.num_sk(
                Rotulo::novo(
                    "cfg_slsk_linhas_priv",
                    "history",
                    tr!("Histórico ao abrir uma conversa"),
                    tr!("Linhas lidas do arquivo"),
                ),
                Num::LinhasPrivadas,
                &[(0, "0"), (50, "50"), (200, "200"), (500, "500")],
                52.0,
                c,
                ds,
            ),
            self.op_sk(
                Rotulo::novo(
                    "cfg_slsk_vigiar",
                    "at-sign",
                    tr!("Vigiar palavras"),
                    tr!("Além do seu nome, estas palavras destacam a mensagem e avisam"),
                ),
                Op::VigiarPalavras,
                c,
                ds,
            ),
        ];
        if c.conversas.vigiar_palavras {
            l.push(self.texto_sk(
                Rotulo::novo(
                    "cfg_slsk_palavras",
                    "at-sign",
                    tr!("Palavras vigiadas"),
                    tr!("Separadas por vírgula; palavra inteira, sem diferença de maiúsculas"),
                ),
                Texto::PalavrasChave,
                c,
                ds,
            ));
        }
        // prévia do /np com o que está tocando
        let previa = match self.atual.as_ref() {
            Some(f) => trf!("Agora sairia: {a0}", a0 = np_de(&c.tocando_agora.formato, f)),
            None => tr!("Escreva /np numa conversa. $t título, $a artista, $b álbum, $y ano, $l duração").to_owned(),
        };
        l.push(self.texto_sk(
            Rotulo::novo("cfg_slsk_np", "music", tr!("Tocando agora (/np)"), &previa),
            Texto::FormatoNp,
            c,
            ds,
        ));
        l.push(self.op_sk(
            Rotulo::novo(
                "cfg_slsk_reg_transf",
                "file-text",
                tr!("Registrar transferências"),
                tr!("Cada download e envio terminado vira uma linha em transferencias.log"),
            ),
            Op::RegistrarTransferencias,
            c,
            ds,
        ));
        l
    }

    fn linhas_notificacoes(&mut self, c: &ConfigSoulseek, ds: &mut Desenho) -> Vec<Linha> {
        let itens: [(&'static str, &'static str, &str, &str, Op); 10] = [
            (
                "cfg_slsk_n_som",
                "bell-ring",
                tr!("Som nos avisos"),
                tr!("Os avisos abaixo tocam um sino com o Soulseek ou a Comunidade na frente e a música parada"),
                Op::Som,
            ),
            (
                "cfg_slsk_n_arq",
                "download",
                tr!("Arquivo baixado"),
                tr!("Cada arquivo que termina"),
                Op::ArquivoBaixado,
            ),
            (
                "cfg_slsk_n_pasta",
                "folder",
                tr!("Pasta baixada"),
                tr!("Quando a pasta inteira termina"),
                Op::PastaBaixada,
            ),
            (
                "cfg_slsk_n_fila",
                "upload",
                tr!("Alguém pediu um arquivo seu"),
                tr!("Um envio novo entrou na fila"),
                Op::EnvioNaFila,
            ),
            (
                "cfg_slsk_n_priv",
                "message-circle",
                tr!("Mensagem privada"),
                tr!("Quando você não está olhando a conversa"),
                Op::MensagemPrivada,
            ),
            (
                "cfg_slsk_n_priv_m",
                "at-sign",
                tr!("Seu nome numa mensagem privada"),
                tr!("Mesmo com o aviso de mensagem desligado"),
                Op::MencaoPrivada,
            ),
            (
                "cfg_slsk_n_sala",
                "hash",
                tr!("Toda mensagem de sala"),
                tr!("Pode ser muita coisa em salas cheias"),
                Op::Sala,
            ),
            (
                "cfg_slsk_n_sala_m",
                "at-sign",
                tr!("Seu nome numa sala"),
                tr!("Ou uma palavra vigiada"),
                Op::MencaoSala,
            ),
            (
                "cfg_slsk_n_wish",
                "star",
                tr!("Wishlist encontrou algo"),
                tr!("Resultados novos para um item guardado"),
                Op::DesejoEncontrado,
            ),
            (
                "cfg_slsk_n_win",
                "monitor",
                tr!("Também no Windows"),
                tr!("Quando a janela não está na frente; clicar na notificação abre a conversa"),
                Op::NotificarWindows,
            ),
        ];
        itens
            .into_iter()
            .map(|(id, icone, titulo, sub, o)| self.op_sk(Rotulo::novo(id, icone, titulo, sub), o, c, ds))
            .collect()
    }

    fn linhas_bloqueio(&mut self, c: &ConfigSoulseek, ds: &mut Desenho) -> Vec<Linha> {
        let v = ds.v;
        let campo = Self::campo_slsk(&self.slsk.campo_bloqueio, "user-x", v);
        let ignorar = self.botao(
            "cfg_slsk_ignorar",
            Some("eye-off"),
            tr!("Ignorar"),
            false,
            ds,
            cf(AcaoCfg::BloquearDigitado(false)),
        );
        let banir = self.botao(
            "cfg_slsk_banir",
            Some("ban"),
            tr!("Banir"),
            false,
            ds,
            cf(AcaoCfg::BloquearDigitado(true)),
        );
        let topo = self.linha_cfg(
            Rotulo::novo(
                "cfg_slsk_bloq",
                "user-x",
                tr!("Bloquear alguém"),
                tr!("Ignorar some com mensagens e buscas da pessoa; banir impede que ela baixe de você"),
            ),
            None,
            None,
            ds,
        );
        let el = div()
            .flex()
            .flex_col()
            .child(topo.el)
            .child(
                div()
                    .pl(px(54.0))
                    .pr(px(10.0))
                    .pb(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().flex_1().min_w_0().child(campo))
                    .child(ignorar)
                    .child(banir),
            )
            .into_any_element();
        let mut l = vec![Linha {
            titulo: tr!("Bloquear alguém").into(),
            sub: tr!("ignorar banir").into(),
            el,
        }];
        let pessoas: Vec<(String, bool)> = c
            .banidos
            .iter()
            .map(|n| (n.clone(), true))
            .chain(c.ignorados.iter().map(|n| (n.clone(), false)))
            .collect();
        for (i, (nome, banido)) in pessoas.into_iter().enumerate() {
            let tirar = self.mini_botao(
                ("cfg_slsk_desbloq", i),
                "x",
                if banido {
                    tr!("Desbanir")
                } else {
                    tr!("Deixar de ignorar")
                },
                false,
                ds,
                cf(AcaoCfg::Bloquear(nome.clone(), banido, false)),
            );
            let el = div()
                .id(("cfg_slsk_bloqueado", i))
                .min_h(px(48.0))
                .px(px(10.0))
                .py(px(6.0))
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .size(px(32.0))
                        .flex_none()
                        .rounded(px(9.0))
                        .bg(hsla(com_alfa(crate::telas::slsk::desenho::VERMELHO, 0.12)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(ico(
                            if banido { "ban" } else { "eye-off" },
                            15.0,
                            crate::acesso_ui::tom(crate::telas::slsk::desenho::VERMELHO),
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            tipo(div(), t().tipo.body)
                                .font_weight(peso(560.0))
                                .truncate()
                                .child(nome.clone()),
                        )
                        .child(tipo(div(), t().tipo.caption).text_color(v.fraco()).child(if banido {
                            tr!("Banido: não baixa de você")
                        } else {
                            tr!("Ignorado: mensagens e buscas somem")
                        })),
                )
                .child(tirar)
                .into_any_element();
            l.push(Linha {
                titulo: nome,
                sub: if banido { "banido".into() } else { "ignorado".into() },
                el,
            });
        }
        l.push(self.op_sk(
            Rotulo::novo(
                "cfg_slsk_motivo",
                "ban",
                tr!("Dizer o motivo a quem está banido"),
                tr!("Senão, o pedido só é recusado"),
            ),
            Op::UsarMotivoBanido,
            c,
            ds,
        ));
        l.push(self.op_sk(
            Rotulo::novo(
                "cfg_slsk_paises",
                "globe",
                tr!("Bloquear países"),
                tr!("Quem se conecta de um país da lista é tratado como banido (pelo IP)"),
            ),
            Op::BloqueioPaises,
            c,
            ds,
        ));
        if c.transferencias.bloqueio_paises {
            l.push(self.texto_sk(
                Rotulo::novo(
                    "cfg_slsk_paises_txt",
                    "globe",
                    tr!("Países"),
                    tr!("Códigos ISO de duas letras, separados por vírgula"),
                ),
                Texto::PaisesBloqueados,
                c,
                ds,
            ));
        }
        if c.transferencias.usar_motivo_banido {
            l.push(self.texto_sk(
                Rotulo::novo(
                    "cfg_slsk_motivo_txt",
                    "ban",
                    tr!("Motivo"),
                    tr!("Em inglês chega a mais gente"),
                ),
                Texto::MotivoBanido,
                c,
                ds,
            ));
        }
        l
    }

    fn linhas_estatisticas(&mut self, c: &ConfigSoulseek, ds: &mut Desenho) -> Vec<Linha> {
        let v = ds.v;
        let e = &c.estatisticas;
        let desde = if e.desde == 0 {
            tr!("Contando desde que o Soulseek foi ligado aqui").to_owned()
        } else {
            trf!("Zeradas {a0}", a0 = ha_quanto(e.desde))
        };
        let numero = |a: u64, b: u64, tam: u64, v: &V| -> AnyElement {
            div()
                .flex()
                .items_baseline()
                .gap(px(6.0))
                .child(
                    tipo(div(), t().tipo.headline)
                        .font_features(tnum())
                        .text_color(v.texto())
                        .child(formatar_num(a)),
                )
                .child(
                    tipo(div(), t().tipo.caption)
                        .font_features(tnum())
                        .text_color(v.fraco())
                        .child(trf!("de {a0} · {a1}", a0 = formatar_num(b), a1 = bytes(tam))),
                )
                .into_any_element()
        };
        let d = numero(e.downloads_concluidos, e.downloads_iniciados, e.baixado, v);
        let u = numero(e.envios_concluidos, e.envios_iniciados, e.enviado, v);
        let dl = self.linha_cfg(
            Rotulo::novo(
                "cfg_slsk_est_dl",
                "download",
                tr!("Downloads concluídos"),
                tr!("De quantos começaram, e o tamanho"),
            ),
            Some(d),
            None,
            ds,
        );
        let up = self.linha_cfg(
            Rotulo::novo(
                "cfg_slsk_est_up",
                "upload",
                tr!("Envios concluídos"),
                tr!("De quantos começaram, e o tamanho"),
            ),
            Some(u),
            None,
            ds,
        );
        let zerar = self.botao(
            "cfg_slsk_zerar",
            Some("rotate-ccw"),
            tr!("Zerar"),
            false,
            ds,
            cf(AcaoCfg::ZerarEstatisticas),
        );
        let z = self.linha_cfg(
            Rotulo::novo("cfg_slsk_est_z", "chart-bar", tr!("Contagem"), &desde),
            Some(zerar.into_any_element()),
            None,
            ds,
        );
        vec![dl, up, z]
    }
}
