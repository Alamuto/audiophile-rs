//! O sino: o que aconteceu no app sem a pessoa olhando, o que falhou e o que pede uma ação. A confirmação do que ela
//! acabou de fazer fica só no aviso rápido. Eventos em série viram uma notificação só ("12 músicas chegaram"), que se
//! atualiza. Fica no banco entre as aberturas ([`core_store::notificacoes`]), gravado fora da linha da interface.

pub(crate) mod desenho;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::collections::{BTreeSet, HashSet};
use std::time::{Duration, Instant};

use core_model::{NoticeAbout, RequestState};
use core_pipeline::estados::Estado;
use core_store::notificacoes::{DIAS, Item, MAXIMO, Notificacao};
use engine::anonimo::{Anonimo, Conhecidos};
use gpui_kit::{Context, ScrollHandle, Window};
use sync::aparelhos::Aparelho;

use crate::app::{Acao, Casca, Tela};
use crate::telas::config::Secao;
use crate::telas::esteira::Filtro;
use crate::telas::slsk::plural;

/// Uma série já lida ainda cresce por este tempo; depois, o que chega começa outra.
const JUNTAR_S: i64 = 600;
/// Quantos nomes uma série guarda.
const NOMES: usize = 60;
/// Quantas a lista mostra de cada vez.
pub const PAGINA: usize = 50;
/// Não gravou (disco cheio, banco ocupado): tenta de novo depois disto.
const DE_NOVO: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tipo {
    Musicas,
    Soulseek,
    Mensagens,
    Colecao,
    Aparelhos,
    Plugins,
    Lancamentos,
    App,
}

impl Tipo {
    pub const TODOS: [Tipo; 8] = [
        Tipo::Musicas,
        Tipo::Soulseek,
        Tipo::Mensagens,
        Tipo::Colecao,
        Tipo::Aparelhos,
        Tipo::Plugins,
        Tipo::Lancamentos,
        Tipo::App,
    ];

    /// O nome gravado no banco e na configuração.
    pub fn chave(self) -> &'static str {
        match self {
            Tipo::Musicas => "musicas",
            Tipo::Soulseek => "soulseek",
            Tipo::Mensagens => "mensagens",
            Tipo::Colecao => "colecao",
            Tipo::Aparelhos => "aparelhos",
            Tipo::Plugins => "plugins",
            Tipo::Lancamentos => "lancamentos",
            Tipo::App => "app",
        }
    }

    pub fn de(chave: &str) -> Option<Tipo> {
        Self::TODOS.into_iter().find(|t| t.chave() == chave)
    }

    pub fn nome(self) -> &'static str {
        match self {
            Tipo::Musicas => tr!("Músicas"),
            Tipo::Soulseek => tr!("Soulseek"),
            Tipo::Mensagens => tr!("Mensagens"),
            Tipo::Colecao => tr!("Coleção"),
            Tipo::Aparelhos => tr!("Aparelhos"),
            Tipo::Plugins => tr!("Plugins"),
            Tipo::Lancamentos => tr!("Lançamentos"),
            Tipo::App => tr!("Aplicativo"),
        }
    }

    pub fn resumo(self) -> &'static str {
        match self {
            Tipo::Musicas => tr!("O que a Esteira trouxe, o que falhou e o que espera você"),
            Tipo::Soulseek => tr!("Downloads que terminaram ou falharam e achados da wishlist"),
            Tipo::Mensagens => tr!("Mensagens que chegaram com você em outra tela"),
            Tipo::Colecao => tr!("Verificações, conversões, FLAC falso e pastas com problema"),
            Tipo::Aparelhos => tr!("Pareamento, músicas que foram para o celular e problemas"),
            Tipo::Plugins => tr!("Plugins que falharam"),
            Tipo::Lancamentos => tr!("Discos novos de quem você acompanha"),
            Tipo::App => tr!("Versão nova, relatos respondidos e outros erros"),
        }
    }

    pub fn icone(self) -> &'static str {
        match self {
            Tipo::Musicas => "music",
            Tipo::Soulseek => "radio",
            Tipo::Mensagens => "messages-square",
            Tipo::Colecao => "library",
            Tipo::Aparelhos => "smartphone",
            Tipo::Plugins => "plug",
            Tipo::Lancamentos => "disc-3",
            Tipo::App => "app-window",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tom {
    Bom,
    /// pede uma ação
    Aviso,
    Erro,
}

impl Tom {
    fn chave(self) -> &'static str {
        match self {
            Tom::Bom => "bom",
            Tom::Aviso => "aviso",
            Tom::Erro => "erro",
        }
    }

    pub fn de(chave: &str) -> Tom {
        match chave {
            "aviso" => Tom::Aviso,
            "erro" => Tom::Erro,
            _ => Tom::Bom,
        }
    }
}

/// Para onde a notificação leva.
#[derive(Debug, Clone, PartialEq)]
pub enum Alvo {
    Tela(Tela),
    Config(Secao),
    /// um pedido da esteira: o álbum, se já está na coleção; senão, ele na Esteira
    Pedido(String),
    Pedidos(Filtro),
    /// o que a notificação do Windows também abre: `privada:NOME`, `sala:NOME`, `desejo:TERMO`, `downloads`
    Soulseek(String),
}

impl Alvo {
    pub fn texto(&self) -> String {
        match self {
            Alvo::Tela(t) => format!("tela:{}", t.chave()),
            Alvo::Config(s) => format!("config:{s:?}"),
            Alvo::Pedido(id) => format!("pedido:{id}"),
            Alvo::Pedidos(f) => format!("pedidos:{f:?}"),
            Alvo::Soulseek(a) => format!("soulseek:{a}"),
        }
    }

    pub fn de(texto: &str) -> Option<Alvo> {
        let (que, r) = texto.split_once(':')?;
        match que {
            "tela" => Tela::de_chave(r).map(Alvo::Tela),
            "config" => Secao::TODAS
                .into_iter()
                .find(|s| format!("{s:?}") == r)
                .map(Alvo::Config),
            "pedido" => Some(Alvo::Pedido(r.into())),
            "pedidos" => Filtro::TODOS
                .into_iter()
                .find(|f| format!("{f:?}") == r)
                .map(Alvo::Pedidos),
            "soulseek" => Some(Alvo::Soulseek(r.into())),
            _ => None,
        }
    }

    /// A tela em que ele cai: com ela na frente da pessoa, a notificação já nasce lida.
    fn tela(&self) -> Tela {
        match self {
            Alvo::Tela(t) => *t,
            Alvo::Config(_) => Tela::Config,
            Alvo::Pedido(_) | Alvo::Pedidos(_) => Tela::Esteira,
            Alvo::Soulseek(a) if a.starts_with("privada:") || a.starts_with("sala:") => Tela::Comunidade,
            Alvo::Soulseek(_) => Tela::Soulseek,
        }
    }

    /// O que o clique faz, em palavras.
    pub fn rotulo(&self) -> String {
        match self {
            Alvo::Pedido(_) => tr!("Abrir").into(),
            Alvo::Config(_) => trf!("Abrir {onde}", onde = Tela::Config.nome()),
            a => trf!("Abrir {onde}", onde = a.tela().nome()),
        }
    }
}

