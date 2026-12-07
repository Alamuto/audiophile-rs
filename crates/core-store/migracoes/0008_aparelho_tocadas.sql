-- R5.4: o que cada aparelho tocou e marcou como favorita (o estatisticas.json do celular, já achado na
-- coleção). Trocado inteiro a cada envio, porque o celular manda as contagens acumuladas.
CREATE TABLE aparelho_tocadas (
    aparelho TEXT NOT NULL,
    caminho  TEXT NOT NULL,
    vezes    INTEGER NOT NULL DEFAULT 0,
    ultima   INTEGER NOT NULL DEFAULT 0,
    favorita INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (aparelho, caminho)
);
