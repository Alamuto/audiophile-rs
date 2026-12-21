//! Ogg (RFC 3533) só no que o Opus precisa: gravar páginas (o gravador de Opus, A11) e trocar o
//! comentário (`OpusTags`, RFC 7845) de um arquivo pronto, para o ReplayGain do álbum e as tags.
//!
//! O comentário é trocado no lugar quando o pacote novo tem o mesmo tamanho do antigo: o gravador deixa
//! uma folga no fim do `OpusTags` (dados extras com o primeiro bit 0, que a RFC deixa descartar), e a
//! troca come ou devolve folga para manter o tamanho. Sem folga suficiente, o arquivo é regravado inteiro
//! (páginas renumeradas, CRC refeito) num `.part` e renomeado no fim.

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Folga deixada no fim do `OpusTags` para trocas no lugar.
pub const FOLGA: usize = 512;
/// Uma página guarda no máximo 255 segmentos.
const SEGMENTOS: usize = 255;

const fn tabela_crc() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut r = (i as u32) << 24;
        let mut j = 0;
        while j < 8 {
            r = if r & 0x8000_0000 != 0 {
                (r << 1) ^ 0x04c1_1db7
            } else {
                r << 1
            };
            j += 1;
        }
        t[i] = r;
        i += 1;
    }
    t
}
static CRC: [u32; 256] = tabela_crc();

/// CRC do Ogg: polinômio 0x04c11db7, sem reflexão, começa em 0.
pub fn crc(dados: &[u8]) -> u32 {
    dados
        .iter()
        .fold(0u32, |c, &b| (c << 8) ^ CRC[((c >> 24) as u8 ^ b) as usize])
}

pub const CONTINUA: u8 = 0x01;
pub const COMECO: u8 = 0x02;
pub const FIM: u8 = 0x04;

/// Uma página lida ou a gravar.
#[derive(Debug, Clone, PartialEq)]
pub struct Pagina {
    pub marcas: u8,
    /// −1 = nenhum pacote termina nesta página.
    pub granulo: i64,
    pub serie: u32,
    pub sequencia: u32,
    pub segmentos: Vec<u8>,
    pub corpo: Vec<u8>,
}

impl Pagina {
    pub fn bytes(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(27 + self.segmentos.len() + self.corpo.len());
        v.extend_from_slice(b"OggS");
        v.push(0);
        v.push(self.marcas);
        v.extend_from_slice(&self.granulo.to_le_bytes());
        v.extend_from_slice(&self.serie.to_le_bytes());
        v.extend_from_slice(&self.sequencia.to_le_bytes());
        v.extend_from_slice(&[0; 4]);
        v.push(self.segmentos.len() as u8);
        v.extend_from_slice(&self.segmentos);
        v.extend_from_slice(&self.corpo);
        let c = crc(&v);
        v[22..26].copy_from_slice(&c.to_le_bytes());
        v
    }

    /// O último pacote da página continua na próxima?
    fn termina_aberta(&self) -> bool {
        self.segmentos.last() == Some(&255)
    }

    /// Lê a próxima página; `Ok(None)` no fim limpo do arquivo.
    pub fn ler(r: &mut impl Read) -> io::Result<Option<Pagina>> {
        let mut cab = [0u8; 27];
        match r.read_exact(&mut cab[..1]) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e),
        }
        r.read_exact(&mut cab[1..])?;
        if &cab[..4] != b"OggS" || cab[4] != 0 {
            return Err(invalido("página Ogg sem a assinatura OggS"));
        }
        let n = cab[26] as usize;
        let mut segmentos = vec![0u8; n];
        r.read_exact(&mut segmentos)?;
        let tamanho: usize = segmentos.iter().map(|&s| s as usize).sum();
        let mut corpo = vec![0u8; tamanho];
        r.read_exact(&mut corpo)?;
        let p = Pagina {
            marcas: cab[5],
            granulo: i64::from_le_bytes(cab[6..14].try_into().unwrap()),
            serie: u32::from_le_bytes(cab[14..18].try_into().unwrap()),
            sequencia: u32::from_le_bytes(cab[18..22].try_into().unwrap()),
            segmentos,
            corpo,
        };
        if p.bytes()[22..26] != cab[22..26] {
            return Err(invalido("página Ogg com CRC errado"));
        }
        Ok(Some(p))
    }
}

