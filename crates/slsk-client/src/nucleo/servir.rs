//! A parte do núcleo que serve os outros: permissões, compartilhamento, respostas a buscas, a
//! navegar e a perfis, e a fila de envios.

use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use slsk_net::Comando;
use slsk_net::proto::pares::{self, FileSearchResponse, Par, TransferResponse};
use slsk_net::proto::servidor::envio;
use slsk_net::proto::tipos::{direcao, recusa};
use tokio::sync::oneshot;
use tracing::{debug, info, warn};

use super::{Evento, Interno, Nucleo};
use crate::compartilhar::{self, Nivel, Permissao, Revelar, Varredura};
use crate::config::{Limite as QualLimite, QuemBaixa};
use crate::pais;
use crate::transferencia::{self, EstadoTransf, Falha, IdTransf, Prioridade};

/// Prazo entre pedir para enviar e a conexão F chegar (o do Nicotine+).
const PRAZO_ENVIO: Duration = Duration::from_secs(45);
/// Intervalo mínimo entre dois pedidos de lista ou de perfil do mesmo usuário.
const INTERVALO_PEDIDOS: Duration = Duration::from_millis(400);

impl Nucleo {
    // ---------- mensagens de pares ----------

    pub(super) fn de_par(&mut self, usuario: String, ip: Ipv4Addr, msg: Par) {
        if let Par::FileSearchResponse(r) = msg {
            self.resultados(usuario, ip, r);
            return;
        }
        if self.ignorado(&usuario, Some(ip)) {
            debug!("pedido de usuário ignorado descartado");
            return;
        }
        let Some(msg) = self.resposta_de_usuario(&usuario, msg) else {
            return;
        };
        match msg {
            Par::SharedFileListRequest(_) => {
                if !self.pode_pedir(&usuario, 0) {
                    return;
                }
                self.emitir(Evento::Registro(format!(
                    "{usuario} está navegando pelos seus arquivos"
                )));
                let perm = self.permissao(&usuario, Some(ip));
                let lista = self.indice.lista(&perm, self.revelar());
                self.rede().par(&usuario, lista);
            }
            Par::FolderContentsRequest(p) => {
                let perm = self.permissao(&usuario, Some(ip));
                let r = self.indice.conteudo(p.token, &p.pasta, &perm, self.revelar());
                self.rede().par(&usuario, r);
            }
            Par::UserInfoRequest(_) => {
                if !self.pode_pedir(&usuario, 1) {
                    return;
                }
                self.emitir(Evento::Registro(format!("{usuario} está vendo seu perfil")));
                let r = self.perfil_para(&usuario, Some(ip));
                self.rede().par(&usuario, r);
            }
            Par::FileSearchRequest(b) => self.pedido_de_busca(&usuario, b.token, &b.termo),
            Par::TransferRequest(r) if super::baixar::e_envio_para_nos(&r) => self.pedido_de_download(&usuario, r),
            Par::QueueUpload(_) | Par::TransferRequest(_) if self.escaneando => {
                self.adiados.push((usuario, ip, msg));
            }
            Par::QueueUpload(q) => self.pedido_de_envio(&usuario, ip, &q.caminho, None),
            Par::TransferRequest(r) if r.direcao == direcao::BAIXAR => {
                self.pedido_de_envio(&usuario, ip, &r.caminho, Some(r.token));
            }
            Par::TransferResponse(r) => self.resposta_de_envio(&usuario, r),
            Par::PlaceInQueueRequest(p) => self.lugar_na_fila(&usuario, p.caminho),
            Par::FolderContentsResponse(r) => self.pasta_recebida(&usuario, r),
            Par::UploadDenied(d) => self.upload_negado(&usuario, d),
            Par::UploadFailed(f) => self.upload_falhou(&usuario, &f.caminho),
            Par::PlaceInQueueResponse(p) => self.lugar_recebido(&usuario, p),
            _ => {}
        }
    }

    // ---------- permissões ----------

    pub(super) fn revelar(&self) -> Revelar {
        let t = &self.config.transferencias;
        Revelar {
            amigos: t.revelar_amigos,
            confianca: t.revelar_confianca,
        }
    }

