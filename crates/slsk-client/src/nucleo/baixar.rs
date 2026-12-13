//! A parte do núcleo que baixa: fila de downloads, pedido ao outro lado, conexão F, retomada,
//! destino, comando ao terminar, pasta inteira, estado dos usuários e a lista gravada em disco.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use slsk_net::ArquivoEntrada;
use slsk_net::proto::pares::{self, FolderContentsResponse, Par, TransferResponse};
use slsk_net::proto::servidor::envio;
use slsk_net::proto::tipos::{direcao, recusa, status};
use tracing::{debug, info, warn};

use super::{ArquivoConhecido, Evento, Interno, Nucleo, PastaPedida};
use crate::config::Limite as QualLimite;
use crate::download::{self, Gravado, Lista};
use crate::transferencia::{self, EstadoTransf, Falha, IdTransf};

/// Prazo para a resposta de um pedido de conteúdo de pasta (tenta duas vezes).
const PRAZO_PASTA: Duration = Duration::from_secs(5);
/// Prazo entre aceitar o pedido de envio do outro lado e a conexão F chegar.
const PRAZO_DOWNLOAD: Duration = Duration::from_secs(45);

impl Nucleo {
    fn pasta_padrao(&self, usuario: &str) -> PathBuf {
        let t = &self.config.transferencias;
        if t.subpasta_por_usuario {
            t.pasta_downloads.join(download::limpar_nome(usuario))
        } else {
            t.pasta_downloads.clone()
        }
    }

    pub(super) fn emitir_download(&self, id: IdTransf) {
        if let Some(t) = self.downloads.itens.get(&id) {
            self.emitir(Evento::Download(t.clone()));
        }
    }

    pub(super) fn atualizar_filtro_download(&mut self) {
        let t = &self.config.transferencias;
        self.filtro_download = if t.filtros_download_ligados {
            let (r, invalidos) = download::filtros(&t.filtros_download);
            if invalidos > 0 {
                self.emitir(Evento::Registro(format!(
                    "{invalidos} filtro(s) de download com expressão inválida"
                )));
            }
            r
        } else {
            None
        };
    }

    pub(super) fn atualizar_limite_download(&self) {
        let t = &self.config.transferencias;
        let kib = match t.limite_download {
            QualLimite::Sem => 0,
            QualLimite::Principal => t.download_kib,
            QualLimite::Alternativo => t.download_alt_kib,
        };
        self.limite_download.definir(transferencia::limite_por_transferencia(
            kib,
            self.downloads.ativos(),
            false,
        ));
    }

    pub(super) fn vigiar(&mut self, usuario: &str) {
        if self.logado() && self.vigiados.insert(usuario.to_owned()) {
            self.rede().servidor(envio::WatchUser {
                usuario: usuario.to_owned(),
            });
        }
    }

    // ---------- pedidos da interface ----------

