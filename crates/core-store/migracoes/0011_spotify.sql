-- O que veio do Spotify: cada faixa ou álbum uma vez só, as listas (curtidas e playlists) e o lugar de
-- cada item nelas. É daqui que sai o que falta, o que conferir e a fila de pedidos.
CREATE TABLE spotify_itens (
    id          INTEGER PRIMARY KEY,
    -- o URI do Spotify (ou artista + título, quando o arquivo não traz)
    chave       TEXT    NOT NULL UNIQUE,
    album_todo  INTEGER NOT NULL DEFAULT 0,
    isrc        TEXT    NOT NULL DEFAULT '',
    titulo      TEXT    NOT NULL,
    -- JSON: ["A", "B"]
    artistas    TEXT    NOT NULL DEFAULT '[]',
    album       TEXT    NOT NULL DEFAULT '',
    duracao_ms  INTEGER NOT NULL DEFAULT 0,
    faixas      INTEGER NOT NULL DEFAULT 0,
    -- falta, tem, conferir, fora (a pessoa não quer)
    situacao    TEXT    NOT NULL,
    caminho     TEXT    NOT NULL DEFAULT '',
    -- JSON: caminhos parecidos da coleção, para conferir
    candidatos  TEXT    NOT NULL DEFAULT '[]',
    -- a pessoa já respondeu: não volta para a conferência
    decidido    INTEGER NOT NULL DEFAULT 0,
    -- 0 curtidas, 1 playlists, 2 álbuns
    ordem       INTEGER NOT NULL DEFAULT 1,
    baixar      INTEGER NOT NULL DEFAULT 0,
    pedido      TEXT    NOT NULL DEFAULT '',
    pedido_em   INTEGER NOT NULL DEFAULT 0,
    tentativas  INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX spotify_itens_situacao ON spotify_itens(situacao, baixar, ordem);

CREATE TABLE spotify_listas (
    id       INTEGER PRIMARY KEY,
    chave    TEXT    NOT NULL UNIQUE,
    nome     TEXT    NOT NULL,
    curtidas INTEGER NOT NULL DEFAULT 0,
    -- vazia depois que a pessoa apaga a playlist: importar de novo não a traz de volta sozinho
    playlist INTEGER REFERENCES playlists(id) ON DELETE SET NULL
);

CREATE TABLE spotify_lista_itens (
    lista    INTEGER NOT NULL REFERENCES spotify_listas(id) ON DELETE CASCADE,
    item     INTEGER NOT NULL REFERENCES spotify_itens(id) ON DELETE CASCADE,
    posicao  INTEGER NOT NULL,
    -- já entrou na playlist (ou virou "Amei"): se a pessoa tirar, não volta
    aplicado INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (lista, item)
);
CREATE INDEX spotify_lista_itens_item ON spotify_lista_itens(item);

-- ISRC lido das etiquetas, só dos arquivos que a associação precisou olhar.
CREATE TABLE faixa_isrc (
    caminho       TEXT    PRIMARY KEY,
    modificado_ns INTEGER NOT NULL,
    isrc          TEXT    NOT NULL
);