    fn ignorado(&self, usuario: &str, ip: Option<Ipv4Addr>) -> bool {
        self.config.ignorados.iter().any(|u| u == usuario)
            || ip.is_some_and(|ip| self.config.ips_ignorados.contains_key(&ip.to_string()))
    }

    /// Nível do usuário, como o Nicotine+: banido (lista, IP, país), amigo de confiança, amigo ou
    /// público. O próprio nome é sempre público (nomes podem ser falsificados).
    pub(super) fn permissao(&self, usuario: &str, ip: Option<Ipv4Addr>) -> Permissao {
        let t = &self.config.transferencias;
        let motivo = |usar: bool, m: &str| (usar && !m.trim().is_empty()).then(|| m.trim().to_owned());
        if self.config.banidos.iter().any(|u| u == usuario)
            || ip.is_some_and(|ip| self.config.ips_bloqueados.contains_key(&ip.to_string()))
        {
            return Permissao::Banido(motivo(t.usar_motivo_banido, &t.motivo_banido));
        }
        if usuario != self.nosso
            && let Some(a) = self.config.amigos.iter().find(|a| a.nome == usuario)
        {
            return if a.confiavel {
                Permissao::Confiavel
            } else {
                Permissao::Amigo
            };
        }
        if let Some(ip) = ip
            && t.bloqueio_paises
        {
            let cc = pais::de(ip);
            if !cc.is_empty() && t.paises_bloqueados.iter().any(|p| p.eq_ignore_ascii_case(&cc)) {
                return Permissao::Banido(motivo(t.usar_motivo_pais, &t.motivo_pais));
            }
        }
        Permissao::Publico
    }

    fn prioridade(&self, usuario: &str) -> Prioridade {
        if self.privilegiados.contains(usuario) {
            return Prioridade::Privilegiado;
        }
        match self.config.amigos.iter().find(|a| a.nome == usuario) {
            Some(a) if a.prioridade || self.config.transferencias.amigos_primeiro => Prioridade::Amigo,
            _ => Prioridade::Normal,
        }
    }

    /// Limita pedidos de lista (0) e de perfil (1) a um a cada 0,4 s por usuário.
    fn pode_pedir(&mut self, usuario: &str, tipo: u8) -> bool {
        let agora = Instant::now();
        let chave = (usuario.to_owned(), tipo);
        if self
            .ultimo_pedido
            .get(&chave)
            .is_some_and(|t| agora < *t + INTERVALO_PEDIDOS)
        {
            return false;
        }
        if self.ultimo_pedido.len() > 4096 {
            self.ultimo_pedido.retain(|_, t| agora < *t + INTERVALO_PEDIDOS);
        }
        self.ultimo_pedido.insert(chave, agora);
        true
    }

    pub(super) fn perfil_para(&self, usuario: &str, ip: Option<Ipv4Addr>) -> pares::UserInfoResponse {
        if let Permissao::Banido(motivo) = self.permissao(usuario, ip) {
            return pares::UserInfoResponse {
                descricao: motivo
                    .map(|m| format!("You are not allowed to download my shared files.\nReason: {m}"))
                    .unwrap_or_default(),
                ..pares::UserInfoResponse::default()
            };
        }
        let p = &self.config.perfil;
        let imagem = if p.imagem.as_os_str().is_empty() {
            None
        } else {
            std::fs::read(&p.imagem).ok().filter(|b| b.len() <= 4 * 1024 * 1024)
        };
        let t = &self.config.transferencias;
        pares::UserInfoResponse {
            descricao: p.descricao.clone(),
            imagem,
            vagas: self.vagas_totais(),
            fila: self.envios.tamanho_para(self.prioridade(usuario)),
            vaga_livre: self.aceita_envio(),
            permissao: Some(if t.envio_remoto { t.quem_envia } else { 0 }),
        }
    }

    // ---------- compartilhamento ----------

