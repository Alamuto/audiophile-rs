"""Retrato lógico de um perfil: python -X utf8 retrato.py PASTA SAIDA.json
Hash de cada tabela (linhas ordenadas) e de cada arquivo de texto; contagem de linhas por tabela."""
import hashlib
import json
import os
import shutil
import sqlite3
import sys
import tempfile

pasta, saida = sys.argv[1], sys.argv[2]
r = {'tabelas': {}, 'arquivos': {}}
# copia o banco (com o -wal) para não mexer no original ao abrir
tmp = tempfile.mkdtemp()
for f in os.listdir(pasta):
    if f.startswith('biblioteca.db'):
        shutil.copy(os.path.join(pasta, f), tmp)
con = sqlite3.connect(os.path.join(tmp, 'biblioteca.db'))
for (t,) in con.execute("select name from sqlite_master where type='table' order by name"):
    linhas = sorted(repr(x) for x in con.execute(f'select * from "{t}"'))
    r['tabelas'][t] = [len(linhas), hashlib.sha256('\n'.join(linhas).encode()).hexdigest()[:16]]
con.close()
shutil.rmtree(tmp, ignore_errors=True)
for raiz, _, fs in os.walk(pasta):
    for f in fs:
        if f.startswith('biblioteca.db') or f.endswith(('-shm', '-wal')):
            continue
        p = os.path.join(raiz, f)
        r['arquivos'][os.path.relpath(p, pasta)] = hashlib.sha256(open(p, 'rb').read()).hexdigest()[:16]
json.dump(r, open(saida, 'w'), indent=1, sort_keys=True)
print(len(r['tabelas']), 'tabelas,', len(r['arquivos']), 'arquivos')
