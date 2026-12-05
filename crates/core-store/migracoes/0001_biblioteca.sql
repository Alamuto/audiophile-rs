-- Biblioteca: pastas vigiadas, faixas, capas e busca.
-- Campos de várias vozes (artistas, gêneros...) vão como no Dopamine: ";a;;b;" (DataDelimiter).

CREATE TABLE pastas (
    id            INTEGER PRIMARY KEY,
    caminho       TEXT    NOT NULL UNIQUE,
    na_colecao    INTEGER NOT NULL DEFAULT 1,
    adicionada_em INTEGER NOT NULL
);

CREATE TABLE capas (
    hash     TEXT    PRIMARY KEY,   -- BLAKE3 do arquivo original, em hexadecimal
    mime     TEXT    NOT NULL,
    largura  INTEGER NOT NULL,
    altura   INTEGER NOT NULL,
    bytes    INTEGER NOT NULL
);

CREATE TABLE faixas (
    id               INTEGER PRIMARY KEY,
    caminho          TEXT    NOT NULL UNIQUE,
    pasta_id         INTEGER NOT NULL REFERENCES pastas(id) ON DELETE CASCADE,
    nome_arquivo     TEXT    NOT NULL,
    tamanho          INTEGER NOT NULL,
    modificado_ns    INTEGER NOT NULL,
    criado_ns        INTEGER NOT NULL DEFAULT 0,
    adicionada_em    INTEGER NOT NULL,

    titulo           TEXT    NOT NULL DEFAULT '',
    artistas         TEXT    NOT NULL DEFAULT '',
    artistas_album   TEXT    NOT NULL DEFAULT '',
    album            TEXT    NOT NULL DEFAULT '',
    generos          TEXT    NOT NULL DEFAULT '',
    compositores     TEXT    NOT NULL DEFAULT '',
    regente          TEXT    NOT NULL DEFAULT '',
    faixa_numero     INTEGER NOT NULL DEFAULT 0,
    faixa_total      INTEGER NOT NULL DEFAULT 0,
    disco_numero     INTEGER NOT NULL DEFAULT 0,
    disco_total      INTEGER NOT NULL DEFAULT 0,
    ano              INTEGER NOT NULL DEFAULT 0,
    bpm              INTEGER NOT NULL DEFAULT 0,
    tem_letra        INTEGER NOT NULL DEFAULT 0,
    nota             INTEGER NOT NULL DEFAULT 0,

    formato          TEXT    NOT NULL DEFAULT '',
    duracao_ms       INTEGER NOT NULL DEFAULT 0,
    kbps             INTEGER NOT NULL DEFAULT 0,
    taxa             INTEGER NOT NULL DEFAULT 0,
    bits             INTEGER NOT NULL DEFAULT 0,
    canais           INTEGER NOT NULL DEFAULT 0,
    rg_faixa_ganho   REAL,
    rg_faixa_pico    REAL,
    rg_album_ganho   REAL,
    rg_album_pico    REAL,

    chave_album      TEXT    NOT NULL DEFAULT '',
    chave_album2     TEXT    NOT NULL DEFAULT '',
    chave_album3     TEXT    NOT NULL DEFAULT '',
    chave_artistas   TEXT    NOT NULL DEFAULT '',
    capa             TEXT    REFERENCES capas(hash),
    capa_origem      TEXT    NOT NULL DEFAULT '',   -- 'embutida', 'pasta' ou ''

    -- uso (vem do Dopamine na migração da R8; aqui nasce zerado)
    amada            INTEGER NOT NULL DEFAULT 0,
    tocada_vezes     INTEGER NOT NULL DEFAULT 0,
    pulada_vezes     INTEGER NOT NULL DEFAULT 0,
    tocada_em        INTEGER NOT NULL DEFAULT 0,

    leitura_ok       INTEGER NOT NULL DEFAULT 1,
    leitura_erro     TEXT    NOT NULL DEFAULT '',
    busca            TEXT    NOT NULL DEFAULT ''    -- texto dobrado (sem acento, minúsculo)
);

CREATE INDEX faixas_pasta    ON faixas(pasta_id);
CREATE INDEX faixas_album    ON faixas(chave_album);
CREATE INDEX faixas_artistas ON faixas(chave_artistas);

-- Faixas que o usuário tirou da coleção sem apagar o arquivo (Dopamine: RemovedTracks).
CREATE TABLE faixas_removidas (
    caminho     TEXT    PRIMARY KEY,
    removida_em INTEGER NOT NULL
);

-- Busca por pedaço de palavra; rowid = faixas.id. Mantida pelo código, na mesma transação.
CREATE VIRTUAL TABLE faixas_busca USING fts5(
    texto,
    content = '',
    contentless_delete = 1,
    tokenize = 'trigram'
);