    pub(super) fn escanear(&mut self) {
        if self.escaneando {
            self.reescanear_depois = true;
            return;
        }
        let t = &self.config.transferencias;
        let v = Varredura {
            grupos: vec![
                (Nivel::Publico, t.compartilhadas.clone()),
                (Nivel::Amigos, t.so_amigos.clone()),
                (Nivel::Confianca, t.de_confianca.clone()),
            ],
            filtros: t.filtros_compartilhar.clone(),
            cache: Some(self.pasta.join("compartilhamento.cache")),
        };
        self.escaneando = true;
        let (pastas, arquivos) = self.indice.contagem(self.revelar());
        self.emitir(Evento::Compartilhamento {
            escaneando: true,
            pastas,
            arquivos,
        });
        let tx = self.interno.clone();
        tokio::task::spawn_blocking(move || {
            let ix = compartilhar::escanear(&v);
            let _ = tx.send(Interno::Varredura(Box::new(ix)));
        });
    }

    pub(super) fn mandar_contagem(&self) {
        if self.logado() && !self.escaneando {
            let (pastas, arquivos) = self.indice.contagem(self.revelar());
            self.rede().servidor(envio::SharedFoldersFiles { pastas, arquivos });
        }
    }

    /// Varredura diária na hora marcada.
    pub(super) fn varredura_do_dia(&mut self) {
        let t = &self.config.transferencias;
        if !t.reescanear_diario {
            return;
        }
        let z = jiff::ZonedDateTime::now();
        let dia = i64::from(z.year()) * 10_000 + i64::from(z.month()) * 100 + i64::from(z.day());
        let passou = u32::try_from(z.hour()).unwrap_or(0) >= t.reescanear_hora;
        match self.varredura_diaria {
            // a varredura ao iniciar conta como a de hoje se já passou da hora
            None => self.varredura_diaria = Some(if passou { dia } else { 0 }),
            Some(d) if d != dia && passou => {
                self.varredura_diaria = Some(dia);
                info!("varredura diária do compartilhamento");
                self.escanear();
            }
            Some(_) => {}
        }
    }

    pub(super) fn do_interno(&mut self, i: Interno) {
        match i {
            Interno::Varredura(ix) => {
                for a in &ix.avisos {
                    warn!("compartilhamento: {a}");
                }
                self.indice = *ix;
                self.escaneando = false;
                let (pastas, arquivos) = self.indice.contagem(self.revelar());
                info!("compartilhamento pronto: {pastas} pastas, {arquivos} arquivos");
                self.emitir(Evento::Compartilhamento {
                    escaneando: false,
                    pastas,
                    arquivos,
                });
                if self.reescanear_depois {
                    self.reescanear_depois = false;
                    self.escanear();
                    return;
                }
                self.mandar_contagem();
                for (u, ip, m) in std::mem::take(&mut self.adiados) {
                    self.de_par(u, ip, m);
                }
                self.verificar_fila();
            }
            Interno::EnvioComecou { id, offset } => {
                self.prazos.remove(&id);
                self.inicio_envio.insert(id, (Instant::now(), offset));
                if let Some(t) = self.envios.itens.get_mut(&id) {
                    t.estado = EstadoTransf::Transferindo;
                    t.feito = offset;
                    let msg = format!("Envio começou: {} para {}", t.caminho, t.usuario);
                    self.emitir(Evento::Registro(msg));
                    self.emitir_envio(id);
                    self.config.estatisticas.envios_iniciados += 1;
                    self.config_mudou();
                }
                self.atualizar_limite();
            }
            Interno::EnvioProgresso { id, pos, velocidade } => {
                if let Some(t) = self.envios.itens.get_mut(&id)
                    && t.estado == EstadoTransf::Transferindo
                {
                    t.feito = pos;
                    t.velocidade = velocidade;
                    self.emitir_envio(id);
                }
            }
            Interno::DownloadComecou { .. } | Interno::DownloadProgresso { .. } | Interno::DownloadFim { .. } => {
                self.interno_download(i);
            }
            Interno::EnvioFim { id, resultado } => {
                self.tarefas.remove(&id);
                let Some(t) = self.envios.itens.get(&id) else { return };
                if !t.estado.ativa() {
                    return;
                }
                let (usuario, caminho, tamanho) = (t.usuario.clone(), t.caminho.clone(), t.tamanho);
                match resultado {
                    Ok(()) => {
                        let enviados = self
                            .inicio_envio
                            .get(&id)
                            .map_or(tamanho, |(_, o)| tamanho.saturating_sub(*o));
                        if let Some((ini, offset)) = self.inicio_envio.get(&id) {
                            let s = ini.elapsed().as_secs_f64();
                            let enviados = tamanho.saturating_sub(*offset);
                            if let Some(t) = self.envios.itens.get_mut(&id) {
                                t.segundos += s as u64;
                            }
                            if s > 0.0 && enviados > 0 && self.logado() {
                                let media = (enviados as f64 / s).min(f64::from(u32::MAX)) as u32;
                                self.rede().servidor(envio::SendUploadSpeed { velocidade: media });
                            }
                        }
                        if let Some(t) = self.envios.itens.get_mut(&id) {
                            t.feito = tamanho;
                        }
                        self.emitir(Evento::Registro(format!("Envio terminado: {caminho} para {usuario}")));
                        self.encerrar_envio(id, EstadoTransf::Concluida);
                        self.contar_transferencia(true, enviados, &usuario, &caminho);
                        if self.config.transferencias.limpar_envios {
                            self.envios.remover(id);
                            self.emitir(Evento::EnvioRemovido(id));
                        }
                    }
                    Err(f) => {
                        if matches!(f, Falha::ConexaoFechada | Falha::ErroLocal(_)) && self.logado() {
                            self.rede().par(&usuario, pares::UploadFailed { caminho });
                        }
                        self.encerrar_envio(id, EstadoTransf::Falhou(f));
                    }
                }
                self.verificar_fila();
            }
        }
    }

