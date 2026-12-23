//! A coleção como as telas a mostram: álbuns, artistas (por tipo), gêneros e pastas, montados na
//! memória a partir das linhas do banco. ~5 mil faixas montam em poucos milissegundos, então as telas
//! ordenam e filtram sem voltar ao banco.
//!
//! Regras do Dopamine: o álbum é a `chave_album` (título + artistas do álbum); os artistas da faixa são
//! separados por `feat.`/`ft.` com as exceções; sem artista do álbum, valem os artistas da faixa.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use core_store::{LinhaColecao, dobrar};

use crate::delimitado::de_delimitado;

pub const ALBUM_DESCONHECIDO: &str = i18n::tr_chave!("Álbum desconhecido");
pub const ARTISTA_DESCONHECIDO: &str = i18n::tr_chave!("Artista desconhecido");
pub const GENERO_DESCONHECIDO: &str = i18n::tr_chave!("Gênero desconhecido");

/// Os nomes de reserva no idioma da interface (R7.15). A coleção é montada com eles; quem compara usa
/// estas funções, não as constantes (que são a chave em português).
pub fn album_desconhecido() -> &'static str {
    i18n::tr(ALBUM_DESCONHECIDO)
}
pub fn artista_desconhecido() -> &'static str {
    i18n::tr(ARTISTA_DESCONHECIDO)
}
pub fn genero_desconhecido() -> &'static str {
    i18n::tr(GENERO_DESCONHECIDO)
}
pub const VARIOS_ARTISTAS: &str = i18n::tr_chave!("Vários artistas");
pub fn varios_artistas() -> &'static str {
    i18n::tr(VARIOS_ARTISTAS)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Faixa {
    pub id: i64,
    pub caminho: String,
    pub titulo: String,
    /// separados (feat., ft.), na ordem das tags
    pub artistas: Vec<String>,
    pub artistas_album: Vec<String>,
    pub album: String,
    pub generos: Vec<String>,
    pub ano: u32,
    pub numero: u32,
    pub disco: u32,
    pub duracao_ms: u64,
    pub formato: String,
    pub taxa: u32,
    pub bits: u32,
    pub kbps: u32,
    pub capa: Option<String>,
    pub adicionada_em: i64,
    pub tocada_vezes: u32,
    pub tocada_em: i64,
    pub amada: bool,
    pub nota: u32,
    /// FLAC falso (o Verificador): os kbps prováveis de onde veio. 0: não é falso, ou não se sabe.
    pub fonte_kbps: u32,
    /// índice em `Colecao::albuns`
    pub album_idx: usize,
    /// texto dobrado (sem acento, minúsculo) de título, artistas e álbum, para o filtro
    pub busca: String,
    /// Outro arquivo da mesma gravação no mesmo álbum (cópia numa pasta de playlist, por exemplo):
    /// o índice da que fica. Cópias não entram no álbum, nos artistas nem na lista de faixas;
    /// continuam nas pastas e nas playlists (retorno R9, itens 11 e 14).
    pub copia_de: Option<usize>,
}

impl Faixa {
    /// (bits, taxa, kbps) para comparar duas cópias: um FLAC falso vale o arquivo com perdas de onde veio.
    pub fn nota_qualidade(&self) -> (u32, u32, u32) {
        if self.fonte_kbps > 0 {
            (0, 0, self.fonte_kbps)
        } else {
            (self.bits, self.taxa, self.kbps)
        }
    }

    /// Título para mostrar: o da tag, ou o nome do arquivo sem extensão.
    pub fn titulo_ou_arquivo(&self) -> &str {
        if self.titulo.trim().is_empty() {
            Path::new(&self.caminho)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&self.caminho)
        } else {
            &self.titulo
        }
    }

    pub fn artistas_texto(&self) -> String {
        if self.artistas.is_empty() {
            artista_desconhecido().into()
        } else {
            self.artistas.join(", ")
        }
    }

    /// "FLAC 24/96", "MP3 320", "FLAC 16/44,1".
    pub fn qualidade(&self) -> String {
        qualidade(&self.formato, self.bits, self.taxa, self.kbps)
    }
}

