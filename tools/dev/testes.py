"""Roda a suíte inteira com os programas de teste ao mesmo tempo (o `cargo test` roda um de cada vez).

    python -X utf8 tools/dev/testes.py [--juntos N] [--filtro NOME] [argumentos do cargo, como -p engine]

No Windows, cada programa roda de `target/testes`, sempre com o mesmo nome: no lugar em que o cargo os deixa o
caminho muda a cada compilação, e o firewall pergunta de novo. `tools/dev/firewall-testes.ps1` libera essa pasta.

Os que medem tempo de verdade (rede e som) rodam depois, sozinhos: com o PC cheio eles estouram o prazo
sem nada errado. Sai com código 1 se algum teste falhar.
"""

import json
import os
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

# programas sensíveis a tempo: (pacote, alvo)
SOZINHOS = {("sync", "canal"), ("sync", "relay"), ("sync", "ipv6"), ("core-audio", "core_audio")}
if (os.cpu_count() or 1) < 12:
    # mede em segundos quanto a música demora a responder: numa máquina fraca (a da CI), só sozinho
    SOZINHOS.add(("sync", "ouvir"))


FILTRO = []


def compilar(extra):
    cmd = ["cargo", "test", "--no-run", "--message-format=json-render-diagnostics", *extra]
    p = subprocess.run(cmd, stdout=subprocess.PIPE, text=True, encoding="utf8")
    if p.returncode:
        sys.exit(p.returncode)
    progs = []
    for linha in p.stdout.splitlines():
        m = json.loads(linha)
        if m.get("reason") == "compiler-artifact" and m["profile"]["test"] and m.get("executable"):
            pasta = os.path.dirname(m["manifest_path"])
            progs.append((os.path.basename(pasta), m["target"]["name"], pasta, m["executable"]))
    return progs


def lugar_fixo(pacote, alvo, exe):
    if os.name != "nt":
        return exe
    raiz = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))), "target", "testes")
    os.makedirs(raiz, exist_ok=True)
    fixo = os.path.join(raiz, f"{pacote}-{alvo}.exe")
    try:
        shutil.copyfile(exe, fixo)
    except OSError:
        # outra sessão está rodando este mesmo teste
        return exe
    return fixo


def rodar(prog):
    pacote, alvo, pasta, exe = prog
    exe = lugar_fixo(pacote, alvo, exe)
    t = time.time()
    env = {**os.environ, "CARGO_MANIFEST_DIR": pasta}
    p = subprocess.run(
        [exe, *FILTRO], cwd=pasta, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf8",
        errors="replace",
    )
    return f"{pacote}/{alvo}", time.time() - t, p.returncode, p.stdout


def main():
    args = sys.argv[1:]
    juntos = 6
    if "--juntos" in args:
        i = args.index("--juntos")
        juntos = int(args[i + 1])
        del args[i : i + 2]
    if "--filtro" in args:
        i = args.index("--filtro")
        FILTRO.append(args[i + 1])
        del args[i : i + 2]
    extra = args or ["--workspace"]
    t0 = time.time()
    progs = compilar(extra)
    t1 = time.time()
    so = [p for p in progs if (p[0], p[1].replace("-", "_")) in SOZINHOS]
    resto = [p for p in progs if p not in so]
    with ThreadPoolExecutor(juntos) as ex:
        res = list(ex.map(rodar, resto))
    res += [rodar(p) for p in so]
    ruins = [r for r in res if r[2]]
    for nome, _, cod, saida in ruins:
        print(f"\n===== {nome} (código {cod})\n{saida}")
    print("mais lentos: " + ", ".join(f"{n} {s:.0f} s" for n, s, _, _ in sorted(res, key=lambda r: -r[1])[:5]))
    passou = sum(int(l.split(" passed")[0].split()[-1]) for r in res for l in r[3].splitlines() if " passed;" in l)
    print(f"{passou} testes passaram, {len(ruins)} de {len(res)} programas falharam; "
          f"compilar {t1 - t0:.0f} s, rodar {time.time() - t1:.0f} s")
    sys.exit(bool(ruins))


if __name__ == "__main__":
    main()
