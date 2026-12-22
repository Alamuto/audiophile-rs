-- As gravações mais ouvidas de cada artista (ListenBrainz), guardadas para não perguntar de novo a cada
-- abertura da página: `quando` diz quando foi a consulta (uma lista vazia também fica, para não repetir).
CREATE TABLE populares_consulta (
    artista  TEXT    PRIMARY KEY,
    quando   INTEGER NOT NULL
);

CREATE TABLE populares (
    artista     TEXT    NOT NULL REFERENCES populares_consulta(artista) ON DELETE CASCADE,
    posicao     INTEGER NOT NULL,
    mbid        TEXT    NOT NULL,
    titulo      TEXT    NOT NULL,
    album       TEXT    NOT NULL,
    duracao_ms  INTEGER NOT NULL,
    escutas     INTEGER NOT NULL,
    PRIMARY KEY (artista, posicao)
);