/// Rótulo curto da qualidade de um arquivo.
pub fn qualidade(formato: &str, bits: u32, taxa: u32, kbps: u32) -> String {
    let f = formato.to_uppercase();
    let perdas = matches!(f.as_str(), "MP3" | "AAC" | "M4A" | "OGG" | "OPUS" | "VORBIS" | "WMA");
    if perdas || bits == 0 {
        if kbps > 0 { format!("{f} {kbps}") } else { f }
    } else {
        let khz = taxa as f32 / 1000.0;
        let khz = if (khz - khz.round()).abs() < 0.05 {
            format!("{}", khz.round() as u32)
        } else {
            format!("{khz:.1}").replace('.', ",")
        };
        format!("{f} {bits}/{khz}")
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Album {
    pub chave: String,
    pub titulo: String,
    /// para mostrar: artistas do álbum, ou os da faixa, ou "Vários artistas"
    pub artista: String,
    pub ano: u32,
    /// índices em `Colecao::faixas`, na ordem do disco
    pub faixas: Vec<usize>,
    pub duracao_ms: u64,
    pub capa: Option<String>,
    pub adicionado: i64,
    pub tocado_em: i64,
    pub tocadas: u32,
    /// a melhor qualidade entre as faixas
    pub qualidade: String,
    pub hi_res: bool,
    pub discos: u32,
    pub busca: String,
    chave_titulo: String,
    chave_artista: String,
}

/// Por que uma versão é a sugerida entre as repetidas (ver [`Colecao::melhor_repetida`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PorQue {
    Qualidade,
    NaoECopia,
    AlbumMaisCompleto,
    TemCapa,
    MaisOuvida,
    /// nada as separa: fica a que chegou primeiro
    Iguais,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Artista {
    pub nome: String,
    pub faixas: Vec<usize>,
    pub albuns: Vec<usize>,
    pub busca: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Genero {
    pub nome: String,
    pub faixas: Vec<usize>,
    pub albuns: Vec<usize>,
    pub busca: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TipoArtista {
    /// quem canta ou toca em cada faixa
    Faixa,
    /// o artista do álbum (sem ele, os da faixa)
    Album,
    Todos,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OrdemAlbum {
    AZ,
    ZA,
    Recentes,
    Artista,
    AnoNovo,
    AnoVelho,
    MaisTocados,
    TocadosAgora,
}

impl OrdemAlbum {
    pub const TODAS: [OrdemAlbum; 8] = [
        OrdemAlbum::Recentes,
        OrdemAlbum::AZ,
        OrdemAlbum::ZA,
        OrdemAlbum::Artista,
        OrdemAlbum::AnoNovo,
        OrdemAlbum::AnoVelho,
        OrdemAlbum::MaisTocados,
        OrdemAlbum::TocadosAgora,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            OrdemAlbum::AZ => i18n::tr!("A a Z"),
            OrdemAlbum::ZA => i18n::tr!("Z a A"),
            OrdemAlbum::Recentes => i18n::tr!("Adicionados há pouco"),
            OrdemAlbum::Artista => i18n::tr!("Artista"),
            OrdemAlbum::AnoNovo => i18n::tr!("Mais novos"),
            OrdemAlbum::AnoVelho => i18n::tr!("Mais antigos"),
            OrdemAlbum::MaisTocados => i18n::tr!("Mais tocados"),
            OrdemAlbum::TocadosAgora => i18n::tr!("Tocados há pouco"),
        }
    }

    pub fn chave(self) -> &'static str {
        match self {
            OrdemAlbum::AZ => "az",
            OrdemAlbum::ZA => "za",
            OrdemAlbum::Recentes => "recentes",
            OrdemAlbum::Artista => "artista",
            OrdemAlbum::AnoNovo => "ano-novo",
            OrdemAlbum::AnoVelho => "ano-velho",
            OrdemAlbum::MaisTocados => "mais-tocados",
            OrdemAlbum::TocadosAgora => "tocados-agora",
        }
    }

    pub fn de_chave(s: &str) -> Option<Self> {
        Self::TODAS.into_iter().find(|o| o.chave() == s)
    }
}

/// Colunas da lista de faixas que ordenam.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColunaFaixa {
    Titulo,
    Artista,
    Album,
    Duracao,
    Qualidade,
    Ano,
    Adicionada,
    Tocadas,
    /// estrelas (R2.5)
    Nota,
}

impl ColunaFaixa {
    pub fn chave(self) -> &'static str {
        match self {
            ColunaFaixa::Titulo => "titulo",
            ColunaFaixa::Artista => "artista",
            ColunaFaixa::Album => "album",
            ColunaFaixa::Duracao => "duracao",
            ColunaFaixa::Qualidade => "qualidade",
            ColunaFaixa::Ano => "ano",
            ColunaFaixa::Adicionada => "adicionada",
            ColunaFaixa::Tocadas => "tocadas",
            ColunaFaixa::Nota => "nota",
        }
    }

    pub fn de_chave(s: &str) -> Option<Self> {
        [
            ColunaFaixa::Titulo,
            ColunaFaixa::Artista,
            ColunaFaixa::Album,
            ColunaFaixa::Duracao,
            ColunaFaixa::Qualidade,
            ColunaFaixa::Ano,
            ColunaFaixa::Adicionada,
            ColunaFaixa::Tocadas,
            ColunaFaixa::Nota,
        ]
        .into_iter()
        .find(|c| c.chave() == s)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Colecao {
    pub faixas: Vec<Faixa>,
    pub albuns: Vec<Album>,
    artistas_faixa: Vec<Artista>,
    artistas_album: Vec<Artista>,
    artistas_todos: Vec<Artista>,
    pub generos: Vec<Genero>,
    pub pastas: Pastas,
    /// Busca que tolera erro de digitação (Dopamine: `useFuzzySearch`).
    pub busca_aproximada: bool,
    /// A lista de faixas mostra uma só de cada música repetida (Dopamine: `hideDuplicateTracks`).
    pub esconder_duplicadas: bool,
    caminhos: Caminhos,
}

/// De caminho para índice em `Colecao::faixas`, sem outra cópia dos caminhos: guarda só o resumo de cada um e
/// confere na própria faixa (um mapa por texto custava uns 100 bytes por faixa).
#[derive(Debug, Clone, Default)]
struct Caminhos {
    sal: std::collections::hash_map::RandomState,
    por_resumo: HashMap<u64, u32>,
    /// os de resumo igual ao de outro caminho (raríssimos)
    choques: Vec<u32>,
}

impl Caminhos {
    fn montar(faixas: &[Faixa]) -> Self {
        let mut c = Self {
            por_resumo: HashMap::with_capacity(faixas.len()),
            ..Self::default()
        };
        for (i, f) in faixas.iter().enumerate() {
            let r = c.resumo(&f.caminho);
            c.guardar(r, i as u32);
        }
        c
    }

    fn resumo(&self, caminho: &str) -> u64 {
        use std::hash::BuildHasher as _;
        self.sal.hash_one(caminho)
    }

    fn guardar(&mut self, resumo: u64, i: u32) {
        if let Some(outro) = self.por_resumo.insert(resumo, i) {
            self.choques.push(outro);
        }
    }

    fn achar(&self, faixas: &[Faixa], caminho: &str) -> Option<usize> {
        let e_ele = |i: &&u32| faixas.get(**i as usize).is_some_and(|f| f.caminho == caminho);
        let achado = self.por_resumo.get(&self.resumo(caminho))?;
        Some(achado)
            .filter(e_ele)
            .or_else(|| self.choques.iter().rev().find(e_ele))
            .map(|&i| i as usize)
    }
}

impl Colecao {
    /// Monta tudo. `raizes` são as pastas vigiadas (para a árvore de pastas).
    pub fn montar(linhas: Vec<LinhaColecao>, separadores: &[&str], excecoes: &[&str], raizes: &[String]) -> Self {
        let conhecidos = crate::agrupar::ArtistasConhecidos::novo(
            linhas.iter().flat_map(|l| limpos(&l.artistas_album)),
            linhas.iter().flat_map(|l| limpos(&l.artistas)),
        );
        let mut faixas: Vec<Faixa> = linhas
            .into_iter()
            .map(|l| {
                let artistas = justo(crate::agrupar::separar_artistas_na_colecao(
                    &limpos(&l.artistas),
                    separadores,
                    excecoes,
                    &conhecidos,
                ));
                let artistas_album = limpos(&l.artistas_album);
                let generos = limpos(&l.generos);
                Faixa {
                    id: l.id,
                    caminho: l.caminho,
                    titulo: l.titulo,
                    artistas,
                    artistas_album,
                    album: l.album,
                    generos,
                    ano: l.ano,
                    numero: l.faixa,
                    disco: l.disco,
                    duracao_ms: l.duracao_ms,
                    formato: l.formato,
                    taxa: l.taxa,
                    bits: l.bits,
                    kbps: l.kbps,
                    capa: l.capa,
                    adicionada_em: l.adicionada_em,
                    tocada_vezes: l.tocada_vezes,
                    tocada_em: l.tocada_em,
                    amada: l.amada,
                    nota: l.nota,
                    fonte_kbps: l.fonte_kbps,
                    album_idx: 0,
                    busca: String::new(),
                    copia_de: None,
                }
                .com_chave(l.chave_album)
            })
            .collect();

        // álbuns, pela chave do Dopamine
        let mut por_chave: HashMap<String, usize> = HashMap::new();
        let mut albuns: Vec<Album> = Vec::new();
        for (i, f) in faixas.iter().enumerate() {
            let chave = &f.busca;
            let a = *por_chave.entry(chave.clone()).or_insert_with(|| {
                albuns.push(Album {
                    chave: chave.clone(),
                    titulo: if f.album.trim().is_empty() {
                        album_desconhecido().into()
                    } else {
                        f.album.clone()
                    },
                    ..Album::default()
                });
                albuns.len() - 1
            });
            albuns[a].faixas.push(i);
        }
        let mut copias: Vec<(usize, usize)> = Vec::new();
        let sem_dados = crate::capa_album::Imagens::default();
        for a in &mut albuns {
            a.faixas.sort_by(|&x, &y| ordem_no_disco(&faixas[x], &faixas[y]));
            let fora = condensar_copias(&faixas, &a.faixas);
            if !fora.is_empty() {
                a.faixas.retain(|i| !fora.iter().any(|(c, _)| c == i));
                copias.extend(fora);
            }
            let mut artistas_album: Vec<String> = Vec::new();
            let mut artistas_faixa: Vec<String> = Vec::new();
            let mut melhor: Option<&Faixa> = None;
            let mut discos = BTreeSet::new();
            for &i in &a.faixas {
                let f = &faixas[i];
                a.duracao_ms += f.duracao_ms;
                a.ano = a.ano.max(f.ano);
                a.adicionado = a.adicionado.max(f.adicionada_em);
                a.tocado_em = a.tocado_em.max(f.tocada_em);
                a.tocadas += f.tocada_vezes;

                if f.disco > 0 {
                    discos.insert(f.disco);
                }
                for n in &f.artistas_album {
                    if !artistas_album.iter().any(|x| x.eq_ignore_ascii_case(n)) {
                        artistas_album.push(n.clone());
                    }
                }
                for n in &f.artistas {
                    if !artistas_faixa.iter().any(|x| x.eq_ignore_ascii_case(n)) {
                        artistas_faixa.push(n.clone());
                    }
                }
                if melhor.is_none_or(|m| f.nota_qualidade() > m.nota_qualidade()) {
                    melhor = Some(f);
                }
            }
            a.artista = if !artistas_album.is_empty() {
                artistas_album.join(", ")
            } else if artistas_faixa.len() > 2 {
                varios_artistas().into()
            } else if artistas_faixa.is_empty() {
                artista_desconhecido().into()
            } else {
                artistas_faixa.join(", ")
            };
            if let Some(m) = melhor {
                a.qualidade = m.qualidade();
                a.hi_res = m.fonte_kbps == 0 && (m.bits > 16 || m.taxa > 48_000);
            }
            // numa coletânea cada faixa traz a capa do seu disco de origem, e a primeira que aparecesse virava a da
            // coletânea (retorno R9, item 12: Tom Waits na "Test Speakers"); ver `capa_album`
            let capas: Vec<Option<&str>> = a.faixas.iter().map(|&i| faixas[i].capa.as_deref()).collect();
            a.capa = crate::capa_album::das_faixas(&capas, crate::capa_album::coletanea(&a.artista), &sem_dados).capa;
            a.discos = discos.len().max(1) as u32;
            a.chave_titulo = dobrar(&a.titulo);
            a.chave_artista = dobrar(&a.artista);
            a.busca = format!("{} {}", a.chave_titulo, a.chave_artista);
            a.faixas.shrink_to_fit();
            a.chave_titulo.shrink_to_fit();
            a.chave_artista.shrink_to_fit();
            a.busca.shrink_to_fit();
        }
        for (ai, a) in albuns.iter().enumerate() {
            for &i in &a.faixas {
                faixas[i].album_idx = ai;
            }
        }
        for (c, fica) in copias {
            faixas[c].copia_de = Some(fica);
            faixas[c].album_idx = faixas[fica].album_idx;
        }
        for f in &mut faixas {
            f.busca = dobrar(&format!(
                "{} {} {}",
                f.titulo_ou_arquivo(),
                f.artistas.join(" "),
                f.album
            ));
            f.busca.shrink_to_fit();
        }
        faixas.shrink_to_fit();
        albuns.shrink_to_fit();
        let caminhos = Caminhos::montar(&faixas);

        let artistas_faixa = agrupar(&faixas, |f| f.artistas.clone());
        let artistas_album = agrupar(&faixas, |f| {
            if f.artistas_album.is_empty() {
                f.artistas.clone()
            } else {
                f.artistas_album.clone()
            }
        });
        let artistas_todos = agrupar(&faixas, |f| {
            let mut v = f.artistas_album.clone();
            for a in &f.artistas {
                if !v.iter().any(|x| x.eq_ignore_ascii_case(a)) {
                    v.push(a.clone());
                }
            }
            v
        });
        let generos = agrupar(&faixas, |f| f.generos.clone())
            .into_iter()
            .map(|a| Genero {
                nome: a.nome,
                faixas: a.faixas,
                albuns: a.albuns,
                busca: a.busca,
            })
            .collect();
        let pastas = Pastas::montar(raizes, &faixas);
        Self {
            faixas,
            albuns,
            artistas_faixa,
            artistas_album,
            artistas_todos,
            busca_aproximada: false,
            esconder_duplicadas: false,
            generos,
            pastas,
            caminhos,
        }
    }

    /// O índice, em `faixas`, da faixa deste arquivo.
    pub fn indice_do_caminho(&self, caminho: &str) -> Option<usize> {
        self.caminhos.achar(&self.faixas, caminho)
    }

    /// Ordena ignorando palavras do começo do nome ("The Beatles" entra no B). O nome mostrado não
    /// muda; só as chaves de ordem dos álbuns (pelo artista) e a ordem das listas de artistas.
    pub fn aplicar_prefixos(&mut self, prefixos: &[String]) {
        if prefixos.is_empty() {
            return;
        }
        for a in &mut self.albuns {
            a.chave_artista = dobrar(sem_prefixo(&a.artista, prefixos));
        }
        for lista in [
            &mut self.artistas_faixa,
            &mut self.artistas_album,
            &mut self.artistas_todos,
        ] {
            lista.sort_by_cached_key(|a| (a.nome.is_empty(), dobrar(sem_prefixo(&a.nome, prefixos))));
        }
    }

    pub fn artistas(&self, tipo: TipoArtista) -> &[Artista] {
        match tipo {
            TipoArtista::Faixa => &self.artistas_faixa,
            TipoArtista::Album => &self.artistas_album,
            TipoArtista::Todos => &self.artistas_todos,
        }
    }

    /// Índices dos álbuns na ordem pedida, só os que casam com `filtro` (vazio: todos).
    pub fn albuns_em(&self, ordem: OrdemAlbum, filtro: &str) -> Vec<usize> {
        let mut v = filtrar(
            self.albuns.iter().map(|a| a.busca.as_str()),
            filtro,
            self.busca_aproximada,
        );
        self.ordenar_albuns(&mut v, ordem);
        v
    }

    pub fn ordenar_albuns(&self, v: &mut [usize], ordem: OrdemAlbum) {
        let a = &self.albuns;
        let az = |x: usize, y: usize| {
            desconhecido_por_ultimo(&a[x].titulo, &a[y].titulo, album_desconhecido())
                .then_with(|| a[x].chave_titulo.cmp(&a[y].chave_titulo))
                .then_with(|| a[x].chave_artista.cmp(&a[y].chave_artista))
        };
        match ordem {
            OrdemAlbum::AZ => v.sort_by(|&x, &y| az(x, y)),
            OrdemAlbum::ZA => v.sort_by(|&x, &y| az(y, x)),
            OrdemAlbum::Recentes => v.sort_by(|&x, &y| a[y].adicionado.cmp(&a[x].adicionado).then_with(|| az(x, y))),
            OrdemAlbum::Artista => v.sort_by(|&x, &y| {
                desconhecido_por_ultimo(&a[x].artista, &a[y].artista, artista_desconhecido())
                    .then_with(|| a[x].chave_artista.cmp(&a[y].chave_artista))
                    .then_with(|| a[x].ano.cmp(&a[y].ano))
                    .then_with(|| az(x, y))
            }),
            OrdemAlbum::AnoNovo => v.sort_by(|&x, &y| a[y].ano.cmp(&a[x].ano).then_with(|| az(x, y))),
            OrdemAlbum::AnoVelho => v.sort_by(|&x, &y| {
                // sem ano vai para o fim
                (a[x].ano == 0)
                    .cmp(&(a[y].ano == 0))
                    .then_with(|| a[x].ano.cmp(&a[y].ano))
                    .then_with(|| az(x, y))
            }),
            OrdemAlbum::MaisTocados => v.sort_by(|&x, &y| a[y].tocadas.cmp(&a[x].tocadas).then_with(|| az(x, y))),
            OrdemAlbum::TocadosAgora => v.sort_by(|&x, &y| a[y].tocado_em.cmp(&a[x].tocado_em).then_with(|| az(x, y))),
        }
    }

    /// Artistas de um tipo em ordem alfabética (desconhecido no fim), filtrados.
    pub fn artistas_em(&self, tipo: TipoArtista, filtro: &str) -> Vec<usize> {
        let lista = self.artistas(tipo);
        filtrar(lista.iter().map(|a| a.busca.as_str()), filtro, self.busca_aproximada)
    }

    pub fn generos_em(&self, filtro: &str) -> Vec<usize> {
        filtrar(
            self.generos.iter().map(|g| g.busca.as_str()),
            filtro,
            self.busca_aproximada,
        )
    }

    /// Faixas ordenadas por uma coluna; `desc` inverte. Empates seguem álbum, disco e número.
    pub fn faixas_em(&self, coluna: ColunaFaixa, desc: bool, filtro: &str) -> Vec<usize> {
        let mut v = filtrar(
            self.faixas.iter().map(|f| f.busca.as_str()),
            filtro,
            self.busca_aproximada,
        );
        v.retain(|&i| self.faixas[i].copia_de.is_none());
        let f = &self.faixas;
        let al = &self.albuns;
        let desempate = |x: usize, y: usize| {
            al[f[x].album_idx]
                .chave_titulo
                .cmp(&al[f[y].album_idx].chave_titulo)
                .then_with(|| ordem_no_disco(&f[x], &f[y]))
        };
        // o texto dobrado de cada faixa, uma vez só (dentro da comparação eram duas Strings novas por par)
        let mut textos: Vec<String> = Vec::new();
        if matches!(coluna, ColunaFaixa::Titulo | ColunaFaixa::Artista) {
            textos.resize(f.len(), String::new());
            for &i in &v {
                textos[i] = if coluna == ColunaFaixa::Titulo {
                    dobrar(f[i].titulo_ou_arquivo())
                } else {
                    dobrar(&f[i].artistas_texto())
                };
            }
        }
        v.sort_by(|&x, &y| {
            let o = match coluna {
                ColunaFaixa::Titulo | ColunaFaixa::Artista => textos[x].cmp(&textos[y]),
                ColunaFaixa::Album => Ordering::Equal,
                ColunaFaixa::Duracao => f[x].duracao_ms.cmp(&f[y].duracao_ms),
                ColunaFaixa::Qualidade => (f[x].bits, f[x].taxa, f[x].kbps).cmp(&(f[y].bits, f[y].taxa, f[y].kbps)),
                ColunaFaixa::Ano => f[x].ano.cmp(&f[y].ano),
                ColunaFaixa::Adicionada => f[x].adicionada_em.cmp(&f[y].adicionada_em),
                ColunaFaixa::Tocadas => f[x].tocada_vezes.cmp(&f[y].tocada_vezes),
                ColunaFaixa::Nota => f[x].nota.cmp(&f[y].nota),
            };
            let o = if desc { o.reverse() } else { o };
            o.then_with(|| desempate(x, y))
        });
        if self.esconder_duplicadas {
            self.sem_duplicadas(&mut v);
        }
        v
    }

    /// Para a tela de busca: as faixas que casam com `filtro`, a grafia mais perto primeiro (o título igual,
    /// depois começando, depois a palavra inteira... e o que só a busca aproximada acha por último). Dentro
    /// do mesmo grau, as mais tocadas primeiro.
    pub fn faixas_por_proximidade(&self, filtro: &str) -> Vec<usize> {
        let mut v = self.faixas_em(ColunaFaixa::Tocadas, true, filtro);
        let f = &self.faixas;
        v.sort_by_cached_key(|&i| {
            let artistas = f[i].artistas_texto();
            proximidade_item(filtro, f[i].titulo_ou_arquivo(), &[&artistas, &f[i].album])
        });
        v
    }

    /// Os álbuns pela proximidade do título (depois do artista); empate: os mais tocados.
    pub fn albuns_por_proximidade(&self, filtro: &str) -> Vec<usize> {
        let mut v = self.albuns_em(OrdemAlbum::MaisTocados, filtro);
        let a = &self.albuns;
        v.sort_by_cached_key(|&i| proximidade_item(filtro, &a[i].titulo, &[&a[i].artista]));
        v
    }

    /// Os artistas pela proximidade do nome; empate: ordem alfabética.
    pub fn artistas_por_proximidade(&self, tipo: TipoArtista, filtro: &str) -> Vec<usize> {
        let mut v = self.artistas_em(tipo, filtro);
        let l = self.artistas(tipo);
        v.sort_by_cached_key(|&i| proximidade(filtro, &l[i].nome));
        v
    }

    /// Grupos da mesma gravação guardada mais de uma vez: mesmo título, mesmos artistas e duração a até
    /// 2 s. Em cada grupo a de melhor qualidade vem primeiro; os grupos seguem a ordem alfabética.
    pub fn repetidas(&self) -> Vec<Vec<usize>> {
        let f = &self.faixas;
        let mut por: HashMap<(String, String), Vec<usize>> = HashMap::new();
        for (i, x) in f.iter().enumerate() {
            if !x.titulo.trim().is_empty() && !x.artistas.is_empty() && x.duracao_ms > 0 {
                por.entry((dobrar(&x.titulo), dobrar(&x.artistas_texto())))
                    .or_default()
                    .push(i);
            }
        }
        let mut saida = Vec::new();
        for (k, mut v) in por.into_iter().filter(|(_, v)| v.len() > 1) {
            v.sort_by_key(|&i| f[i].duracao_ms);
            // corta onde a duração salta: versão de rádio e versão do disco não são a mesma
            let mut grupo: Vec<usize> = Vec::new();
            for i in v {
                if grupo.first().is_some_and(|&g| f[i].duracao_ms - f[g].duracao_ms > 2000) {
                    saida.push((k.clone(), std::mem::take(&mut grupo)));
                }
                grupo.push(i);
            }
            saida.push((k, grupo));
        }
        saida.retain(|(_, g)| g.len() > 1);
        for (_, g) in &mut saida {
            g.sort_by_key(|&i| {
                (
                    std::cmp::Reverse((f[i].bits, f[i].taxa, f[i].kbps)),
                    f[i].copia_de.is_some(),
                    f[i].caminho.clone(),
                )
            });
        }
        saida.sort();
        saida.into_iter().map(|(_, g)| g).collect()
    }

    /// Qual versão de um grupo de repetidas vale a pena guardar, e por quê. `None` só no grupo vazio.
    pub fn melhor_repetida(&self, g: &[usize]) -> Option<(usize, PorQue)> {
        let f = &self.faixas;
        // entre arquivos sem perdas o bitrate só diz o quanto comprimiu
        let qualidade = |i: usize| match f[i].nota_qualidade() {
            (0, _, k) => (0, 0, k),
            (b, t, _) => (b, t, 0),
        };
        let no_album = |i: usize| self.albuns.get(f[i].album_idx).map_or(0, |a| a.faixas.len());
        // cada critério corta os candidatos; o primeiro que separa alguém é o motivo
        type Nota<'a> = (PorQue, Box<dyn Fn(usize) -> (u64, u64, u64) + 'a>);
        let criterios: [Nota; 5] = [
            (
                PorQue::Qualidade,
                Box::new(|i| {
                    let (b, t, k) = qualidade(i);
                    (b.into(), t.into(), k.into())
                }),
            ),
            (
                PorQue::NaoECopia,
                Box::new(|i| (u64::from(f[i].copia_de.is_none()), 0, 0)),
            ),
            (PorQue::AlbumMaisCompleto, Box::new(|i| (no_album(i) as u64, 0, 0))),
            (PorQue::TemCapa, Box::new(|i| (u64::from(f[i].capa.is_some()), 0, 0))),
            (PorQue::MaisOuvida, Box::new(|i| (f[i].tocada_vezes.into(), 0, 0))),
        ];
        let mut v = g.to_vec();
        let mut motivo = None;
        for (q, nota) in &criterios {
            let teto = v.iter().map(|&i| nota(i)).max()?;
            let antes = v.len();
            v.retain(|&i| nota(i) == teto);
            if v.len() < antes && motivo.is_none() {
                motivo = Some(*q);
            }
        }
        let i = v
            .into_iter()
            .min_by_key(|&i| (f[i].adicionada_em, f[i].caminho.clone()))?;
        Some((i, motivo.unwrap_or(PorQue::Iguais)))
    }

    /// Tira as repetidas (mesmo título, mesmos artistas, duração a menos de 2 s), ficando com a de
    /// melhor qualidade, na posição da primeira que apareceu.
    pub fn sem_duplicadas(&self, v: &mut Vec<usize>) {
        let f = &self.faixas;
        let chave = |i: usize| {
            (
                dobrar(f[i].titulo_ou_arquivo()),
                dobrar(&f[i].artistas_texto()),
                (f[i].duracao_ms + 1000) / 2000,
            )
        };
        let mut melhor: HashMap<(String, String, u64), usize> = HashMap::new();
        for &i in v.iter() {
            let k = chave(i);
            match melhor.get_mut(&k) {
                Some(m) => {
                    if f[i].nota_qualidade() > f[*m].nota_qualidade() {
                        *m = i;
                    }
                }
                None => {
                    melhor.insert(k, i);
                }
            }
        }
        let mut vistos = std::collections::HashSet::new();
        let mut saida = Vec::with_capacity(melhor.len());
        for &i in v.iter() {
            let k = chave(i);
            if vistos.insert(k.clone())
                && let Some(&m) = melhor.get(&k)
            {
                saida.push(m);
            }
        }
        *v = saida;
    }

    /// Álbuns de um artista, do mais novo ao mais antigo.
    pub fn albuns_do_artista(&self, a: &Artista) -> Vec<usize> {
        let mut v = a.albuns.clone();
        self.ordenar_albuns(&mut v, OrdemAlbum::AnoNovo);
        v
    }
}

impl Faixa {
    /// Guarda a chave do álbum no campo de busca até os álbuns serem montados.
    fn com_chave(mut self, chave: String) -> Self {
        self.busca = chave;
        self
    }
}

/// Valores de um campo delimitado, sem os vazios.
fn limpos(s: &str) -> Vec<String> {
    let v = de_delimitado(s)
        .into_iter()
        .map(|x| x.trim().to_owned())
        .filter(|x| !x.is_empty())
        .collect();
    justo(v)
}

/// Sem folga: um `Vec` que cresce reserva lugar para quatro valores, e quase toda faixa tem um só (três listas
/// por faixa: ~200 bytes à toa em cada uma).
fn justo(mut v: Vec<String>) -> Vec<String> {
    v.shrink_to_fit();
    for s in &mut v {
        s.shrink_to_fit();
    }
    v
}

fn ordem_no_disco(x: &Faixa, y: &Faixa) -> Ordering {
    x.disco
        .cmp(&y.disco)
        .then_with(|| (x.numero == 0).cmp(&(y.numero == 0)))
        .then_with(|| x.numero.cmp(&y.numero))
        .then_with(|| dobrar(x.titulo_ou_arquivo()).cmp(&dobrar(y.titulo_ou_arquivo())))
        .then_with(|| x.caminho.cmp(&y.caminho))
}

fn desconhecido_por_ultimo(a: &str, b: &str, desconhecido: &str) -> Ordering {
    (a == desconhecido).cmp(&(b == desconhecido))
}

/// Agrupa faixas por nomes (artistas ou gêneros), sem diferenciar maiúsculas. O nome mostrado é a
/// primeira grafia vista. Faixas sem nome entram no grupo "desconhecido", que fica por último.
/// Cópias da mesma gravação dentro de um álbum: mesmo título (sem caixa nem acento), mesmo disco e
/// duração a menos de 2 s. Fica a de melhor qualidade; no empate, a que está na pasta com mais faixas
/// do álbum (a pasta do disco, não a de uma playlist). Devolve (cópia, a que fica).
fn condensar_copias(faixas: &[Faixa], do_album: &[usize]) -> Vec<(usize, usize)> {
    let pasta = |i: usize| {
        let c = &faixas[i].caminho;
        c.rfind(['/', '\\']).map_or("", |p| &c[..p]).to_owned()
    };
    let mut na_pasta: HashMap<String, usize> = HashMap::new();
    for &i in do_album {
        *na_pasta.entry(pasta(i)).or_default() += 1;
    }
    let mut grupos: Vec<Vec<usize>> = Vec::new();
    let mut por_titulo: HashMap<(String, u32), Vec<usize>> = HashMap::new();
    for &i in do_album {
        let f = &faixas[i];
        let gs = por_titulo.entry((dobrar(f.titulo_ou_arquivo()), f.disco)).or_default();
        match gs
            .iter()
            .find(|&&g| faixas[grupos[g][0]].duracao_ms.abs_diff(f.duracao_ms) <= 2000)
        {
            Some(&g) => grupos[g].push(i),
            None => {
                gs.push(grupos.len());
                grupos.push(vec![i]);
            }
        }
    }
    let mut fora = Vec::new();
    for g in grupos.into_iter().filter(|g| g.len() > 1) {
        let fica = *g
            .iter()
            .max_by_key(|&&i| {
                let f = &faixas[i];
                (
                    f.nota_qualidade(),
                    na_pasta.get(&pasta(i)).copied().unwrap_or(0),
                    std::cmp::Reverse(i),
                )
            })
            .expect("grupo não vazio");
        fora.extend(g.into_iter().filter(|&i| i != fica).map(|i| (i, fica)));
    }
    fora
}

fn agrupar(faixas: &[Faixa], nomes: impl Fn(&Faixa) -> Vec<String>) -> Vec<Artista> {
    let mut por_nome: HashMap<String, usize> = HashMap::new();
    let mut grupos: Vec<Artista> = Vec::new();
    for (i, f) in faixas.iter().enumerate() {
        if f.copia_de.is_some() {
            continue;
        }
        let mut v = nomes(f);
        if v.is_empty() {
            v.push(String::new());
        }
        for n in v {
            let k = dobrar(&n);
            let g = *por_nome.entry(k.clone()).or_insert_with(|| {
                grupos.push(Artista {
                    nome: n.clone(),
                    busca: k,
                    ..Artista::default()
                });
                grupos.len() - 1
            });
            let gr = &mut grupos[g];
            if gr.faixas.last() != Some(&i) {
                gr.faixas.push(i);
            }
            // a faixa seguinte quase sempre é do mesmo álbum; as repetidas saem no fim (o `contains` a cada
            // faixa era quadrático: 500 mil faixas levavam minutos, achado da bancada)
            if gr.albuns.last() != Some(&f.album_idx) {
                gr.albuns.push(f.album_idx);
            }
        }
    }
    for g in &mut grupos {
        let mut vistos = std::collections::HashSet::with_capacity(g.albuns.len());
        g.albuns.retain(|a| vistos.insert(*a));
        g.albuns.shrink_to_fit();
        g.faixas.shrink_to_fit();
        g.busca.shrink_to_fit();
    }
    grupos.sort_by(|a, b| {
        a.nome
            .is_empty()
            .cmp(&b.nome.is_empty())
            .then_with(|| a.busca.cmp(&b.busca))
    });
    grupos
}

/// O nome sem o primeiro prefixo que casar (sem caixa, seguido de espaço): "The Cure" → "Cure".
pub fn sem_prefixo<'a>(nome: &'a str, prefixos: &[String]) -> &'a str {
    for p in prefixos {
        let p = p.trim();
        if p.is_empty() || nome.len() <= p.len() + 1 {
            continue;
        }
        if let (Some(cabeca), Some(resto)) = (nome.get(..p.len()), nome.get(p.len()..))
            && cabeca.eq_ignore_ascii_case(p)
            && resto.starts_with(' ')
        {
            return resto.trim_start();
        }
    }
    nome
}