    // ---------- envios ----------

    fn vagas_totais(&self) -> u32 {
        let t = &self.config.transferencias;
        if !t.vagas_por_banda {
            return t.vagas.max(1);
        }
        let ativos = self.envios.ativos() as u32;
        if self.aceita_envio() { ativos + 1 } else { ativos.max(1) }
    }

    /// Cabe mais um envio agora (vagas ou banda).
    pub(super) fn aceita_envio(&self) -> bool {
        if self.escaneando {
            return false;
        }
        let t = &self.config.transferencias;
        if t.vagas_por_banda {
            let limite = u64::from(t.banda_envio) * 1024;
            limite == 0 || self.envios.velocidade_total() < limite
        } else {
            self.envios.ativos() < t.vagas.max(1) as usize
        }
    }

    pub(super) fn atualizar_limite(&self) {
        let t = &self.config.transferencias;
        let kib = match t.limite_envio {
            QualLimite::Sem => 0,
            QualLimite::Principal => t.envio_kib,
            QualLimite::Alternativo => t.envio_alt_kib,
        };
        let ativos = self
            .envios
            .itens
            .values()
            .filter(|x| x.estado == EstadoTransf::Transferindo)
            .count();
        self.limite_envio.definir(transferencia::limite_por_transferencia(
            kib,
            ativos,
            t.limite_por_transferencia,
        ));
    }

    pub(super) fn emitir_envio(&self, id: IdTransf) {
        if let Some(t) = self.envios.itens.get(&id) {
            if !matches!(t.estado, EstadoTransf::Transferindo) {
                self.marcar_sujo();
            }
            self.emitir(Evento::Envio(t.clone()));
        }
    }