impl EscritorOgg<std::io::BufWriter<std::fs::File>> {
    /// Manda ao arquivo as páginas já fechadas; devolve quantos bytes ele tem.
    pub fn escoar(&mut self) -> io::Result<u64> {
        self.saida.flush()?;
        Ok(self.saida.get_ref().metadata()?.len())
    }
}

fn invalido(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_owned())
}

/// Monta páginas a partir de pacotes, para um fluxo lógico só.
pub struct EscritorOgg<W: Write> {
    saida: W,
    serie: u32,
    sequencia: u32,
    segmentos: Vec<u8>,
    corpo: Vec<u8>,
    granulo: i64,
    continua: bool,
    comeco: bool,
}

impl<W: Write> EscritorOgg<W> {
    pub fn novo(saida: W, serie: u32) -> Self {
        EscritorOgg {
            saida,
            serie,
            sequencia: 0,
            segmentos: Vec::new(),
            corpo: Vec::new(),
            granulo: -1,
            continua: false,
            comeco: true,
        }
    }

    /// Acrescenta um pacote que termina no grânulo `granulo`. Páginas cheias (255 segmentos) saem sozinhas.
    pub fn pacote(&mut self, dados: &[u8], granulo: i64) -> io::Result<()> {
        let inteiros = dados.len() / 255;
        let mut pos = 0;
        for i in 0..=inteiros {
            if self.segmentos.len() == SEGMENTOS {
                self.gravar_pagina(false)?;
                self.continua = i > 0;
            }
            let n = if i < inteiros { 255 } else { dados.len() % 255 };
            self.segmentos.push(n as u8);
            self.corpo.extend_from_slice(&dados[pos..pos + n]);
            pos += n;
        }
        self.granulo = granulo;
        Ok(())
    }

    /// Fecha a página atual (se tiver algo). `fim` marca a última do fluxo.
    pub fn fluir(&mut self, fim: bool) -> io::Result<()> {
        if !self.segmentos.is_empty() {
            self.gravar_pagina(fim)?;
        }
        Ok(())
    }

    /// Há segmentos esperando na página atual.
    pub fn pendente(&self) -> bool {
        !self.segmentos.is_empty()
    }

    fn gravar_pagina(&mut self, fim: bool) -> io::Result<()> {
        let mut marcas = 0;
        if self.continua {
            marcas |= CONTINUA;
        }
        if self.comeco {
            marcas |= COMECO;
        }
        if fim {
            marcas |= FIM;
        }
        let p = Pagina {
            marcas,
            granulo: if self.granulo_nao_fechou() { -1 } else { self.granulo },
            serie: self.serie,
            sequencia: self.sequencia,
            segmentos: std::mem::take(&mut self.segmentos),
            corpo: std::mem::take(&mut self.corpo),
        };
        self.saida.write_all(&p.bytes())?;
        self.sequencia += 1;
        self.comeco = false;
        self.continua = false;
        Ok(())
    }

    /// Página que só tem o começo de um pacote (nenhum pacote termina nela): grânulo −1.
    fn granulo_nao_fechou(&self) -> bool {
        // só um segmento-terminador (< 255) fecha um pacote
        !self.segmentos.iter().any(|&s| s < 255)
    }

    pub fn terminar(mut self) -> io::Result<W> {
        self.saida.flush()?;
        Ok(self.saida)
    }
}

// Comentário do Opus ------------------------------------------------------------------------------

/// O `OpusTags` separado em partes.
#[derive(Debug, Clone, PartialEq)]
pub struct OpusTags {
    pub fornecedor: Vec<u8>,
    /// Linhas `CHAVE=valor`, como no comentário do FLAC (`flac_comentario`).
    pub linhas: Vec<Vec<u8>>,
    /// Dados binários depois dos comentários que precisam ficar (primeiro bit 1).
    pub guardar: Vec<u8>,
}