/// Quão perto a grafia de `texto` está do que foi buscado; menor é mais perto. 0: igual; 1: começa com;
/// 2: todas as palavras aparecem inteiras; 3: todas começam palavras; 4: todas aparecem dentro de palavras;
/// 7: só a busca aproximada acha; 9: não casa. Caixa, acento e pontuação não contam ("Wave" = "wave!").
pub fn proximidade(filtro: &str, texto: &str) -> u8 {
    let q = dobrar(filtro);
    let t = dobrar(texto);
    let palavras = |s: &str| -> Vec<String> {
        s.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let (qp, tp) = (palavras(&q), palavras(&t));
    if qp.is_empty() {
        return 9;
    }
    if qp == tp {
        0
    } else if tp.len() > qp.len() && tp[..qp.len()] == qp[..] {
        1
    } else if qp.iter().all(|p| tp.contains(p)) {
        2
    } else if qp.iter().all(|p| tp.iter().any(|w| w.starts_with(p.as_str()))) {
        3
    } else if qp.iter().all(|p| t.contains(p.as_str())) {
        4
    } else if qp.iter().all(|p| t.contains(p.as_str()) || casa_aproximado(p, &t)) {
        7
    } else {
        9
    }
}

/// A proximidade de um item com um texto principal (o título; o nome) e outros (artista, álbum): o que casa
/// no principal vem antes; depois o que casa nos outros (5 inteiro, 6 pedaço); por fim o aproximado.
pub fn proximidade_item(filtro: &str, principal: &str, outros: &[&str]) -> u8 {
    let p = proximidade(filtro, principal);
    if p <= 4 {
        return p;
    }
    let o = outros.iter().map(|s| proximidade(filtro, s)).min().unwrap_or(9);
    if o <= 4 {
        return 5 + u8::from(o >= 2);
    }
    if o <= 7 || p <= 7 {
        return 7 + u8::from(p > 7);
    }
    // as palavras espalhadas entre os campos ("jobim wave")
    let tudo = format!("{principal} {}", outros.join(" "));
    6 + 2 * u8::from(proximidade(filtro, &tudo) > 4)
}

/// Índices cujo texto dobrado contém todas as palavras do filtro (em qualquer ordem).
fn filtrar<'a>(textos: impl Iterator<Item = &'a str>, filtro: &str, aproximada: bool) -> Vec<usize> {
    let palavras: Vec<String> = dobrar(filtro).split_whitespace().map(str::to_owned).collect();
    textos
        .enumerate()
        .filter(|(_, t)| {
            palavras
                .iter()
                .all(|p| t.contains(p.as_str()) || (aproximada && casa_aproximado(p, t)))
        })
        .map(|(i, _)| i)
        .collect()
}

