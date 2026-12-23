"""Confere que a bancada de testes (docs/BANCADA.md) não vai aos pacotes publicados (decisão do usuário,
2026-12-21: a bancada é nossa, vai ao código aberto, nunca ao audiophile-releases).

Três provas, em segundos:
  1. features: o build do pacote do PC (`-p ui-desktop -p engine`, o que tools/release/empacotar.ps1 compila)
     e o do celular (`-p mobile-ffi`) não ligam a feature `bancada` em crate nenhum. Para o teste não passar
     à toa, confere também que, pedindo a feature, ela aparece.
  2. scripts: empacotar.ps1 e o build do APK não falam em bancada.
  3. binário (com --exe CAMINHO): o programa não contém o canal de controle nem a varredura sem janela.

    python -X utf8 tools/dev/sem-bancada-no-pacote.py
    python -X utf8 tools/dev/sem-bancada-no-pacote.py --exe target/release/audiophile-desktop.exe
"""
import argparse
import os
import subprocess
import sys

RAIZ = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
SCRIPTS = ["tools/release/empacotar.ps1", "tools/android/dentro.sh"]
# textos que só existem no código do canal e da varredura sem janela
# (e os desvios de teste da instalação, `instalar_ui::teste`, e as telas de mentira de `--abrir`)
MARCAS = [b"bancada.json", b"--bancada-sem-janela", b"bancada: canal em", b"--registro-falso", b"--sem-perguntar",
          b"--mini-trocar", b"guia_alvo_plugin", b"playlist_grande_yt"]


def features(*args):
    # cada linha: "pacote vX (caminho)|feature1,feature2" (o caminho pode ter "bancada" no nome da pasta)
    r = subprocess.run(["cargo", "tree", "-e", "normal", "--target", "all", "--prefix", "none", "-f", "{p}|{f}",
                        *args], cwd=RAIZ, capture_output=True, text=True, encoding="utf8")
    if r.returncode != 0:
        sys.exit(f"cargo tree falhou: {r.stderr[-2000:]}")
    achou = set()
    for l in r.stdout.splitlines():
        pacote, _, fs = l.rpartition("|")
        if "bancada" in fs.split(","):
            achou.add(pacote.split(" ")[0])
    return sorted(achou)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--exe", help="binário a examinar (por exemplo o de release)")
    a = ap.parse_args()
    erros = []
    for alvo in (["-p", "ui-desktop", "-p", "engine"], ["-p", "mobile-ffi"]):
        achou = features(*alvo)
        if achou:
            erros.append(f"o build de {' '.join(alvo)} liga a bancada em {achou}")
    if not features("-p", "ui-desktop", "--features", "ui-desktop/bancada"):
        erros.append("o teste não vê a feature nem quando ela é pedida (cargo tree mudou de formato?)")
    for s in SCRIPTS:
        caminho = os.path.join(RAIZ, s)
        if os.path.exists(caminho) and "bancada" in open(caminho, encoding="utf8", errors="replace").read().lower():
            erros.append(f"{s} fala em bancada")
    if a.exe:
        dados = open(a.exe, "rb").read()
        for m in MARCAS:
            if m in dados:
                erros.append(f"{a.exe} contém {m.decode()!r}")
    if erros:
        print("A BANCADA IRIA AO PACOTE:\n  " + "\n  ".join(erros))
        sys.exit(1)
    print("ok: a bancada fica fora dos pacotes" + (f" ({os.path.basename(a.exe)} examinado)" if a.exe else ""))


if __name__ == "__main__":
    main()