    /// Alguém pediu um arquivo (QueueUpload, ou TransferRequest antigo com `token`).
    fn pedido_de_envio(&mut self, usuario: &str, ip: Ipv4Addr, caminho: &str, token: Option<u32>) {
        let recusar = |s: &Self, motivo: String| match token {
            Some(token) => s.rede().par(usuario, TransferResponse::Recusada { token, motivo }),
            None => s.rede().par(
                usuario,
                pares::UploadDenied {
                    caminho: caminho.to_owned(),
                    motivo,
                },
            ),
        };
        let perm = self.permissao(usuario, Some(ip));
        if let Permissao::Banido(m) = &perm {
            let motivo = match m {
                Some(m) => format!("{} ({m})", recusa::BANIDO),
                None => recusa::BANIDO.to_owned(),
            };
            recusar(self, motivo);
            return;
        }
        // pediu de novo um arquivo que já está mandando dados: quem baixa perdeu esse envio (fechou o app, caiu a
        // conexão) e o lado de cá ainda não percebeu. O envio velho sai e o pedido entra na fila de novo; sem
        // isso o pedido novo era ignorado e, quando o velho caía, ninguém recomeçava (achado no ensaio R9).
        // Ainda no aperto de mão (`Pedindo`) não: o pedido repetido pode ter cruzado com o nosso no caminho, e
        // um `Pedindo` velho expira sozinho e volta para a fila.
        if let Some(id) = self.envios.achar(usuario, caminho)
            && self
                .envios
                .itens
                .get(&id)
                .is_some_and(|t| t.estado == EstadoTransf::Transferindo)
        {
            self.encerrar_envio(id, EstadoTransf::Falhou(Falha::ConexaoFechada));
        }
        if self.envios.pendente(usuario, caminho) {
            if let Some(id) = self.envios.achar(usuario, caminho)
                && self
                    .envios
                    .itens
                    .get(&id)
                    .is_some_and(|t| t.estado == EstadoTransf::Pedindo)
            {
                self.repedidos.insert(id);
            }
            // já está na fila: o QueueUpload repetido não recebe nada; o pedido antigo ouve "Queued"
            if token.is_some() {
                recusar(self, recusa::NA_FILA.to_owned());
            }
            return;
        }
        let t = &self.config.transferencias;
        let amigo = matches!(perm, Permissao::Amigo | Permissao::Confiavel);
        let permitido = match t.quem_baixa {
            QuemBaixa::Todos => true,
            QuemBaixa::Ninguem => false,
            QuemBaixa::Amigos => amigo,
            QuemBaixa::Confiaveis => perm == Permissao::Confiavel,
        };
        if !(t.amigos_sem_limite && amigo) {
            let (n, bytes) = self.envios.fila_do(usuario);
            if t.fila_arquivos >= 1 && n >= t.fila_arquivos as usize {
                recusar(self, recusa::ARQUIVOS_DEMAIS.to_owned());
                return;
            }
            let limite = u64::from(t.fila_mb) * 1024 * 1024;
            if limite >= 1 && bytes >= limite {
                recusar(self, recusa::MEGABYTES_DEMAIS.to_owned());
                return;
            }
        }
        let Some(e) = self.indice.arquivo(caminho, &perm).filter(|_| permitido) else {
            recusar(self, recusa::NAO_COMPARTILHADO.to_owned());
            return;
        };
        let (local, tamanho) = (e.real.clone(), e.tamanho);
        let prioridade = self.prioridade(usuario);
        let id = self.envios.enfileirar(usuario, caminho, local, tamanho, prioridade);
        self.emitir_envio(id);
        if let Some(token) = token {
            self.rede().par(
                usuario,
                TransferResponse::Recusada {
                    token,
                    motivo: recusa::NA_FILA.to_owned(),
                },
            );
        }
        self.verificar_fila();
    }

    fn lugar_na_fila(&mut self, usuario: &str, caminho: String) {
        let Some(id) = self.envios.achar(usuario, &caminho) else {
            return;
        };
        let Some(lugar) = self.envios.lugar(id, self.config.transferencias.fila_em_ordem) else {
            return;
        };
        self.rede().par(usuario, pares::PlaceInQueueResponse { caminho, lugar });
        if let Some(t) = self.envios.itens.get_mut(&id)
            && let EstadoTransf::NaFila { lugar: l, .. } = &mut t.estado
        {
            *l = Some(lugar);
            self.emitir_envio(id);
        }
    }