/// Uma palavra da busca casa com alguma palavra do texto com até um erro (dois a partir de oito
/// letras): letra trocada, sobrando, faltando ou duas vizinhas invertidas. Palavras curtas (menos
/// de 4 letras) só casam exatas, para não encher a lista de ruído.
pub fn casa_aproximado(p: &str, texto: &str) -> bool {
    let n = p.chars().count();
    if n < 4 {
        return false;
    }
    let max = if n >= 8 { 2 } else { 1 };
    let p: Vec<char> = p.chars().collect();
    texto.split(|c: char| !c.is_alphanumeric()).any(|w| {
        let w: Vec<char> = w.chars().collect();
        // a palavra inteira, ou o começo dela do tamanho do que foi digitado ("beethovn" em
        // "beethovens")
        distancia(&p, &w, max) <= max || (w.len() > p.len() && distancia(&p, &w[..p.len()], max) <= max)
    })
}

/// Distância de Damerau-Levenshtein (com transposição de vizinhas), parando cedo acima de `max`.
fn distancia(a: &[char], b: &[char], max: usize) -> usize {
    let (n, m) = (a.len(), b.len());
    if n.abs_diff(m) > max {
        return max + 1;
    }
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, linha) in d.iter_mut().enumerate() {
        linha[0] = i;
    }
    for (j, c) in d[0].iter_mut().enumerate() {
        *c = j;
    }
    for i in 1..=n {
        let mut menor = usize::MAX;
        for j in 1..=m {
            let custo = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + custo);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = v;
            menor = menor.min(v);
        }
        if menor > max {
            return max + 1;
        }
    }
    d[n][m]
}

