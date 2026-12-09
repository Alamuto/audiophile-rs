"""Auditoria das traduções: python -X utf8 auditar.py LANG [N amostra]
- quantas ficaram iguais ao inglês (fora as que não têm letras para traduzir ou são nomes)
- para escritas não latinas, quantas têm a escrita esperada
- amostra aleatória (semente fixa) de N linhas: pt | en | tradução"""
import os
import random
import re
import sys

D = os.path.dirname(os.path.abspath(__file__))
lang = sys.argv[1]
n = int(sys.argv[2]) if len(sys.argv) > 2 else 0
fonte = {}
for i in range(1, 10):
    for l in open(os.path.join(D, 'fonte', f'parte_{i:02d}.tsv'), encoding='utf8'):
        l = l.rstrip('\n')
        if l.startswith('chave\t'):
            continue
        k, pt, en = l.split('\t')
        fonte[k] = (pt, en)
trad = {}
for l in open(os.path.join(D, 'saida', f'{lang}.tsv'), encoding='utf8'):
    k, t = l.rstrip('\n').split('\t', 1)
    trad[k] = t

ESCRITA = {'ar': '؀-ۿ', 'fa': '؀-ۿ', 'he': '֐-׿', 'ru': 'Ѐ-ӿ',
           'bg': 'Ѐ-ӿ', 'el': 'Ͱ-Ͽ', 'ja-JP': '぀-ヿ一-鿿',
           'ko': '가-힯', 'zh-CN': '一-鿿', 'zh-TW': '一-鿿'}


def palavras(s):
    s = re.sub(r'\{[^}]*\}|`[^`]*`|\\n', ' ', s)
    return re.findall(r'[A-Za-zÀ-ÿ]{4,}', s)


iguais = []
sem_escrita = []
for k, t in trad.items():
    pt, en = fonte.get(k, ('', ''))
    if t == en and en != pt and len(palavras(en)) >= 2:
        iguais.append(k)
    if lang in ESCRITA and len(palavras(en)) >= 2 and not re.search(f'[{ESCRITA[lang]}]', t):
        sem_escrita.append(k)
print(f'{lang}: {len(trad)} frases; iguais ao inglês {len(iguais)}; sem a escrita esperada {len(sem_escrita)}')
for k in (iguais + sem_escrita)[:12]:
    print('   ?', fonte[k][1][:70], '→', trad[k][:70])
if n:
    random.seed(7)
    for k in random.sample(sorted(trad), n):
        if k in fonte:
            print(f'   {fonte[k][0][:60]} | {trad[k][:80]}')