// As séries: o título sai da chave e da conta, no idioma de agora.
const CHEGARAM: &str = "musicas.chegaram";
const ESPERANDO: &str = "musicas.esperando";
const FALHARAM: &str = "musicas.falharam";
const NAO_TOCARAM: &str = "app.nao_tocaram";
const BAIXADOS: &str = "soulseek.baixados";
const NAO_BAIXARAM: &str = "soulseek.nao_baixaram";
const MENSAGENS: &str = "mensagens";
const PENDENTE: &str = "aparelhos.pendente";
/// seguida do id do aparelho
const SINCRONIZADAS: &str = "aparelhos.sync:";
const DISCOS: &str = "lancamentos";
const PASTAS: &str = "colecao.problemas";

/// O título de uma série; `None`: a notificação tem o dela.
fn titulo_da_serie(chave: &str, n: usize) -> Option<String> {
    Some(match chave {
        CHEGARAM => plural(n, tr!("música chegou"), tr!("músicas chegaram")),
        ESPERANDO => plural(n, tr!("pedido espera você"), tr!("pedidos esperam você")),
        FALHARAM => plural(n, tr!("pedido não deu certo"), tr!("pedidos não deram certo")),
        NAO_TOCARAM => plural(n, tr!("música não tocou"), tr!("músicas não tocaram")),
        BAIXADOS => plural(n, tr!("download terminou"), tr!("downloads terminaram")),
        NAO_BAIXARAM => plural(n, tr!("download falhou"), tr!("downloads falharam")),
        MENSAGENS => plural(n, tr!("mensagem nova no Soulseek"), tr!("mensagens novas no Soulseek")),
        PENDENTE => plural(n, tr!("aparelho quer entrar"), tr!("aparelhos querem entrar")),
        DISCOS => plural(n, tr!("disco novo"), tr!("discos novos")),
        PASTAS => plural(n, tr!("problema na coleção"), tr!("problemas na coleção")),
        c if c.starts_with(SINCRONIZADAS) => plural(
            n,
            tr!("música foi para o aparelho"),
            tr!("músicas foram para o aparelho"),
        ),
        _ => return None,
    })
}

pub fn titulo(n: &Notificacao) -> String {
    titulo_da_serie(&n.chave, n.quantos as usize).unwrap_or_else(|| {
        if n.quantos > 1 {
            trf!("{titulo} ({n} vezes)", titulo = n.titulo, n = n.quantos)
        } else {
            n.titulo.clone()
        }
    })
}

/// A linha de baixo: o texto dela, ou os últimos nomes da série.
pub fn texto(n: &Notificacao) -> String {
    let mut nomes: Vec<&str> = Vec::new();
    for i in n.itens.iter().rev().filter(|i| !i.nome.is_empty()) {
        if !nomes.contains(&i.nome.as_str()) {
            nomes.push(&i.nome);
        }
    }
    if nomes.is_empty() {
        return n.texto.clone();
    }
    let resto = nomes.len().saturating_sub(3);
    nomes.truncate(3);
    let s = nomes.join(" · ");
    if resto > 0 {
        trf!("{nomes} e mais {n}", nomes = s, n = resto)
    } else {
        s
    }
}

/// Para onde ela leva agora: a série de um pedido só vai direto a ele.
pub fn alvo(n: &Notificacao) -> Option<Alvo> {
    if matches!(n.chave.as_str(), CHEGARAM | ESPERANDO | FALHARAM) {
        if let [um] = n.itens.as_slice() {
            return Some(Alvo::Pedido(um.id.clone()));
        }
        return Some(Alvo::Pedidos(if n.chave == CHEGARAM {
            Filtro::Prontos
        } else {
            Filtro::Esperando
        }));
    }
    Alvo::de(&n.alvo)
}

/// O que entra na central.
#[derive(Debug, Clone, PartialEq)]
pub struct Nova {
    chave: String,
    tipo: Tipo,
    tom: Tom,
    titulo: String,
    texto: String,
    alvo: Alvo,
    item: Option<Item>,
}

impl Nova {
    fn serie(chave: impl Into<String>, tipo: Tipo, tom: Tom, alvo: Alvo, item: Item) -> Self {
        Self {
            chave: chave.into(),
            tipo,
            tom,
            titulo: String::new(),
            texto: String::new(),
            alvo,
            item: Some(item),
        }
    }

    fn uma(chave: impl Into<String>, tipo: Tipo, tom: Tom, titulo: impl Into<String>, alvo: Alvo) -> Self {
        Self {
            chave: chave.into(),
            tipo,
            tom,
            titulo: titulo.into(),
            texto: String::new(),
            alvo,
            item: None,
        }
    }

    /// O mesmo erro de novo só soma. A chave não leva o texto, que pode trazer o que não se grava.
    fn erro(tipo: Tipo, texto: &str, alvo: Alvo) -> Self {
        Self::uma(format!("erro:{:016x}", hash(texto)), tipo, Tom::Erro, texto, alvo)
    }

    fn com_texto(mut self, texto: impl Into<String>) -> Self {
        self.texto = texto.into();
        self
    }
}

fn item(id: impl Into<String>, nome: impl Into<String>, peso: usize) -> Item {
    Item {
        id: id.into(),
        nome: nome.into(),
        peso: u32::try_from(peso).unwrap_or(u32::MAX).max(1),
    }
}

fn agora_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn agora() -> i64 {
    crate::telas::playlists::agora_s()
}

/// O número do dia, no relógio do computador.
fn dia(s: i64) -> i64 {
    // "+HHMM" ou "-HHMM"
    let z = engine::soulseek::cliente::conversa::hora_local(s.max(0) as u64, "%z");
    let n = z.parse::<i64>().unwrap_or(0);
    (s + (n / 100) * 3600 + (n % 100) * 60).div_euclid(86_400)
}

/// "Hoje", "Ontem", "Há 5 dias".
fn nome_do_dia(ha: i64) -> String {
    match ha {
        ..=0 => tr!("Hoje").into(),
        1 => tr!("Ontem").into(),
        n => trf!("Há {a0} dias", a0 = n),
    }
}

/// As notificações na memória; o banco é a cópia.
#[derive(Default)]
pub struct Central {
    /// da mais nova para a mais velha
    pub lista: Vec<Notificacao>,
    pub filtro: Option<Tipo>,
    pub mostrar: usize,
    /// os tipos desligados nas Configurações
    pub fora: Vec<String>,
    pub rolagem: ScrollHandle,
    /// as que a pessoa ainda não tinha visto quando abriu a lista
    pub novas: HashSet<i64>,
    /// o que havia antes de cada "dispensar" ou "limpar"
    desfazer: Vec<Vec<Notificacao>>,
    carregada: bool,
    /// chegaram antes de o banco responder: a nova e se já nasce lida
    adiadas: Vec<(Nova, i64, bool)>,
    ultimo_id: i64,
    mudaram: BTreeSet<i64>,
    sairam: BTreeSet<i64>,
    gravando: bool,
    esperar: Option<Instant>,
    /// quando o app abriu: o que chegou antes já foi contado
    desde: i64,
    /// pedidos da esteira que mudaram, para olhar de uma vez
    pedidos: BTreeSet<u64>,
    olhando: bool,
    chegaram: HashSet<String>,
}

impl Central {
    /// O banco já respondeu.
    #[cfg(feature = "bancada")]
    pub fn carregada(&self) -> bool {
        self.carregada
    }