/// A árvore de pastas que têm música, a partir das pastas vigiadas. Montada só com os caminhos do
/// banco: navegar não toca o disco.
#[derive(Debug, Clone, Default)]
pub struct Pastas {
    pub raizes: Vec<String>,
    filhas: HashMap<String, BTreeSet<String>>,
    diretas: HashMap<String, Vec<usize>>,
    total: HashMap<String, usize>,
}

impl Pastas {
    fn montar(raizes: &[String], faixas: &[Faixa]) -> Self {
        let mut p = Pastas {
            raizes: raizes.to_vec(),
            ..Self::default()
        };
        for (i, f) in faixas.iter().enumerate() {
            let Some(dir) = Path::new(&f.caminho).parent() else {
                continue;
            };
            let dir_s = dir.to_string_lossy().to_string();
            p.diretas.entry(dir_s).or_default().push(i);
            let raiz = raizes
                .iter()
                .filter(|r| dir.starts_with(Path::new(r.as_str())))
                .max_by_key(|r| r.len());
            let mut atual = Some(dir);
            while let Some(d) = atual {
                let ds = d.to_string_lossy().to_string();
                *p.total.entry(ds.clone()).or_default() += 1;
                if raiz.is_some_and(|r| Path::new(r.as_str()) == d) {
                    break;
                }
                let pai = d.parent();
                match (pai, raiz) {
                    (Some(pai), Some(_)) => {
                        p.filhas
                            .entry(pai.to_string_lossy().to_string())
                            .or_default()
                            .insert(ds);
                    }
                    _ => break,
                }
                atual = pai;
            }
        }
        for v in p.diretas.values_mut() {
            v.sort_by(|&x, &y| ordem_no_disco(&faixas[x], &faixas[y]));
        }
        p
    }

