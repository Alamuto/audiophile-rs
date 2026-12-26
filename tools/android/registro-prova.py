"""O registro do celular conta cada toque, e nada de pessoal? (docs/REGISTRO.md)

    python -X utf8 tools/android/registro-prova.py [--porta 5584] [--toques 60]

Anda pelo app de depuração já instalado no emulador `r11_teste` (nunca noutro aparelho): em cada tela toca no que houver,
segura, desliza, escreve e volta. Depois confere no registro que cada toque deixou um passo com tela e resultado, e que
nenhum texto da biblioteca, do PC ou digitado aparece nele. Não toca no que apaga, manda ou sai do app.
"""
import glob
import os
import re
import sqlite3
import subprocess
import sys
import tempfile
import time

PORTA = sys.argv[sys.argv.index("--porta") + 1] if "--porta" in sys.argv else "5584"
TOQUES = int(sys.argv[sys.argv.index("--toques") + 1]) if "--toques" in sys.argv else 60
ADB = os.path.join(os.environ.get("LOCALAPPDATA", ""), "Android", "Sdk", "platform-tools", "adb.exe")
APP = "app.audiophile"
NAO = re.compile(r"forget|esquecer|delete|apagar|remove|tirar|send|enviar|mandar|update|atualiz|sign|sair|pair|parear|frees|libera|spotify|import|clear|limpar|share|compartilhar|request|pedir|copy|salvar|save|folder|pasta", re.I)
DIGITADO = "zuleica"


def adb(*a):
    return subprocess.run([ADB, "-s", f"emulator-{PORTA}", *a], capture_output=True).stdout.decode("utf8", "replace")


def tela():
    adb("shell", "uiautomator", "dump", "/sdcard/u.xml")
    v = []
    for n in re.findall(r"<node [^>]*>", adb("shell", "cat", "/sdcard/u.xml")):
        g = lambda k: (re.search(rf' {k}="([^"]*)"', n) or [0, ""])[1]  # noqa: B023, E731
        if g("package") == APP:
            v.append((g("text") or g("content-desc"), g("clickable") == "true", [int(x) for x in re.findall(r"\d+", g("bounds"))]))
    return v


def registro():
    return adb("shell", f"run-as {APP} cat files/logs/trilha.txt").splitlines()


def nomes():
    """Títulos, artistas, álbuns e playlists do banco do app: nenhum pode estar no registro."""
    v = set()
    with tempfile.TemporaryDirectory() as d:
        for f in adb("shell", f"run-as {APP} find files -name *.db*").split():
            b = subprocess.run([ADB, "-s", f"emulator-{PORTA}", "exec-out", f"run-as {APP} cat {f}"], capture_output=True).stdout
            open(os.path.join(d, os.path.basename(f)), "wb").write(b)
        for f in glob.glob(d + "/*.db"):
            c = sqlite3.connect(f)
            for (t,) in list(c.execute("select name from sqlite_master where type='table'")):
                for col in [x[1] for x in c.execute(f"pragma table_info({t})")]:
                    if re.search(r"titulo|artista|album|nome", col) and not re.search(r"chave|_id|n_", col):
                        for (x,) in c.execute(f"select distinct {col} from {t} limit 5000"):
                            v |= {p.strip().lower() for p in re.split(r"[\x1f;\x00]", x if isinstance(x, str) else "")}
            c.close()
    return {n for n in v if len(n) > 1 and not re.fullmatch(r"[\d\W]+", n)}


def main():
    if "r11_teste" not in adb("emu", "avd", "name"):
        print("só no emulador r11_teste")
        return 2
    adb("shell", "monkey", "-p", APP, "-c", "android.intent.category.LAUNCHER", "1")
    time.sleep(4)
    antes = len(registro())
    vistos, feitos, t0 = set(), 0, time.time()
    for aba in ("Your library|Sua biblioteca", "Home|Início", "Search|Buscar", "You|Você"):
        for volta in range(max(1, TOQUES // 4)):
            nos = tela()
            if not nos:
                adb("shell", "input", "keyevent", "4")
                adb("shell", "monkey", "-p", APP, "-c", "android.intent.category.LAUNCHER", "1")
                time.sleep(1)
                continue
            # um cartão clicável não tem texto próprio: o que está dentro dele diz o que é
            alvos = []
            for _, c, q in nos:
                if not c or q[1] > 2180 or q[2] <= q[0]:
                    continue
                dentro = " ".join(t for t, _, r in nos if t and r[0] >= q[0] and r[1] >= q[1] and r[2] <= q[2] and r[3] <= q[3])
                if (aba, dentro, q[0] // 50) not in vistos and not NAO.search(dentro):
                    alvos.append((dentro, q))
            if volta == 0 or not alvos:
                q = next((r for t, _, r in nos if t in aba.split("|") and r[1] > 2000), None)
                if not q:
                    adb("shell", "input", "keyevent", "4")
                    time.sleep(0.3)
                    continue
                if volta and not alvos:
                    break
            else:
                dentro, q = alvos[volta % len(alvos)]
                vistos.add((aba, dentro, q[0] // 50))
            x, y = (q[0] + q[2]) // 2, (q[1] + q[3]) // 2
            if volta % 7 == 5:
                adb("shell", "input", "swipe", str(x), str(y), str(x), str(y), "700")
            else:
                adb("shell", "input", "tap", str(x), str(y))
            feitos += 1
            if aba.startswith("Search") and volta == 1:
                adb("shell", "input", "text", DIGITADO)
    time.sleep(4)
    linhas = registro()[antes:]
    toques = [i for i, l in enumerate(linhas) if " dedo.gesto qual=tocou" in l or " dedo.gesto qual=segurou" in l]
    mudos = []
    for k, i in enumerate(toques):
        fim = toques[k + 1] if k + 1 < len(toques) else len(linhas)
        # o toque que abre uma folha pode sair um instante antes da linha do dedo
        if not any(" PASSO " in l for l in linhas[max(0, i - 2):fim]):
            mudos.append(linhas[i])
    texto = "\n".join(linhas).lower()
    # sem os códigos e sem os nomes das telas e dos botões, que são do programa
    texto = re.sub(r"\b(?:tela|botao|para)=\S+|\b[a-z]+:[a-z0-9_-]{6}", " ", texto)
    # as amostras de som têm álbuns com nome de formato ("Opus"), que também é palavra do programa
    todos = (nomes() | {DIGITADO}) - {"opus", "mp3", "flac", "longo"}
    vazou = [n for n in todos if re.search(rf"(?<!\w){re.escape(n)}(?!\w)", texto)]
    acoes = {(m[1], (re.search(r"tela=(\S+)", l) or [0, ""])[1], (re.search(r"botao=(\S+)", l) or [0, ""])[1]) for l in linhas if (m := re.search(r" PASSO \S+ (\S+)", l))}
    sem_fim = [l for l in linhas if " PASSO " in l and " toque." in l and " tela=" not in l]
    print(f"registro do celular: {feitos} toques em {time.time() - t0:.0f} s, {len(toques)} chegaram ao app, {len(acoes)} ações diferentes, {len(linhas)} linhas")
    print("  toques sem passo:", len(mudos), *["\n    " + m for m in mudos[:8]])
    print(f"  nomes da biblioteca ({len(todos)}) ou o que se escreveu, no registro:", vazou or "nenhum")
    print("  passos sem tela:", len(sem_fim))
    if "--lista" in sys.argv:
        print("\n".join(" ".join(a) for a in sorted(acoes)))
    return 1 if vazou or sem_fim or not acoes else 0


if __name__ == "__main__":
    sys.exit(main())
