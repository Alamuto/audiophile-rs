"""R7.12: catálogos de idiomas.

  python -X utf8 tools/i18n/extrair.py                 varre o código e atualiza crates/i18n/catalogos/*.ftl
  python -X utf8 tools/i18n/extrair.py --faltando en   lista (chave, português) sem tradução em en (TSV)
  python -X utf8 tools/i18n/extrair.py --juntar en arquivo.tsv
                                                       junta traduções (chave<TAB>texto) ao en.ftl

O português fica no código (`tr!("…")`, `trf!("… {x} …", x = …)`, `tr_chave!("…")` no Rust;
`tr("…")`, `trf("… {x} …", "x" to …)`, `trChave("…")` no Kotlin). A chave é `t-` + FNV-1a 32 bits do
texto já sem os escapes. Variáveis: `{x}` no português e nas traduções; no .ftl viram `{ $x }`.
"""
import glob
import os
import re
import sys

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CAT = os.path.join(RAIZ, 'crates', 'i18n', 'catalogos')
B = chr(92)
# R8.10: só estes foram revisados por gente; os outros saem com o aviso "a revisar" no topo
REVISADOS = {'en'}


def fnv(s):
    h = 0x811C9DC5
    for b in s.encode('utf8'):
        h ^= b
        h = (h * 0x01000193) & 0xFFFFFFFF
    return f't-{h:08x}'


def desescapar(s):
    out = []
    i = 0
    while i < len(s):
        c = s[i]
        if c == B and i + 1 < len(s):
            n = s[i + 1]
            if n in '\r\n':
                # continuação de linha do Rust: a quebra e o espaço do começo da linha seguinte somem
                i += 1
                while i < len(s) and s[i] in ' \t\r\n':
                    i += 1
                continue
            if n == 'n':
                out.append('\n'); i += 2; continue
            if n == 't':
                out.append('\t'); i += 2; continue
            if n == 'u' and s[i + 2:i + 3] == '{':
                j = s.index('}', i)
                out.append(chr(int(s[i + 3:j], 16))); i = j + 1; continue
            if n == 'u':
                out.append(chr(int(s[i + 2:i + 6], 16))); i += 6; continue
            out.append(n); i += 2; continue
        out.append(c)
        i += 1
    return ''.join(out)


LIT = r'"((?:[^"' + B * 2 + r']|' + B * 2 + r'.)*)"'
# re.S: o `\` de continuação de linha do Rust escapa a própria quebra
PADROES_RS = [re.compile(r'\b(?:tr|trf|tr_chave)!\(\s*' + LIT, re.S)]
PADROES_KT = [re.compile(r'(?<![\w.])(?:tr|trf|trChave)\(\s*' + LIT, re.S)]
# Mensagens de erro do protocolo PC↔celular: o PC manda o texto em português e o celular traduz ao
# mostrar (Pc.kt, mensagemRemota). Num `format!`, valem os trechos fixos entre ": " (sem `{}`).
PADROES_ERRO = [re.compile(r'(?:ErroRemoto::novo|\berro)\(\s*codigos::\w+\s*,\s*(format!\(\s*)?' + LIT, re.S)]


def coletar():
    vistos = {}
    for f in glob.glob(os.path.join(RAIZ, 'crates', '**', '*.rs'), recursive=True):
        if os.sep + 'i18n' + os.sep in f:
            continue
        s = open(f, encoding='utf8').read()
        for p in PADROES_RS:
            for m in p.finditer(s):
                t = desescapar(m.group(1))
                vistos.setdefault(fnv(t), (t, os.path.relpath(f, RAIZ)))
        # sem os testes (o módulo `#[cfg(test)]` no fim do arquivo e a pasta tests/)
        sem_testes = '' if os.sep + 'tests' + os.sep in f else s.split('#[cfg(test)]')[0]
        for p in PADROES_ERRO:
            for m in p.finditer(sem_testes):
                t = desescapar(m.group(2))
                partes = [x for x in t.split(': ') if x and '{' not in x] if m.group(1) else [t]
                for x in partes:
                    vistos.setdefault(fnv(x), (x, os.path.relpath(f, RAIZ)))
    for f in glob.glob(os.path.join(RAIZ, 'android', 'app', 'src', 'main', 'java', '**', '*.kt'), recursive=True):
        s = open(f, encoding='utf8').read()
        for p in PADROES_KT:
            for m in p.finditer(s):
                t = desescapar(m.group(1))
                vistos.setdefault(fnv(t), (t, os.path.relpath(f, RAIZ)))
    return vistos


