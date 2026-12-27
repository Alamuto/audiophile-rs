#!/usr/bin/env python3
"""A bancada do celular (docs/BANCADA-CELULAR.md): abre cada tela do app, toca em cada peça, sorteia sequências e julga
tudo pelo olho (nomes, tamanhos, cortes), pelo app (quedas, travadas, invariantes) e pelo registro (tools/dev/juiz.py).

  python tools/dev/bancada-celular.py rapido                     o que roda antes de enviar (camada A, na JVM do Docker)
  python tools/dev/bancada-celular.py completo                   todos os cenários e sementes
  python tools/dev/bancada-celular.py varrer --cenario X --filtro Y
  python tools/dev/bancada-celular.py encolher "aleatorio:7:60" --cenario X   os passos que bastam para falhar
  python tools/dev/bancada-celular.py referencia mostrar|gravar
  python tools/dev/bancada-celular.py preparar                   compila o núcleo, os dados e o app
"""
import argparse
import collections
import concurrent.futures as cf
import datetime
import hashlib
import json
import os
import re
import subprocess
import sys
import threading
import time

AQUI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, AQUI)
import juiz  # noqa: E402

REPO = os.path.dirname(os.path.dirname(AQUI))
TESTES = os.environ.get("AUDIOPHILE_TESTES") or os.path.join(os.path.dirname(REPO), "testes")
SAIDA = os.path.join(TESTES, "tmp", "bancada-celular")
RELATORIOS = os.path.join(TESTES, "relatorios")
NOME = "audiophile-bancada-celular"
SH = "tools/android/bancada.sh"
BASH = r"C:\Program Files\Git\bin\bash.exe" if os.name == "nt" else "bash"
# quanto um caso pode ficar sem dizer nada
PRAZO_S = 90
# no CI a máquina já é Linux e é jogada fora: roda direto nela, com /src, /saida, /perfis e /target feitos pelo workflow
AQUI_MESMO = os.environ.get("NO_DOCKER") == "1"
PERFIL_CARGO = os.environ.get("BANCADA_PERFIL_CARGO", "release-celular")

PERFIS = {"normal": 600, "vazio": 0, "grande": 20000}


def cen(nome, tela="w411dp-h891dp-420dpi", idioma="pt-rBR", **k):
    return {"nome": nome, "tela": f"{idioma}-{tela}" if idioma else tela, "perfil": "normal", **k}


# a tela, a letra, o idioma, os dados: cada par importante aparece em algum
CENARIOS = {c["nome"]: c for c in [
    cen("comum"),
    cen("pequeno-letra-grande", "w320dp-h569dp-320dpi", letra=2.0),
    cen("arabe", idioma="ar", prefs={"idioma": "ar"}),
    cen("japones-claro", "w360dp-h740dp-xxhdpi", idioma="ja", prefs={"idioma": "ja", "tema": "Claro"}),
    cen("alemao-letra-media", "w360dp-h640dp-xhdpi", idioma="de", letra=1.3, prefs={"idioma": "de", "tema": "Preto"}),
    cen("deitado", "w891dp-h411dp-land-420dpi"),
    cen("tablet", "w800dp-h1280dp-xhdpi", idioma="en", prefs={"idioma": "en"}),
    cen("vazio", perfil="vazio"),
    cen("sem-movimento", prefs={"movimento_reduzido": True}),
    cen("grande", perfil="grande"),
]}
RAPIDOS = ["comum", "pequeno-letra-grande", "vazio"]


def bash(*a, **k):
    return subprocess.run([BASH, SH, *a], cwd=REPO, encoding="utf8", errors="replace", **k)


def docker(*a, **k):
    if AQUI_MESMO:
        return subprocess.run(list(a[2:]) if a[0] == "exec" else ["true"], encoding="utf8", errors="replace", **k)
    env = {**os.environ, "MSYS_NO_PATHCONV": "1"}
    return subprocess.run(["docker", *a], env=env, encoding="utf8", errors="replace", **k)


