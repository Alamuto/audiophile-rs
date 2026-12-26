"""As mensagens de erro do próprio programa, tiradas do código: o registro reconhece a frase inteira e deixa a causa
legível, com código anônimo no que é variável (docs/REGISTRO.md).

    python -X utf8 tools/dev/moldes.py [--conferir]

Escreve `crates/feedback/src/moldes.txt`, um molde por linha, como está no código (`sem contato com o PC: {e}`).
Fica no repositório, e não num `build.rs`, porque ali cada edição em qualquer lugar recompilaria tudo. `--conferir`
(no `antes-de-enviar.ps1` e na CI) só diz se está em dia. Só lê `*.rs` e `*.kt`, sem os testes.
"""

import glob
import re
import sys

SAIDA = "crates/feedback/src/moldes.txt"
CRATES = ("engine", "sync", "mobile-ffi", "ui-desktop", "feedback")
FORA = re.compile(r"[\\/](?:testes?|tests|bancada|examples|bin)(?:[\\/.]|_)|testes\.rs$|_teste|limpo\.rs$|molde\.rs$")
RS = re.compile(r'//[^\n]*|/\*.*?\*/|r(#*)"(?P<cru>.*?)"\1|b?\'(?:\\.[^\']*|[^\\\'])\'|"(?P<s>(?:\\.|[^"\\])*)"', re.S)
KT = re.compile(r'//[^\n]*|/\*.*?\*/|"""(?P<cru>.*?)"""|\'(?:\\.[^\']*|[^\\\'])\'|"(?P<s>(?:\\.|[^"\\$]|\$\{(?:[^{}"]|"[^"]*"|\{[^{}]*\})*\}|\$)*)"', re.S)
ERRO_RS = re.compile(
    r"#\[error\(\s*$|\bErr\(|map_err|ok_or|or_else|\bbail!|\banyhow!|context\(|\bexpect\(|\bpanic!|\bassert\w*!|unreachable!|"
    r"::novo\(|Error::(?:other|new)|\b[Ee]rro\w*\b|[Ff]alh|\bwarn!|\berror!|motivo"
)
ERRO_KT = re.compile(r"(?:Exception|\berror|\brequire\w*|\bcheck\w*)\(|\bthrow\b|: IOException\(|[Ee]rro\b|motivo")


def literais(t, r):
    for m in r.finditer(t):
        if m.lastgroup == "s":
            # desde o começo da instrução
            antes = t[max(0, m.start() - 240) : m.start()]
            yield m["s"], re.split(r";\s|\}\s*\n|\{\s*\n|=>|\n\s*\n", antes)[-1]


def limpo(s):
    s = re.sub(r"\\\r?\n\s*", "", s)
    if re.search(r"\\[nrtu0x]", s) or "\n" in s:
        return None
    return s.replace('\\"', '"').replace("\\'", "'").replace("\\\\", "\\").replace("\\$", "$")


def kotlin(s):
    """`${x.message}` e `$x` como no Rust."""
    return re.sub(r"\$\{([^}]*)\}|\$([A-Za-z_]\w*)", lambda m: "{" + ((re.findall(r"\w+", m[1] or m[2]) or ["x"])[-1]) + "}", s)


def palavras(s):
    return re.findall(r"[^\W\d_]{2,}", re.sub(r"\{[^{}]*\}", " ", s))


def todos():
    v = set()
    fontes = [(p, RS, ERRO_RS) for c in CRATES + tuple(p.replace("\\", "/").split("/")[1] for p in glob.glob("crates/core-*")) for p in glob.glob(f"crates/{c}/src/**/*.rs", recursive=True)]
    fontes += [(p, KT, ERRO_KT) for p in glob.glob("android/app/src/main/java/app/audiophile/**/*.kt", recursive=True)]
    for p, r, erro in fontes:
        if FORA.search(p[6:]) or p.replace("\\", "/").startswith("crates/core-sim"):
            continue
        t = re.split(r"\n#\[cfg\(test\)\]\s*\n(?:#\[[^\n]*\n)*\s*mod ", open(p, encoding="utf8").read())[0]
        for s, antes in literais(t, r):
            s = limpo(s)
            if s is None or len(s) > 240:
                continue
            if r is KT:
                s = kotlin(s)
            s = re.sub(r"\s+", " ", s).strip()
            n = len(palavras(s))
            frase = n >= 4 and r is RS and "ui-desktop" not in p and s[:1].islower()
            # "Ao mesmo tempo" é um rótulo da tela, e também o nome de uma música: fica de fora
            if s[:1].isupper() and n < 5 and s[-1:] != "." and "{" not in s:
                continue
            if (n >= 2 and erro.search(antes) or frase) and " " in s and not re.search(r"\b(?:SELECT|INSERT|UPDATE|DELETE|WHERE|FROM|CREATE|ALTER|select|insert into|pragma)\b|</|=\?|\?\d", s):
                v.add(s)
    return sorted(v)


if __name__ == "__main__":
    novo = "\n".join(todos()) + "\n"
    try:
        velho = open(SAIDA, encoding="utf8").read()
    except FileNotFoundError:
        velho = ""
    if "--conferir" in sys.argv:
        if velho != novo:
            sys.exit("moldes: há mensagem nova no código; rode python -X utf8 tools/dev/moldes.py")
        print("moldes: em dia")
    else:
        open(SAIDA, "w", encoding="utf8", newline="\n").write(novo)
        print(f"moldes: {novo.count(chr(10))}")
