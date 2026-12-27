"""Confere que a bancada de testes (docs/BANCADA.md) não vai aos pacotes publicados (decisão do usuário,
2026-12-21: a bancada é nossa, vai ao código aberto, nunca ao audiophile-releases).

Quatro provas, em segundos:
  1. features: o build do pacote do PC (`-p ui-desktop -p engine`, o que tools/release/empacotar.ps1 compila)
     e o do celular (`-p mobile-ffi`) não ligam a feature `bancada` em crate nenhum. Para o teste não passar
     à toa, confere também que, pedindo a feature, ela aparece.
  2. scripts: empacotar.ps1 e o build do APK não falam em bancada.
  3. app do celular: a bancada (docs/BANCADA-CELULAR.md) só entra no build com -Pbancada, e nada do app fala dela.
  4. pacotes prontos (com --exe ou --apk CAMINHO): não contêm o canal de controle nem o motor da bancada. A
     contraprova é o próprio pacote da bancada: com --tem, a prova exige achar.

    python -X utf8 tools/dev/sem-bancada-no-pacote.py
    python -X utf8 tools/dev/sem-bancada-no-pacote.py --exe target/release/audiophile-desktop.exe
    python -X utf8 tools/dev/sem-bancada-no-pacote.py --apk dist/Audiophile.apk
    python -X utf8 tools/dev/sem-bancada-no-pacote.py --apk android/app/build/outputs/apk/bancada/app-bancada.apk --tem
"""
import argparse
import os
import re
import subprocess
import sys
import zipfile

RAIZ = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
SCRIPTS = ["tools/release/empacotar.ps1", "tools/android/dentro.sh"]
# textos que só existem no código do canal e da varredura sem janela
# (e os desvios de teste da instalação, `instalar_ui::teste`, e as telas de mentira de `--abrir`)
MARCAS = [b"bancada.json", b"--bancada-sem-janela", b"bancada: canal em", b"--registro-falso", b"--sem-perguntar",
          b"--mini-trocar", b"guia_alvo_plugin", b"playlist_grande_yt"]
# no APK, os nomes das classes ficam nos .dex, dentro do zip
MARCAS_APK = [b"Lapp/audiophile/bancada/", b"audiophile-bancada"]
GRADLE = "android/app/build.gradle.kts"


def do_apk(caminho):
    """As marcas da bancada que estão no APK (código e manifesto)."""
    achou = set()
    with zipfile.ZipFile(caminho) as z:
        partes = [n for n in z.namelist() if n.endswith(".dex") or n == "AndroidManifest.xml"]
        if not any(n.endswith(".dex") for n in partes):
            sys.exit(f"{caminho} não tem código: não é o APK do app?")
        for n in partes:
            dados = z.read(n)
            achou |= {m.decode() for m in MARCAS_APK if m in dados}
            if n == "AndroidManifest.xml" and "bancada".encode("utf-16-le") in dados:
                achou.add("o manifesto fala em bancada")
    return sorted(achou)


def app_do_celular():
    """O que faria a bancada entrar no app publicado."""
    erros = []
    base = os.path.join(RAIZ, "android/app/src/main")
    for d, _, fs in os.walk(base):
        for f in fs:
            if f.endswith((".kt", ".xml")) and "app.audiophile.bancada" in open(os.path.join(d, f), encoding="utf8").read():
                erros.append(f"{f}, do app, usa a bancada")
    # no build, toda linha que fala da bancada mora dentro de um `if (project.hasProperty("bancada"))`
    fundo, dentro = 0, None
    for n, l in enumerate(open(os.path.join(RAIZ, GRADLE), encoding="utf8"), 1):
        codigo = re.sub(r"(^|\s)//.*", "", l)
        porta = 'hasProperty("bancada")' in codigo
        if "bancada" in codigo.lower() and not porta and dentro is None:
            erros.append(f"{GRADLE}:{n} põe a bancada em todo build")
        if porta and codigo.strip().startswith("if") and dentro is None:
            dentro = fundo
        fundo += codigo.count("{") - codigo.count("}")
        if dentro is not None and fundo <= dentro:
            dentro = None
    return erros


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
    ap.add_argument("--apk", help="APK a examinar")
    ap.add_argument("--tem", action="store_true", help="contraprova: o APK dado é o da bancada, e a prova tem de achar")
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
    erros += app_do_celular()
    if a.apk:
        achou = do_apk(a.apk)
        if a.tem and len(achou) < len(MARCAS_APK):
            erros.append(f"a prova não vê a bancada nem no APK dela (achou {achou})")
        elif not a.tem and achou:
            erros.append(f"{a.apk} contém {achou}")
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