impl OpusTags {
    pub fn analisar(p: &[u8]) -> io::Result<OpusTags> {
        let ruim = || invalido("OpusTags malformado");
        if p.len() < 16 || &p[..8] != b"OpusTags" {
            return Err(ruim());
        }
        let mut pos = 8;
        let u32_em = |pos: &mut usize| -> io::Result<usize> {
            let v = p.get(*pos..*pos + 4).ok_or_else(ruim)?;
            *pos += 4;
            Ok(u32::from_le_bytes(v.try_into().unwrap()) as usize)
        };
        let n = u32_em(&mut pos)?;
        let fornecedor = p.get(pos..pos + n).ok_or_else(ruim)?.to_vec();
        pos += n;
        let total = u32_em(&mut pos)?;
        let mut linhas = Vec::with_capacity(total.min(1024));
        for _ in 0..total {
            let n = u32_em(&mut pos)?;
            linhas.push(p.get(pos..pos + n).ok_or_else(ruim)?.to_vec());
            pos += n;
        }
        let resto = &p[pos..];
        let guardar = if resto.first().is_some_and(|b| b & 1 == 1) {
            resto.to_vec()
        } else {
            Vec::new()
        };
        Ok(OpusTags {
            fornecedor,
            linhas,
            guardar,
        })
    }

    /// O pacote, com `folga` bytes zerados no fim (ignorada se houver dados a guardar).
    pub fn pacote(&self, folga: usize) -> Vec<u8> {
        let mut v = Vec::with_capacity(self.tamanho_base() + folga);
        v.extend_from_slice(b"OpusTags");
        v.extend_from_slice(&(self.fornecedor.len() as u32).to_le_bytes());
        v.extend_from_slice(&self.fornecedor);
        v.extend_from_slice(&(self.linhas.len() as u32).to_le_bytes());
        for l in &self.linhas {
            v.extend_from_slice(&(l.len() as u32).to_le_bytes());
            v.extend_from_slice(l);
        }
        if self.guardar.is_empty() {
            v.resize(v.len() + folga, 0);
        } else {
            v.extend_from_slice(&self.guardar);
        }
        v
    }

    fn tamanho_base(&self) -> usize {
        8 + 4 + self.fornecedor.len() + 4 + self.linhas.iter().map(|l| 4 + l.len()).sum::<usize>() + self.guardar.len()
    }
}

/// Os cabeçalhos de um Ogg Opus: o pacote `OpusHead`, o `OpusTags` e as páginas que o carregam.
struct Cabecalhos {
    cabeca: Pagina,
    tags: Vec<(u64, Pagina)>,
    pacote_tags: Vec<u8>,
    /// Onde começa a primeira página de áudio.
    audio: u64,
}

fn ler_cabecalhos(r: &mut (impl Read + Seek)) -> io::Result<Cabecalhos> {
    let cabeca = Pagina::ler(r)?.ok_or_else(|| invalido("arquivo Ogg vazio"))?;
    if !cabeca.corpo.starts_with(b"OpusHead") || cabeca.termina_aberta() || cabeca.segmentos.len() != 1 {
        return Err(invalido("não é um Ogg Opus de um fluxo só"));
    }
    let mut tags = Vec::new();
    let mut pacote = Vec::new();
    loop {
        let pos = r.stream_position()?;
        let p = Pagina::ler(r)?.ok_or_else(|| invalido("o OpusTags acaba no meio"))?;
        if p.serie != cabeca.serie {
            return Err(invalido("Ogg com mais de um fluxo"));
        }
        pacote.extend_from_slice(&p.corpo);
        let aberta = p.termina_aberta();
        // o OpusTags termina a página dele; o áudio começa numa página nova (RFC 7845, 3)
        let fecha = p.segmentos.iter().any(|&s| s < 255);
        if fecha && p.segmentos.iter().position(|&s| s < 255) != Some(p.segmentos.len() - 1) {
            return Err(invalido("áudio na mesma página do OpusTags"));
        }
        tags.push((pos, p));
        if !aberta {
            break;
        }
    }
    let audio = r.stream_position()?;
    Ok(Cabecalhos {
        cabeca,
        tags,
        pacote_tags: pacote,
        audio,
    })
}

