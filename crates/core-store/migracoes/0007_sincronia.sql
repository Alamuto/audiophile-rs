-- R5.3: sincronização de álbuns com os aparelhos.

-- BLAKE3 de cada arquivo dos prontos, recalculado só quando o tamanho ou a data mudam.
CREATE TABLE sync_hashes (
    caminho    TEXT PRIMARY KEY,
    tamanho    INTEGER NOT NULL,
    modificado INTEGER NOT NULL,
    hash       TEXT NOT NULL
);

-- O que cada aparelho confirmou ter (caminho relativo aos prontos, com '/').
CREATE TABLE sync_entregues (
    aparelho TEXT NOT NULL,
    caminho  TEXT NOT NULL,
    hash     TEXT NOT NULL,
    em       INTEGER NOT NULL,
    PRIMARY KEY (aparelho, caminho)
);
