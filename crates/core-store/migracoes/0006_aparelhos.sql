-- R5: aparelhos pareados (celular, outro PC) e a fila de pedidos que chega depois.

CREATE TABLE aparelhos (
    id          TEXT PRIMARY KEY,           -- chave pública do iroh, em texto
    nome        TEXT NOT NULL,
    tipo        TEXT NOT NULL DEFAULT 'celular',
    estado      TEXT NOT NULL,              -- pendente | permitido | revogado
    permissoes  TEXT NOT NULL DEFAULT '',   -- "pedir,controlar,receber"
    criado      INTEGER NOT NULL,
    visto       INTEGER,                    -- último contato
    caminho     TEXT NOT NULL DEFAULT '',   -- "direto" | "relay" no último contato
    selecao     TEXT NOT NULL DEFAULT '{}', -- o que vai para o aparelho (R5.4), JSON
    cursor      INTEGER NOT NULL DEFAULT 0  -- último evento entregue (para retomar)
);

-- Cada pedido da fila sem rede é processado uma vez só (30 dias), como a caixa postal do Python.
CREATE TABLE remoto_vistos (
    id       TEXT NOT NULL,
    aparelho TEXT NOT NULL,
    em       INTEGER NOT NULL,
    resposta TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (aparelho, id)
);

-- Eventos para os aparelhos, numerados, para o aparelho retomar de onde parou.
CREATE TABLE remoto_eventos (
    seq   INTEGER PRIMARY KEY AUTOINCREMENT,
    em    INTEGER NOT NULL,
    dados TEXT NOT NULL
);
