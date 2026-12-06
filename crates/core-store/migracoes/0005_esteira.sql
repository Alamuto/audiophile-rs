-- Esteira (R4): cada álbum ou faixa que chega passa por um pedido, com a linha do tempo de cada mudança de
-- estado. Os campos JSON são guardados como texto; quem lê e escreve é o core-pipeline.

CREATE TABLE pedidos (
    id          TEXT    PRIMARY KEY,
    tipo        TEXT    NOT NULL,                 -- pasta | faixas
    origem      TEXT    NOT NULL,                 -- soulseek | manual | vigia | celular…
    estado      TEXT    NOT NULL,
    titulo      TEXT    NOT NULL,
    pasta_fonte TEXT,                             -- de onde veio (recebidos ou dentro da coleção)
    pasta_album TEXT,                             -- onde ficou na coleção
    destino     TEXT,                             -- destino decidido antes de renomear (retomada sem duplicar)
    arquivos    TEXT    NOT NULL DEFAULT '[]',
    saidas      TEXT    NOT NULL DEFAULT '[]',
    laudo       TEXT    NOT NULL DEFAULT '{}',
    erro        TEXT    NOT NULL DEFAULT '',
    tentativas  INTEGER NOT NULL DEFAULT 0,
    consulta    TEXT,
    candidato   TEXT    NOT NULL DEFAULT '{}',
    chave_idem  TEXT,
    criado      INTEGER NOT NULL,                 -- milissegundos Unix
    atualizado  INTEGER NOT NULL
);
CREATE INDEX pedidos_estado ON pedidos(estado);
CREATE INDEX pedidos_fonte  ON pedidos(pasta_fonte COLLATE NOCASE);
CREATE UNIQUE INDEX pedidos_idem ON pedidos(chave_idem) WHERE chave_idem IS NOT NULL;

CREATE TABLE pedido_eventos (
    id        INTEGER PRIMARY KEY,
    pedido_id TEXT    NOT NULL REFERENCES pedidos(id) ON DELETE CASCADE,
    quando    INTEGER NOT NULL,
    de        TEXT,
    para      TEXT    NOT NULL,
    motivo    TEXT    NOT NULL DEFAULT '',
    dados     TEXT    NOT NULL DEFAULT '{}'
);
CREATE INDEX pedido_eventos_pedido ON pedido_eventos(pedido_id);

-- Quem entregou e quem falhou, para o ranqueamento preferir pares confiáveis (R4.6).
CREATE TABLE reputacao_pares (
    usuario    TEXT    PRIMARY KEY,
    entregas   INTEGER NOT NULL DEFAULT 0,
    falhas     INTEGER NOT NULL DEFAULT 0,
    atualizado INTEGER NOT NULL
);

CREATE TABLE esteira_meta (
    chave TEXT PRIMARY KEY,
    valor TEXT NOT NULL
);