def digestao(pastas):
    h = hashlib.sha256()
    for p in pastas:
        p = os.path.join(REPO, p)
        arqs = [p] if os.path.isfile(p) else sorted(
            os.path.join(d, f) for d, _, fs in os.walk(p) if not re.search(r"[\\/](target|build|\.gradle|\.kotlin|jniLibs)([\\/]|$)", d) for f in fs)
        for a in arqs:
            # as regras e a lista de bloqueio são da pessoa: nem para o resumo se leem
            if os.path.basename(a) in ("regras.toml", "bloqueio.toml"):
                continue
            h.update(os.path.relpath(a, REPO).encode())
            with open(a, "rb") as f:
                h.update(f.read())
    return h.hexdigest()


def preparar(perfis, forcar=False):
    """Compila só o que mudou desde a última vez."""
    os.makedirs(SAIDA, exist_ok=True)
    guardado = os.path.join(SAIDA, "feito.json")
    feito = json.load(open(guardado, encoding="utf8")) if os.path.exists(guardado) else {}

    def etapa(nome, marca, *args):
        if feito.get(nome) == marca and not forcar:
            return
        t = time.time()
        r = bash(*args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        if r.returncode:
            print(r.stdout[-6000:])
            raise SystemExit(f"não deu para preparar: {nome}")
        feito[nome] = marca
        with open(guardado, "w", encoding="utf8") as f:
            json.dump(feito, f)
        print(f"  {nome}: {time.time() - t:.0f} s")

    etapa("nucleo", digestao(["crates", "Cargo.lock", "vendor"]), "nucleo")
    gerador = digestao(["crates/mobile-ffi/examples", "crates/core-store/src"])
    for p in perfis:
        etapa(f"dados {p}", gerador + str(PERFIS[p]), "dados", p, str(PERFIS[p]))
    etapa("app", digestao(["android/app/src", "android/app/build.gradle.kts", "android/build.gradle.kts", "i18n", "crates/i18n"]), "compila")


def ligar():
    docker("rm", "-f", NOME, capture_output=True)
    if AQUI_MESMO:
        return
    r = bash("fica", capture_output=True)
    if r.returncode:
        raise SystemExit(r.stderr)


JAVA = ("echo $$ > /tmp/{n}/pid; cd /src/android/app; exec java -Xmx1400m -XX:ReservedCodeCacheSize=256m -XX:+UseSerialGC -XX:TieredStopAtLevel=1 -Djava.io.tmpdir=/tmp/{n} "
        "-Duniffi.component.audiophile_nucleo.libraryOverride=/target/" + ("debug" if PERFIL_CARGO == "dev" else PERFIL_CARGO) + "/libaudiophile_nucleo.so "
        "-Drobolectric.graphicsMode=NATIVE -Drobolectric.offline=false -Drobolectric.logging.enabled=false "
        "-Dbancada.trabalho=/saida/{pasta}/trabalho.json "
        "--add-opens=java.base/java.lang=ALL-UNNAMED --add-opens=java.base/java.util=ALL-UNNAMED --add-opens=java.base/java.io=ALL-UNNAMED "
        "-cp \"$(cat /saida/classpath.txt)\" org.junit.runner.JUnitCore app.audiophile.bancada.Rodar")


def ler_jsonl(p):
    v = []
    if os.path.exists(p):
        with open(p, encoding="utf8", errors="replace") as f:
            for l in f:
                try:
                    v.append(json.loads(l))
                except ValueError:
                    pass
    return v


def uma_fatia(rodada, n, c, casos, ref):
    """Um processo por vez até os casos acabarem: o que cai ou trava é contado, e o resto segue em outro."""
    res, volta, prontos = [], 0, []
    # com 20 mil faixas um caso inteiro leva 40 s sozinho, e o dobro com a máquina cheia
    prazo = PRAZO_S * (2 if PERFIS[c["perfil"]] > 5_000 else 1)
    # o Robolectric guarda as janelas que já fecharam, cada uma com a sua coleção (no Android de verdade não: `horas`)
    # um sorteio abre várias vezes mais telas do que um caso fixo
    lote = len(casos) if PERFIS[c["perfil"]] <= 5_000 else 20 if any(x.startswith("aleatorio") for x in casos) else 60
    while casos:
        nome = f"{n:03}-{volta}"
        pasta = f"{rodada}/{nome}"
        dir_ = os.path.join(SAIDA, rodada, nome)
        os.makedirs(dir_, exist_ok=True)
        t = {"tela": c["tela"], "letra": c.get("letra", 1.0), "prefs": {"idioma": "pt-BR", "boas_vindas_vistas": True, "letras_online": False, "atualizar_ao_abrir": False, "guia_lembrete_visto": True, **c.get("prefs", {})},
             "perfil": f"/perfis/{c['perfil']}", "pareado": True, "saida": f"/saida/{pasta}", "casos": casos[:lote]}
        with open(os.path.join(dir_, "trabalho.json"), "w", encoding="utf8") as f:
            json.dump(t, f, ensure_ascii=False)
        with open(os.path.join(dir_, "java.txt"), "w", encoding="utf8") as sai:
            p = subprocess.Popen([*([] if AQUI_MESMO else ["docker", "exec", NOME]), "bash", "-c", f"mkdir -p /tmp/{nome}; " + JAVA.format(n=nome, pasta=pasta)],
                                 stdout=sai, stderr=subprocess.STDOUT)
            quieto, tam, travou = time.time(), 0, None
            arq = os.path.join(dir_, "casos.jsonl")
            while p.poll() is None:
                time.sleep(0.5)
                novo = os.path.getsize(arq) if os.path.exists(arq) else 0
                if novo != tam:
                    quieto, tam = time.time(), novo
                elif time.time() - quieto > prazo * (4 if not tam else 1):
                    travou = docker("exec", NOME, "bash", "-c", f"P=$(cat /tmp/{nome}/pid); jstack $P | grep -A60 'SDK 36 Main'; kill -9 $P",
                                    capture_output=True).stdout[:6000]
                    p.wait()
        linhas = ler_jsonl(arq)
        docker("exec", NOME, "rm", "-rf", f"/tmp/{nome}", capture_output=True)
        feitos = [l for l in linhas if "caso" in l]
        prontos += [l["pronto"] for l in linhas if "pronto" in l]
        if os.path.exists(os.path.join(dir_, "registro.txt")):
            os.makedirs(os.path.join(dir_, "logs"), exist_ok=True)
            os.replace(os.path.join(dir_, "registro.txt"), os.path.join(dir_, "logs", "trilha.txt"))
        juiz.julgar_processo(os.path.join(dir_, "logs"), feitos, {"faixas": PERFIS[c["perfil"]]}, {}, ref)
        for l in feitos:
            # mil mudanças na fila de propósito: aqui a repetição é o teste
            if l["caso"] == "fluxo:fila_sorteada" and "registro" in l:
                l["registro"]["falhas"] = [x for x in l["registro"].get("falhas", []) if x["regra"] != "laco"]
        comecados = [l["comecou"] for l in linhas if "comecou" in l]
        if len(comecados) > len(feitos):
            with open(os.path.join(dir_, "java.txt"), encoding="utf8", errors="replace") as f:
                fim = f.read()[-3000:]
            feitos.append({"caso": comecados[-1], "ms": 0, **({"travou": f"{prazo} s sem responder", "pilha": travou} if travou else {"panico": "o processo morreu", "pilha": fim})})
        elif not comecados:
            with open(os.path.join(dir_, "java.txt"), encoding="utf8", errors="replace") as f:
                feitos.append({"caso": "abrir o app", "ms": 0, "panico": "o app não abriu", "pilha": (travou or f.read())[-4000:]})
            casos = []
        for l in feitos:
            l["cenario"] = c["nome"]
            l["pasta"] = pasta
        res += feitos
        casos = casos[len([x for x in feitos if x["caso"] in casos]):]
        volta += 1
        if volta > 60:
            break
    return res, prontos


LUGARES = re.compile(r'(?:Lugar|tela)\("([a-z0-9_]+)"')


def larguras(textos):
    """A largura de cada texto medida na JVM (o emulador mede os mesmos)."""
    preparar(["normal"])
    ligar()
    pasta = "larguras"
    dir_ = os.path.join(SAIDA, pasta)
    os.makedirs(dir_, exist_ok=True)
    arq = os.path.join(dir_, "casos.jsonl")
    if os.path.exists(arq):
        os.remove(arq)
    with open(os.path.join(dir_, "trabalho.json"), "w", encoding="utf8") as f:
        json.dump({"tela": CENARIOS["comum"]["tela"], "prefs": {"idioma": "pt-BR", "boas_vindas_vistas": True}, "perfil": "/perfis/normal", "saida": f"/saida/{pasta}", "casos": [], "textos": textos}, f, ensure_ascii=False)
    try:
        docker("exec", NOME, "bash", "-c", f"mkdir -p /tmp/{pasta}; " + JAVA.format(n=pasta, pasta=pasta), capture_output=True, timeout=240)
    finally:
        docker("rm", "-f", NOME, capture_output=True)
    return next(l["larguras"] for l in ler_jsonl(arq) if "larguras" in l)


def lugares():
    with open(os.path.join(REPO, "android/app/src/bancada/java/app/audiophile/bancada/Lugares.kt"), encoding="utf8") as f:
        s = f.read()
    v = [f"aba_{a}" for a in ("Inicio", "Buscar", "Biblioteca", "Voce")] + LUGARES.findall(s)
    for prefixo, lista in re.findall(r'for \(\w in listOf\(([^)]*)\)\) add\(tela\("([a-z]+)_\$', s):
        v += [f"{lista}_{x.replace(':', '')}" for x in re.findall(r'"([^"]+)"', prefixo)]
    return v


def fluxos():
    with open(os.path.join(REPO, "android/app/src/bancada/java/app/audiophile/bancada/Fluxos.kt"), encoding="utf8") as f:
        return re.findall(r'^ {8,12}"([a-z0-9_]+)" to', f.read(), re.M)


def casos_de(c, modo, semente):
    v = [f"ver:{l}" for l in lugares()]
    if modo == "completo" or c["nome"] == "comum":
        v += [f"tocar:{l}:{k}:3" for l in lugares() for k in range(3)]
        # sem música não há fluxo; e a Activity do Robolectric não renasce (girar é do emulador)
        v += [f"fluxo:{f}" for f in fluxos() if c["perfil"] != "vazio" and f != "girar_no_player"]
    n, passos = {"rapido": (6, 40), "completo": (40, 60)}[modo]
    base = int(hashlib.md5(f"{semente}{c['nome']}".encode()).hexdigest()[:6], 16)
    v += [f"aleatorio:{base + k}:{passos}" for k in range(n)]
    return v


def rodar(pares, quantos, ref, nome_modo):
    """`pares`: (cenário, casos). Reparte em fatias que terminam juntas e devolve tudo."""
    rodada = datetime.datetime.now().strftime("r%d%H%M%S")
    peso = {"ver": 1.0, "tocar": 3.0, "aleatorio": 4.0, "fluxo": 3.0}
    total = sum(peso[x.split(":")[0]] for _, cs in pares for x in cs)
    fatias = []
    for c, cs in pares:
        k = max(1, round(quantos * 1.5 * sum(peso[x.split(":")[0]] for x in cs) / total))
        cs = sorted(cs, key=lambda x: -peso[x.split(":")[0]])
        fatias += [(c, cs[i::k]) for i in range(min(k, len(cs)))]
    fatias.sort(key=lambda f: -sum(peso[x.split(":")[0]] for x in f[1]))
    ligar()
    t0 = time.time()
    trava, res, prontos = threading.Lock(), [], []
    try:
        with cf.ThreadPoolExecutor(quantos) as ex:
            for f in cf.as_completed([ex.submit(uma_fatia, rodada, n, c, cs, ref) for n, (c, cs) in enumerate(fatias)]):
                r, p = f.result()
                with trava:
                    res += r
                    prontos += p
    finally:
        docker("rm", "-f", NOME, capture_output=True)
    return res, prontos, time.time() - t0


def defeitos(l, tela=False):
    v = []
    for k in ("panico", "travou", "falhou"):
        if k in l:
            v.append(f"{k}: {l[k]}")
    v += [f"registro: {f['regra']}: {f['o_que']}" for f in l.get("registro", {}).get("falhas", [])]
    if tela:
        v += [f"{x['tipo']}: [{x['tela']}] {x['onde']} {x['texto']}" for x in l.get("acesso", [])]
    return v


def aceitos():
    p = os.path.join(juiz.REFERENCIAS, "celular-tela.json")
    return json.load(open(p, encoding="utf8")) if os.path.exists(p) else {}


def resumir(res, prontos, t, modo, a_mostrar=25):
    ruins = [(l, d) for l in res for d in defeitos(l)]
    ja = aceitos()
    olho = {}
    for l in res:
        for x in l.get("acesso", []):
            onde = re.sub(r"\d+", "N", x["onde"])
            o = olho.setdefault((x["tipo"], x["tela"].split("+")[-1] if x["tipo"] != "texto_sobre_texto" else "", onde), {"vezes": 0, "cen": set(), "texto": x["texto"], "caso": l["caso"]})
            o["vezes"] += x["vezes"]
            o["cen"].add(l["cenario"])
    novos = {k: o for k, o in olho.items() if f"{k[0]}|{k[2]}" not in ja and k[0] not in ja}
    print(f"bancada do celular {modo}: {len(res)} casos em {t:.0f} s; {len(ruins)} falhas, {len(novos)} problemas de tela; abrir o app {juiz_mediana(prontos)} ms")
    grupos = collections.OrderedDict()
    for l, d in ruins:
        grupos.setdefault(re.sub(r"\d+", "N", d)[:160], []).append((l, d))
    for g, v in sorted(grupos.items(), key=lambda x: -len(x[1])):
        l, d = v[0]
        print(f"  RUIM {len(v)}× {d[:260]}\n       {l['cenario']} | {l['caso']} | {l.get('fez', '')[:90]} | {l['pasta']}")
        if l.get("pilha"):
            print("       " + " ⏎ ".join(x.strip() for x in l["pilha"].splitlines() if "app.audiophile" in x or "Exception" in x)[:500])
    por = collections.Counter(k[0] for k in novos)
    for (tipo, tela, onde), o in sorted(novos.items(), key=lambda x: (x[0][0], -x[1]["vezes"]))[:a_mostrar]:
        print(f"  {tipo} {o['vezes']}× [{tela}] “{onde[:50]}” {o['texto'][:80]} ({','.join(sorted(o['cen']))[:60]}; {o['caso']})")
    if len(novos) > a_mostrar:
        print(f"  … {dict(por)}")
    lentos = sorted(res, key=lambda l: -l.get("ms", 0))[:4]
    print("  mais lentos: " + ", ".join(f"{l['cenario']} {l['caso']} {l['ms'] / 1000:.0f} s" for l in lentos))
    os.makedirs(RELATORIOS, exist_ok=True)
    arq = os.path.join(RELATORIOS, f"bancada-celular-{modo}-{datetime.datetime.now():%Y-%m-%d-%H%M%S}.json")
    with open(arq, "w", encoding="utf8") as f:
        json.dump({"modo": modo, "segundos": round(t), "casos": res}, f, ensure_ascii=False)
    print("  " + arq)
    return 1 if ruins or novos else 0


def juiz_mediana(v):
    return sorted(v)[len(v) // 2] if v else 0


def encolher(a, ref):
    """O menor pedaço da sequência que ainda falha do mesmo jeito (corta metades, quartos… e por fim passo a passo)."""
    _, semente, passos = a.resto[0].split(":")[:3]
    c = CENARIOS[a.cenario or "comum"]

    def falha(conjuntos):
        pares = [(c, [f"aleatorio:{semente}:{passos}:{','.join(map(str, s))}"]) for s in conjuntos]
        res, _, _ = rodar(pares, min(a.processos, len(pares)), ref, "encolher")
        return {tuple(map(int, l["caso"].split(":")[3].split(","))): defeitos(l, True) for l in res if ":" in l["caso"]}

    s = list(range(int(passos)))
    d0 = falha([s])[tuple(s)]
    if not d0:
        print("não falhou agora")
        return 0
    d0 = [d for d in d0 if a.filtro in d]
    if not d0:
        print("falhou, mas não desse jeito")
        return 0
    chave = a.filtro or re.sub(r"\d+", "N", d0[0])[:80]
    print(f"{d0[0][:200]}")
    n = 2
    while len(s) > 1:
        tam = max(1, len(s) // n)
        tentativas = [s[:i] + s[i + tam:] for i in range(0, len(s), tam)]
        r = falha([x for x in tentativas if x])
        boa = next((x for x in tentativas if x and any((a.filtro in d if a.filtro else re.sub(r"\d+", "N", d)[:80] == chave) for d in r.get(tuple(x), []))), None)
        if boa:
            s, n = boa, max(2, n - 1)
            print(f"  {len(s)} passos")
        elif tam == 1:
            break
        else:
            n = min(len(s), n * 2)
    print(f"bastam {len(s)}: aleatorio:{semente}:{passos}:{','.join(map(str, s))}")
    return 1


def referencia(a):
    """As formas de erro que a bancada sabe que saem, com a condição de cada uma. `gravar` soma as da última rodada, e só as
    que casam com `--so`: entra na referência o que alguém olhou e explicou, nunca uma rodada inteira às cegas."""
    so = re.compile(a.so) if a.so else None
    arqs = sorted(x for x in os.listdir(RELATORIOS) if x.startswith(("bancada-celular-rapido", "bancada-celular-completo", "bancada-celular-varrer", "bancada-celular-emulador")))
    antes = juiz.referencia("celular") or {"erros": {}, "repete": {}}
    erros = {k: set(v) for k, v in antes["erros"].items()}
    repete = dict(antes["repete"])
    for x in arqs[-a.ultimas:]:
        with open(os.path.join(RELATORIOS, x), encoding="utf8") as f:
            for l in json.load(f)["casos"]:
                r = l.get("registro", {})
                for k in r.get("erros", []):
                    if so and not so.search(k):
                        continue
                    erros.setdefault(k, set()).add(r["condicao"])
                for k, n in r.get("repete", {}).items():
                    if so and not so.search(k):
                        continue
                    repete[k] = max(repete.get(k, 0), n)
    for k, v in sorted(erros.items()):
        if v - set(antes["erros"].get(k, ())):
            print(f"  + {sorted(v)} {k}")
    if a.resto[:1] == ["gravar"]:
        if not so:
            raise SystemExit("diga em --so o que foi conferido, por exemplo --so 'pc.falhou.*timed out'")
        with open(os.path.join(juiz.REFERENCIAS, "celular.json"), "w", encoding="utf8", newline="\n") as f:
            json.dump({"erros": {k: sorted(v) for k, v in sorted(erros.items())}, "repete": dict(sorted(repete.items()))}, f, ensure_ascii=False, indent=1)
            f.write("\n")
        print(f"gravadas {len(erros)} formas de erro")
    return 0


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("modo", choices=["rapido", "completo", "varrer", "encolher", "referencia", "preparar"])
    ap.add_argument("resto", nargs="*")
    ap.add_argument("--cenario")
    ap.add_argument("--filtro", default="")
    ap.add_argument("--processos", type=int, default=7)
    ap.add_argument("--semente", default="1")
    ap.add_argument("--ultimas", type=int, default=1)
    ap.add_argument("--so", default="", help="em `referencia`: só as formas que casam com esta expressão")
    ap.add_argument("--sem-compilar", action="store_true")
    a = ap.parse_args()
    if a.modo == "referencia":
        return referencia(a)
    nomes = a.cenario.split(",") if a.cenario else (RAPIDOS if a.modo == "rapido" else ["comum"] if a.modo in ("varrer", "encolher") else list(CENARIOS))
    if not a.sem_compilar:
        preparar(sorted({CENARIOS[n]["perfil"] for n in nomes}) if a.modo != "preparar" else ["normal", "vazio"])
    if a.modo == "preparar":
        return 0
    ref = juiz.referencia("celular") or {"erros": {}, "repete": {}}
    if a.modo == "encolher":
        return encolher(a, ref)
    pares = []
    for n in nomes:
        c = CENARIOS[n]
        cs = casos_de(c, "completo" if a.modo == "varrer" else a.modo, a.semente) if ":" not in a.filtro or not re.match(r"aleatorio:\d+:\d+", a.filtro) else [a.filtro]
        cs = [x for x in cs if a.filtro in x]
        if cs:
            pares.append((c, cs))
    res, prontos, t = rodar(pares, a.processos, ref, a.modo)
    return resumir(res, prontos, t, a.modo)


if __name__ == "__main__":
    for s in (sys.stdout, sys.stderr):
        s.reconfigure(encoding="utf8", line_buffering=True)
    raise SystemExit(main())