def para_ftl(texto):
    """Texto com {x} → valor Fluent ({ $x }), com quebras de linha indentadas."""
    t = texto.replace('{', '\x00').replace('}', '\x01')
    t = re.sub('\x00([A-Za-z_]\\w*)\x01', r'{ $\1 }', t)
    t = t.replace('\x00', '{"{"}').replace('\x01', '{"}"}')
    linhas = t.split('\n')
    linhas = [('{""}' + l if l[:1] in '.*[' else l) for l in linhas]
    if linhas[0].startswith(' ') or linhas[-1].endswith(' '):
        linhas[0] = '{""}' + linhas[0] if linhas[0].startswith(' ') else linhas[0]
        linhas[-1] = linhas[-1] + '{""}' if linhas[-1].endswith(' ') else linhas[-1]
    if len(linhas) == 1:
        return linhas[0]
    return '\n' + '\n'.join('    ' + (l if l else '{""}') for l in linhas)


def ler_ftl(caminho):
    """chave → texto (no formato {x}) de um .ftl gerado por este script (lê o comentário # tr: )."""
    out = {}
    if not os.path.exists(caminho):
        return out
    for m in re.finditer(r'(?m)^# tr: (.*)\n(t-[0-9a-f]{8}) =', open(caminho, encoding='utf8').read()):
        out[m.group(2)] = m.group(1).replace(B + 'n', '\n').replace(B + B, B)
    return out


def escrever(lang, vistos, trad):
    nome = os.path.join(CAT, f'{lang}.ftl')
    linhas = [f'# Audiófilo — {lang}. Gerado por tools/i18n/extrair.py a partir do português no código.',
              '# Para traduzir: python -X utf8 tools/i18n/extrair.py --faltando ' + lang]
    if lang not in REVISADOS:
        linhas += ['# A REVISAR: traduzido por máquina a partir do português e do inglês (R8.10); ninguém revisou',
                   '# ainda. Ao revisar uma frase, troque a linha "# tr:" e o valor; ao terminar, ponha o idioma em',
                   '# REVISADOS no extrair.py.']
    linhas.append('')
    n = 0
    for k in sorted(vistos, key=lambda k: (vistos[k][1], vistos[k][0])):
        if k not in trad:
            continue
        pt, _ = vistos[k]
        t = trad[k]
        linhas.append('# pt: ' + pt.replace(B, B + B).replace('\n', B + 'n'))
        linhas.append('# tr: ' + t.replace(B, B + B).replace('\n', B + 'n'))
        linhas.append(f'{k} = {para_ftl(t)}')
        linhas.append('')
        n += 1
    open(nome, 'w', encoding='utf8', newline='\n').write('\n'.join(linhas))
    return n


def main():
    vistos = coletar()
    a = sys.argv[1:]
    if a[:1] == ['--faltando']:
        lang = a[1]
        trad = ler_ftl(os.path.join(CAT, f'{lang}.ftl'))
        for k, (pt, f) in sorted(vistos.items(), key=lambda kv: (kv[1][1], kv[1][0])):
            if k not in trad:
                print(f'{k}\t' + pt.replace(B, B + B).replace('\n', B + 'n'))
        return
    if a[:1] == ['--juntar']:
        lang, arq = a[1], a[2]
        trad = ler_ftl(os.path.join(CAT, f'{lang}.ftl'))
        for l in open(arq, encoding='utf8'):
            l = l.rstrip('\n')
            if '\t' not in l:
                continue
            k, t = l.split('\t', 1)
            trad[k.strip()] = t.replace(B + 'n', '\n').replace(B + B, B)
        print(lang, escrever(lang, vistos, trad), 'de', len(vistos))
        return
    for f in glob.glob(os.path.join(CAT, '*.ftl')):
        lang = os.path.basename(f)[:-4]
        print(lang, escrever(lang, vistos, ler_ftl(f)), 'de', len(vistos))
    print('frases no código:', len(vistos))


if __name__ == '__main__':
    main()
