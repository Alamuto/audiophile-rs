"""Confere as traduções de um idioma: python -X utf8 conferir.py LANG [--juntar]
Saída: problemas por chave; com --juntar, grava saida/LANG.tsv (só as linhas boas)."""
import os
import re
import sys

D = os.path.dirname(os.path.abspath(__file__))
lang = sys.argv[1]
fonte = {}
ordem = []
for i in range(1, 10):
    for l in open(os.path.join(D, 'fonte', f'parte_{i:02d}.tsv'), encoding='utf8'):
        l = l.rstrip('\n')
        if l.startswith('chave\t'):
            continue
        k, pt, en = l.split('\t')
        fonte[k] = (pt, en)
        ordem.append(k)

PH = re.compile(r'\{([A-Za-z_]\w*)\}')
saida = {}
faltam_partes = []
for i in range(1, 10):
    f = os.path.join(D, 'saida', lang, f'parte_{i:02d}.tsv')
    if not os.path.exists(f):
        faltam_partes.append(i)
        continue
    for l in open(f, encoding='utf8'):
        l = l.rstrip('\r\n')
        if '\t' not in l:
            continue
        k, t = l.split('\t', 1)
        saida[k.strip()] = t

ruins = []
boas = {}
for k in ordem:
    pt, en = fonte[k]
    t = saida.get(k)
    if t is None:
        ruins.append((k, 'faltando'))
        continue
    if not t.strip() and pt.strip():
        ruins.append((k, 'vazia'))
        continue
    if '\t' in t:
        ruins.append((k, 'tab'))
        continue
    if sorted(PH.findall(t)) != sorted(PH.findall(pt)):
        ruins.append((k, f'variáveis {sorted(set(PH.findall(pt)))} → {sorted(set(PH.findall(t)))}'))
        continue
    if t.count('\\n') != pt.count('\\n'):
        ruins.append((k, 'quebras de linha'))
        continue
    # cópia do português (nomes de exemplo) onde o inglês é diferente: melhor o inglês
    if t == pt and en != pt and lang != 'pt-PT':
        t = en
    boas[k] = t

sobra = [k for k in saida if k not in fonte]
print(f'{lang}: {len(boas)}/{len(ordem)} boas; partes faltando {faltam_partes}; chaves a mais {len(sobra)}')
for k, m in ruins[:15]:
    print('  ', k, m, '|', fonte[k][0][:60], '|', (saida.get(k) or '')[:60])
if len(ruins) > 15:
    print('   …', len(ruins) - 15, 'mais')
if '--juntar' in sys.argv:
    with open(os.path.join(D, 'saida', f'{lang}.tsv'), 'w', encoding='utf8', newline='\n') as f:
        for k in ordem:
            if k in boas:
                f.write(f'{k}\t{boas[k]}\n')
