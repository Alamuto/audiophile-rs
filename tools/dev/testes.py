"""Roda a suíte inteira com os programas de teste ao mesmo tempo (o `cargo test` roda um de cada vez).

    python -X utf8 tools/dev/testes.py [--juntos N] [--filtro NOME] [--afetados BASE] [argumentos do cargo, como -p engine]

`--afetados BASE` testa só os pacotes que mudaram desde BASE (um commit, `origin/main`) e os que dependem deles.

No Windows, cada programa roda de `target/testes`, sempre com o mesmo nome: no lugar em que o cargo os deixa o
caminho muda a cada compilação. Com tudo no loopback (docs/TESTES.md, "Só loopback"), o firewall já nem pergunta.

Os que medem tempo de verdade (rede e som) rodam depois, sozinhos: com o PC cheio eles estouram o prazo
sem nada errado. Sai com código 1 se algum teste falhar.

Enquanto rodam, `vigia_portas.py` lê o `netstat`: programa de teste escutando fora do loopback (0.0.0.0, ::) também
faz sair com código 1 (docs/TESTES.md, "Só loopback").
"""

import json
import os
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from vigia_portas import Vigia  # noqa: E402

# programas sensíveis a tempo: (pacote, alvo)
SOZINHOS = {("sync", "canal"), ("sync", "relay"), ("sync", "ipv6"), ("core-audio", "core_audio")}
if (os.cpu_count() or 1) < 12:
    # mede em segundos quanto a música demora a responder: numa máquina fraca (a da CI), só sozinho
    SOZINHOS.add(("sync", "ouvir"))


# mexer em qualquer um destes roda tudo
GLOBAIS = ("Cargo.lock", "Cargo.toml", "vendor/", ".github/workflows/", "tools/dev/testes.py", ".cargo/", "rust-toolchain")


def sozinhos_mudaram(base):
    """Diz se os testes sozinhos precisam rodar e por quê. Na dúvida, roda (True)."""
    if not base or set(base) == {"0"}:
        return True, "sem faixa de commits"
    d = subprocess.run(["git", "diff", "--name-only", base, "HEAD"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding="utf8")
    m = subprocess.run(["cargo", "metadata", "--format-version", "1", "--no-deps"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding="utf8")
    if d.returncode or m.returncode:
        return True, "não deu para calcular a faixa"
    arquivos = [a.strip() for a in d.stdout.splitlines() if a.strip()]
    raiz = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    for a in arquivos:
        if a.startswith(GLOBAIS):
            return True, f"mudou {a}"
    pacotes = json.loads(m.stdout)["packages"]
    dir_de = {os.path.normcase(os.path.dirname(x["manifest_path"])): x for x in pacotes}
    # fecho dos crates locais de que os testes sozinhos dependem
    fila = [x for x in pacotes if os.path.basename(os.path.dirname(x["manifest_path"])) in {p for p, _ in SOZINHOS}]
    visto = set()
    while fila:
        x = fila.pop()
        pasta = os.path.normcase(os.path.dirname(x["manifest_path"]))
        if pasta in visto:
            continue
        visto.add(pasta)
        for dep in x["dependencies"]:
            alvo = dep.get("path") and dir_de.get(os.path.normcase(os.path.normpath(dep["path"])))
            if alvo:
                fila.append(alvo)
    prefixos = [os.path.relpath(v, os.path.normcase(raiz)).replace("\\", "/") + "/" for v in visto]
    for a in arquivos:
        for pref in prefixos:
            if a.lower().startswith(pref.lower()):
                return True, f"mudou {a}"
    return False, "nenhum crate deles (nem dependência local) mudou"


def afetados(base):
    """Os pacotes que um envio desde `base` pode quebrar: os que mudaram e os que dependem deles.
    None quando é para testar tudo (mudou algo global ou não deu para calcular)."""
    d = subprocess.run(["git", "diff", "--name-only", base], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding="utf8")
    s = subprocess.run(["git", "ls-files", "--others", "--exclude-standard"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding="utf8")
    m = subprocess.run(["cargo", "metadata", "--format-version", "1", "--no-deps"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding="utf8")
    if d.returncode or m.returncode:
        return None
    arquivos = [a.strip() for a in (d.stdout + s.stdout).splitlines() if a.strip()]
    if any(a.startswith(GLOBAIS) for a in arquivos):
        return None
    raiz = os.path.normcase(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
    pacotes = json.loads(m.stdout)["packages"]
    pasta_de = {x["name"]: os.path.relpath(os.path.normcase(os.path.dirname(x["manifest_path"])), raiz).replace("\\", "/") + "/" for x in pacotes}
    mudaram = {n for n, pref in pasta_de.items() if any(a.lower().startswith(pref.lower()) for a in arquivos)}
    nome_de = {os.path.normcase(os.path.dirname(x["manifest_path"])): x["name"] for x in pacotes}
    quem_usa = {}
    for x in pacotes:
        for dep in x["dependencies"]:
            alvo = dep.get("path") and nome_de.get(os.path.normcase(os.path.normpath(dep["path"])))
            if alvo:
                quem_usa.setdefault(alvo, set()).add(x["name"])
    fila, visto = list(mudaram), set(mudaram)
    while fila:
        for u in quem_usa.get(fila.pop(), ()):
            if u not in visto:
                visto.add(u)
                fila.append(u)
    return sorted(visto)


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
    desde = None
    if "--so-se-mudou" in args:
        i = args.index("--so-se-mudou")
        desde = args[i + 1]
        del args[i : i + 2]
    if "--afetados" in args:
        i = args.index("--afetados")
        base = args[i + 1]
        del args[i : i + 2]
        so = afetados(base)
        if so is not None:
            so = [p for p in so if p != "gpui-nowplaying"]
            if not so:
                print(f"nenhum pacote mudou desde {base}: sem testes de código")
                sys.exit(0)
            print("testes afetados: " + ", ".join(so))
            args = [a for a in args if a not in ("--workspace",)]
            args = [x for p in so for x in ("-p", p)] + [a for a in args if not a.startswith("--exclude")]
            # o --exclude vinha com o nome logo depois
            args = [a for i, a in enumerate(args) if not (i and args[i - 1] == "--exclude")]
        else:
            print("testes afetados: todos")
    extra = args or ["--workspace"]
    t0 = time.time()
    progs = compilar(extra)
    t1 = time.time()
    so = [p for p in progs if (p[0], p[1].replace("-", "_")) in SOZINHOS]
    resto = [p for p in progs if p not in so]
    if desde is not None:
        rodam, porque = sozinhos_mudaram(desde)
        if rodam:
            print(f"testes sozinhos: rodando todos ({porque})")
        else:
            print("testes sozinhos PULADOS: " + ", ".join(f"{p[0]}/{p[1]}" for p in so) + f" ({porque})")
            so = []
    with Vigia() as vigia:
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
    portas = vigia.relatorio()
    if portas:
        print(portas)
    sys.exit(bool(ruins) or bool(vigia.achados))


if __name__ == "__main__":
    main()
