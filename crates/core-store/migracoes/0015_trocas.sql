-- Faixas de playlist trocadas por uma substituta (a mesma música, outra cópia na coleção): o registro serve para
-- desfazer cada troca. `de` é o caminho que tinha sumido, `para` o da cópia que ficou no lugar.
CREATE TABLE playlist_trocas (
    id        INTEGER PRIMARY KEY,
    playlist  INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    posicao   INTEGER NOT NULL,
    de        TEXT    NOT NULL,
    para      TEXT    NOT NULL,
    quando    INTEGER NOT NULL
);
CREATE INDEX playlist_trocas_playlist ON playlist_trocas(playlist);
