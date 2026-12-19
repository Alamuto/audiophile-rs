-- Quando o aparelho terminou a última sincronização com músicas (segundos Unix). O tutorial só dá o celular por
-- pronto com uma rodada inteira, e não com a primeira música que chegou.
ALTER TABLE aparelhos ADD COLUMN rodada INTEGER;

-- quem já sincronizava antes desta coluna (os arquivos internos e as capas, letras e playlists não contam)
UPDATE aparelhos SET rodada = (
    SELECT MAX(em) FROM sync_entregues
    WHERE aparelho = aparelhos.id
      AND caminho NOT LIKE '.audiofilo%'
      AND (caminho LIKE '%.opus' OR caminho LIKE '%.mp3' OR caminho LIKE '%.m4a' OR caminho LIKE '%.flac'
        OR caminho LIKE '%.ogg' OR caminho LIKE '%.wav' OR caminho LIKE '%.aac' OR caminho LIKE '%.aif'
        OR caminho LIKE '%.aiff')
);