    /// Começa os envios que couberem.
    pub(super) fn verificar_fila(&mut self) {
        if !self.logado() {
            return;
        }
        let em_ordem = self.config.transferencias.fila_em_ordem;
        while self.aceita_envio() {
            let Some(id) = self.envios.candidato(em_ordem) else {
                return;
            };
            let t = &self.envios.itens[&id];
            let (usuario, caminho) = (t.usuario.clone(), t.caminho.clone());
            let perm = self.permissao(&usuario, None);
            let Some(e) = self.indice.arquivo(&caminho, &perm) else {
                self.rede().par(
                    &usuario,
                    pares::UploadDenied {
                        caminho,
                        motivo: recusa::NAO_COMPARTILHADO.to_owned(),
                    },
                );
                let f = Falha::Recusada(recusa::NAO_COMPARTILHADO.into());
                self.encerrar_envio(id, EstadoTransf::Falhou(f));
                continue;
            };
            let local = e.real.clone();
            let tamanho = match std::fs::metadata(&local) {
                Ok(m) if m.is_file() => m.len(),
                Ok(_) | Err(_) => {
                    self.rede().par(
                        &usuario,
                        pares::UploadDenied {
                            caminho,
                            motivo: recusa::ERRO_DE_LEITURA.to_owned(),
                        },
                    );
                    let f = Falha::ErroLocal("arquivo inacessível".into());
                    self.encerrar_envio(id, EstadoTransf::Falhou(f));
                    continue;
                }
            };
            let token = self.token();
            if let Some(t) = self.envios.itens.get_mut(&id) {
                t.local = local;
                t.tamanho = tamanho;
            }
            self.envios.ativar(id, token);
            self.prazos.insert(id, Instant::now() + PRAZO_ENVIO);
            self.rede().par(
                &usuario,
                pares::TransferRequest {
                    direcao: direcao::ENVIAR,
                    token,
                    caminho,
                    tamanho: Some(tamanho),
                },
            );
            self.emitir_envio(id);
        }
    }

    fn resposta_de_envio(&mut self, usuario: &str, r: TransferResponse) {
        let Some(id) = self.envios.por_token(usuario, r.token()) else {
            debug!("resposta de transferência desconhecida");
            return;
        };
        if self.tarefas.contains_key(&id) {
            return;
        }
        match r {
            TransferResponse::Aceita { token, .. } => {
                let t = &self.envios.itens[&id];
                let (local, tamanho) = (t.local.clone(), t.tamanho);
                let (tx, rx) = oneshot::channel();
                self.rede().enviar(Comando::AbrirArquivo {
                    usuario: usuario.to_owned(),
                    token,
                    resposta: tx,
                });
                let interno = self.interno.clone();
                // o limite já vale desde o primeiro byte (o "EnvioComecou" chega depois que a tarefa
                // começa a mandar; até lá o limite era 0, sem freio)
                self.atualizar_limite();
                let limite = self.limite_envio.clone();
                let h = tokio::spawn(async move {
                    let resultado = match rx.await {
                        Ok(Ok(saida)) => {
                            let _ = interno.send(Interno::EnvioComecou {
                                id,
                                offset: saida.offset,
                            });
                            let prog = interno.clone();
                            transferencia::enviar_arquivo(
                                saida.conexao,
                                local,
                                saida.offset,
                                tamanho,
                                limite,
                                move |pos, velocidade| {
                                    let _ = prog.send(Interno::EnvioProgresso { id, pos, velocidade });
                                },
                            )
                            .await
                        }
                        Ok(Err(_)) | Err(_) => Err(Falha::TempoEsgotado),
                    };
                    let _ = interno.send(Interno::EnvioFim { id, resultado });
                });
                self.tarefas.insert(id, h.abort_handle());
            }
            TransferResponse::Recusada { motivo, .. } => {
                let estado = if motivo == recusa::COMPLETA {
                    EstadoTransf::Concluida
                } else if motivo == recusa::CANCELADA {
                    EstadoTransf::Falhou(Falha::Cancelada)
                } else {
                    EstadoTransf::Falhou(Falha::Recusada(motivo))
                };
                self.encerrar_envio(id, estado);
                self.verificar_fila();
            }
        }
    }

    pub(super) fn encerrar_envio(&mut self, id: IdTransf, estado: EstadoTransf) {
        self.prazos.remove(&id);
        if estado != EstadoTransf::Falhou(Falha::TempoEsgotado) {
            self.repedidos.remove(&id);
        }
        self.inicio_envio.remove(&id);
        if let Some(h) = self.tarefas.remove(&id) {
            h.abort();
        }
        self.envios.encerrar(id, estado);
        self.emitir_envio(id);
        self.atualizar_limite();
    }

