-- Alicerces para depois da paridade (memorando de 05/12/2026): os dados entram desde já, as telas depois.

-- Edição ou masterização ("Remaster 2011", "Deluxe"), Dynamic Range (DR, calculado na R4) e os IDs do
-- MusicBrainz, que agrupam edições da mesma obra e ligam os créditos.
ALTER TABLE faixas ADD COLUMN edicao        TEXT    NOT NULL DEFAULT '';
ALTER TABLE faixas ADD COLUMN dr            INTEGER;
ALTER TABLE faixas ADD COLUMN mb_gravacao   TEXT    NOT NULL DEFAULT '';
ALTER TABLE faixas ADD COLUMN mb_lancamento TEXT    NOT NULL DEFAULT '';
ALTER TABLE faixas ADD COLUMN mb_grupo      TEXT    NOT NULL DEFAULT '';
CREATE INDEX faixas_mb_grupo ON faixas(mb_grupo) WHERE mb_grupo <> '';

-- Créditos navegáveis: quem fez o quê (produtor, engenheiro, músicos…), das tags e, na R4, do MusicBrainz.
CREATE TABLE creditos (
    faixa_id   INTEGER NOT NULL REFERENCES faixas(id) ON DELETE CASCADE,
    papel      TEXT    NOT NULL,
    nome       TEXT    NOT NULL,
    mb_artista TEXT    NOT NULL DEFAULT '',
    PRIMARY KEY (faixa_id, papel, nome)
);
CREATE INDEX creditos_nome ON creditos(nome COLLATE NOCASE);

-- Histórico unificado: cada reprodução, no computador ou no celular, com o envio aos serviços de scrobbling.
CREATE TABLE historico (
    id            INTEGER PRIMARY KEY,
    faixa_id      INTEGER REFERENCES faixas(id) ON DELETE SET NULL,
    caminho       TEXT    NOT NULL,
    titulo        TEXT    NOT NULL,
    artistas      TEXT    NOT NULL,
    album         TEXT    NOT NULL,
    duracao_ms    INTEGER NOT NULL,
    quando        INTEGER NOT NULL,          -- começo, em segundos Unix
    tocado_ms     INTEGER NOT NULL,
    aparelho      TEXT    NOT NULL,          -- 'pc' ou o nome do aparelho pareado
    lastfm        INTEGER NOT NULL DEFAULT 0, -- 0 pendente, 1 enviado, 2 não se aplica
    listenbrainz  INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX historico_quando ON historico(quando);
CREATE INDEX historico_faixa  ON historico(faixa_id);

-- Extras da pasta do álbum: encartes em PDF, scans, .cue, .log de extração, textos.
CREATE TABLE extras (
    id            INTEGER PRIMARY KEY,
    pasta_id      INTEGER NOT NULL REFERENCES pastas(id) ON DELETE CASCADE,
    caminho       TEXT    NOT NULL UNIQUE,
    diretorio     TEXT    NOT NULL,
    tipo          TEXT    NOT NULL,          -- encarte | imagem | cue | log | texto
    tamanho       INTEGER NOT NULL,
    modificado_ns INTEGER NOT NULL
);
CREATE INDEX extras_diretorio ON extras(diretorio);
