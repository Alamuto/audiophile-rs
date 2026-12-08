-- R8: o que a migração dos apps antigos já trouxe. Uma linha por (origem, área): rodar a migração de novo
-- não soma as contagens duas vezes; o relatório mostra "já importado em <data>".
CREATE TABLE migracao (
    origem  TEXT    NOT NULL,   -- dopamine | nicotine | audiophile | auxio
    area    TEXT    NOT NULL,   -- uso, playlists, pedidos…
    quando  INTEGER NOT NULL,   -- segundos Unix
    resumo  TEXT    NOT NULL DEFAULT '',
    PRIMARY KEY (origem, area)
);