/// Lê o `OpusTags` de um arquivo.
pub fn ler_tags(caminho: &Path) -> io::Result<OpusTags> {
    let mut f = BufReader::new(File::open(caminho)?);
    OpusTags::analisar(&ler_cabecalhos(&mut f)?.pacote_tags)
}

/// Divide `pacote` em páginas com os mesmos tamanhos de corpo das `antigas` (mesmo tamanho total).
fn mesmas_paginas(antigas: &[(u64, Pagina)], pacote: &[u8]) -> Vec<(u64, Pagina)> {
    let mut pos = 0;
    antigas
        .iter()
        .map(|(onde, p)| {
            let n = p.corpo.len();
            let novo = Pagina {
                corpo: pacote[pos..pos + n].to_vec(),
                ..p.clone()
            };
            pos += n;
            (*onde, novo)
        })
        .collect()
}

/// Lacing de um pacote inteiro, em páginas novas a partir de `sequencia`.
fn paginas_novas(pacote: &[u8], serie: u32, sequencia: u32) -> Vec<Pagina> {
    let mut v: Vec<u8> = Vec::new();
    let mut esc = EscritorOgg::novo(&mut v, serie);
    esc.sequencia = sequencia;
    esc.comeco = false;
    esc.pacote(pacote, 0).expect("memória");
    esc.fluir(false).expect("memória");
    let mut r = io::Cursor::new(v);
    std::iter::from_fn(|| Pagina::ler(&mut r).expect("acabou de gravar")).collect()
}

/// Troca as linhas do comentário. `mudar` devolve `false` se não mudou nada (o arquivo não é tocado).
/// Devolve se gravou.
pub fn editar_tags(caminho: &Path, mudar: impl FnOnce(&mut Vec<Vec<u8>>) -> bool) -> io::Result<bool> {
    let mut f = File::options().read(true).write(true).open(caminho)?;
    let cab = {
        let mut r = BufReader::new(&mut f);
        ler_cabecalhos(&mut r)?
    };
    let mut tags = OpusTags::analisar(&cab.pacote_tags)?;
    if !mudar(&mut tags.linhas) {
        return Ok(false);
    }
    let antigo = cab.pacote_tags.len();
    let base = tags.pacote(0).len();
    if tags.guardar.is_empty() && base < antigo || base == antigo {
        // no lugar: a folga absorve a diferença
        let pacote = tags.pacote(antigo - base);
        for (onde, p) in mesmas_paginas(&cab.tags, &pacote) {
            f.seek(SeekFrom::Start(onde))?;
            f.write_all(&p.bytes())?;
        }
        f.sync_all()?;
        return Ok(true);
    }
    // não cabe: regrava inteiro, renumerando as páginas de áudio
    let pacote = tags.pacote(FOLGA);
    let novas = paginas_novas(&pacote, cab.cabeca.serie, 1);
    let delta = novas.len() as i64 - cab.tags.len() as i64;
    // sempre um arquivo novo ao lado (o `caminho` está aberto para leitura), mesmo que ele já seja um parcial
    let parcial = caminho.with_file_name(format!(
        "{}.tags{}",
        caminho
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        crate::arquivos::MARCA_PARCIAL
    ));
    let mut gravar = || -> io::Result<()> {
        let mut saida = BufWriter::new(File::create(&parcial)?);
        saida.write_all(&cab.cabeca.bytes())?;
        for p in &novas {
            saida.write_all(&p.bytes())?;
        }
        f.seek(SeekFrom::Start(cab.audio))?;
        let mut r = BufReader::new(&mut f);
        while let Some(mut p) = Pagina::ler(&mut r)? {
            p.sequencia = (i64::from(p.sequencia) + delta) as u32;
            saida.write_all(&p.bytes())?;
        }
        saida.into_inner().map_err(|e| e.into_error())?.sync_all()
    };
    if let Err(e) = gravar() {
        let _ = std::fs::remove_file(&parcial);
        return Err(e);
    }
    drop(f);
    std::fs::rename(&parcial, caminho)?;
    Ok(true)
}