    /// Subpastas com música, em ordem alfabética, com o total de faixas abaixo de cada uma.
    pub fn filhas(&self, dir: &str) -> Vec<(String, usize)> {
        let mut v: Vec<(String, usize)> = self
            .filhas
            .get(dir)
            .map(|s| {
                s.iter()
                    .map(|d| (d.clone(), self.total.get(d).copied().unwrap_or(0)))
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by_key(|(d, _)| dobrar(nome_da_pasta(d)));
        v
    }

    /// Faixas direto nesta pasta, na ordem do disco.
    pub fn faixas(&self, dir: &str) -> &[usize] {
        self.diretas.get(dir).map_or(&[], Vec::as_slice)
    }

    /// Todas as faixas desta pasta e das de baixo, pasta por pasta em ordem alfabética.
    pub fn faixas_abaixo(&self, dir: &str) -> Vec<usize> {
        let mut v = self.faixas(dir).to_vec();
        for (filha, _) in self.filhas(dir) {
            v.extend(self.faixas_abaixo(&filha));
        }
        v
    }

    pub fn total(&self, dir: &str) -> usize {
        self.total.get(dir).copied().unwrap_or(0)
    }
}

pub fn nome_da_pasta(caminho: &str) -> &str {
    Path::new(caminho)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(caminho)
}

#[cfg(test)]
mod testes_busca {
    use super::*;

    #[test]
    fn aproximada_tolera_um_erro_e_ignora_palavras_curtas() {
        assert!(casa_aproximado("beethovn", "ludwig van beethoven"));
        assert!(casa_aproximado("radiohaed", "radiohead the bends"));
        assert!(casa_aproximado("coltrnae", "john coltrane"), "vizinhas trocadas");
        assert!(casa_aproximado("beatl", "the beatles"), "começo de palavra");
        assert!(
            casa_aproximado("machuca", "para machuchar meu coracao"),
            "erro na própria tag"
        );
        assert!(!casa_aproximado("abc", "abd"), "curta só exata");
        assert!(!casa_aproximado("madonna", "metallica"));
        assert_eq!(
            filtrar(["the beatles", "metallica"].into_iter(), "beatels", true),
            vec![0]
        );
        assert!(filtrar(["the beatles"].into_iter(), "beatels", false).is_empty());
    }
}

#[cfg(test)]
mod testes_prefixos {
    use super::sem_prefixo;

    #[test]
    fn tira_so_o_prefixo_inteiro() {
        let p = vec!["The".to_owned(), "Los".to_owned()];
        assert_eq!(sem_prefixo("The Cure", &p), "Cure");
        assert_eq!(sem_prefixo("the beatles", &p), "beatles");
        assert_eq!(sem_prefixo("Theatre of Tragedy", &p), "Theatre of Tragedy");
        assert_eq!(sem_prefixo("The", &p), "The");
        assert_eq!(sem_prefixo("Los Hermanos", &p), "Hermanos");
        assert_eq!(sem_prefixo("Ásgeir", &p), "Ásgeir");
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::agrupar::{SEPARADORES_PADRAO, chave_album};
    use crate::delimitado::para_delimitado;

    #[allow(clippy::too_many_arguments)]
    fn linha(
        id: i64,
        caminho: &str,
        titulo: &str,
        artistas: &[&str],
        album_artista: &[&str],
        album: &str,
        ano: u32,
        disco_faixa: (u32, u32),
    ) -> LinhaColecao {
        LinhaColecao {
            id,
            caminho: caminho.into(),
            titulo: titulo.into(),
            artistas: para_delimitado(artistas),
            artistas_album: para_delimitado(album_artista),
            album: album.into(),
            chave_album: chave_album(album, album_artista),
            generos: para_delimitado(&["Rock"]),
            ano,
            disco: disco_faixa.0,
            faixa: disco_faixa.1,
            duracao_ms: 200_000,
            formato: "FLAC".into(),
            taxa: 44_100,
            bits: 16,
            adicionada_em: id,
            ..LinhaColecao::default()
        }
    }

    /// "wave" acha "Wave" (Jobim, nunca tocada) primeiro, mesmo com "Water..." muito tocadas que só a
    /// busca aproximada acha; o que casa só no artista ou no álbum vem depois do que casa no título.
    #[test]
    fn busca_poe_a_grafia_mais_perto_primeiro() {
        let mut linhas = vec![
            linha(
                1,
                "a/1.flac",
                "Waters of March",
                &["Antônio Carlos Jobim"],
                &[],
                "Stone Flower",
                1970,
                (1, 1),
            ),
            linha(2, "a/2.flac", "Salt Water", &["Ed Sheeran"], &[], "+", 2011, (1, 2)),
            linha(
                3,
                "b/3.flac",
                "Wave",
                &["Antônio Carlos Jobim"],
                &[],
                "Wave",
                1967,
                (1, 1),
            ),
            linha(4, "b/4.flac", "Brazilian Wave", &["Fulano"], &[], "Outro", 1999, (1, 2)),
            linha(
                5,
                "c/5.flac",
                "Wavelength",
                &["Van Morrison"],
                &[],
                "Wavelength",
                1978,
                (1, 1),
            ),
            linha(6, "d/6.flac", "Mojave", &["Fulano"], &[], "Wave Days", 2000, (1, 1)),
            linha(7, "e/7.flac", "Wave!", &["Outro"], &[], "Coisas", 2001, (1, 1)),
        ];
        linhas[0].tocada_vezes = 50;
        linhas[1].tocada_vezes = 40;
        linhas[6].tocada_vezes = 3;
        let mut c = Colecao::montar(linhas, &[], &[], &[]);
        c.busca_aproximada = true;
        let titulos: Vec<&str> = c
            .faixas_por_proximidade("wave")
            .iter()
            .map(|&i| c.faixas[i].titulo.as_str())
            .collect();
        assert_eq!(
            titulos,
            [
                "Wave!",
                "Wave",
                "Brazilian Wave",
                "Wavelength",
                "Mojave",
                "Waters of March",
                "Salt Water"
            ],
            "igual (a mais tocada antes), palavra inteira, começo de palavra, só no álbum, aproximadas"
        );
        // o fuzzy continua: sem ele as "Water" somem
        c.busca_aproximada = false;
        assert_eq!(c.faixas_por_proximidade("wave").len(), 5);
        let albuns: Vec<&str> = c
            .albuns_por_proximidade("wave")
            .iter()
            .map(|&i| c.albuns[i].titulo.as_str())
            .collect();
        assert_eq!(albuns[0], "Wave");
        assert_eq!(proximidade("aguas de marco", "Águas de Março"), 0, "sem acento");
        assert_eq!(proximidade("wave", "Wave (Remastered)"), 1);
        assert_eq!(proximidade("jobim wave", "Wave"), 9);
        assert_eq!(
            proximidade_item("jobim wave", "Wave", &["Antônio Carlos Jobim", "Wave"]),
            6,
            "espalhadas"
        );
    }

    /// Caminho de teste escrito no estilo do Windows, com o separador da plataforma onde roda.
    fn cp(s: &str) -> String {
        s.replace('\\', std::path::MAIN_SEPARATOR_STR)
    }

    /// Retorno R9, itens 11 e 14: a mesma faixa na pasta do disco e em duas pastas de playlist vira
    /// uma só no álbum, no artista e na lista; as cópias continuam nas pastas.
    #[test]
    fn copias_da_mesma_faixa_viram_uma() {
        let l = |id, c: &str, t: &str, n| linha(id, &cp(c), t, &["Thundercat"], &[], "Drunk", 2017, (1, n));
        let mut linhas = vec![
            l(1, r"D:\m\flacs\All\137 - Them Changes.flac", "Them Changes", 10),
            l(2, r"D:\m\flacs\Drunk\10 Them Changes.flac", "Them Changes", 10),
            l(3, r"D:\m\flacs\Drunk\11 Where I'm Going.flac", "Where I'm Going", 11),
            l(4, r"D:\m\flacs\1 grama\10 - Them Changes.flac", "them changes", 10),
        ];
        linhas[3].duracao_ms = 201_500; // outra codificação, quase a mesma duração
        let c = Colecao::montar(linhas, &[], &[], &[]);
        assert_eq!(c.albuns.len(), 1);
        let a = &c.albuns[0];
        assert_eq!(a.faixas.len(), 2);
        // fica a da pasta do disco (mesma qualidade; a pasta tem mais faixas do álbum)
        let fica = a
            .faixas
            .iter()
            .copied()
            .find(|&i| c.faixas[i].titulo == "Them Changes")
            .unwrap();
        assert!(c.faixas[fica].caminho.contains("Drunk"));
        assert_eq!(c.faixas_em(ColunaFaixa::Titulo, false, "").len(), 2);
        assert_eq!(c.artistas(TipoArtista::Faixa)[0].faixas.len(), 2);
        assert_eq!(c.faixas.iter().filter(|f| f.copia_de == Some(fica)).count(), 2);
    }

    #[test]
    fn coletanea_sem_capa_de_uma_faixa_so() {
        let l = |id, t: &str, a: &str, capa: &str| {
            let mut x = linha(
                id,
                &cp(&format!(r"D:\m\VA\{t}.flac")),
                t,
                &[a],
                &[],
                "Test Speakers",
                2007,
                (1, id as u32),
            );
            x.capa = (!capa.is_empty()).then(|| capa.to_owned());
            x
        };
        let c = Colecao::montar(
            vec![
                l(1, "Uh Uh", "Thundercat", ""),
                l(2, "Spoon", "Can", ""),
                l(3, "Hope", "Tom Waits", "waits.jpg"),
            ],
            &[],
            &[],
            &[],
        );
        assert_eq!(c.albuns[0].capa, None);
        let c = Colecao::montar(
            vec![l(1, "A", "X", "d.jpg"), l(2, "B", "X", "d.jpg"), l(3, "C", "X", "")],
            &[],
            &[],
            &[],
        );
        assert_eq!(c.albuns[0].capa.as_deref(), Some("d.jpg"));
    }

    fn colecao() -> Colecao {
        let linhas = vec![
            linha(
                1,
                &cp(r"D:\m\Radiohead\OK Computer\02.flac"),
                "Paranoid Android",
                &["Radiohead"],
                &[],
                "OK Computer",
                1997,
                (1, 2),
            ),
            linha(
                2,
                &cp(r"D:\m\Radiohead\OK Computer\01.flac"),
                "Airbag",
                &["Radiohead"],
                &[],
                "OK Computer",
                1997,
                (1, 1),
            ),
            linha(
                3,
                &cp(r"D:\m\Elis\Elis & Tom\01.flac"),
                "Águas de Março",
                &["Elis Regina", "Tom Jobim"],
                &["Elis Regina"],
                "Elis & Tom",
                1974,
                (1, 1),
            ),
            linha(
                4,
                &cp(r"D:\m\Vários\Hits\01.flac"),
                "Um",
                &["A feat. B"],
                &[],
                "Hits",
                2001,
                (0, 0),
            ),
            linha(
                5,
                &cp(r"D:\m\Vários\Hits\02.flac"),
                "Dois",
                &["C"],
                &[],
                "Hits",
                2001,
                (0, 0),
            ),
            linha(
                6,
                &cp(r"D:\m\Vários\Hits\03.flac"),
                "Três",
                &["D"],
                &[],
                "Hits",
                2001,
                (0, 0),
            ),
            LinhaColecao {
                generos: String::new(),
                ..linha(7, &cp(r"D:\m\solto.flac"), "", &[], &[], "", 0, (0, 0))
            },
        ];
        let mut c = Colecao::montar(linhas, SEPARADORES_PADRAO, &[], &[cp(r"D:\m")]);
        c.faixas[0].bits = 24;
        c.faixas[0].taxa = 96_000;
        c
    }

    #[test]
    fn albuns_agrupados_na_ordem_do_disco() {
        let c = colecao();
        assert_eq!(c.albuns.len(), 4);
        let ok = c.albuns.iter().find(|a| a.titulo == "OK Computer").unwrap();
        let titulos: Vec<&str> = ok.faixas.iter().map(|&i| c.faixas[i].titulo.as_str()).collect();
        assert_eq!(titulos, ["Airbag", "Paranoid Android"]);
        assert_eq!(ok.artista, "Radiohead");
        assert_eq!(ok.duracao_ms, 400_000);
        let hits = c.albuns.iter().find(|a| a.titulo == "Hits").unwrap();
        assert_eq!(hits.artista, VARIOS_ARTISTAS, "4 artistas de faixa e nenhum do álbum");
        let elis = c.albuns.iter().find(|a| a.titulo == "Elis & Tom").unwrap();
        assert_eq!(elis.artista, "Elis Regina", "o artista do álbum vence");
        assert!(c.albuns.iter().any(|a| a.titulo == ALBUM_DESCONHECIDO));
        for (ai, a) in c.albuns.iter().enumerate() {
            assert!(a.faixas.iter().all(|&i| c.faixas[i].album_idx == ai));
        }
    }

    #[test]
    fn ordens_de_album() {
        let c = colecao();
        let nomes = |o| -> Vec<String> { c.albuns_em(o, "").iter().map(|&i| c.albuns[i].titulo.clone()).collect() };
        assert_eq!(
            nomes(OrdemAlbum::AZ),
            ["Elis & Tom", "Hits", "OK Computer", ALBUM_DESCONHECIDO]
        );
        assert_eq!(nomes(OrdemAlbum::AnoNovo)[0], "Hits");
        assert_eq!(
            nomes(OrdemAlbum::AnoVelho),
            ["Elis & Tom", "OK Computer", "Hits", ALBUM_DESCONHECIDO]
        );
        assert_eq!(
            nomes(OrdemAlbum::Recentes)[0],
            ALBUM_DESCONHECIDO,
            "adicionada por último"
        );
        assert_eq!(
            c.albuns_em(OrdemAlbum::AZ, "agua").len(),
            0,
            "o filtro de álbum olha título e artista"
        );
        assert_eq!(c.albuns_em(OrdemAlbum::AZ, "elis").len(), 1);
        for o in OrdemAlbum::TODAS {
            assert_eq!(OrdemAlbum::de_chave(o.chave()), Some(o));
        }
    }

    #[test]
    fn artistas_por_tipo_separados_e_sem_acento() {
        let c = colecao();
        let nomes = |t| -> Vec<String> { c.artistas(t).iter().map(|a| a.nome.clone()).collect() };
        let faixa = nomes(TipoArtista::Faixa);
        assert!(
            faixa.contains(&"A".to_string()) && faixa.contains(&"B".to_string()),
            "feat. separa: {faixa:?}"
        );
        assert!(faixa.contains(&"Tom Jobim".to_string()));
        assert_eq!(faixa.last().unwrap(), "", "desconhecido por último");
        let album = nomes(TipoArtista::Album);
        assert!(album.contains(&"Elis Regina".to_string()));
        assert!(!album.contains(&"Tom Jobim".to_string()), "Tom só é artista de faixa");
        let todos = nomes(TipoArtista::Todos);
        assert!(todos.contains(&"Tom Jobim".to_string()) && todos.contains(&"Elis Regina".to_string()));
        let elis = c
            .artistas(TipoArtista::Todos)
            .iter()
            .find(|a| a.nome == "Elis Regina")
            .unwrap();
        assert_eq!(elis.faixas.len(), 1);
        assert_eq!(c.artistas_em(TipoArtista::Faixa, "jobim").len(), 1);
    }

    #[test]
    fn faixas_por_coluna_e_filtro_sem_acento() {
        let c = colecao();
        let v = c.faixas_em(ColunaFaixa::Titulo, false, "");
        assert_eq!(c.faixas[v[0]].titulo, "Águas de Março", "Á ordena como A");
        let q = c.faixas_em(ColunaFaixa::Qualidade, true, "");
        assert_eq!(c.faixas[q[0]].titulo, "Paranoid Android");
        assert_eq!(c.faixas[q[0]].qualidade(), "FLAC 24/96");
        assert_eq!(c.faixas_em(ColunaFaixa::Titulo, false, "marco elis").len(), 1);
        assert_eq!(
            c.faixas[c.faixas_em(ColunaFaixa::Titulo, false, "solto")[0]].titulo_ou_arquivo(),
            "solto"
        );
    }

    #[test]
    fn acha_a_faixa_pelo_caminho_ate_com_resumos_iguais() {
        let c = colecao();
        for (i, f) in c.faixas.iter().enumerate() {
            assert_eq!(c.indice_do_caminho(&f.caminho), Some(i));
        }
        assert_eq!(c.indice_do_caminho("nao/existe.flac"), None);
        // todos com o mesmo resumo: quem decide é o caminho
        let mut m = Caminhos::default();
        let faixas = &c.faixas[..3];
        for (i, f) in faixas.iter().enumerate() {
            let r = m.resumo(&faixas[0].caminho);
            m.guardar(r, i as u32);
            assert!(i == 0 || f.caminho != faixas[0].caminho);
        }
        assert_eq!(m.achar(faixas, &faixas[0].caminho), Some(0));
        let r = m.resumo("nao/existe.flac");
        m.guardar(r, 2);
        assert_eq!(m.achar(faixas, "nao/existe.flac"), None);
    }

    /// A memória de uma biblioteca grande: nenhum texto nem lista de cada faixa com lugar sobrando.
    #[test]
    fn a_colecao_nao_guarda_folga() {
        let c = colecao();
        for f in &c.faixas {
            for v in [&f.artistas, &f.artistas_album, &f.generos] {
                assert_eq!(v.capacity(), v.len(), "{}", f.caminho);
            }
            assert_eq!(f.busca.capacity(), f.busca.len());
        }
        for a in &c.albuns {
            assert_eq!(a.faixas.capacity(), a.faixas.len());
            assert_eq!(a.busca.capacity(), a.busca.len());
        }
        for a in c.artistas(TipoArtista::Todos) {
            assert_eq!(a.faixas.capacity(), a.faixas.len());
            assert_eq!(a.albuns.capacity(), a.albuns.len());
        }
    }

    /// A ordem com o texto dobrado de antemão é a mesma de dobrar a cada comparação.
    #[test]
    fn a_ordem_do_titulo_e_do_artista_nao_mudou() {
        let c = colecao();
        let f = &c.faixas;
        for desc in [false, true] {
            for (coluna, texto) in [
                (
                    ColunaFaixa::Titulo,
                    (|f| dobrar(f.titulo_ou_arquivo())) as fn(&Faixa) -> String,
                ),
                (ColunaFaixa::Artista, |f| dobrar(&f.artistas_texto())),
            ] {
                let mut v: Vec<usize> = (0..f.len()).filter(|&i| f[i].copia_de.is_none()).collect();
                v.sort_by(|&x, &y| {
                    let o = texto(&f[x]).cmp(&texto(&f[y]));
                    (if desc { o.reverse() } else { o })
                        .then_with(|| {
                            let t = |i: usize| &c.albuns[f[i].album_idx].chave_titulo;
                            t(x).cmp(t(y))
                        })
                        .then_with(|| ordem_no_disco(&f[x], &f[y]))
                });
                assert_eq!(c.faixas_em(coluna, desc, ""), v);
            }
        }
    }

    #[test]
    fn generos_e_pastas() {
        let c = colecao();
        assert_eq!(c.generos.len(), 2, "Rock e o desconhecido");
        let raiz = &cp(r"D:\m");
        let filhas = c.pastas.filhas(raiz);
        let nomes: Vec<&str> = filhas.iter().map(|(d, _)| nome_da_pasta(d)).collect();
        assert_eq!(nomes, ["Elis", "Radiohead", "Vários"]);
        assert_eq!(filhas[1].1, 2);
        assert_eq!(c.pastas.total(raiz), 7);
        assert_eq!(c.pastas.faixas(raiz).len(), 1, "solto.flac fica na raiz");
        let tudo = c.pastas.faixas_abaixo(raiz);
        assert_eq!(tudo.len(), 7);
        assert_eq!(
            c.faixas[tudo[0]].titulo_ou_arquivo(),
            "solto",
            "as da própria pasta primeiro"
        );
        let ok = cp(&format!(r"{raiz}\Radiohead\OK Computer"));
        let t: Vec<&str> = c
            .pastas
            .faixas(&ok)
            .iter()
            .map(|&i| c.faixas[i].titulo.as_str())
            .collect();
        assert_eq!(t, ["Airbag", "Paranoid Android"]);
    }

    #[test]
    fn rotulo_de_qualidade() {
        assert_eq!(qualidade("flac", 16, 44_100, 0), "FLAC 16/44,1");
        assert_eq!(qualidade("FLAC", 24, 96_000, 0), "FLAC 24/96");
        assert_eq!(qualidade("MP3", 0, 44_100, 320), "MP3 320");
        assert_eq!(qualidade("opus", 0, 48_000, 0), "OPUS");
    }
}

#[cfg(test)]
mod testes_duplicadas {
    use super::*;
    use crate::agrupar::chave_album;
    use crate::delimitado::para_delimitado;

    fn l(id: i64, titulo: &str, album: &str, dur: u64, bits: u32) -> LinhaColecao {
        LinhaColecao {
            id,
            caminho: format!("m{id}.flac"),
            titulo: titulo.into(),
            artistas: para_delimitado(&["Chet Baker"]),
            album: album.into(),
            chave_album: chave_album::<&str>(album, &[]),
            duracao_ms: dur,
            formato: "FLAC".into(),
            taxa: 44_100,
            bits,
            adicionada_em: id,
            ..LinhaColecao::default()
        }
    }

    #[test]
    fn um_flac_falso_perde_do_mp3_de_verdade() {
        let falso = LinhaColecao {
            fonte_kbps: 128,
            ..l(1, "Almost Blue", "Um", 200_000, 16)
        };
        let mp3 = LinhaColecao {
            caminho: "m2.mp3".into(),
            formato: "MP3".into(),
            kbps: 320,
            ..l(2, "Almost Blue", "Outro", 200_000, 0)
        };
        let c = Colecao::montar(vec![falso, mp3], &[], &[], &[]);
        let id = |i: usize| c.faixas[i].id;
        assert_eq!(
            c.melhor_repetida(&[0, 1]).map(|(i, q)| (id(i), q)),
            Some((2, PorQue::Qualidade))
        );
        let mut v = vec![0, 1];
        c.sem_duplicadas(&mut v);
        assert_eq!(v.into_iter().map(id).collect::<Vec<_>>(), [2]);
        assert!(!crate::facetas::sem_perdas(&c.faixas[0]));
    }

    #[test]
    fn repetida_fica_a_de_melhor_qualidade_no_lugar_da_primeira() {
        let c = Colecao::montar(
            vec![
                l(1, "Tenderly", "Coletânea", 399_000, 16),
                l(2, "Almost Blue", "Coletânea", 250_000, 16),
                l(3, "tenderly", "Original", 399_800, 24),
                l(4, "Tenderly", "Ao vivo", 460_000, 24),
            ],
            &[],
            &[],
            &[],
        );
        let mut v: Vec<usize> = (0..c.faixas.len()).collect();
        let id = |i: usize| c.faixas[i].id;
        v.sort_by_key(|&i| id(i));
        c.sem_duplicadas(&mut v);
        let ids: Vec<i64> = v.iter().map(|&i| id(i)).collect();
        assert_eq!(
            ids,
            vec![3, 2, 4],
            "a de 24 bits toma o lugar; a ao vivo dura mais e fica"
        );
    }

    #[test]
    fn grupos_de_repetidas_com_a_melhor_primeiro() {
        let c = Colecao::montar(
            vec![
                l(1, "Tenderly", "Coletânea", 399_000, 16),
                l(2, "Almost Blue", "Coletânea", 250_000, 16),
                l(3, "tenderly", "Original", 399_800, 24),
                l(4, "Tenderly", "Ao vivo", 460_000, 24),
                l(5, "Almost Blue", "Coletânea", 250_500, 16),
            ],
            &[],
            &[],
            &[],
        );
        let ids: Vec<Vec<i64>> = c
            .repetidas()
            .iter()
            .map(|g| g.iter().map(|&i| c.faixas[i].id).collect())
            .collect();
        assert_eq!(ids, vec![vec![2, 5], vec![3, 1]]);
        // a sugerida e o motivo
        let sugere = |c: &Colecao| {
            c.repetidas()
                .iter()
                .map(|g| c.melhor_repetida(g).map(|(i, q)| (c.faixas[i].id, q)))
                .collect::<Vec<_>>()
        };
        assert_eq!(sugere(&c)[1], Some((3, PorQue::Qualidade)));
        let mut c2 = c.clone();
        for f in &mut c2.faixas {
            // o bitrate de um arquivo sem perdas não é qualidade
            (f.bits, f.taxa) = (16, 44_100);
            f.kbps = 900 + f.id as u32;
            (f.album_idx, f.copia_de) = (0, None);
            f.adicionada_em = f.id;
        }
        assert_eq!(sugere(&c2)[0], Some((2, PorQue::Iguais)));
        c2.faixas.iter_mut().for_each(|f| f.tocada_vezes = u32::from(f.id == 5));
        assert_eq!(sugere(&c2)[0], Some((5, PorQue::MaisOuvida)));
        assert_eq!(c2.melhor_repetida(&[]), None);
        let csv = crate::playlist_io::exportar_colecao(&c.faixas, crate::playlist_io::Formato::Csv, None);
        assert_eq!(csv.lines().count(), 6);
        let colunas = csv.lines().next().unwrap().split(',').count();
        assert!(csv.lines().all(|x| x.split(',').count() == colunas));
    }
}
