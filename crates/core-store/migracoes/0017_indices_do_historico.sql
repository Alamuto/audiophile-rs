-- O histórico só cresce, e estas consultas liam a tabela inteira: a última reprodução de um aparelho, a fila de
-- cada serviço (só o que falta mandar entra no índice) e a troca de caminho de uma faixa.
CREATE INDEX historico_aparelho     ON historico(aparelho, quando);
CREATE INDEX historico_caminho      ON historico(caminho);
CREATE INDEX historico_lastfm       ON historico(quando) WHERE lastfm = 0;
CREATE INDEX historico_listenbrainz ON historico(quando) WHERE listenbrainz = 0;