/// `nome.part.opus` ao lado de `destino`.
pub fn parcial_de(destino: &Path) -> PathBuf {
    // destino que já é um parcial (a conversão monta em `nome.part.opus`): grava nele mesmo, sem um
    // `nome.part.part.opus` que sobraria se o processo fosse morto no meio
    if destino
        .file_stem()
        .is_some_and(|s| s.to_string_lossy().ends_with(crate::arquivos::MARCA_PARCIAL))
    {
        return destino.to_path_buf();
    }
    let stem = destino
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = destino
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_else(|| "opus".into());
    destino.with_file_name(format!("{stem}.part.{ext}"))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn parcial_nao_dobra_a_marca() {
        assert_eq!(parcial_de(Path::new("a/x.opus")), Path::new("a/x.part.opus"));
        assert_eq!(parcial_de(Path::new("a/x.part.opus")), Path::new("a/x.part.opus"));
    }

    #[test]
    fn crc_conhecido() {
        // CRC-32 com polinômio 0x04c11db7, início 0 e sem inversão final (o do Ogg)
        assert_eq!(crc(b"123456789"), 0x89A1_897F);
    }

    #[test]
    fn pacote_grande_atravessa_paginas() {
        let grande: Vec<u8> = (0..70_000u32).map(|i| i as u8).collect();
        let mut v = Vec::new();
        let mut e = EscritorOgg::novo(&mut v, 7);
        e.pacote(b"OpusHead........", 0).unwrap();
        e.fluir(false).unwrap();
        e.pacote(&grande, 0).unwrap();
        e.fluir(false).unwrap();
        e.pacote(&[1, 2, 3], 960).unwrap();
        e.fluir(true).unwrap();
        let mut r = io::Cursor::new(v);
        let paginas: Vec<Pagina> = std::iter::from_fn(|| Pagina::ler(&mut r).unwrap()).collect();
        assert_eq!(paginas.len(), 4);
        assert_eq!(paginas[0].marcas, COMECO);
        assert_eq!(
            paginas[1].granulo, -1,
            "nenhum pacote termina na primeira página do pacote grande"
        );
        assert_eq!(paginas[2].marcas, CONTINUA);
        assert_eq!(paginas[3].marcas, FIM);
        assert_eq!(paginas[3].granulo, 960);
        let junto: Vec<u8> = paginas[1].corpo.iter().chain(&paginas[2].corpo).copied().collect();
        assert_eq!(junto, grande);
        assert_eq!(paginas.iter().map(|p| p.sequencia).collect::<Vec<_>>(), [0, 1, 2, 3]);
    }

    #[test]
    fn pacote_multiplo_de_255_fecha_com_segmento_zero() {
        let mut v = Vec::new();
        let mut e = EscritorOgg::novo(&mut v, 1);
        e.pacote(&[9; 510], 5).unwrap();
        e.fluir(true).unwrap();
        let p = Pagina::ler(&mut io::Cursor::new(v)).unwrap().unwrap();
        assert_eq!(p.segmentos, [255, 255, 0]);
        assert_eq!(p.granulo, 5);
    }

    #[test]
    fn tags_ida_e_volta_com_folga_e_dados_guardados() {
        let t = OpusTags {
            fornecedor: b"x".to_vec(),
            linhas: vec![b"TITLE=a".to_vec()],
            guardar: vec![],
        };
        let p = t.pacote(10);
        assert_eq!(OpusTags::analisar(&p).unwrap(), t);
        let g = OpusTags {
            guardar: vec![1, 2, 3],
            ..t.clone()
        };
        assert_eq!(
            OpusTags::analisar(&g.pacote(10)).unwrap(),
            g,
            "dados com o primeiro bit 1 ficam"
        );
    }
}
