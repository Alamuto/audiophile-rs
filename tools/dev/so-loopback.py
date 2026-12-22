"""Prova, no código, que testes, exemplos e bancada só escutam no loopback (docs/TESTES.md, "Só loopback").

    python -X utf8 tools/dev/so-loopback.py

Procura binds em todas as interfaces (`0.0.0.0`, `UNSPECIFIED`, `[::]`, `"::"`) em todo o Rust de `crates/`:
- no código do app, cada um precisa da marca `escuta-todas` num comentário (na linha ou até 3 acima): escutar em
  todas as interfaces é escolha explícita, nunca padrão esquecido;
- em código de teste (`tests/`, `examples/`, `benches/`, a bancada, `*testes*.rs` e o que vem depois de um
  `#[cfg(test)]`), nenhum; só `escuta-todas-ignorado`, num arquivo com `#[ignore`, para teste que roda à parte e
  precisa de outra rede (o laboratório do IPv6, por exemplo).
Sai com código 1 e a lista quando acha algum. O vigia do `netstat` (`vigia_portas.py`) confere o mesmo rodando.
"""

import os
import re
import sys

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TODAS = re.compile(r'"0\.0\.0\.0[:"]|\(\s*"0\.0\.0\.0"|Ipv[46]Addr::UNSPECIFIED|"\[::\]:|"::"|"::0"')
# onde um endereço vira escuta
BIND = re.compile(r"bind|Listener|RelayConfig::new|UdpSocket")
TESTE_DIR = ("/tests/", "/examples/", "/benches/", "/bancada/")
ACIMA = 3


def eh_teste(rel):
    r = "/" + rel.replace("\\", "/")
    return any(d in r for d in TESTE_DIR) or "testes" in os.path.basename(r)


def checar(rel, texto):
    linhas = texto.splitlines()
    teste_desde = 0 if eh_teste(rel) else next(
        (i for i, l in enumerate(linhas) if l.strip().startswith("#[cfg(test)]")), len(linhas))
    tem_ignore = "#[ignore" in texto
    ruins = []
    for i, l in enumerate(linhas):
        codigo = l.split("//", 1)[0]
        if not TODAS.search(codigo):
            continue
        janela = linhas[max(0, i - ACIMA): i + 1]
        if not any(BIND.search(x.split("//", 1)[0]) for x in janela):
            continue
        marca = " ".join(janela)
        if i >= teste_desde:
            if "escuta-todas-ignorado" in marca and tem_ignore:
                continue
            ruins.append((rel, i + 1, "teste escutando fora do loopback", l.strip()))
        elif "escuta-todas" not in marca:
            ruins.append((rel, i + 1, "todas as interfaces sem a marca `escuta-todas`", l.strip()))
    return ruins


def main():
    ruins, vistos = [], 0
    for pasta, dirs, arquivos in os.walk(os.path.join(RAIZ, "crates")):
        dirs[:] = [d for d in dirs if d not in ("target", ".git")]
        for a in arquivos:
            # só Rust: os .toml de regras e bloqueio ficam de fora de propósito
            if not a.endswith(".rs"):
                continue
            caminho = os.path.join(pasta, a)
            with open(caminho, encoding="utf8", errors="replace") as f:
                texto = f.read()
            vistos += 1
            ruins += checar(os.path.relpath(caminho, RAIZ), texto)
    for rel, n, porque, l in ruins:
        print(f"{rel}:{n}: {porque}: {l}")
    if ruins:
        print(f"FALHOU: {len(ruins)} binds fora do loopback (docs/TESTES.md, \"Só loopback\")")
        return 1
    print(f"só loopback: {vistos} arquivos Rust conferidos, nenhum bind de teste fora do loopback")
    return 0


if __name__ == "__main__":
    sys.exit(main())
