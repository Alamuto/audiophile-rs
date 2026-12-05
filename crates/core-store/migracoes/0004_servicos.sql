-- R2.6: o que os serviços externos trazem fica aqui, nunca nos arquivos (R-D14).

-- Letras do LRCLIB. `achou = 0`: o serviço respondeu que não tem (tenta de novo depois de 30 dias).
CREATE TABLE letras_online (
    caminho      TEXT    PRIMARY KEY,
    sincronizada TEXT,
    simples      TEXT,
    instrumental INTEGER NOT NULL DEFAULT 0,
    achou        INTEGER NOT NULL,
    quando       INTEGER NOT NULL
);

-- Artistas: ID do MusicBrainz, foto (Wikimedia Commons) e resumo da Wikipédia.
CREATE TABLE artistas_info (
    chave          TEXT    PRIMARY KEY,          -- nome dobrado (sem acento e caixa)
    nome           TEXT    NOT NULL,
    mbid           TEXT    NOT NULL DEFAULT '',
    wikidata       TEXT    NOT NULL DEFAULT '',
    tipo           TEXT    NOT NULL DEFAULT '',
    pais           TEXT    NOT NULL DEFAULT '',
    imagem         TEXT    NOT NULL DEFAULT '',  -- arquivo na pasta de artistas
    imagem_credito TEXT    NOT NULL DEFAULT '',  -- nome do arquivo no Commons (crédito e licença)
    bio            TEXT    NOT NULL DEFAULT '',
    bio_url        TEXT    NOT NULL DEFAULT '',
    bio_idioma     TEXT    NOT NULL DEFAULT '',
    achou          INTEGER NOT NULL,
    quando         INTEGER NOT NULL
);

-- Lançamentos do MusicBrainz pelo ID das tags.
CREATE TABLE lancamentos_mb (
    mbid              TEXT    PRIMARY KEY,
    titulo            TEXT    NOT NULL DEFAULT '',
    data              TEXT    NOT NULL DEFAULT '',
    tipo              TEXT    NOT NULL DEFAULT '',
    tipos_secundarios TEXT    NOT NULL DEFAULT '',
    gravadora         TEXT    NOT NULL DEFAULT '',
    pais              TEXT    NOT NULL DEFAULT '',
    generos           TEXT    NOT NULL DEFAULT '',   -- delimitado: ;a;;b;
    grupo             TEXT    NOT NULL DEFAULT '',
    tem_capa          INTEGER NOT NULL DEFAULT 0,
    achou             INTEGER NOT NULL,
    quando            INTEGER NOT NULL
);

-- Os IDs do MusicBrainz entraram na 0002, mas arquivos já lidos não foram relidos: a próxima
-- varredura relê todos (uma vez).
UPDATE faixas SET modificado_ns = -1;
