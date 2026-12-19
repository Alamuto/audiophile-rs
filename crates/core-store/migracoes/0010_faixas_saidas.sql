-- Os dados das faixas de playlist cujo arquivo saiu da coleção: com eles a playlist passa para a outra
-- cópia da mesma música (ou para o lugar novo do arquivo). Um gatilho pega toda saída, também a de uma
-- pasta inteira (ON DELETE CASCADE).
CREATE TABLE faixas_saidas (
    caminho     TEXT    PRIMARY KEY,
    titulo      TEXT    NOT NULL,
    artistas    TEXT    NOT NULL,
    album       TEXT    NOT NULL,
    duracao_ms  INTEGER NOT NULL
);

CREATE TRIGGER faixa_de_playlist_saiu BEFORE DELETE ON faixas
WHEN OLD.titulo <> '' AND EXISTS (SELECT 1 FROM playlist_faixas WHERE caminho = OLD.caminho)
BEGIN
    INSERT OR REPLACE INTO faixas_saidas (caminho, titulo, artistas, album, duracao_ms)
    VALUES (OLD.caminho, OLD.titulo, OLD.artistas, OLD.album, OLD.duracao_ms);
END;
