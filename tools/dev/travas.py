"""Prova, no código, que ninguém pega uma trava direto (docs do porquê: crates/core-model/src/trava.rs).

    python -X utf8 tools/dev/travas.py

Um pânico com a trava na mão a envenena, e cada `.lock().unwrap()` seguinte derruba mais um pedaço do app. No código
do app, `Mutex`, `RwLock` e `Condvar` se pegam por `core_model::trava` (`trava()`, `trava_refeita()`, `ler()`,
`mudar()`, `esperar_ate()`, `destravado()`). Os testes ficam de fora: neles o pânico tem de aparecer.
A trava do tokio (`.lock().await`) não envenena. Exceção explicada: `trava-direta` num comentário, na linha ou na de cima.
Sai com código 1 e a lista quando acha algum.
"""

import os
import re
import sys

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TESTE_DIR = ("/tests/", "/examples/", "/benches/")
AJUDANTE = "crates/core-model/src/trava.rs"
MARCA = "trava-direta"
DIRETA = re.compile(
    r"(?<!stdin\(\))(?<!stdout\(\))(?<!stderr\(\))\s*\.\s*lock\(\)(?!\s*\.\s*await)"
    r"|\.\s*(?:read|write)\(\)\s*(?:\.\s*(?:unwrap|expect|unwrap_or_else|map|is_ok)\b|\{)"
    r"|\.\s*wait(?:_timeout|_while|_timeout_while)\("
    r"|\bPoisonError\b|\bTryLockError\b"
    r"|\.\s*into_inner\(\)\s*\.\s*(?:unwrap|expect)\("
)


def eh_teste(rel):
    r = "/" + rel.replace("\\", "/")
    return any(d in r for d in TESTE_DIR) or "testes" in r.rsplit("/", 1)[1] or "/testes/" in r


def linhas_de_teste(linhas):
    """Os números (de 0) das linhas dos itens com `#[cfg(test)]`: até o `;` ou a chave que fecha no mesmo recuo."""
    fora, i = set(), 0
    while i < len(linhas):
        l = linhas[i]
        if not re.match(r"\s*#\[cfg\((all\()?test\b", l):
            i += 1
            continue
        recuo = l[: len(l) - len(l.lstrip())]
        j = i + 1
        while j < len(linhas) and linhas[j].lstrip().startswith(("#[", "//")):
            j += 1
        # a assinatura acaba no `;` (ou na `,` de um campo), ou abre o bloco
        while j < len(linhas) - 1 and not linhas[j].split("//", 1)[0].rstrip().endswith((";", ",", "{", "}")):
            j += 1
        if linhas[j].split("//", 1)[0].rstrip().endswith("{"):
            j += 1
            while j < len(linhas) - 1 and not linhas[j].startswith(recuo + "}"):
                j += 1
        fora.update(range(i, j + 1))
        i = j + 1
    return fora


def sem_comentario(l):
    return re.sub(r'(^|[^:"])//.*$', r"\1", l)


def modulos_de_teste(caminho, texto):
    """Os arquivos dos `#[cfg(test)] mod x;` deste arquivo: são teste inteiros, seja qual for o nome."""
    linhas = texto.splitlines()
    pasta, nome = os.path.split(caminho)
    if nome not in ("mod.rs", "lib.rs", "main.rs"):
        pasta = os.path.join(pasta, nome[:-3])
    achados = set()
    for i in linhas_de_teste(linhas):
        m = re.match(r"(?:pub(?:\([a-z]+\))? )?mod (\w+);", linhas[i])
        if m:
            achados.add(os.path.join(pasta, m.group(1) + ".rs"))
    return achados


def checar(rel, texto):
    if eh_teste(rel) or rel.replace("\\", "/") == AJUDANTE:
        return []
    linhas = texto.splitlines()
    fora = linhas_de_teste(linhas)
    limpo = "\n".join("" if i in fora else sem_comentario(l) for i, l in enumerate(linhas))
    ruins = []
    for m in DIRETA.finditer(limpo):
        trecho = m.group(0)
        n = limpo.count("\n", 0, m.start() + len(trecho) - len(trecho.lstrip()))
        if MARCA in " ".join(linhas[max(0, n - 1): n + 1]):
            continue
        ruins.append((rel, n + 1, linhas[n].strip()))
    return ruins


def main():
    textos = {}
    for pasta, dirs, arquivos in os.walk(os.path.join(RAIZ, "crates")):
        dirs[:] = [d for d in dirs if d not in ("target", ".git")]
        for a in arquivos:
            # só Rust: os .toml de regras e bloqueio ficam de fora de propósito
            if not a.endswith(".rs"):
                continue
            caminho = os.path.join(pasta, a)
            with open(caminho, encoding="utf8", errors="replace") as f:
                textos[caminho] = f.read()
    de_teste = set().union(*(modulos_de_teste(c, t) for c, t in textos.items()))
    ruins = []
    for caminho, texto in textos.items():
        if caminho not in de_teste:
            ruins += checar(os.path.relpath(caminho, RAIZ), texto)
    for rel, n, l in ruins:
        print(f"{rel}:{n}: trava direta: {l}")
    if ruins:
        print(f"FALHOU: {len(ruins)} travas diretas; use `core_model::trava` (crates/core-model/src/trava.rs)")
        return 1
    print(f"travas: {len(textos)} arquivos Rust conferidos, nenhuma trava direta fora dos testes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
