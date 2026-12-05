-- R2.5: playlists, pastas de playlists e listas inteligentes.
--
-- As faixas de uma playlist são guardadas pelo caminho, não pelo id: o id muda se a faixa sair e voltar
-- à coleção, e o caminho é o que os arquivos .m3u8 e a sincronização com o celular usam. Uma faixa que
-- sumiu do disco continua na playlist (aparece como "não encontrada") até o usuário tirá-la.

CREATE TABLE pastas_playlist (
    id      INTEGER PRIMARY KEY,
    nome    TEXT    NOT NULL,
    pai     INTEGER REFERENCES pastas_playlist(id) ON DELETE CASCADE,
    criada  INTEGER NOT NULL
);

CREATE TABLE playlists (
    id          INTEGER PRIMARY KEY,
    nome        TEXT    NOT NULL,
    pasta       INTEGER REFERENCES pastas_playlist(id) ON DELETE CASCADE,
    -- vazio: playlist comum. Senão, as regras da lista inteligente em JSON (core-library::inteligente)
    regras      TEXT    NOT NULL DEFAULT '',
    criada      INTEGER NOT NULL,
    modificada  INTEGER NOT NULL
);

CREATE TABLE playlist_faixas (
    playlist    INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    posicao     INTEGER NOT NULL,
    caminho     TEXT    NOT NULL,
    adicionada  INTEGER NOT NULL,
    PRIMARY KEY (playlist, posicao)
);
CREATE INDEX playlist_faixas_caminho ON playlist_faixas(caminho);
