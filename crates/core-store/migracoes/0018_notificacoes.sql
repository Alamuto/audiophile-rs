-- A central de notificações do PC (o sino): uma linha por aviso ou por série ("12 músicas chegaram").
-- Nada de segredo, endereço de rede ou conta: quem grava limpa o texto antes.
CREATE TABLE notificacoes (
    id         INTEGER PRIMARY KEY,
    chave      TEXT NOT NULL,
    tipo       TEXT NOT NULL,
    tom        TEXT NOT NULL,
    titulo     TEXT NOT NULL,
    texto      TEXT NOT NULL,
    alvo       TEXT NOT NULL,
    quantos    INTEGER NOT NULL,
    itens      TEXT NOT NULL,
    criada     INTEGER NOT NULL,
    atualizada INTEGER NOT NULL,
    lida       INTEGER NOT NULL
);
CREATE INDEX notificacoes_quando ON notificacoes (atualizada DESC);
