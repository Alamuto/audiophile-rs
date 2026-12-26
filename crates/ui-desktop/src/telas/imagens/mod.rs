//! "Trocar capa" e "Trocar foto": as imagens que as músicas já trazem, as da internet e a de um arquivo. A escolha
//! fica no app (os arquivos de música não mudam) e nunca é trocada sozinha.

pub(crate) mod desenho;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use engine::imagens::{Candidata, Disco, Opcao, somar_opcao};
use gpui_kit::{Context, PathPromptOptions};

use crate::app::Casca;
use crate::dialogos::Dialogo;
use crate::sons::Som;

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoImagens {
    /// a capa deste álbum (índice na coleção)
    Capa(usize),
    /// a foto deste artista
    Foto(String),
    Procurar,
    Marcar(usize),
    Arquivo,
    /// volta à escolha automática
    Automatica,
    Usar,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Alvo {
    Capa(Disco),
    Foto(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Busca {
    /// a pessoa desligou as buscas nas Configurações: só com o botão
    Parada,
    Procurando {
        plugins: bool,
    },
    Pronta,
    Falhou(String),
}

pub struct EditorImagens {
    pub alvo: Alvo,
    pub opcoes: Vec<Opcao>,
    pub marcada: Option<usize>,
    pub atual: Option<usize>,
    pub busca: Busca,
    /// a de agora foi escolhida pela pessoa: dá para voltar à automática
    pub escolhida: bool,
    /// fechar o diálogo para os plugins que ainda procuram
    pub cancelar: Arc<AtomicBool>,
    /// qual abertura do diálogo é esta: a busca de uma anterior não mexe nela
    vez: u64,
}

impl Casca {
    pub fn executar_imagens(&mut self, a: &AcaoImagens, cx: &mut Context<Self>) {
        match a {
            AcaoImagens::Capa(ai) => {
                let Some(c) = self.colecao.clone() else { return };
                let Some(a) = c.albuns.get(*ai) else { return };
                let d = Disco::de(&c, a);
                let escolhida = self.motor.capa_foi_escolhida(&d.chave);
                self.imagens_abrir(Alvo::Capa(d), escolhida, a.capa.clone(), cx);
            }
            AcaoImagens::Foto(nome) => {
                let escolhida = self.motor.foto_foi_escolhida(nome);
                self.imagens_abrir(Alvo::Foto(nome.clone()), escolhida, None, cx);
            }
            AcaoImagens::Procurar => self.imagens_procurar(cx),
            AcaoImagens::Marcar(i) => {
                if let Some(e) = self.imagens.as_mut() {
                    e.marcada = Some(*i);
                }
            }
            AcaoImagens::Arquivo => self.imagens_do_arquivo(cx),
            AcaoImagens::Automatica => self.imagens_guardar(None, cx),
            AcaoImagens::Usar => {
                let marcada = self
                    .imagens
                    .as_ref()
                    .and_then(|e| e.marcada.filter(|m| Some(*m) != e.atual || !e.escolhida));
                match marcada {
                    Some(i) => self.imagens_guardar(Some(i), cx),
                    None => self.tocar_som(Som::Atencao),
                }
            }
        }
        cx.notify();
    }

    fn imagens_abrir(&mut self, alvo: Alvo, escolhida: bool, capa: Option<String>, cx: &mut Context<Self>) {
        let vez = self.imagens.as_ref().map_or(0, |e| e.vez) + 1;
        self.imagens = Some(EditorImagens {
            alvo: alvo.clone(),
            opcoes: Vec::new(),
            marcada: None,
            atual: None,
            busca: Busca::Procurando { plugins: false },
            cancelar: Arc::default(),
            escolhida,
            vez,
        });
        self.abrir_dialogo_simples(Dialogo::Imagens);
        let servicos = self.motor.config().servicos.clone();
        let liga = match alvo {
            Alvo::Capa(_) => servicos.baixar_capas,
            Alvo::Foto(_) => servicos.imagens_de_artistas,
        };
        let motor = self.motor.clone();
        // um álbum sem capa não tem "a de agora"
        let tem_atual = capa.is_some() || matches!(alvo, Alvo::Foto(_));
        cx.tarefa(async move |this, cx| {
            let v = cx
                .background_executor()
                .rodar(async move {
                    motor.limpar_opcoes_de_imagem();
                    match &alvo {
                        Alvo::Capa(d) => motor.capas_do_disco(d, capa.as_deref()),
                        Alvo::Foto(nome) => motor.fotos_do_artista(nome),
                    }
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                if let Some(e) = me.imagens.as_mut().filter(|e| e.vez == vez) {
                    // a primeira é a que aparece hoje
                    e.atual = (tem_atual && !v.is_empty()).then_some(0);
                    e.marcada = e.atual;
                    e.opcoes = v;
                    e.busca = Busca::Parada;
                    if liga {
                        me.imagens_procurar(cx);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn imagens_procurar(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.imagens.as_mut() else { return };
        e.busca = Busca::Procurando { plugins: false };
        e.cancelar = Arc::default();
        let (vez, alvo, motor, k) = (e.vez, e.alvo.clone(), self.motor.clone(), e.cancelar.clone());
        let com_plugins = !motor.plugins().ativos(engine::plugins::Tipo::Dados).is_empty();
        let alvo2 = alvo.clone();
        cx.tarefa(async move |this, cx| {
            let m = motor.clone();
            let achadas = cx
                .background_executor()
                .rodar(async move {
                    // o MusicBrainz responde "devagar" (503) com frequência: espera e tenta mais duas vezes
                    let mut r = Err(core_meta::http::ErroRede::Conexao(String::new()));
                    for espera in [0, 4, 10] {
                        std::thread::sleep(std::time::Duration::from_secs(espera));
                        r = match &alvo {
                            Alvo::Capa(d) => m.capas_da_internet(d),
                            Alvo::Foto(nome) => m.fotos_da_internet(nome),
                        };
                        if !r.as_ref().is_err_and(|e| e.passageiro()) {
                            break;
                        }
                    }
                    r
                })
                .await;
            let mut fim = Busca::Pronta;
            let lista: Vec<Candidata> = achadas.unwrap_or_else(|e| {
                fim = Busca::Falhou(e.to_string());
                Vec::new()
            });
            for c in lista {
                let m = motor.clone();
                let r = cx.background_executor().rodar(async move { m.baixar_opcao(&c) }).await;
                let segue = this.update(cx, |me, cx| {
                    let aberto = matches!(me.dialogos.dialogo, Some(Dialogo::Imagens)) && !me.dialogos.dialogo_fechando;
                    let Some(e) = me.imagens.as_mut().filter(|e| e.vez == vez && aberto) else {
                        return false;
                    };
                    match r {
                        Ok(Some(o)) => {
                            somar_opcao(&mut e.opcoes, o);
                        }
                        Ok(None) => {}
                        // uma que falhou não derruba as outras
                        Err(x) => fim = Busca::Falhou(x.to_string()),
                    }
                    cx.notify();
                    true
                });
                if !matches!(segue, Ok(true)) {
                    return;
                }
            }
            if com_plugins {
                let segue = this.update(cx, |me, cx| {
                    if let Some(e) = me.imagens.as_mut().filter(|e| e.vez == vez) {
                        e.busca = Busca::Procurando { plugins: true };
                    }
                    cx.notify();
                });
                if segue.is_err() {
                    return;
                }
                let v = cx
                    .background_executor()
                    .rodar(async move {
                        match &alvo2 {
                            Alvo::Capa(d) => motor.capas_dos_plugins(d, &k),
                            Alvo::Foto(nome) => motor.fotos_dos_plugins(nome, &k),
                        }
                    })
                    .await;
                let _ = this.update(cx, |me, _| {
                    if let Some(e) = me.imagens.as_mut().filter(|e| e.vez == vez) {
                        for o in v {
                            somar_opcao(&mut e.opcoes, o);
                        }
                    }
                });
            }
            let _ = this.update(cx, |me, cx| {
                if let Some(e) = me.imagens.as_mut().filter(|e| e.vez == vez) {
                    e.busca = fim;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn imagens_do_arquivo(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.escolhendo, true) {
            return;
        }
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr!("Abrir").into()),
        });
        cx.tarefa(async move |this, cx| {
            let r = rx.await;
            let _ = this.update(cx, |me, cx| {
                me.escolhendo = false;
                if let Ok(Ok(Some(v))) = r
                    && let Some(p) = v.first()
                {
                    me.imagens_soltar(p);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Uma imagem da pessoa entra na lista, já marcada.
    fn imagens_soltar(&mut self, p: &Path) {
        let Some(o) = self.motor.opcao_de_arquivo(p) else {
            self.recusar(tr!("Use uma imagem JPEG ou PNG de até 20 MB"));
            return;
        };
        if let Some(e) = self.imagens.as_mut() {
            // sem comparar: se a pessoa trouxe uma parecida, é essa que ela quer
            let i = e.opcoes.iter().position(|x| x.imagem == o.imagem).unwrap_or_else(|| {
                e.opcoes.push(o);
                e.opcoes.len() - 1
            });
            e.marcada = Some(i);
        }
    }

    fn imagens_guardar(&mut self, qual: Option<usize>, cx: &mut Context<Self>) {
        let Some(e) = self.imagens.as_ref() else { return };
        let o = qual.and_then(|i| e.opcoes.get(i));
        let r = match &e.alvo {
            Alvo::Capa(d) => self.motor.escolher_capa(&d.chave, o.map(|o| o.inteira.as_path())),
            Alvo::Foto(nome) => self
                .motor
                .escolher_foto(nome, o.map(|o| (o.inteira.as_path(), o.arquivo.as_str()))),
        };
        let texto = match (&e.alvo, qual) {
            (Alvo::Capa(_), Some(_)) => tr!("Capa trocada. As músicas não foram alteradas."),
            (Alvo::Foto(_), Some(_)) => tr!("Foto trocada."),
            (_, None) => tr!("De volta à escolha automática."),
        };
        match r {
            Ok(()) => {
                e.cancelar.store(true, Ordering::Relaxed);
                self.avisar(texto, false);
                self.tocar_som(Som::Chegou);
                self.dialogos.dialogo_fechando = true;
                self.alvo("dialogo", "smooth", 0.0);
                if self.aparencia.reduzido {
                    self.dialogos.dialogo = None;
                }
            }
            Err(e) => self.avisar(trf!("Não deu: {e}", e = e), true),
        }
        cx.notify();
    }
}
