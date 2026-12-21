-- R11 (2.0): o celular ouve a coleção do PC.

-- No PC: o que o celular vê, com um ID que não muda. `faixas.id` não serve: o SQLite reaproveita o número de
-- uma linha apagada, e o arquivo que muda de lugar vira outra linha.
CREATE TABLE catalogo (
    id      TEXT PRIMARY KEY,            -- 16 hexadecimais
    caminho TEXT NOT NULL,               -- o arquivo da coleção
    chave   TEXT NOT NULL,               -- quem é a música: acha a dona quando o arquivo muda de lugar ou de formato
    dados   TEXT NOT NULL,               -- a linha mandada ao celular (JSON)
    versao  INTEGER NOT NULL,            -- em que versão do catálogo mudou
    sumiu   INTEGER NOT NULL DEFAULT 0   -- quando saiu da coleção (segundos); 0: está nela
);
CREATE INDEX catalogo_versao  ON catalogo(versao, id);
CREATE INDEX catalogo_caminho ON catalogo(caminho);
CREATE INDEX catalogo_chave   ON catalogo(chave);

-- Valores soltos: a era e a versão do catálogo, até onde o celular leu, etc.
CREATE TABLE ajustes (
    chave TEXT PRIMARY KEY,
    valor TEXT NOT NULL
);

-- No celular: o que a linha `pc:/<id>` de `faixas` tem a mais.
CREATE TABLE remoto (
    id      TEXT PRIMARY KEY,
    rel     TEXT NOT NULL DEFAULT '',    -- o arquivo pronto, relativo à pasta da sincronização
    rev     TEXT NOT NULL DEFAULT '',    -- muda quando o arquivo do PC muda (vale no cache do streaming)
    chave   TEXT NOT NULL DEFAULT '',
    local   TEXT,                        -- o arquivo neste aparelho, se houver
    proprio INTEGER NOT NULL DEFAULT 0,  -- 1: o arquivo não veio do PC (nunca é apagado)
    mapa    TEXT NOT NULL DEFAULT ''     -- o que o PC pode mandar: "o" original tocável
);
CREATE INDEX remoto_local ON remoto(local);

-- Quem já recebia música passa a poder ouvir.
UPDATE aparelhos SET permissoes = permissoes || ',ouvir'
 WHERE ',' || permissoes || ',' LIKE '%,receber,%' AND ',' || permissoes || ',' NOT LIKE '%,ouvir,%';