    /// O que estava no banco, por baixo do que já chegou nesta abertura.
    fn carregar(&mut self, guardadas: Vec<Notificacao>, agora: i64) {
        self.ultimo_id = guardadas.iter().map(|n| n.id).max().unwrap_or(0).max(self.ultimo_id);
        self.lista = guardadas;
        self.carregada = true;
        for (n, quando, lida) in std::mem::take(&mut self.adiadas) {
            self.anotar(n, quando, lida);
        }
        self.podar(agora);
    }

    /// Junta à série de hoje que ainda não foi lida, ou começa outra. `false`: já estava contada.
    fn anotar(&mut self, nova: Nova, agora: i64, lida: bool) -> bool {
        if !self.carregada {
            self.adiadas.push((nova, agora, lida));
            return true;
        }
        if let Some(i) = nova.item.as_ref().filter(|i| !i.id.is_empty())
            && self
                .lista
                .iter()
                .any(|n| n.chave == nova.chave && n.itens.iter().any(|x| x.id == i.id))
        {
            return false;
        }
        let hoje = dia(agora);
        let junta = self.lista.iter().position(|n| {
            n.chave == nova.chave
                && dia(n.atualizada) == hoje
                && (!n.lida || agora - n.atualizada <= JUNTAR_S)
                && (nova.item.is_some() || n.titulo == nova.titulo)
        });
        let peso = nova.item.as_ref().map_or(1, |i| i.peso);
        let n = match junta {
            Some(p) => {
                let mut n = self.lista.remove(p);
                n.quantos = n.quantos.saturating_add(peso);
                n.atualizada = agora;
                n.lida = lida;
                n.alvo = nova.alvo.texto();
                n.tom = nova.tom.chave().into();
                n.texto = nova.texto;
                n.itens.extend(nova.item);
                let sobra = n.itens.len().saturating_sub(NOMES);
                n.itens.drain(..sobra);
                n
            }
            None => {
                self.ultimo_id = agora_ms().max(self.ultimo_id + 1);
                Notificacao {
                    id: self.ultimo_id,
                    chave: nova.chave,
                    tipo: nova.tipo.chave().into(),
                    tom: nova.tom.chave().into(),
                    titulo: nova.titulo,
                    texto: nova.texto,
                    alvo: nova.alvo.texto(),
                    quantos: peso,
                    itens: nova.item.into_iter().collect(),
                    criada: agora,
                    atualizada: agora,
                    lida,
                }
            }
        };
        self.mudaram.insert(n.id);
        if lida {
            self.novas.insert(n.id);
        }
        self.lista.insert(0, n);
        self.podar(agora);
        true
    }

    /// O que esperava a pessoa se resolveu: sai da série (e a série vazia some).
    fn resolver(&mut self, chave: &str, item: &str) {
        let Some(p) = self
            .lista
            .iter()
            .position(|n| n.chave == chave && n.itens.iter().any(|i| i.id == item))
        else {
            return;
        };
        let n = &mut self.lista[p];
        if n.itens.len() == 1 && n.quantos <= n.itens[0].peso {
            let id = n.id;
            self.lista.remove(p);
            self.tirou(id);
            return;
        }
        n.itens.retain(|i| {
            let sai = i.id == item;
            if sai {
                n.quantos = n.quantos.saturating_sub(i.peso).max(1);
            }
            !sai
        });
        self.mudaram.insert(n.id);
    }

    fn tirou(&mut self, id: i64) {
        self.mudaram.remove(&id);
        self.sairam.insert(id);
    }

    /// O mesmo limite do banco.
    fn podar(&mut self, agora: i64) {
        let limite = agora - DIAS * 86_400;
        let mut n = 0;
        let mut fora = Vec::new();
        self.lista.retain(|x| {
            n += 1;
            let fica = n <= MAXIMO && x.atualizada >= limite;
            if !fica {
                fora.push(x.id);
            }
            fica
        });
        for id in fora {
            self.tirou(id);
        }
    }

    pub fn nao_lidas(&self) -> usize {
        self.a_vista().filter(|n| !n.lida).count()
    }

    /// Todas menos as dos tipos que a pessoa desligou.
    fn a_vista(&self) -> impl Iterator<Item = &Notificacao> {
        self.lista.iter().filter(|n| !self.fora.contains(&n.tipo))
    }

    /// Os tipos que há na lista, na ordem de sempre.
    pub fn tipos(&self) -> Vec<Tipo> {
        let mut v = Tipo::TODOS.to_vec();
        v.retain(|t| self.a_vista().any(|n| n.tipo == t.chave()));
        v
    }

    /// A lista está na frente da pessoa. As que eram novas ficam marcadas até ela sair da tela.
    pub fn ver(&mut self) {
        for n in self.lista.iter_mut().filter(|n| !n.lida) {
            n.lida = true;
            self.mudaram.insert(n.id);
            self.novas.insert(n.id);
        }
    }

    pub fn no_filtro(&self) -> impl Iterator<Item = &Notificacao> {
        let f = self.filtro.map(Tipo::chave);
        self.a_vista().filter(move |n| f.is_none_or(|f| n.tipo == f))
    }

    fn tirar(&mut self, sai: impl Fn(&Notificacao) -> bool) -> usize {
        let (foram, ficam): (Vec<_>, Vec<_>) = std::mem::take(&mut self.lista).into_iter().partition(sai);
        self.lista = ficam;
        for n in &foram {
            self.tirou(n.id);
        }
        let n = foram.len();
        if n > 0 {
            self.desfazer.push(foram);
        }
        n
    }

    /// Volta a última que saiu (ou o lote inteiro).
    fn devolver(&mut self, agora: i64) -> bool {
        let Some(v) = self.desfazer.pop() else { return false };
        for n in &v {
            self.sairam.remove(&n.id);
            self.mudaram.insert(n.id);
        }
        self.lista.extend(v);
        self.lista.sort_by_key(|n| std::cmp::Reverse((n.atualizada, n.id)));
        self.podar(agora);
        true
    }

    /// As da página, por dia: o nome do dia e as posições dele em `lista`.
    pub fn por_dia(&self, agora: i64) -> Vec<(String, Vec<i64>)> {
        let hoje = dia(agora);
        let mut v: Vec<(i64, Vec<i64>)> = Vec::new();
        for n in self.no_filtro().take(self.mostrar.max(PAGINA)) {
            let ha = (hoje - dia(n.atualizada)).max(0);
            match v.last_mut() {
                Some((d, ids)) if *d == ha => ids.push(n.id),
                _ => v.push((ha, vec![n.id])),
            }
        }
        v.into_iter().map(|(d, ids)| (nome_do_dia(d), ids)).collect()
    }

    pub fn pega(&self, id: i64) -> Option<&Notificacao> {
        self.lista.iter().find(|n| n.id == id)
    }

    /// O que falta gravar.
    fn a_gravar(&mut self) -> Option<(Vec<Notificacao>, Vec<i64>)> {
        if !self.carregada || (self.mudaram.is_empty() && self.sairam.is_empty()) {
            return None;
        }
        let m = std::mem::take(&mut self.mudaram);
        let v = self.lista.iter().filter(|n| m.contains(&n.id)).cloned().collect();
        Some((v, std::mem::take(&mut self.sairam).into_iter().collect()))
    }