    /// Cancela (e, com `remover`, tira da lista). Quem estava na fila recebe "Cancelled".
    pub(super) fn cancelar_envio(&mut self, id: IdTransf, remover: bool) {
        let Some(t) = self.envios.itens.get(&id) else { return };
        let (usuario, caminho, na_fila, ativa) = (
            t.usuario.clone(),
            t.caminho.clone(),
            t.estado.na_fila(),
            t.estado.ativa(),
        );
        if na_fila && self.logado() {
            self.rede().par(
                &usuario,
                pares::UploadDenied {
                    caminho,
                    motivo: recusa::CANCELADA.to_owned(),
                },
            );
        }
        if na_fila || ativa {
            self.encerrar_envio(id, EstadoTransf::Falhou(Falha::Cancelada));
        }
        if remover {
            self.envios.remover(id);
            self.emitir(Evento::EnvioRemovido(id));
        }
    }

    pub(super) fn repetir_envio(&mut self, id: IdTransf) {
        let Some(t) = self.envios.itens.get(&id) else { return };
        if t.estado.ativa() || t.estado.na_fila() || t.estado == EstadoTransf::Concluida {
            return;
        }
        let (u, c, l, s) = (t.usuario.clone(), t.caminho.clone(), t.local.clone(), t.tamanho);
        let p = self.prioridade(&u);
        self.envios.enfileirar(&u, &c, l, s, p);
        self.emitir_envio(id);
    }

    /// Banido: tudo do usuário sai da lista, e quem estava na fila ouve o motivo.
    pub(super) fn recusar_tudo_de(&mut self, usuario: &str) {
        let t = &self.config.transferencias;
        let motivo = if t.usar_motivo_banido && !t.motivo_banido.trim().is_empty() {
            format!("{} ({})", recusa::BANIDO, t.motivo_banido.trim())
        } else {
            recusa::BANIDO.to_owned()
        };
        let ids: Vec<IdTransf> = self
            .envios
            .itens
            .values()
            .filter(|x| x.usuario == usuario && !x.estado.terminada())
            .map(|x| x.id)
            .collect();
        for id in ids {
            let t = &self.envios.itens[&id];
            if t.estado.na_fila() && self.logado() {
                self.rede().par(
                    usuario,
                    pares::UploadDenied {
                        caminho: t.caminho.clone(),
                        motivo: motivo.clone(),
                    },
                );
            }
            self.encerrar_envio(id, EstadoTransf::Falhou(Falha::Recusada(motivo.clone())));
            self.envios.remover(id);
            self.emitir(Evento::EnvioRemovido(id));
        }
        self.verificar_fila();
    }

    // ---------- buscas dos outros ----------

    /// Alguém buscou (rede distribuída, servidor ou direto): responde com o que casar.
    pub(super) fn pedido_de_busca(&mut self, usuario: &str, token: u32, termo: &str) {
        let b = &self.config.busca;
        if !b.responder || termo.is_empty() {
            return;
        }
        if usuario == self.nosso && !self.proprios.remove(&token) {
            return;
        }
        let max = b.max_resultados as usize;
        if max == 0 || termo.chars().count() < b.min_caracteres as usize {
            return;
        }
        if self.ignorado(usuario, None) {
            return;
        }
        let perm = self.permissao(usuario, None);
        if matches!(perm, Permissao::Banido(_)) || self.indice.vazio() {
            return;
        }
        let (arquivos, privados) = self
            .indice
            .responder(termo, max, &perm, self.revelar(), &self.frases_excluidas);
        if arquivos.is_empty() && privados.is_empty() {
            return;
        }
        debug!("respondendo busca com {} resultados", arquivos.len() + privados.len());
        let r = FileSearchResponse {
            usuario: self.nosso.clone(),
            token,
            arquivos,
            vaga_livre: self.aceita_envio(),
            velocidade: self.velocidade_envio,
            fila: self.envios.tamanho_para(self.prioridade(usuario)),
            privados,
        };
        self.rede().par(usuario, r);
    }
}