    /// Põe um arquivo na lista e pede ao outro lado. `pasta`: destino (vazio: o padrão).
    pub(super) fn baixar(
        &mut self,
        usuario: &str,
        caminho: &str,
        tamanho: u64,
        atributos: Vec<(u32, u32)>,
        pasta: Option<PathBuf>,
    ) -> Option<IdTransf> {
        if usuario.is_empty() || caminho.is_empty() {
            return None;
        }
        let pasta = pasta
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| self.pasta_padrao(usuario));
        if let Some(id) = self.downloads.achar(usuario, caminho) {
            let t = &self.downloads.itens[&id];
            if t.estado == EstadoTransf::Concluida && t.local != pasta {
                self.downloads.itens.remove(&id);
                self.emitir(Evento::DownloadRemovido(id));
            } else {
                return Some(id);
            }
        }
        let id = self.downloads.adicionar(usuario, caminho, pasta, tamanho, atributos);
        self.enfileirar_download(id, false);
        self.emitir_download(id);
        self.marcar_sujo();
        Some(id)
    }

    /// Pede o conteúdo de uma pasta para baixá-la inteira.
    pub(super) fn baixar_pasta(
        &mut self,
        usuario: &str,
        pasta: &str,
        destino: Option<PathBuf>,
        conhecidos: Vec<ArquivoConhecido>,
    ) {
        if !self.logado() {
            self.emitir(Evento::PastaFalhou {
                usuario: usuario.to_owned(),
                pasta: pasta.to_owned(),
                motivo: "sem conexão com o Soulseek".into(),
            });
            return;
        }
        // os que já se conhece vão para a fila agora, no mesmo lugar em que a resposta os poria
        let base = destino.clone().unwrap_or_else(|| self.pasta_padrao(usuario));
        let mut adiantados = 0;
        for (caminho, tamanho, atributos) in conhecidos {
            let Some((dir, _)) = caminho.rsplit_once('\\') else {
                continue;
            };
            let alvo = download::pasta_destino(&base, dir, pasta);
            if self.baixar(usuario, &caminho, tamanho, atributos, Some(alvo)).is_some() {
                adiantados += 1;
            }
        }
        let token = self.token();
        self.pastas_pedidas.insert(
            (usuario.to_owned(), pasta.to_owned()),
            PastaPedida {
                token,
                prazo: Instant::now() + PRAZO_PASTA,
                tentou: false,
                destino,
                adiantados,
            },
        );
        self.rede().par(
            usuario,
            pares::FolderContentsRequest {
                token,
                pasta: pasta.to_owned(),
            },
        );
    }

    /// Volta para a fila (do jeito do Nicotine+: filtro, já baixado, incompleto completo, usuário fora).
    pub(super) fn enfileirar_download(&mut self, id: IdTransf, ignorar_filtro: bool) -> bool {
        let Some(t) = self.downloads.itens.get(&id) else {
            return false;
        };
        let (usuario, caminho, tamanho, pasta) = (t.usuario.clone(), t.caminho.clone(), t.tamanho, t.local.clone());
        if !ignorar_filtro
            && let Some(f) = &self.filtro_download
            && f.is_match(&caminho)
        {
            self.encerrar_download(id, EstadoTransf::Falhou(Falha::Filtrada));
            return false;
        }
        let (final_, existe) = download::destino(&pasta, &caminho, tamanho);
        if existe && tamanho > 0 {
            if let Some(t) = self.downloads.itens.get_mut(&id) {
                t.arquivo = Some(final_);
                t.feito = tamanho;
            }
            self.encerrar_download(id, EstadoTransf::Concluida);
            return false;
        }
        let inc = download::incompleto(&self.config.transferencias.pasta_incompletos, &usuario, &caminho);
        if tamanho > 0 && std::fs::metadata(&inc).is_ok_and(|m| m.len() >= tamanho) {
            self.finalizar_download(id, &inc);
            return false;
        }
        if self.fora.contains(&usuario) {
            self.encerrar_download(id, EstadoTransf::Falhou(Falha::UsuarioSaiu));
            return false;
        }
        if let Some(t) = self.downloads.itens.get_mut(&id) {
            Lista::enfileirado(t);
            if let Ok(m) = std::fs::metadata(&inc) {
                t.feito = m.len();
            }
        }
        if self.logado() {
            self.vigiar(&usuario);
            self.rede().par(&usuario, pares::QueueUpload { caminho });
        }
        self.marcar_sujo();
        true
    }

    pub(super) fn pausar_downloads(&mut self, ids: Vec<IdTransf>) {
        for id in ids {
            let Some(t) = self.downloads.itens.get(&id) else {
                continue;
            };
            if matches!(t.estado, EstadoTransf::Pausada | EstadoTransf::Concluida) {
                continue;
            }
            self.encerrar_download(id, EstadoTransf::Pausada);
        }
    }

    pub(super) fn retomar_downloads(&mut self, ids: Vec<IdTransf>) {
        let um = ids.len() == 1;
        for id in ids {
            let Some(t) = self.downloads.itens.get(&id) else {
                continue;
            };
            if t.estado.ativa() || t.estado == EstadoTransf::Concluida {
                continue;
            }
            // um filtrado retomado sozinho passa pelo filtro (o usuário quer este)
            let ignorar = um && t.estado == EstadoTransf::Falhou(Falha::Filtrada);
            self.retentados.remove(&id);
            self.enfileirar_download(id, ignorar);
            self.emitir_download(id);
        }
    }

    pub(super) fn limpar_downloads(&mut self, ids: Vec<IdTransf>) {
        for id in ids {
            if let Some(h) = self.tarefas_dl.remove(&id) {
                h.abort();
            }
            self.prazos_dl.remove(&id);
            if self.downloads.itens.remove(&id).is_some() {
                self.emitir(Evento::DownloadRemovido(id));
            }
        }
        self.atualizar_limite_download();
        self.marcar_sujo();
    }

    // ---------- mensagens dos pares ----------

    /// O outro lado quer nos mandar um arquivo (o que pedimos, ou um envio espontâneo).
    pub(super) fn pedido_de_download(&mut self, usuario: &str, r: pares::TransferRequest) {
        let token = r.token;
        let tamanho = r.tamanho.unwrap_or(0);
        let pendente = self.downloads.achar(usuario, &r.caminho).filter(|id| {
            let e = &self.downloads.itens[id].estado;
            e.na_fila() || matches!(e, EstadoTransf::Falhou(_))
        });
        if let Some(id) = pendente {
            if let Some(t) = self.downloads.itens.get_mut(&id) {
                if tamanho > 0 {
                    if t.tamanho != tamanho {
                        self.tamanho_mudou.insert(id);
                    }
                    t.tamanho = tamanho;
                }
                t.estado = EstadoTransf::Pedindo;
                t.token = Some(token);
            }
            self.prazos_dl.insert(id, Instant::now() + PRAZO_DOWNLOAD);
            self.rede()
                .par(usuario, TransferResponse::Aceita { token, tamanho: None });
            self.emitir_download(id);
            return;
        }
        let mut motivo = recusa::CANCELADA;
        if let Some(id) = self.downloads.achar(usuario, &r.caminho) {
            if self.downloads.itens[&id].estado == EstadoTransf::Concluida {
                motivo = recusa::COMPLETA;
            }
        } else if self.pode_receber(usuario) {
            let recebidos = self.config.transferencias.pasta_recebidos.clone();
            let pasta_virtual = r.caminho.rsplit_once('\\').map_or("", |(p, _)| p);
            let nome_pasta = pasta_virtual.rsplit('\\').next().unwrap_or("");
            let mut pasta = recebidos.join(download::limpar_nome(usuario));
            if !nome_pasta.is_empty() {
                pasta.push(download::limpar_nome(nome_pasta));
            }
            let (_, existe) = download::destino(&pasta, &r.caminho, tamanho);
            if existe {
                motivo = recusa::COMPLETA;
            } else {
                let id = self
                    .downloads
                    .adicionar(usuario, &r.caminho, pasta, tamanho, Vec::new());
                if let Some(t) = self.downloads.itens.get_mut(&id) {
                    t.estado = EstadoTransf::Pedindo;
                    t.token = Some(token);
                }
                self.prazos_dl.insert(id, Instant::now() + PRAZO_DOWNLOAD);
                self.emitir(Evento::Registro(format!(
                    "{usuario} está mandando um arquivo: {}",
                    r.caminho
                )));
                self.rede()
                    .par(usuario, TransferResponse::Aceita { token, tamanho: None });
                self.emitir_download(id);
                self.marcar_sujo();
                return;
            }
        }
        self.rede().par(
            usuario,
            TransferResponse::Recusada {
                token,
                motivo: motivo.to_owned(),
            },
        );
    }

    /// Quem pode nos mandar arquivos sem pedirmos (as regras do Nicotine+: "todos" nunca vale).
    fn pode_receber(&self, usuario: &str) -> bool {
        use slsk_net::proto::tipos::permissao_upload as p;
        let t = &self.config.transferencias;
        if !t.envio_remoto || t.quem_envia == p::TODOS || usuario == self.nosso {
            return false;
        }
        let amigo = self.config.amigos.iter().find(|a| a.nome == usuario);
        match t.quem_envia {
            p::LISTA => amigo.is_some(),
            p::PERMITIDOS => amigo.is_some_and(|a| a.confiavel),
            _ => false,
        }
    }

    /// A conexão F de quem vai nos mandar chegou.
    pub(super) fn arquivo_chegou(&mut self, a: ArquivoEntrada) {
        let Some(id) = self.downloads.por_token(&a.usuario, a.token) else {
            debug!("conexão de arquivo com token desconhecido; fechada");
            return;
        };
        if self.tarefas_dl.contains_key(&id) {
            return;
        }
        self.prazos_dl.remove(&id);
        let t = &self.downloads.itens[&id];
        let inc = download::incompleto(&self.config.transferencias.pasta_incompletos, &t.usuario, &t.caminho);
        let tamanho = t.tamanho;
        let truncar = self.tamanho_mudou.remove(&id);
        let interno = self.interno.clone();
        let limite = self.limite_download.clone();
        let comecou = interno.clone();
        let prog = interno.clone();
        let h = tokio::spawn(async move {
            let resultado = transferencia::receber_arquivo(
                a.conexao,
                inc,
                tamanho,
                truncar,
                limite,
                move |offset| {
                    let _ = comecou.send(Interno::DownloadComecou { id, offset });
                },
                move |pos, velocidade| {
                    let _ = prog.send(Interno::DownloadProgresso { id, pos, velocidade });
                },
            )
            .await;
            let _ = interno.send(Interno::DownloadFim { id, resultado });
        });
        self.tarefas_dl.insert(id, h.abort_handle());
    }

    pub(super) fn upload_negado(&mut self, usuario: &str, d: pares::UploadDenied) {
        let Some(id) = self
            .downloads
            .achar(usuario, &d.caminho)
            .filter(|id| self.downloads.itens[id].estado.na_fila())
        else {
            return;
        };
        let mut motivo = d.motivo;
        if motivo == recusa::ARQUIVOS_DEMAIS
            || motivo == recusa::MEGABYTES_DEMAIS
            || motivo.starts_with("User limit of")
        {
            // a fila do outro lado encheu: tenta de novo quando algo dele terminar
            let na_fila = self.downloads.na_fila().filter(|t| t.usuario == usuario).count();
            self.limites_usuario
                .insert(usuario.to_owned(), na_fila.saturating_sub(1).max(5));
            motivo = recusa::NA_FILA.to_owned();
        }
        self.encerrar_download(id, EstadoTransf::Falhou(Falha::Recusada(motivo)));
    }

    pub(super) fn upload_falhou(&mut self, usuario: &str, caminho: &str) {
        let Some(id) = self.downloads.achar(usuario, caminho) else {
            return;
        };
        let e = &self.downloads.itens[&id].estado;
        if !(e.na_fila() || e.ativa() || matches!(e, EstadoTransf::Falhou(_))) {
            return;
        }
        if matches!(e, EstadoTransf::Falhou(Falha::PastaDestino(_) | Falha::ErroLocal(_))) {
            return;
        }
        self.encerrar_download(id, EstadoTransf::Falhou(Falha::ConexaoFechada));
        // a primeira falha ganha uma nova tentativa na hora
        if self.retentados.insert(id) {
            self.enfileirar_download(id, false);
            self.emitir_download(id);
        }
    }

    pub(super) fn lugar_recebido(&mut self, usuario: &str, p: pares::PlaceInQueueResponse) {
        let Some(id) = self.downloads.achar(usuario, &p.caminho) else {
            return;
        };
        if let Some(t) = self.downloads.itens.get_mut(&id)
            && let EstadoTransf::NaFila { lugar, .. } = &mut t.estado
        {
            *lugar = Some(p.lugar);
            self.emitir_download(id);
        }
    }

    pub(super) fn pasta_recebida(&mut self, usuario: &str, r: FolderContentsResponse) {
        let Some(pedida) = self.pastas_pedidas.remove(&(usuario.to_owned(), r.pasta.clone())) else {
            return;
        };
        let arquivos: usize = r.pastas.iter().map(|p| p.arquivos.len()).sum();
        if arquivos == 0 && pedida.adiantados == 0 {
            self.emitir(Evento::PastaFalhou {
                usuario: usuario.to_owned(),
                pasta: r.pasta,
                motivo: "pasta vazia ou não compartilhada".into(),
            });
            return;
        }
        let base = pedida.destino.unwrap_or_else(|| self.pasta_padrao(usuario));
        for p in &r.pastas {
            let destino = download::pasta_destino(&base, &p.caminho, &r.pasta);
            let mut lista: Vec<_> = p.arquivos.iter().collect();
            lista.sort_by(|a, b| a.caminho.cmp(&b.caminho));
            for a in lista {
                let caminho = format!("{}\\{}", p.caminho, a.caminho);
                self.baixar(usuario, &caminho, a.tamanho, a.atributos.clone(), Some(destino.clone()));
            }
        }
        self.emitir(Evento::PastaRecebida {
            usuario: usuario.to_owned(),
            pasta: r.pasta,
            arquivos,
        });
    }

    /// Mensagens que não chegaram ao par (sem conexão).
    pub(super) fn falha_par_download(&mut self, usuario: &str, mensagens: &[Par], desconectado: bool) {
        for m in mensagens {
            match m {
                Par::QueueUpload(pares::QueueUpload { caminho })
                | Par::PlaceInQueueRequest(pares::PlaceInQueueRequest { caminho }) => {
                    if let Some(id) = self
                        .downloads
                        .achar(usuario, caminho)
                        .filter(|id| self.downloads.itens[id].estado.na_fila())
                    {
                        let f = if desconectado {
                            Falha::UsuarioSaiu
                        } else {
                            Falha::TempoEsgotado
                        };
                        self.encerrar_download(id, EstadoTransf::Falhou(f));
                    }
                }
                Par::FolderContentsRequest(p) => {
                    let chave = (usuario.to_owned(), p.pasta.clone());
                    if self.pastas_pedidas.contains_key(&chave) {
                        self.pasta_sem_resposta(chave, desconectado);
                    }
                }
                _ => {}
            }
        }
    }

    fn pasta_sem_resposta(&mut self, chave: (String, String), desconectado: bool) {
        let Some(mut p) = self.pastas_pedidas.remove(&chave) else {
            return;
        };
        if p.tentou || desconectado {
            if p.adiantados > 0 {
                // a pasta não veio, mas os arquivos da busca já estão na fila: não é falha
                return;
            }
            self.emitir(Evento::PastaFalhou {
                usuario: chave.0,
                pasta: chave.1,
                motivo: if desconectado {
                    "usuário fora".into()
                } else {
                    "sem resposta".into()
                },
            });
            return;
        }
        p.tentou = true;
        p.token = self.token();
        p.prazo = Instant::now() + PRAZO_PASTA;
        self.rede().par(
            &chave.0,
            pares::FolderContentsRequest {
                token: p.token,
                pasta: chave.1.clone(),
            },
        );
        self.pastas_pedidas.insert(chave, p);
    }

    // ---------- estado dos usuários ----------

    /// Status de um usuário vigiado: fora derruba os pendentes; de volta, tenta os que falharam.
    pub(super) fn status_de(&mut self, usuario: &str, st: u32) {
        let tem_algo = self.downloads.itens.values().any(|t| t.usuario == usuario)
            || self.envios.itens.values().any(|t| t.usuario == usuario);
        if !tem_algo {
            return;
        }
        if st == status::DESCONECTADO {
            self.online.remove(usuario);
            self.fora.insert(usuario.to_owned());
            let ids: Vec<IdTransf> = self
                .downloads
                .itens
                .values()
                .filter(|t| {
                    t.usuario == usuario
                        && (t.estado.na_fila()
                            || t.estado == EstadoTransf::Pedindo
                            || matches!(&t.estado, EstadoTransf::Falhou(f) if !matches!(f, Falha::PastaDestino(_))))
                })
                .map(|t| t.id)
                .collect();
            for id in ids {
                self.encerrar_download(id, EstadoTransf::Falhou(Falha::UsuarioSaiu));
            }
            let envios: Vec<IdTransf> = self
                .envios
                .itens
                .values()
                .filter(|t| t.usuario == usuario && (t.estado == EstadoTransf::Pedindo || t.estado.na_fila()))
                .map(|t| t.id)
                .collect();
            for id in envios {
                self.encerrar_envio(id, EstadoTransf::Falhou(Falha::UsuarioSaiu));
            }
            self.verificar_fila();
            return;
        }
        self.fora.remove(usuario);
        if !self.online.insert(usuario.to_owned()) {
            return;
        }
        let ids: Vec<IdTransf> = self
            .downloads
            .itens
            .values()
            .filter(|t| t.usuario == usuario && matches!(t.estado, EstadoTransf::Falhou(_)))
            .filter(|t| !matches!(t.estado, EstadoTransf::Falhou(Falha::Filtrada)))
            .map(|t| t.id)
            .collect();
        for id in ids {
            self.enfileirar_download(id, false);
            self.emitir_download(id);
        }
    }

    /// Ao entrar: vigia quem tem downloads pendentes e repete os pedidos da fila.
    pub(super) fn downloads_ao_entrar(&mut self) {
        self.atualizar_limite_download();
        let mut usuarios: Vec<String> = self
            .downloads
            .itens
            .values()
            .filter(|t| t.estado.na_fila() || matches!(t.estado, EstadoTransf::Falhou(_)))
            .map(|t| t.usuario.clone())
            .collect();
        usuarios.sort();
        usuarios.dedup();
        for u in usuarios {
            self.vigiar(&u);
        }
        let fila: Vec<(String, String)> = self
            .downloads
            .na_fila()
            .map(|t| (t.usuario.clone(), t.caminho.clone()))
            .collect();
        for (u, c) in fila {
            self.rede().par(&u, pares::QueueUpload { caminho: c });
        }
    }

    /// Caiu a conexão com o servidor: tudo que estava em andamento para (como o Nicotine+).
    pub(super) fn downloads_ao_sair(&mut self) {
        let ids: Vec<IdTransf> = self
            .downloads
            .itens
            .values()
            .filter(|t| t.estado.na_fila() || t.estado.ativa())
            .map(|t| t.id)
            .collect();
        for id in ids {
            self.encerrar_download(id, EstadoTransf::Falhou(Falha::UsuarioSaiu));
        }
        let envios: Vec<IdTransf> = self
            .envios
            .itens
            .values()
            .filter(|t| t.estado.na_fila() || t.estado.ativa())
            .map(|t| t.id)
            .collect();
        for id in envios {
            self.encerrar_envio(id, EstadoTransf::Falhou(Falha::UsuarioSaiu));
        }
        self.vigiados.clear();
        self.online.clear();
        self.fora.clear();
        self.pastas_pedidas.clear();
        self.limites_usuario.clear();
    }

    // ---------- fim ----------

    pub(super) fn encerrar_download(&mut self, id: IdTransf, estado: EstadoTransf) {
        self.prazos_dl.remove(&id);
        if let Some(h) = self.tarefas_dl.remove(&id) {
            h.abort();
        }
        if let Some(t) = self.downloads.itens.get_mut(&id) {
            t.estado = estado;
            t.velocidade = 0;
            t.token = None;
        }
        self.emitir_download(id);
        self.atualizar_limite_download();
        self.marcar_sujo();
    }

    /// Move o incompleto para o destino e roda as ações de arquivo e de pasta terminados.
    fn finalizar_download(&mut self, id: IdTransf, inc: &Path) {
        let Some(t) = self.downloads.itens.get(&id) else { return };
        let (usuario, caminho, pasta, tamanho) = (t.usuario.clone(), t.caminho.clone(), t.local.clone(), t.tamanho);
        let movido = std::fs::create_dir_all(&pasta).and_then(|()| {
            let alvo = download::nome_livre(&pasta, &caminho);
            std::fs::rename(inc, &alvo)
                .or_else(|_| std::fs::copy(inc, &alvo).and_then(|_| std::fs::remove_file(inc)))
                .map(|()| alvo)
        });
        let alvo = match movido {
            Ok(a) => a,
            Err(e) => {
                warn!("não deu para mover o download: {e}");
                self.encerrar_download(id, EstadoTransf::Falhou(Falha::PastaDestino(e.to_string())));
                return;
            }
        };
        if let Some(t) = self.downloads.itens.get_mut(&id) {
            t.arquivo = Some(alvo.clone());
            t.feito = tamanho;
        }
        self.retentados.remove(&id);
        self.encerrar_download(id, EstadoTransf::Concluida);
        info!("download concluído");
        self.emitir(Evento::Registro(format!("Download terminado: {caminho} de {usuario}")));
        self.emitir(Evento::DownloadConcluido {
            id,
            usuario: usuario.clone(),
            caminho: caminho.clone(),
            arquivo: alvo.clone(),
        });
        self.contar_transferencia(false, tamanho, &usuario, &caminho);
        let cmd = self.config.transferencias.ao_terminar.clone();
        if !cmd.trim().is_empty()
            && let Err(e) = download::rodar(&cmd, &alvo.to_string_lossy())
        {
            self.emitir(Evento::Registro(format!("O comando ao terminar falhou: {e}")));
        }
        if pasta != self.pasta_padrao(&usuario) && !self.downloads.pasta_pendente(&usuario, &pasta) {
            self.emitir(Evento::PastaConcluida {
                usuario: usuario.clone(),
                pasta: pasta.clone(),
            });
            let cmd = self.config.transferencias.ao_terminar_pasta.clone();
            if !cmd.trim().is_empty()
                && let Err(e) = download::rodar(&cmd, &pasta.to_string_lossy())
            {
                self.emitir(Evento::Registro(format!("O comando ao terminar a pasta falhou: {e}")));
            }
        }
        // a fila dele andou: os que esbarraram no limite tentam de novo
        if let Some(n) = self.limites_usuario.remove(&usuario) {
            let ids: Vec<IdTransf> = self
                .downloads
                .itens
                .values()
                .filter(|t| {
                    t.usuario == usuario && t.estado == EstadoTransf::Falhou(Falha::Recusada(recusa::NA_FILA.into()))
                })
                .map(|t| t.id)
                .take(n)
                .collect();
            for id in ids {
                self.enfileirar_download(id, false);
                self.emitir_download(id);
            }
        }
        if self.config.transferencias.limpar_downloads {
            self.downloads.itens.remove(&id);
            self.emitir(Evento::DownloadRemovido(id));
        }
    }

    pub(super) fn interno_download(&mut self, i: Interno) {
        match i {
            Interno::DownloadComecou { id, offset } => {
                self.inicio_download.insert(id, Instant::now());
                if let Some(t) = self.downloads.itens.get_mut(&id) {
                    t.feito = offset;
                    if offset < t.tamanho {
                        t.estado = EstadoTransf::Transferindo;
                        let msg = format!("Download começou: {} de {}", t.caminho, t.usuario);
                        self.emitir(Evento::Registro(msg));
                        self.config.estatisticas.downloads_iniciados += 1;
                        self.config_mudou();
                    }
                }
                self.emitir_download(id);
                self.atualizar_limite_download();
            }
            Interno::DownloadProgresso { id, pos, velocidade } => {
                if let Some(t) = self.downloads.itens.get_mut(&id)
                    && t.estado.ativa()
                {
                    t.feito = pos;
                    t.velocidade = velocidade;
                    self.emitir_download(id);
                }
            }
            Interno::DownloadFim { id, resultado } => {
                self.tarefas_dl.remove(&id);
                if let Some(ini) = self.inicio_download.remove(&id)
                    && let Some(t) = self.downloads.itens.get_mut(&id)
                {
                    t.segundos += ini.elapsed().as_secs();
                }
                let Some(t) = self.downloads.itens.get(&id) else { return };
                if !t.estado.ativa() {
                    return;
                }
                let inc = download::incompleto(&self.config.transferencias.pasta_incompletos, &t.usuario, &t.caminho);
                match resultado {
                    Ok(()) => self.finalizar_download(id, &inc),
                    Err(Falha::ConexaoFechada) => {
                        let usuario = t.usuario.clone();
                        let f = if self.fora.contains(&usuario) {
                            Falha::UsuarioSaiu
                        } else {
                            Falha::Cancelada
                        };
                        self.encerrar_download(id, EstadoTransf::Falhou(f));
                    }
                    Err(f) => self.encerrar_download(id, EstadoTransf::Falhou(f)),
                }
            }
            _ => {}
        }
    }

    // ---------- relógio ----------

    pub(super) fn relogio_downloads(&mut self, agora: Instant) {
        let vencidos: Vec<IdTransf> = self
            .prazos_dl
            .iter()
            .filter(|(_, t)| **t <= agora)
            .map(|(i, _)| *i)
            .collect();
        for id in vencidos {
            self.encerrar_download(id, EstadoTransf::Falhou(Falha::TempoEsgotado));
        }
        let pastas: Vec<(String, String)> = self
            .pastas_pedidas
            .iter()
            .filter(|(_, p)| p.prazo <= agora)
            .map(|(k, _)| k.clone())
            .collect();
        for k in pastas {
            self.pasta_sem_resposta(k, false);
        }
        if !self.logado() {
            return;
        }
        // lugar na fila a cada 5 min
        if agora >= self.proximas_posicoes {
            self.proximas_posicoes = agora + Duration::from_secs(300);
            let fila: Vec<(String, String)> = self
                .downloads
                .na_fila()
                .map(|t| (t.usuario.clone(), t.caminho.clone()))
                .collect();
            for (u, c) in fila {
                self.rede().par(&u, pares::PlaceInQueueRequest { caminho: c });
            }
        }
        // falhas de conexão a cada 3 min; de arquivo e pasta a cada 15 min
        let conexao = agora >= self.proxima_retentativa_dl;
        let disco = agora >= self.proxima_retentativa_io;
        if conexao {
            self.proxima_retentativa_dl = agora + Duration::from_secs(180);
        }
        if disco {
            self.proxima_retentativa_io = agora + Duration::from_secs(900);
        }
        if conexao || disco {
            let ids: Vec<IdTransf> = self
                .downloads
                .itens
                .values()
                .filter(|t| match &t.estado {
                    EstadoTransf::Falhou(Falha::TempoEsgotado | Falha::ConexaoFechada) => conexao,
                    EstadoTransf::Falhou(Falha::Recusada(m)) if m == recusa::DESLIGANDO => conexao,
                    EstadoTransf::Falhou(Falha::PastaDestino(_) | Falha::ErroLocal(_)) => disco,
                    EstadoTransf::Falhou(Falha::Recusada(m)) if m == recusa::ERRO_DE_LEITURA => disco,
                    _ => false,
                })
                .map(|t| t.id)
                .collect();
            for id in ids {
                self.enfileirar_download(id, false);
                self.emitir_download(id);
            }
        }
    }

    // ---------- lista em disco ----------

    pub(super) fn marcar_sujo(&self) {
        self.sujo.set(true);
    }

    fn arquivo_lista(&self) -> PathBuf {
        self.pasta.join("transferencias.json")
    }

    pub(super) fn carregar_lista(&mut self) {
        let g = download::ler_lista(&self.arquivo_lista());
        self.downloads.carregar(g.downloads);
        self.envios.carregar(g.envios);
        let inc = &self.config.transferencias.pasta_incompletos;
        let validos: Vec<PathBuf> = self
            .downloads
            .itens
            .values()
            .filter(|t| t.estado != EstadoTransf::Concluida)
            .map(|t| download::incompleto(inc, &t.usuario, &t.caminho))
            .collect();
        let n = download::apagar_incompletos_orfaos(inc, &validos);
        if n > 0 {
            debug!("{n} incompletos órfãos apagados");
        }
        for t in self.downloads.itens.values() {
            self.emitir(Evento::Download(t.clone()));
        }
        for t in self.envios.itens.values() {
            self.emitir(Evento::Envio(t.clone()));
        }
    }

    pub(super) fn gravar_lista(&self) {
        if !self.sujo.replace(false) {
            return;
        }
        let g = Gravado {
            versao: 1,
            downloads: self.downloads.itens.values().cloned().collect(),
            envios: self
                .envios
                .itens
                .values()
                .filter(|t| t.estado == EstadoTransf::Concluida)
                .cloned()
                .collect(),
        };
        if let Err(e) = download::gravar_lista(&self.arquivo_lista(), &g) {
            warn!("não deu para gravar a lista de transferências: {e}");
            self.sujo.set(true);
        }
    }
}

/// O TransferRequest de quem vai nos mandar (direção "enviar" do ponto de vista dele).
pub(super) fn e_envio_para_nos(r: &pares::TransferRequest) -> bool {
    r.direcao == direcao::ENVIAR
}
