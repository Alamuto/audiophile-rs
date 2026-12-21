-- 2.0: a capa certa de cada álbum e a foto que a pessoa escolheu para um artista. Os arquivos de música não mudam.

-- `chave`: a chave do álbum. `escolhida`: a que a pessoa escolheu (nunca é trocada sozinha); `online`: a oficial,
-- baixada quando as faixas não concordam ou não trazem capa. As duas são hashes da pasta de capas.
CREATE TABLE capas_album (
    chave     TEXT PRIMARY KEY,
    escolhida TEXT    NOT NULL DEFAULT '',
    online    TEXT    NOT NULL DEFAULT '',
    tentada   INTEGER NOT NULL DEFAULT 0   -- última busca (segundos)
);

-- `chave`: a mesma de `artistas_info`. `imagem` vazia: vale a foto automática. `mini`: o hash da foto quadrada na
-- pasta de capas (é o que vai ao celular), feita a partir do arquivo `mini_de`.
CREATE TABLE fotos_artista (
    chave   TEXT PRIMARY KEY,
    imagem  TEXT NOT NULL DEFAULT '',
    credito TEXT NOT NULL DEFAULT '',
    mini    TEXT NOT NULL DEFAULT '',
    mini_de TEXT NOT NULL DEFAULT ''
);

-- Como a imagem se parece (para saber que duas capas são a mesma em tamanhos diferentes); '-': ilegível.
ALTER TABLE capas ADD COLUMN assinatura TEXT NOT NULL DEFAULT '';
-- A capa que a faixa mostra, quando não é a do arquivo dela.
ALTER TABLE faixas ADD COLUMN capa_vista TEXT;
-- No celular: a foto do artista principal da faixa.
ALTER TABLE remoto ADD COLUMN foto TEXT NOT NULL DEFAULT '';
