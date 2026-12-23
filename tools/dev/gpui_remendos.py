"""As nossas mudanças na GPUI (docs/GPUI.md): o que são, e levá-las para uma versão nova.

As cópias em vendor/ são o crate do crates.io mais os nossos remendos. A lista sai sempre da comparação com o
original do registro do Cargo, nunca da memória de alguém.

    python -X utf8 tools/dev/gpui_remendos.py                       # o que mudou, por arquivo
    python -X utf8 tools/dev/gpui_remendos.py --conferir            # falha se docs/GPUI.md não cita um deles
    python -X utf8 tools/dev/gpui_remendos.py --remendo SAIDA.patch # tudo num .patch, para ler
    python -X utf8 tools/dev/gpui_remendos.py --para 0.3.16 --saida PASTA

`--para` junta em três pontas (original velho, a nossa cópia, original novo) e escreve em PASTA/<crate>; vendor/ não é
tocado. Sai com erro e lista os arquivos em conflito, que ficam com as marcas `<<<<<<<`. A versão nova tem de estar no
registro do Cargo (`cargo fetch` com ela no Cargo.toml de um projeto qualquer).
"""
import argparse
import difflib
import glob
import os
import re
import shutil
import subprocess
import sys

RAIZ = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
CRATES = ["gpui-pre", "gpui-pre-windows"]
# não vão para vendor/ (ou são do registro): a falta deles não é um remendo
FORA = ("examples/", "benches/", "tests/", "docs/")
FORA_ARQUIVOS = {".cargo-ok", ".cargo_vcs_info.json", "Cargo.toml.orig", "Cargo.lock", ".cargo-checksum.json"}


def original(crate, versao):
    casa = os.environ.get("CARGO_HOME") or os.path.join(os.path.expanduser("~"), ".cargo")
    achou = glob.glob(os.path.join(glob.escape(casa), "registry", "src", "*", f"{crate}-{versao}"))
    if not achou:
        sys.exit(f"{crate} {versao} não está no registro do Cargo ({casa})")
    return achou[0]


def versao_de(pasta):
    with open(os.path.join(pasta, "Cargo.toml"), encoding="utf8") as f:
        return re.search(r'^version = "([^"]+)"', f.read(), re.M).group(1)


def arquivos(pasta):
    r = {}
    for d, _, fs in os.walk(pasta):
        for f in fs:
            rel = os.path.relpath(os.path.join(d, f), pasta).replace(os.sep, "/")
            if not rel.startswith(FORA) and rel not in FORA_ARQUIVOS:
                with open(os.path.join(d, f), "rb") as h:
                    r[rel] = h.read().replace(b"\r\n", b"\n")
    return r


def mudancas(crate):
    """(arquivo, "novo" | "mudado" | "tirado", antes, depois)"""
    nossa = os.path.join(RAIZ, "vendor", crate)
    a, b = arquivos(original(crate, versao_de(nossa))), arquivos(nossa)
    for f in sorted(a.keys() | b.keys()):
        if a.get(f) != b.get(f):
            yield f, "novo" if f not in a else "tirado" if f not in b else "mudado", a.get(f, b""), b.get(f, b"")


def diff(crate, f, antes, depois):
    return list(difflib.unified_diff(antes.decode("utf8", "replace").splitlines(True), depois.decode("utf8", "replace").splitlines(True),
                                     f"a/vendor/{crate}/{f}", f"b/vendor/{crate}/{f}"))


def levar(crate, versao, saida):
    nossa = os.path.join(RAIZ, "vendor", crate)
    velho, novo = original(crate, versao_de(nossa)), original(crate, versao)
    destino = os.path.join(saida, crate)
    if os.path.exists(destino):
        sys.exit(f"{destino} já existe: escolha outra pasta")
    for f, dados in arquivos(novo).items():
        os.makedirs(os.path.dirname(os.path.join(destino, f)), exist_ok=True)
        with open(os.path.join(destino, f), "wb") as h:
            h.write(dados)
    conflitos = []
    for f, tipo, antes, depois in mudancas(crate):
        alvo = os.path.join(destino, f)
        if tipo == "tirado":
            if os.path.exists(alvo):
                os.remove(alvo)
            continue
        os.makedirs(os.path.dirname(alvo), exist_ok=True)
        if tipo == "novo":
            if os.path.exists(alvo):
                conflitos.append(f"{f} (a versão nova também criou um arquivo com este nome)")
            with open(alvo, "wb") as h:
                h.write(depois)
            continue
        if not os.path.exists(alvo):
            conflitos.append(f"{f} (não existe mais na versão nova)")
            continue
        # três pontas; as cópias em LF, para o fim de linha não virar conflito
        pontas = []
        for nome, dados in (("nosso", depois), ("velho", antes)):
            pontas.append(f"{alvo}.{nome}")
            with open(pontas[-1], "wb") as h:
                h.write(dados)
        r = subprocess.run(["git", "merge-file", "-p", "-L", "nosso", "-L", f"original {versao_de(velho)}", "-L", f"original {versao}",
                            pontas[0], pontas[1], alvo], capture_output=True)
        for p in pontas:
            os.remove(p)
        with open(alvo, "wb") as h:
            h.write(r.stdout)
        if r.returncode != 0:
            conflitos.append(f"{f} ({r.returncode} trechos)" if 0 < r.returncode < 128 else f"{f} (git merge-file falhou: {r.stderr.decode()})")
    return [f"{crate}/{c}" for c in conflitos]


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--conferir", action="store_true")
    ap.add_argument("--remendo")
    ap.add_argument("--para")
    ap.add_argument("--saida")
    a = ap.parse_args()
    if a.para:
        if not a.saida:
            ap.error("--para pede --saida")
        conflitos = [c for k in CRATES for c in levar(k, a.para, os.path.abspath(a.saida))]
        if conflitos:
            sys.exit("Conflitos para resolver na mão:\n  " + "\n  ".join(conflitos))
        print(f"ok: remendos levados para {a.para} em {a.saida}. Agora siga docs/GPUI.md a partir do passo 3.")
        return
    with open(os.path.join(RAIZ, "docs", "GPUI.md"), encoding="utf8") as h:
        doc = h.read()
    faltam, tudo = [], []
    for k in CRATES:
        secao = re.search(rf"^### `{re.escape(k)}`\n(.*?)(?=^##|\Z)", doc, re.M | re.S)
        for f, tipo, antes, depois in mudancas(k):
            d = diff(k, f, antes, depois)
            tudo += d
            mais = sum(l.startswith("+") and not l.startswith("+++") for l in d)
            menos = sum(l.startswith("-") and not l.startswith("---") for l in d)
            print(f"{k}/{f}: {tipo}, +{mais} -{menos}")
            if not secao or f"`{f}`" not in secao.group(1):
                faltam.append(f"{k}/{f}")
    if a.remendo:
        with open(a.remendo, "w", encoding="utf8", newline="\n") as h:
            h.writelines(tudo)
    if a.conferir and faltam:
        sys.exit("docs/GPUI.md não cita:\n  " + "\n  ".join(faltam))


if __name__ == "__main__":
    main()