    fn nao_gravou(&mut self, v: &[Notificacao], sairam: &[i64]) {
        self.mudaram.extend(
            v.iter()
                .map(|n| n.id)
                .filter(|id| self.lista.iter().any(|x| x.id == *id)),
        );
        self.sairam
            .extend(sairam.iter().filter(|id| self.lista.iter().all(|x| x.id != **id)));
        self.esperar = Some(Instant::now() + DE_NOVO);
    }
}

/// Os códigos que o limpador de relatos põe no lugar (`<ip-1>`, `<caminho-2>`) viram reticências.
fn sem_codigos(s: &str) -> String {
    let mut fim = String::with_capacity(s.len());
    let mut resto = s;
    while let Some(i) = resto.find('<') {
        fim.push_str(&resto[..i]);
        let r = &resto[i + 1..];
        let codigo = r.find('>').filter(|f| {
            r[..*f]
                .rsplit_once('-')
                .is_some_and(|(a, n)| !a.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        });
        match codigo {
            Some(f) => {
                fim.push('…');
                resto = &r[f + 1..];
            }
            None => {
                fim.push('<');
                resto = r;
            }
        }
    }
    fim + resto
}

/// Como ela vai para o banco: sem segredo, endereço de rede nem conta. Das mensagens fica só a conta delas; os erros,
/// que trazem texto do sistema, passam pelo mesmo limpador dos relatos.
fn para_guardar(mut n: Notificacao, limpo: &mut Anonimo) -> Notificacao {
    if n.tipo == Tipo::Mensagens.chave() {
        n.itens.clear();
        n.texto.clear();
        n.alvo = Alvo::Tela(Tela::Comunidade).texto();
        return n;
    }
    let mut limpar = |s: &mut String| *s = sem_codigos(&limpo.escrito(s));
    // os nomes de músicas e discos ficam como são
    if n.tom != Tom::Bom.chave() && !matches!(n.chave.as_str(), CHEGARAM | ESPERANDO | FALHARAM) {
        limpar(&mut n.titulo);
        limpar(&mut n.texto);
        for i in &mut n.itens {
            limpar(&mut i.nome);
        }
    }
    n
}

/// De que parte do app é um erro, pelo arquivo do código que avisou: a pessoa pode já estar em outra tela.
fn lugar_do_modulo(arquivo: &str) -> Option<(Tipo, Alvo)> {
    let nome = arquivo.rsplit(['/', '\\']).next()?.strip_suffix(".rs")?;
    Some(match nome {
        "esteira_ui" | "conferir_ui" => (Tipo::Musicas, Alvo::Tela(Tela::Esteira)),
        "slsk_ui" | "downloads_ui" => (Tipo::Soulseek, Alvo::Tela(Tela::Soulseek)),
        "slsk_cfg" => (Tipo::Soulseek, Alvo::Config(Secao::Soulseek)),
        "social_ui" => (Tipo::Soulseek, Alvo::Tela(Tela::Comunidade)),
        "aparelhos_ui" => (Tipo::Aparelhos, Alvo::Tela(Tela::Aparelhos)),
        "plugins_ui" => (Tipo::Plugins, Alvo::Tela(Tela::Plugins)),
        "verificacoes_ui" => (Tipo::Colecao, Alvo::Tela(Tela::Verificacoes)),
        "verificador_ui" => (Tipo::Colecao, Alvo::Tela(Tela::Verificador)),
        "repetidas_ui" => (Tipo::Colecao, Alvo::Tela(Tela::Repetidas)),
        "saidas_ui" => (Tipo::Colecao, Alvo::Config(Secao::Esteira)),
        "nomes_ui" => (Tipo::Colecao, Alvo::Config(Secao::Colecao)),
        "spotify_ui" => (Tipo::App, Alvo::Tela(Tela::Spotify)),
        "feedback_ui" => (Tipo::App, Alvo::Tela(Tela::Feedback)),
        "listas" => (Tipo::App, Alvo::Tela(Tela::Playlists)),
        "servicos_ui" | "integracao" => (Tipo::App, Alvo::Config(Secao::Servicos)),
        "instalar_ui" => (Tipo::App, Alvo::Config(Secao::Sistema)),
        _ => return None,
    })
}

fn hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoNotif {
    Abrir(i64),
    Dispensar(i64),
    /// Todas as do filtro.
    Limpar,
    Devolver,
    Filtro(Option<Tipo>),
    Mais,
    /// Configurações: mostrar ou não este tipo.
    Ligar(Tipo),
    /// Leva às opções (de tudo, ou as das mensagens, que são do Soulseek).
    Opcoes(Secao),
}

impl Casca {
    /// Lê as guardadas, fora da linha da interface.
    pub fn notificacoes_iniciar(&mut self, cx: &mut Context<Self>) {
        self.notificacoes.desde = agora();
        self.notificacoes.fora = self.motor.config().notificacoes.fora.clone();
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            let v = cx
                .background_executor()
                .rodar(async move { motor.com_banco(|b| b.notificacoes()) })
                .await;
            let _ = this.update(cx, |me, cx| {
                let v = v.unwrap_or_else(|e| {
                    tracing::warn!("notificações: não li as guardadas: {e}");
                    Vec::new()
                });
                me.notificacoes.carregar(v, agora());
                cx.notify();
            });
        })
        .detach();
    }

    /// Põe na central, se a pessoa quer este tipo. Com o lugar dela já na frente, nasce lida.
    pub fn notificar(&mut self, n: Nova) {
        if self.notificacoes.fora.iter().any(|x| x == n.tipo.chave()) {
            return;
        }
        let vendo = !self.janela_fora() && (self.tela == Tela::Notificacoes || self.tela == n.alvo.tela());
        self.notificacoes.anotar(n, agora(), vendo);
    }

    /// O relógio de 1 s da casca: olha os pedidos que mudaram, grava o que falta e conta como lidas as que chegaram
    /// com a lista na frente.
    pub fn notificacoes_tique(&mut self, cx: &mut Context<Self>) -> bool {
        self.notif_olhar_pedidos(cx);
        if !self.notificacoes.gravando
            && self.notificacoes.esperar.is_none_or(|t| Instant::now() >= t)
            && let Some((v, sairam)) = self.notificacoes.a_gravar()
        {
            self.notificacoes.gravando = true;
            self.notificacoes.esperar = None;
            let motor = self.motor.clone();
            cx.tarefa(async move |this, cx| {
                let (v, sairam, r) = cx
                    .background_executor()
                    .rodar(async move {
                        let r = gravar(&motor, &v, &sairam);
                        (v, sairam, r)
                    })
                    .await;
                let _ = this.update(cx, |me, _| {
                    me.notificacoes.gravando = false;
                    if let Err(e) = r {
                        tracing::warn!("notificações: não gravei: {e}");
                        me.notificacoes.nao_gravou(&v, &sairam);
                    }
                });
            })
            .detach();
        }
        let vendo = self.tela == Tela::Notificacoes && self.notificacoes.nao_lidas() > 0 && !self.janela_fora();
        if vendo {
            self.notificacoes.ver();
        }
        vendo
    }

    /// Ao fechar o app: o que ainda não foi gravado.
    pub fn notificacoes_salvar(&mut self) {
        if let Some((v, sairam)) = self.notificacoes.a_gravar()
            && let Err(e) = gravar(&self.motor, &v, &sairam)
        {
            tracing::warn!("notificações: não gravei ao fechar: {e}");
            self.notificacoes.nao_gravou(&v, &sairam);
        }
    }

    // ------------------------------------------------------------------ as origens

    /// Um erro que apareceu no aviso rápido.
    pub(crate) fn notificar_erro(&mut self, texto: &str, arquivo: &str) {
        let (tipo, alvo) = lugar_do_modulo(arquivo).unwrap_or((Tipo::App, Alvo::Tela(self.tela)));
        self.notificar(Nova::erro(tipo, texto, alvo));
    }

    /// A música não tocou (arquivo sumido ou estragado): uma série só.
    pub(crate) fn notificar_nao_tocou(&mut self, nome: String) {
        self.notificar(Nova::serie(
            NAO_TOCARAM,
            Tipo::App,
            Tom::Erro,
            Alvo::Tela(Tela::Tocando),
            item("", nome, 1),
        ));
    }

    /// Um pedido da esteira mudou de estado; o relógio de 1 s olha todos de uma vez.
    pub fn notificar_pedido(&mut self, id: u64, estado: RequestState) {
        use RequestState as R;
        // o meio do caminho não é notícia
        if !matches!(estado, R::NaFila | R::Baixando | R::Verificando | R::Importando) {
            self.notificacoes.pedidos.insert(id);
        }
    }

    fn notif_olhar_pedidos(&mut self, cx: &mut Context<Self>) {
        if self.notificacoes.olhando || self.notificacoes.pedidos.is_empty() {
            return;
        }
        self.notificacoes.olhando = true;
        let ids = std::mem::take(&mut self.notificacoes.pedidos);
        let (motor, desde) = (self.motor.clone(), self.notificacoes.desde);
        cx.tarefa(async move |this, cx| {
            let v = cx
                .background_executor()
                .rodar(async move {
                    ids.into_iter()
                        .filter_map(|id| {
                            let p = motor.pedido(&format!("{id:012x}")).ok().flatten()?;
                            // já tinha chegado antes desta abertura (agora só foi para o celular)
                            let antiga = ja_chegou(p.estado)
                                && motor
                                    .linha_do_tempo(&p.id)
                                    .unwrap_or_default()
                                    .iter()
                                    .any(|e| ja_chegou(e.para) && e.quando < desde);
                            let musicas = p.saidas.len().max(p.arquivos.len());
                            Some((p.id, p.titulo, p.estado, musicas, antiga))
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.notificacoes.olhando = false;
                for (id, titulo, estado, musicas, antiga) in v {
                    me.notif_pedido(&id, &titulo, estado, musicas, antiga);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Onde um pedido entra (e de onde sai), pelo estado dele agora.
    pub(crate) fn notif_pedido(&mut self, id: &str, titulo: &str, e: Estado, musicas: usize, antiga: bool) {
        let espera = matches!(e, Estado::Escolhendo | Estado::Quarentena | Estado::SemResultado);
        if !espera {
            self.notificacoes.resolver(ESPERANDO, id);
        }
        if e != Estado::Erro {
            self.notificacoes.resolver(FALHARAM, id);
        }
        let (chave, tom, peso) = match e {
            _ if espera => (ESPERANDO, Tom::Aviso, 1),
            Estado::Erro => (FALHARAM, Tom::Erro, 1),
            e if ja_chegou(e) => {
                if antiga || !self.notificacoes.chegaram.insert(id.to_owned()) {
                    return;
                }
                (CHEGARAM, Tom::Bom, musicas)
            }
            _ => return,
        };
        self.notificar(Nova::serie(
            chave,
            Tipo::Musicas,
            tom,
            Alvo::Pedido(id.to_owned()),
            item(id, titulo, peso),
        ));
    }

    /// Um aviso do motor.
    pub fn notificar_do_motor(&mut self, titulo: &str, mensagem: &str, atencao: bool, sobre: NoticeAbout) {
        let (tipo, alvo) = match sobre {
            // estes já entram pelo estado do pedido e pela lista de aparelhos
            NoticeAbout::Request if atencao => return,
            NoticeAbout::Pairing => return,
            NoticeAbout::Request => (Tipo::Musicas, Alvo::Tela(Tela::Esteira)),
            NoticeAbout::FakeLossless => (Tipo::Colecao, Alvo::Tela(Tela::Verificador)),
            NoticeAbout::Library => (Tipo::Colecao, Alvo::Tela(Tela::Esteira)),
            NoticeAbout::Outputs => (Tipo::Colecao, Alvo::Config(Secao::Esteira)),
            NoticeAbout::Devices => (Tipo::Aparelhos, Alvo::Tela(Tela::Playlists)),
        };
        let tom = if atencao { Tom::Aviso } else { Tom::Bom };
        let chave = format!("motor:{sobre:?}");
        self.notificar(Nova::uma(chave, tipo, tom, titulo, alvo).com_texto(mensagem));
    }

    /// Uma pasta da coleção sumiu, o observador caiu.
    pub fn notificar_problema(&mut self, mensagem: &str) {
        self.notificar(Nova::serie(
            PASTAS,
            Tipo::Colecao,
            Tom::Erro,
            Alvo::Config(Secao::Colecao),
            item(format!("{:016x}", hash(mensagem)), i18n::traduzir(mensagem), 1),
        ));
    }

    /// Uma verificação ou conferência da coleção acabou.
    pub fn notificar_fim(&mut self, texto: &str, tela: Tela, atencao: bool) {
        let tom = if atencao { Tom::Aviso } else { Tom::Bom };
        let chave = format!("fim:{}", tela.chave());
        self.notificar(Nova::uma(chave, Tipo::Colecao, tom, texto, Alvo::Tela(tela)));
    }

    /// A fila de downloads do Soulseek acabou. Com a esteira ligada, o que baixou vira pedido e é ela que conta.
    pub fn notificar_downloads(&mut self, feitos: usize, falhas: usize) {
        let alvo = || Alvo::Soulseek("downloads".into());
        if feitos > 0 && !self.motor.esteira_ligada() {
            self.notificar(Nova::serie(
                BAIXADOS,
                Tipo::Soulseek,
                Tom::Bom,
                alvo(),
                item("", "", feitos),
            ));
        }
        if falhas > 0 {
            self.notificar(Nova::serie(
                NAO_BAIXARAM,
                Tipo::Soulseek,
                Tom::Erro,
                alvo(),
                item("", "", falhas),
            ));
        }
    }

    pub fn notificar_mensagem(&mut self, previa: String, alvo: String) {
        self.notificar(Nova::serie(
            MENSAGENS,
            Tipo::Mensagens,
            Tom::Bom,
            Alvo::Soulseek(alvo),
            item("", previa, 1),
        ));
    }

    pub fn notificar_desejo(&mut self, texto: String, termo: &str) {
        self.notificar(Nova::uma(
            format!("desejo:{termo}"),
            Tipo::Soulseek,
            Tom::Bom,
            texto,
            Alvo::Soulseek(format!("desejo:{termo}")),
        ));
    }

    pub fn notificar_discos(&mut self, novos: Vec<(String, String)>) {
        for (grupo, nome) in novos {
            self.notificar(Nova::serie(
                DISCOS,
                Tipo::Lancamentos,
                Tom::Bom,
                Alvo::Tela(Tela::Buscar),
                item(grupo, nome, 1),
            ));
        }
    }

    pub fn notificar_sincronizado(&mut self, id: &str, nome: &str, musicas: usize) {
        self.notificar(
            Nova::serie(
                format!("{SINCRONIZADAS}{id}"),
                Tipo::Aparelhos,
                Tom::Bom,
                Alvo::Tela(Tela::Aparelhos),
                item("", "", musicas),
            )
            .com_texto(nome),
        );
    }

    /// Compara a lista de aparelhos de antes com a de agora.
    pub fn notificar_aparelhos(&mut self, antes: &[Aparelho], agora: &[Aparelho]) {
        use sync::aparelhos::EstadoAparelho as E;
        for a in agora {
            let era = antes.iter().find(|x| x.id == a.id).map(|x| x.estado);
            if era == Some(a.estado) {
                continue;
            }
            if a.estado == E::Pendente {
                self.notificar(Nova::serie(
                    PENDENTE,
                    Tipo::Aparelhos,
                    Tom::Aviso,
                    Alvo::Tela(Tela::Aparelhos),
                    item(&a.id, &a.nome, 1),
                ));
                continue;
            }
            self.notificacoes.resolver(PENDENTE, &a.id);
            if a.estado == E::Permitido && matches!(era, None | Some(E::Pendente)) && self.tela != Tela::Aparelhos {
                self.notificar(Nova::uma(
                    format!("aparelhos.pareado:{}", a.id),
                    Tipo::Aparelhos,
                    Tom::Bom,
                    trf!("{nome} pareado", nome = a.nome),
                    Alvo::Tela(Tela::Aparelhos),
                ));
            }
        }
        for a in antes.iter().filter(|a| agora.iter().all(|x| x.id != a.id)) {
            self.notificacoes.resolver(PENDENTE, &a.id);
        }
    }

    /// A mesma versão só é notícia uma vez, mesmo dispensada.
    pub fn notificar_versao(&mut self, versao: &str) {
        if self.motor.config().notificacoes.versao_avisada == versao {
            return;
        }
        let v = versao.to_owned();
        if let Err(e) = self.motor.mudar_config(|c| c.notificacoes.versao_avisada = v) {
            tracing::warn!("notificações: {e}");
        }
        self.notificar(Nova::uma(
            "app.versao",
            Tipo::App,
            Tom::Aviso,
            trf!("Versão {v} disponível", v = versao),
            Alvo::Config(Secao::Sistema),
        ));
    }

    /// Relatos que andaram desde a última olhada.
    pub fn notificar_relatos(&mut self, antes: &[engine::relato::Envio], agora: &[engine::relato::Envio]) {
        use engine::relato::Andamento as A;
        for e in agora {
            let mudou = antes.iter().any(|x| x.id == e.id && x.andamento != e.andamento);
            let titulo = match e.andamento {
                _ if !mudou => continue,
                A::Resolvido => tr!("Seu relato foi resolvido"),
                A::Andamento => tr!("Estou cuidando do seu relato"),
                A::Recusado => tr!("Um relato seu foi recusado"),
                A::NaFila | A::Recebido => continue,
            };
            let tom = if e.andamento == A::Recusado {
                Tom::Aviso
            } else {
                Tom::Bom
            };
            self.notificar(
                Nova::uma(
                    format!("relato:{}", e.id),
                    Tipo::App,
                    tom,
                    titulo,
                    Alvo::Tela(Tela::Feedback),
                )
                .com_texto(&e.titulo),
            );
        }
    }

    // ------------------------------------------------------------------ as ações

    pub fn executar_notificacoes(&mut self, a: &AcaoNotif, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoNotif::Abrir(id) => {
                if let Some(alvo) = self.notificacoes.pega(*id).and_then(alvo) {
                    self.abrir_notificacao(alvo, window, cx);
                }
            }
            AcaoNotif::Dispensar(id) => {
                if self.notificacoes.tirar(|n| n.id == *id) > 0 {
                    if self.notificacoes.no_filtro().next().is_none() {
                        self.notificacoes.filtro = None;
                    }
                    self.avisar_com_desfazer(tr!("Notificação dispensada"), Acao::Notificacoes(AcaoNotif::Devolver));
                }
            }
            AcaoNotif::Limpar => {
                let f = self.notificacoes.filtro.map(Tipo::chave);
                let fora = self.notificacoes.fora.clone();
                let n = self
                    .notificacoes
                    .tirar(|n| !fora.contains(&n.tipo) && f.is_none_or(|f| n.tipo == f));
                self.notificacoes.filtro = None;
                if n > 0 {
                    self.avisar_com_desfazer(
                        plural(n, tr!("notificação dispensada"), tr!("notificações dispensadas")),
                        Acao::Notificacoes(AcaoNotif::Devolver),
                    );
                }
            }
            AcaoNotif::Devolver => {
                if self.notificacoes.devolver(agora())
                    && let Some(a) = self.aviso.as_mut()
                {
                    a.desfazer = None;
                    a.mola.ir(0.0);
                }
            }
            AcaoNotif::Filtro(f) => {
                self.notificacoes.filtro = *f;
                self.notificacoes.mostrar = PAGINA;
                self.notificacoes
                    .rolagem
                    .set_offset(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(0.0)));
            }
            AcaoNotif::Mais => self.notificacoes.mostrar = self.notificacoes.mostrar.max(PAGINA) + PAGINA,
            AcaoNotif::Ligar(t) => {
                let k = t.chave().to_owned();
                let r = self.motor.mudar_config(|c| {
                    let f = &mut c.notificacoes.fora;
                    if f.contains(&k) {
                        f.retain(|x| *x != k);
                    } else {
                        f.push(k);
                    }
                });
                self.notificacoes.fora = self.motor.config().notificacoes.fora.clone();
                if let Err(e) = r {
                    self.avisar(trf!("Não deu para gravar: {e}", e = e), true);
                }
            }
            AcaoNotif::Opcoes(s) => self.abrir_secao_config(*s, window, cx),
        }
        cx.notify();
    }

    fn abrir_secao_config(&mut self, s: Secao, window: &mut Window, cx: &mut Context<Self>) {
        self.ir_pela_aba(Tela::Config, window, cx);
        self.executar(&Acao::Config(crate::telas::config::AcaoConfig::Secao(s)), window, cx);
    }

    pub fn abrir_notificacao(&mut self, alvo: Alvo, window: &mut Window, cx: &mut Context<Self>) {
        match alvo {
            // os discos novos ficam na busca vazia: um texto antigo os esconderia
            Alvo::Tela(Tela::Buscar) => {
                self.ir_pela_aba(Tela::Buscar, window, cx);
                self.busca_nova(window, cx);
            }
            Alvo::Tela(t) => self.ir_pela_aba(t, window, cx),
            Alvo::Config(s) => self.abrir_secao_config(s, window, cx),
            Alvo::Pedidos(f) => {
                self.ir_pela_aba(Tela::Esteira, window, cx);
                self.esteira.filtro = f;
            }
            Alvo::Soulseek(a) => self.abrir_aviso(&a, window, cx),
            Alvo::Pedido(id) => {
                let motor = self.motor.clone();
                cx.tarefa_em(window, async move |this, cx| {
                    let p = cx
                        .background_executor()
                        .rodar(async move { motor.pedido(&id).ok().flatten() })
                        .await;
                    let _ = this.update_in(cx, |me, window, cx| {
                        me.abrir_pedido_ou_album(p, window, cx);
                        cx.notify();
                    });
                })
                .detach();
            }
        }
    }

    /// O álbum que o pedido trouxe, se já está na coleção; senão, o pedido na Esteira.
    fn abrir_pedido_ou_album(
        &mut self,
        p: Option<core_pipeline::pedidos::Pedido>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = p else {
            self.ir_pela_aba(Tela::Esteira, window, cx);
            self.recusar(tr!("Este pedido não está mais na Esteira"));
            return;
        };
        let album = p
            .pasta_album
            .as_ref()
            .filter(|_| ja_chegou(p.estado))
            .and_then(|pasta| self.album_da_pasta(pasta));
        if let Some(a) = album {
            self.executar(&Acao::AbrirAlbum(a), window, cx);
            return;
        }
        self.esteira.filtro = Filtro::TODOS
            .into_iter()
            .find(|f| f.aceita(p.estado))
            .unwrap_or(Filtro::Todos);
        self.esteira.sel = Some(p.id);
        self.esteira.sujo = true;
        self.ir_pela_aba(Tela::Esteira, window, cx);
        self.esteira_ao_mostrar(cx);
    }

    fn album_da_pasta(&self, pasta: &std::path::Path) -> Option<usize> {
        let c = self.colecao.as_ref()?;
        let f = c
            .faixas
            .iter()
            .position(|f| core_pipeline::arquivos::dentro_de(std::path::Path::new(&f.caminho), pasta))?;
        c.albuns.iter().position(|a| a.faixas.contains(&f))
    }

    /// Ctrl Z na lista de notificações.
    pub fn notificacoes_tecla(&mut self, tecla: &str, ctrl: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let da = self.tela == Tela::Notificacoes && ctrl && tecla == "z" && !self.notificacoes.desfazer.is_empty();
        if da {
            self.executar(&Acao::Notificacoes(AcaoNotif::Devolver), window, cx);
        }
        da
    }

    /// A lista de exemplo das capturas: `cheia`, `vazia` ou `longa` (nomes que não cabem).
    #[cfg(feature = "bancada")]
    pub fn notificacoes_demo(&mut self, qual: &str) {
        self.notificacoes = Central {
            carregada: true,
            chegaram: std::mem::take(&mut self.notificacoes.chegaram),
            desde: agora(),
            ..Default::default()
        };
        let agora = agora();
        let longo = "Concerto para violino e orquestra em ré maior, com um nome que não acaba nunca ".repeat(3);
        let c = &mut self.notificacoes;
        let ped = |chave, tom, id: &str, nome: &str, peso| {
            Nova::serie(chave, Tipo::Musicas, tom, Alvo::Pedido(id.into()), item(id, nome, peso))
        };
        let v: Vec<(i64, Nova)> = match qual {
            "vazia" => Vec::new(),
            "longa" => (0..6)
                .flat_map(|i| {
                    [
                        (i, ped(CHEGARAM, Tom::Bom, &format!("l{i}"), &format!("{longo}{i}"), 12)),
                        (
                            i,
                            Nova::uma(
                                format!("erro:{i}"),
                                Tipo::Plugins,
                                Tom::Erro,
                                &longo,
                                Alvo::Tela(Tela::Plugins),
                            )
                            .com_texto(&longo),
                        ),
                    ]
                })
                .collect(),
            _ => {
                let mut v = vec![
                    (
                        9,
                        Nova::uma(
                            "app.versao",
                            Tipo::App,
                            Tom::Aviso,
                            trf!("Versão {v} disponível", v = "9.9.9"),
                            Alvo::Config(Secao::Sistema),
                        ),
                    ),
                    (3, ped(FALHARAM, Tom::Erro, "d1", "Disco que falhou", 1)),
                    (1, ped(CHEGARAM, Tom::Bom, "d2", "Kind of Blue", 5)),
                    (
                        1,
                        Nova::serie(
                            format!("{SINCRONIZADAS}x"),
                            Tipo::Aparelhos,
                            Tom::Bom,
                            Alvo::Tela(Tela::Aparelhos),
                            item("", "", 34),
                        )
                        .com_texto("Celular"),
                    ),
                    (
                        0,
                        Nova::serie(
                            MENSAGENS,
                            Tipo::Mensagens,
                            Tom::Bom,
                            Alvo::Soulseek("privada:maria".into()),
                            item("", "maria: oi, tudo bem?", 1),
                        ),
                    ),
                    (
                        0,
                        Nova::serie(
                            DISCOS,
                            Tipo::Lancamentos,
                            Tom::Bom,
                            Alvo::Tela(Tela::Buscar),
                            item("g", "Artista · Disco novo", 1),
                        ),
                    ),
                    (
                        0,
                        Nova::uma(
                            "fim:verificacoes",
                            Tipo::Colecao,
                            Tom::Aviso,
                            trf!("Verificação concluída: {n} resultado(s) para revisar", n = 8),
                            Alvo::Tela(Tela::Verificacoes),
                        ),
                    ),
                    (0, ped(ESPERANDO, Tom::Aviso, "d3", "Disco com três versões", 1)),
                ];
                v.extend((0..4).map(|i| (0, ped(CHEGARAM, Tom::Bom, &format!("c{i}"), &format!("Disco {i}"), 3))));
                v
            }
        };
        for (dias, n) in v {
            c.anotar(n, agora - dias * 86_400, false);
        }
        c.lista.sort_by_key(|n| std::cmp::Reverse((n.atualizada, n.id)));
        // as de exemplo não vão para o banco
        c.mudaram.clear();
    }
}

fn ja_chegou(e: Estado) -> bool {
    matches!(e, Estado::Pronto | Estado::Sincronizando | Estado::NoCelular)
}

fn gravar(motor: &engine::Motor, v: &[Notificacao], sairam: &[i64]) -> engine::Res<()> {
    let cfg = motor.config();
    let cred = motor.credenciais();
    let mut limpo = Anonimo::novo(&Conhecidos {
        nomes: vec![
            cfg.soulseek.usuario.clone(),
            cfg.lastfm.usuario.clone(),
            cfg.listenbrainz.usuario.clone(),
        ],
        segredos: vec![
            cred.lastfm.chave_api,
            cred.lastfm.segredo,
            cred.lastfm.sessao,
            cred.listenbrainz.token,
            cred.soulseek.senha,
            cred.acoustid.chave,
        ],
        musicas: Vec::new(),
    });
    let v: Vec<Notificacao> = v.iter().cloned().map(|n| para_guardar(n, &mut limpo)).collect();
    motor.com_banco(|b| b.notificacoes_gravar(&v, sairam, agora()))
}

#[cfg(test)]
mod testes {
    use super::*;

    const AGORA: i64 = 1_800_000_000;

    fn central() -> Central {
        Central {
            carregada: true,
            ..Default::default()
        }
    }

    fn chegou(id: &str, musicas: usize) -> Nova {
        Nova::serie(
            CHEGARAM,
            Tipo::Musicas,
            Tom::Bom,
            Alvo::Pedido(id.into()),
            item(id, format!("Disco {id}"), musicas),
        )
    }

    fn erro(texto: &str) -> Nova {
        Nova::erro(Tipo::App, texto, Alvo::Tela(Tela::Inicio))
    }

    #[test]
    fn a_serie_vira_uma_so_e_nao_conta_duas_vezes() {
        let mut c = central();
        assert!(c.anotar(chegou("a", 5), AGORA, false));
        assert!(c.anotar(chegou("b", 7), AGORA + 60, false));
        assert!(!c.anotar(chegou("a", 5), AGORA + 90, false), "o mesmo pedido");
        assert_eq!(c.lista.len(), 1);
        assert_eq!(c.lista[0].quantos, 12);
        assert_eq!(texto(&c.lista[0]), "Disco b · Disco a");
        assert_eq!(c.nao_lidas(), 1);
        // lida há mais de dez minutos: o que chega depois é notícia nova
        c.ver();
        c.anotar(chegou("c", 1), AGORA + 60 + JUNTAR_S + 1, false);
        assert_eq!(c.lista.len(), 2);
        // e a de ontem não cresce hoje
        c.anotar(chegou("d", 1), AGORA + 2 * 86_400, false);
        assert_eq!(c.lista.len(), 3);
    }

    #[test]
    fn erros_diferentes_nao_se_juntam_e_o_mesmo_conta_as_vezes() {
        let mut c = central();
        c.anotar(erro("um"), AGORA, false);
        c.anotar(erro("dois"), AGORA, false);
        c.anotar(erro("um"), AGORA + 5, false);
        assert_eq!(c.lista.len(), 2);
        assert_eq!((c.lista[0].titulo.as_str(), c.lista[0].quantos), ("um", 2));
    }

    #[test]
    fn o_que_se_resolveu_sai_da_serie() {
        let mut c = central();
        let espera = |id: &str| {
            Nova::serie(
                ESPERANDO,
                Tipo::Musicas,
                Tom::Aviso,
                Alvo::Pedido(id.into()),
                item(id, id, 1),
            )
        };
        c.anotar(espera("a"), AGORA, false);
        c.anotar(espera("b"), AGORA, false);
        assert_eq!(alvo(&c.lista[0]), Some(Alvo::Pedidos(Filtro::Esperando)));
        c.resolver(ESPERANDO, "a");
        assert_eq!(c.lista[0].quantos, 1);
        assert_eq!(
            alvo(&c.lista[0]),
            Some(Alvo::Pedido("b".into())),
            "um só: vai direto a ele"
        );
        c.resolver(ESPERANDO, "b");
        assert!(c.lista.is_empty());
    }

    #[test]
    fn ver_marca_como_lidas_e_dispensar_volta_com_desfazer() {
        let mut c = central();
        for i in 0..4 {
            c.anotar(erro(&i.to_string()), AGORA + i, false);
        }
        c.ver();
        assert_eq!((c.nao_lidas(), c.novas.len()), (0, 4));
        let antes = c.lista.clone();
        let id = c.lista[1].id;
        c.tirar(|n| n.id == id);
        c.tirar(|_| true);
        assert!(c.lista.is_empty());
        let (v, sairam) = c.a_gravar().unwrap();
        assert_eq!((v.len(), sairam.len()), (0, 4));
        assert!(c.devolver(AGORA) && c.devolver(AGORA));
        assert_eq!(c.lista, antes, "na ordem de antes");
        assert_eq!(c.a_gravar().unwrap().0.len(), 4, "e volta para o banco");
        assert!(!c.devolver(AGORA));
    }

    #[test]
    fn tipo_desligado_some_da_lista_e_da_conta() {
        let mut c = central();
        c.anotar(erro("um"), AGORA, false);
        c.anotar(chegou("a", 1), AGORA, false);
        assert_eq!(c.tipos(), [Tipo::Musicas, Tipo::App]);
        c.fora = vec!["app".into()];
        assert_eq!((c.nao_lidas(), c.no_filtro().count()), (1, 1));
        assert_eq!(c.tipos(), [Tipo::Musicas]);
    }

    #[test]
    fn o_limite_vale_na_memoria() {
        let mut c = central();
        c.anotar(erro("velha"), AGORA - (DIAS + 1) * 86_400, false);
        for i in 0..MAXIMO + 5 {
            c.anotar(erro(&i.to_string()), AGORA, false);
        }
        assert_eq!(c.lista.len(), MAXIMO);
        assert_eq!(c.lista[0].titulo, (MAXIMO + 4).to_string());
        assert!(c.lista.iter().all(|n| n.titulo != "velha"));
    }

    #[test]
    fn o_que_chega_antes_do_banco_responder_fica_por_cima() {
        let mut c = Central::default();
        c.anotar(chegou("a", 1), AGORA, false);
        assert!(c.a_gravar().is_none());
        let mut antes = central();
        antes.anotar(erro("antiga"), AGORA - 100, false);
        c.carregar(antes.lista, AGORA);
        assert_eq!(c.lista.len(), 2);
        assert_eq!(c.lista[0].chave, CHEGARAM);
        assert_eq!(c.a_gravar().unwrap().0.len(), 1, "só a nova vai para o banco");
    }

    #[test]
    fn agrupa_por_dia() {
        let mut c = central();
        c.anotar(erro("c"), AGORA - 5 * 86_400, false);
        c.anotar(erro("b"), AGORA - 86_400, false);
        c.anotar(erro("a"), AGORA, false);
        c.anotar(erro("a2"), AGORA, false);
        let v: Vec<_> = c.por_dia(AGORA).into_iter().map(|(d, ids)| (d, ids.len())).collect();
        assert_eq!(v, [("Hoje".into(), 2), ("Ontem".into(), 1), ("Há 5 dias".into(), 1)]);
    }

    #[test]
    fn todo_alvo_volta_do_texto() {
        let mut v: Vec<Alvo> = Tela::TODAS.into_iter().map(Alvo::Tela).collect();
        v.extend(Secao::TODAS.into_iter().map(Alvo::Config));
        v.extend(Filtro::TODOS.into_iter().map(Alvo::Pedidos));
        v.push(Alvo::Pedido("00000000000a".into()));
        v.push(Alvo::Soulseek("privada:a:b".into()));
        for a in v {
            assert_eq!(Alvo::de(&a.texto()), Some(a));
        }
        assert_eq!(Alvo::de("tela:nada"), None);
    }

    #[test]
    fn nada_de_ip_conta_ou_mensagem_no_banco() {
        let mut limpo = Anonimo::novo(&Conhecidos {
            nomes: vec!["minhaconta".into()],
            segredos: vec!["s3gr3d0-longo".into()],
            musicas: Vec::new(),
        });
        let mut c = central();
        c.anotar(erro("caiu em 203.0.113.7 com minhaconta e s3gr3d0-longo"), AGORA, false);
        c.anotar(
            Nova::serie(
                MENSAGENS,
                Tipo::Mensagens,
                Tom::Bom,
                Alvo::Soulseek("privada:fulano".into()),
                item("", "fulano: oi", 1),
            ),
            AGORA,
            false,
        );
        let tudo: String = c
            .lista
            .iter()
            .map(|n| format!("{:?}", para_guardar(n.clone(), &mut limpo)))
            .collect();
        for segredo in ["203.0.113.7", "minhaconta", "s3gr3d0", "fulano"] {
            assert!(!tudo.contains(segredo), "{segredo} em {tudo}");
        }
        assert_eq!(sem_codigos("de <ip-1> a <b> e <caminho-12>"), "de … a <b> e …");
    }

    #[test]
    fn os_icones_existem() {
        for t in Tipo::TODOS {
            assert!(
                crate::assets::ICONES
                    .iter()
                    .any(|(n, _)| *n == format!("icons/{}.svg", t.icone())),
                "{}",
                t.icone()
            );
        }
    }
}
