-- O tempo de cada palavra da letra, à parte dela: a letra (no arquivo, no `.lrc` ou em `letras_online`) não muda.
-- `estado`: 0 o serviço não tem; 1 tem; 2 a faixa não tinha letra por linha; 3 a pessoa não quer (não procura mais).
CREATE TABLE letras_palavras (
    caminho  TEXT    PRIMARY KEY,
    palavras TEXT    NOT NULL,
    estado   INTEGER NOT NULL,
    quando   INTEGER NOT NULL
);
