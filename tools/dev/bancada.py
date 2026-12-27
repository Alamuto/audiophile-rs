"""A bancada de testes da interface (docs/BANCADA.md).

    python -X utf8 tools/dev/bancada.py rapido                 # < 1-2 min: sempre, e antes de cada envio
    python -X utf8 tools/dev/bancada.py completo               # até os limites: antes de versões
    python -X utf8 tools/dev/bancada.py varrer --cenario NOME [--filtro CASO] [--explorar N]
    python -X utf8 tools/dev/bancada.py aleatorio --cenario NOME --semente S --passos N
    python -X utf8 tools/dev/bancada.py roteiro RELATO [--sessao S] [--so-traduzir]   # refaz os passos de um relato
    python -X utf8 tools/dev/bancada.py referencia mostrar|gravar [--ultimas N]   # o que o juiz do registro já conhece
    python -X utf8 tools/dev/bancada.py cenarios               # lista os cenários (rapido e completo)

  O app de verdade, pelo canal de controle (um perfil de teste, nunca o real):
    python -X utf8 tools/dev/bancada.py app [--exe CAMINHO] [--faixas N]   # monta o perfil, abre e espera o canal
    python -X utf8 tools/dev/bancada.py canal arvore [--tudo]
    python -X utf8 tools/dev/bancada.py canal clicar ALVO | direito ALVO | tocar ALVO | segurar ALVO | deslizar ALVO DX DY | rolar ALVO DY | digitar ALVO TEXTO
    python -X utf8 tools/dev/bancada.py canal teclas "ctrl-k escape" | esperar TEXTO [MS] | estado | captura NOME | sair

ALVO: o nome interno (ou o fim dele: `topo_config`), `texto=Configurações`, `texto==Sair` ou `#N` da última árvore.

Opções: --juntos N (processos ao mesmo tempo; padrão: núcleos - 2), --perfil-cargo P (padrão `bancada`; a CI usa
`dev`), --sem-compilar, --exe CAMINHO. Sai com 1 se houver pânico, travamento, falha ou
algo que o juiz do registro (tools/dev/juiz.py) reprova: clique mudo, ação sem fim, falha calada, erro novo, laço.
Relatórios: projeto audiofilo\\testes\\relatorios\\bancada-AAAA-MM-DD-HHMMSS.{json,html}.
"""

import argparse
import datetime
import html
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import juiz  # noqa: E402
from vigia_portas import Vigia  # noqa: E402

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TESTES = os.environ.get("AUDIOPHILE_TESTES") or os.path.join(os.path.dirname(RAIZ), "testes")
TMP = os.path.join(TESTES, "tmp", "bancada")
RELATORIOS = os.path.join(TESTES, "relatorios")
# o disco do usuário anda cheio: abaixo disso a bancada nem começa
MINIMO_LIVRE_GB = 10


def cen(nome, **k):
    c = {"nome": nome, "largura": 1360, "altura": 860, "escala": 1.0, "tema": "escuro", "idioma": "pt-BR",
         "faixas": 2000, "nucleos": 0, "memoria_mb": 0, "disco": "normal", "texto": 1.0, "reduzido": True,
         "semente": 1, "online": False, "toque": "auto", "contraste": False}
    if "rede" in k:
        # rede ruim: as buscas na internet ligadas, e mais prazo (as tentativas esperam de verdade)
        k.setdefault("online", True)
        k.setdefault("limite_s", 240)
    extra = {x: k.pop(x) for x in ("rede", "soulseek_falso", "explorar", "passos", "limite_s", "relogio_s") if x in k}
    c.update(k)
    return c, extra


# O modo rápido: o essencial em cada dimensão que mais quebra a tela (tamanho, escala, idioma longo, tema)
RAPIDO = [
    cen("padrao"),
    cen("pequeno-150-longo", largura=960, altura=600, escala=1.5, idioma="longo", tema="claro"),
    cen("4k-200-en-20mil", largura=1920, altura=1080, escala=2.0, idioma="en", tema="preto", faixas=20000),
    cen("vazio-1nucleo", faixas=0, nucleos=1, disco="cheio"),
    cen("toque-960", largura=960, altura=600, toque="sempre"),
]
RAPIDO_ALEATORIO = [cen("aleatorio-rapido", semente=7, passos=120)]

# O modo completo: combinações de todas as dimensões (pares cobertos, não o produto inteiro)
COMPLETO = RAPIDO + [
    cen("minimo-960", largura=960, altura=600),
    cen("hd-125-de", largura=1600, altura=900, escala=1.25, idioma="de"),
    cen("fullhd-150-ja", largura=1920, altura=1080, escala=1.5, idioma="ja-JP", tema="claro"),
    cen("4k-250-ru", largura=3840, altura=2160, escala=2.5, idioma="ru"),
    cen("ultra-larga-el", largura=3440, altura=1440, escala=1.0, idioma="el", tema="preto"),
    cen("alta-estreita", largura=960, altura=1400, escala=1.0, idioma="fr"),
    cen("texto-grande-longo", largura=1360, altura=860, texto=1.4, idioma="longo"),
    cen("texto-200", largura=960, altura=600, texto=2.0),
    cen("contraste-escuro", contraste=True),
    cen("contraste-claro-toque", contraste=True, tema="claro", toque="sempre"),
    cen("toque-largo-longo", toque="sempre", idioma="longo", largura=1920, altura=1080),
    cen("texto-pequeno-zh", texto=0.85, idioma="zh-CN", tema="claro"),
    cen("movimento-ligado", reduzido=False, tema="claro"),
    cen("500mil", faixas=500000, largura=1920, altura=1080, explorar=8),
    cen("100mil-2nucleos-lento", faixas=100000, nucleos=2, disco="lento", explorar=8),
    cen("50mil-pouca-memoria", faixas=50000, memoria_mb=1200),
    cen("1-faixa", faixas=1, idioma="en"),
    cen("disco-cheio-longo", disco="cheio", idioma="longo", largura=960, altura=600),
    cen("rede-lenta", rede="lenta", soulseek_falso=True, explorar=2),
    cen("rede-perda-slsk", rede="perda", soulseek_falso=True, idioma="en", explorar=2),
    cen("slsk-falso-4k", soulseek_falso=True, largura=2560, altura=1440, escala=2.0),
    cen("es-claro", idioma="es", tema="claro", faixas=5000),
    cen("pt-PT-preto", idioma="pt-PT", tema="preto"),
    cen("vi-tr-150", idioma="vi", escala=1.5),
]
COMPLETO_ALEATORIO = [
    cen(f"aleatorio-{s}", semente=s, passos=1500, **({"faixas": 20000} if s % 2 else {})) for s in (11, 23, 37, 41, 59, 67)
] + [
    cen("aleatorio-longo-pequeno", semente=83, passos=1500, idioma="longo", largura=960, altura=600, escala=1.5),
    cen("aleatorio-slsk", semente=97, passos=1000, soulseek_falso=True, rede="perda"),
]


def todos():
    return {c["nome"]: (c, e) for c, e in COMPLETO + COMPLETO_ALEATORIO + RAPIDO_ALEATORIO}


def exe_padrao(perfil):
    return os.path.join(RAIZ, "target", "debug" if perfil == "dev" else perfil, "audiophile-desktop.exe")


def compilar(perfil):
    t = time.time()
    cmd = ["cargo", "build", "-p", "ui-desktop", "--features", "bancada", "--profile", perfil]
    p = subprocess.run(cmd, cwd=RAIZ)
    if p.returncode:
        sys.exit(p.returncode)
    return time.time() - t


def um_processo(exe, pasta, t):
    """Um processo: um caso da varredura (ou uma sequência aleatória) num app recém-aberto, num perfil só dele."""
    cenario, nome, casos = t["cenario"], t["nome"], t["casos"]
    saida = os.path.join(pasta, f"{nome}.jsonl")
    perfil = os.path.join(pasta, "perfis", nome)
    pedido = {"cenario": cenario, "perfil": perfil, "saida": saida, "modo": t["modo"], "casos": casos, **t["opcoes"]}
    arq = os.path.join(pasta, f"{nome}.pedido.json")
    with open(arq, "w", encoding="utf8") as f:
        json.dump(pedido, f, ensure_ascii=False)
    t0 = time.time()
    p = subprocess.run([exe, "--bancada-sem-janela", arq], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                       text=True, encoding="utf8", errors="replace", timeout=6 * 3600)
    linhas = ler_jsonl(saida)
    # 101 e 102: pânico e travamento, já escritos com o caso e a pilha
    if p.returncode not in (0, 101, 102):
        linhas.append({"cenario": cenario["nome"], "caso": "processo", "falhou":
                       f"saiu com {p.returncode}: {p.stdout[-2000:]}"})
    # cada caso pedido tem de ter dado resposta: um que some não pode passar por bom
    # (num pânico ou travamento o caso vem como "12:tela:config > botão")
    feitos = {re.sub(r"^\d+:", "", str(l["caso"])).split(" > ")[0] for l in linhas if "caso" in l}
    for c in casos:
        if c not in feitos:
            linhas.append({"cenario": cenario["nome"], "caso": c, "sem_resposta": True,
                           "falhou": f"não deu resultado (o processo saiu com {p.returncode})"})
    # o registro do app nesse perfil, caso por caso (tools/dev/juiz.py)
    tj = time.perf_counter()
    juiz.julgar_processo(os.path.join(perfil, "logs"), linhas, cenario, t["opcoes"], t.get("ref"))
    if linhas:
        linhas[0]["_juiz_s"] = time.perf_counter() - tj
    if not t.get("manter"):
        shutil.rmtree(perfil, ignore_errors=True)
    s = time.time() - t0
    for l in linhas:
        l["_processo"] = nome
    return nome, s, linhas


def listar_casos(exe, pasta):
    arq, saida = os.path.join(pasta, "casos.pedido.json"), os.path.join(pasta, "casos.json")
    with open(arq, "w", encoding="utf8") as f:
        json.dump({"modo": "casos", "saida": saida}, f)
    subprocess.run([exe, "--bancada-sem-janela", arq], check=True)
    with open(saida, encoding="utf8") as f:
        return json.load(f)


# Acima disto, abrir o app para cada tela custaria minutos: as telas e os diálogos vão em grupos (os fluxos, nunca)
FAIXAS_DEMAIS = 50_000


def repartir(c, casos):
    """Os casos de cada processo do cenário: um por processo, para nada do caso anterior ficar (B3)."""
    if c["faixas"] < FAIXAS_DEMAIS:
        return [[k] for k in casos]
    olhar = [k for k in casos if not k.startswith("fluxo:")]
    return [g for g in (olhar[i::8] for i in range(8)) if g] + [[k] for k in casos if k.startswith("fluxo:")]


def fluxos_sem_prova(linhas, casos):
    """Os fluxos que não conferiram em cenário nenhum: pulado em todos, o teste não prova nada (U5)."""
    bons = {l["caso"] for l in linhas if "medidas" in l and not l.get("pulou") and not l.get("falhou")}
    return [k for k in casos if k.startswith("fluxo:") and k not in bons]


def ler_jsonl(caminho):
    v = []
    if os.path.exists(caminho):
        with open(caminho, encoding="utf8") as f:
            for l in f:
                l = l.strip()
                if l:
                    try:
                        v.append(json.loads(l))
                    except json.JSONDecodeError:
                        pass
    return v


def repetir_cmd(l, cen):
    if "passo" in l or str(l.get("caso", "")).startswith("passo") or "aleatorio" in cen:
        return f'python -X utf8 tools/dev/bancada.py aleatorio --cenario {cen}'
    caso = str(l.get("caso", ""))
    if ":" in caso and caso.split(":", 1)[0].isdigit():
        caso = caso.split(":", 1)[1]
    base = caso.split(" > ")[0]
    ex = " --explorar 999" if " > " in caso else ""
    return f'python -X utf8 tools/dev/bancada.py varrer --cenario {cen} --filtro "{base}"{ex}'


def resumir(linhas, tempos, modo_nome, t_compilar, t_total):
    por_cen = {}
    ruins = []
    problemas = {}
    for l in linhas:
        c = l.get("cenario", "?")
        r = por_cen.setdefault(c, {"casos": 0, "panicos": 0, "travou": 0, "falhas": 0, "erros": 0,
                                   "problemas": 0, "encurtados": 0, "p95_ms": 0.0, "max_ms": 0.0, "mem_mb": 0.0,
                                   "abrir_ms": None})
        if "medidas" in l:
            r["casos"] += 1
            m = l["medidas"]
            r["p95_ms"] = max(r["p95_ms"], m.get("quadro_p95_ms", 0))
            r["max_ms"] = max(r["max_ms"], m.get("quadro_max_ms", 0))
            r["mem_mb"] = max(r["mem_mb"], m.get("memoria_mb", 0))
            r["encurtados"] = max(r["encurtados"], l.get("encurtados", 0))
        if l.get("abrir_ms") is not None:
            r["abrir_ms"] = l["abrir_ms"]
        for p in l.get("problemas", []):
            r["problemas"] += 1
            k = (p["tipo"], p.get("onde", ""), p.get("texto", "")[:80])
            d = problemas.setdefault(k, {"tipo": p["tipo"], "onde": p.get("onde", ""), "texto": p.get("texto", ""),
                                         "vezes": 0, "cenarios": set(), "casos": set(), "repetir": repetir_cmd(l, c)})
            d["vezes"] += 1
            d["cenarios"].add(c)
            d["casos"].add(str(l.get("caso", "")))
        erros = [e for e in l.get("erros", []) if e.startswith("ERROR")]
        r["erros"] += len(erros)
        grave = None
        if "panico" in l:
            r["panicos"] += 1
            grave = "pânico: " + l["panico"]
        elif "travou" in l:
            r["travou"] += 1
            grave = "travou: " + l["travou"]
        elif l.get("falhou") and (l.get("sem_resposta") or l.get("caso") in ("abrir", "processo", "bancada")
                                  or str(l.get("caso", "")).startswith("fluxo:")):
            r["falhas"] += 1
            grave = "falhou: " + str(l["falhou"])
        elif l.get("acesso"):
            r["falhas"] += 1
            grave = "acesso: " + str(l["acesso"])
        elif (l.get("registro") or {}).get("falhas"):
            r["falhas"] += 1
            fs = l["registro"]["falhas"]
            grave = "registro: " + "; ".join(f"{f['regra']}: {f['o_que']}" for f in fs[:4])
        elif erros:
            grave = "erro: " + erros[0]
        if grave:
            ruins.append({"cenario": c, "caso": l.get("caso"), "o_que": grave, "pilha": l.get("pilha", "")[:4000],
                          "tempo": (l.get("registro") or {}).get("tempo", []),
                          "repetir": repetir_cmd(l, c)})
    lista = sorted(problemas.values(), key=lambda d: (-len(d["cenarios"]), -d["vezes"]))
    for d in lista:
        d["cenarios"] = sorted(d["cenarios"])
        d["casos"] = sorted(d["casos"])[:6]
    return {"modo": modo_nome, "quando": datetime.datetime.now().isoformat(timespec="seconds"),
            "compilar_s": round(t_compilar, 1), "total_s": round(t_total, 1),
            "processos": {n: round(s, 1) for n, s in tempos}, "cenarios": por_cen, "ruins": ruins,
            "problemas": lista, "registro": do_registro(linhas)}


def do_registro(linhas):
    """O que o juiz viu na rodada inteira: é disto que a referência é feita."""
    acoes, erros, repete, casos, mapa = {}, {}, {}, 0, {}
    for l in linhas:
        g = l.get("registro") or {}
        casos += "acoes" in g
        for k, v in g.get("acoes", {}).items():
            acoes.setdefault(k, []).extend(v)
        for k, d in g.get("mapa", {}).items():
            for el, n in d.items():
                m = mapa.setdefault(k, {})
                m[el] = m.get(el, 0) + n
        for a in g.get("erros", []):
            erros.setdefault(a, set()).add(g["condicao"])
        for k, n in g.get("repete", {}).items():
            repete[k] = max(repete.get(k, 0), n)
    return {"casos": casos, "acoes": acoes, "erros": {k: sorted(v) for k, v in erros.items()}, "repete": repete, "mapa": mapa,
            "juiz_s": round(sum(l.get("_juiz_s", 0) for l in linhas), 1)}


# --- a referência -------------------------------------------------------------------------------

# Os tempos são desta máquina (outra é outra história); os erros são do programa e vão no repositório
TEMPOS = os.path.join(TESTES, "bancada", "referencia", "tempos-pc.json")
# menos amostras que isto não dizem nada
AMOSTRAS = 20
FOLGA, FOLGA_MS = 1.5, 50


def ler_tempos():
    if not os.path.exists(TEMPOS):
        return {}
    with open(TEMPOS, encoding="utf8") as f:
        return json.load(f)


def quantil(v, q):
    v = sorted(v)
    return v[round((len(v) - 1) * q)] if v else 0


def teto_ms(t):
    return max(t["p95"] * FOLGA, t["p95"] + FOLGA_MS)


def lentas(acoes, tempos):
    """As ações cuja mediana passou do teto da referência, da pior para a melhor."""
    v = [(quantil(ms, 0.5) - teto_ms(tempos[k]), k) for k, ms in acoes.items()
         if len(ms) >= 3 and tempos.get(k, {}).get("n", 0) >= AMOSTRAS]
    return [k for d, k in sorted(v, reverse=True) if d > 0]


def cmd_referencia(a):
    """`mostrar`: o que mudaria. `gravar`: grava. Sai das últimas rodadas `rapido` e `completo` sem pânico nem fluxo quebrado."""
    rel = []
    for p in sorted((os.path.join(RELATORIOS, x) for x in os.listdir(RELATORIOS)
                     if re.match(rf"bancada-(rapido|completo{'|varrer' if a.com_varrer else ''})-.*\.json$", x)), key=lambda p: re.search(r"\d{4}-[\d-]+", p)[0], reverse=True):
        with open(p, encoding="utf8") as f:
            r = json.load(f)["resumo"]
        # as falhas do próprio registro são o que se está aceitando aqui; as outras, não
        if r.get("registro", {}).get("casos") and (a.revisada or all(x["o_que"].startswith(("registro: erro_novo", "registro: laco", "erro:"))
                                                       for x in r["ruins"])):
            rel.append((os.path.basename(p), r["registro"]))
        if len(rel) >= a.ultimas:
            break
    if not rel:
        print("nenhuma rodada boa com o registro julgado: rode `bancada.py rapido` antes")
        return 1
    print("de: " + ", ".join(n for n, _ in rel))
    antes = juiz.referencia("pc") or {"erros": {}, "repete": {}}
    # só soma: uma rodada rápida não apaga o que só o completo vê
    erros = {k: set(v) for k, v in antes["erros"].items()}
    repete, acoes = dict(antes["repete"]), {}
    for _, g in rel:
        for k, v in g["erros"].items():
            erros.setdefault(k, set()).update(v)
        for k, n in g["repete"].items():
            repete[k] = max(repete.get(k, 0), n)
        for k, v in g["acoes"].items():
            acoes.setdefault(k, []).extend(v)
    for k, v in sorted(erros.items()):
        for c in sorted(v - set(antes["erros"].get(k, ()))):
            print(f"  + erro [{c}] {k}")
    for k, n in sorted(repete.items()):
        if n > antes["repete"].get(k, 0):
            print(f"  ~ repete {k}: {antes['repete'].get(k, 0)} -> {n}")
    velhos = ler_tempos()
    tempos = {**velhos, **{k: {"n": len(v), "mediana": quantil(v, 0.5), "p95": quantil(v, 0.95)} for k, v in acoes.items()}}
    for k, t in sorted(tempos.items()):
        if k in velhos and t["p95"] > teto_ms(velhos[k]):
            print(f"  ~ tempo {k}: p95 {velhos[k]['p95']} -> {t['p95']} ms")
    mapa = ler_mapa()
    for _, g in rel:
        for k, d in g.get("mapa", {}).items():
            mapa["passos"].setdefault(k, {}).update(d)
    print(f"  {len(erros)} formas de erro, {len(tempos)} ações com tempo, {len(mapa['passos'])} passos com elemento")
    if a.resto[:1] != ["gravar"]:
        print("nada gravado (use `referencia gravar`)")
        return 0
    os.makedirs(juiz.REFERENCIAS, exist_ok=True)
    with open(os.path.join(juiz.REFERENCIAS, "pc.json"), "w", encoding="utf8", newline="\n") as f:
        json.dump({"erros": {k: sorted(v) for k, v in sorted(erros.items())}, "repete": dict(sorted(repete.items()))},
                  f, ensure_ascii=False, indent=1)
        f.write("\n")
    os.makedirs(os.path.dirname(TEMPOS), exist_ok=True)
    with open(TEMPOS, "w", encoding="utf8", newline="\n") as f:
        json.dump(dict(sorted(tempos.items())), f, ensure_ascii=False, indent=1)
    # o texto de cada linha do código junto: noutra versão o número dela é outro
    for k in mapa["passos"]:
        if k.startswith("clique "):
            t = linha_do_codigo(k[7:])
            if t:
                mapa["codigo"][k] = t
    with open(MAPA, "w", encoding="utf8", newline="\n") as f:
        json.dump(mapa, f, ensure_ascii=False, indent=1)
    print("gravado")
    return 0


ESTILO_TEMPO = (".tempo{font:11px ui-monospace,Consolas,monospace;white-space:pre-wrap;max-height:420px;overflow:auto;"
                "background:#181818;padding:6px}.passo{color:#8cf}.feito{color:#9d9}.aviso{color:#fc6}.erro,.queda{color:#f77}"
                ".app{color:#999}.alvo{background:#5a2020;font-weight:600}")


MAPA = os.path.join(TESTES, "bancada", "referencia", "mapa-pc.json")


def ler_mapa():
    if not os.path.exists(MAPA):
        return {"passos": {}, "codigo": {}}
    with open(MAPA, encoding="utf8") as f:
        return json.load(f)


_FONTES = {}


def linha_do_codigo(onde, commit=None):
    """O texto de `arquivo.rs:41`, hoje ou num commit. Dois arquivos de mesmo nome: não se adivinha."""
    arq, _, n = onde.rpartition(":")
    if not n.isdigit():
        return None
    if (arq, commit) not in _FONTES:
        nomes = subprocess.run(["git", "ls-tree", "-r", "--name-only", commit or "HEAD", "crates/ui-desktop/src"], cwd=RAIZ,
                               capture_output=True, text=True, encoding="utf8").stdout.split("\n")
        v = [x for x in nomes if x.endswith("/" + arq)]
        t = None
        if len(v) == 1 and commit:
            t = subprocess.run(["git", "show", f"{commit}:{v[0]}"], cwd=RAIZ, capture_output=True, text=True,
                               encoding="utf8").stdout.splitlines()
        elif len(v) == 1:
            with open(os.path.join(RAIZ, v[0]), encoding="utf8") as f:
                t = f.read().splitlines()
        _FONTES[(arq, commit)] = t
    t = _FONTES[(arq, commit)]
    n = int(n)
    # a linha e as vizinhas: um `.on_click(cx.ouvir(` sozinho é igual em todo lugar
    return " ".join(x.strip() for x in t[max(0, n - 4):n + 3]) if t and n <= len(t) else None


def traduzir(linhas, mapa):
    """Os passos de um registro como ações da bancada. O que não se sabe fazer sai com `manual`, nunca some."""
    versao = next((l.campos["versao"] for l in linhas if "versao" in l.campos), None)
    commit = None
    if versao:
        commit = subprocess.run(["git", "log", "-1", "--format=%H", "--grep", f"^{re.escape(versao)}: vers"], cwd=RAIZ,
                                capture_output=True, text=True).stdout.strip() or None
    por_codigo = {t: k for k, t in mapa["codigo"].items()}
    v, ponto, antes = [], None, None
    for l in linhas:
        if l.nome == "mouse":
            ponto = l
        elif l.nome == "tecla":
            v.append(({"acao": "teclas", "teclas": l.campos["qual"].replace("+", "-")}, "tecla", l))
        elif l.nome == "teclado.escreve" and l.tipo == "FEITO":
            n = int(l.campos.get("vezes", 1))
            v.append(({"acao": "digitar", "texto": ("lorem ipsum dolor " * (n // 18 + 1))[:n]}, "texto", l))
        elif l.tipo == "PASSO" and l.campos.get("de", "").startswith("clique") and l.nome != "tela.mudou":
            # vários ouvintes do mesmo clique deixam vários passos: o clique é um só. A linha do mouse não separa um clique
            # do outro: o registro cala as repetidas
            if antes and l.ms() - antes.ms() < 8 and l.campos["de"] == antes.campos["de"]:
                continue
            antes = l
            if ponto and l.ms() - ponto.ms() > 1000:
                ponto = None
            ks = juiz.chaves_do_passo(l)
            k = next((x for x in ks if x in mapa["passos"]), ks[-1])
            if k.startswith("clique ") and commit:
                t = linha_do_codigo(k[7:], commit)
                k = por_codigo.get(t, k if t is None or t == mapa["codigo"].get(k) else "clique ?")
            els = mapa["passos"].get(k)
            como = l.campos["de"]
            if els and como in ("clique", "clique_duplo"):
                el = max(els, key=els.get)
                v.append(({"acao": "clicar", "alvo": "~" + el, "duplo": como == "clique_duplo"}, "elemento", l))
            elif ponto:
                v.append(({"acao": "ponto", "x": int(ponto.campos["x"]), "y": int(ponto.campos["y"]),
                           "direito": como == "clique_direito", "duplo": como == "clique_duplo"}, "lugar", l))
            else:
                v.append((None, "manual", l))
    return v


def cmd_roteiro(a):
    """Um relato (ou um registro) vira um roteiro e roda sem janela, com a biblioteca falsa no lugar da pessoa."""
    if not a.resto:
        print("falta o arquivo do relato")
        return 2
    with open(a.resto[0], encoding="utf8", errors="replace") as f:
        linhas = juiz.ler(f.read())
    # a última sessão é a do problema
    s = a.sessao or (linhas[-1].sessao if linhas else "")
    linhas = [l for l in linhas if l.sessao == s]
    if not linhas:
        print("nenhuma linha de registro nesse arquivo (os relatos de antes da 2.6.1 têm outro formato)")
        return 2
    passos = traduzir(linhas, ler_mapa())
    tam = [l for l in linhas if l.nome == "janela.tamanho" and "largura" in l.campos]
    c, e = cen("roteiro", faixas=a.faixas)
    if tam:
        c["largura"], c["altura"] = int(tam[-1].campos["largura"]), int(tam[-1].campos["altura"])
        c["escala"] = int(tam[-1].campos.get("escala", 100)) / 100
    nomes = {"elemento": "pelo elemento", "lugar": "pelo lugar do clique", "tecla": "teclas", "texto": "textos inventados",
             "manual": "à mão"}
    conta = {n: sum(x[1] == k for x in passos) for k, n in nomes.items()}
    print(f"sessão {s}: {len(passos)} passos (" + ", ".join(f"{n} {k}" for k, n in conta.items() if n) + ")")
    for _, como, l in passos:
        if como == "manual":
            print(f"  à mão: {l.texto[:140]}")
    e["roteiro"] = [x[0] for x in passos if x[0]]
    # a pasta dos relatos é da pessoa: fica em testes, nunca no repositório
    pasta = os.path.join(TESTES, "relatos")
    os.makedirs(pasta, exist_ok=True)
    arq = os.path.join(pasta, f"roteiro-{s}.json")
    with open(arq, "w", encoding="utf8") as f:
        json.dump({"cenario": c, "roteiro": e["roteiro"]}, f, ensure_ascii=False, indent=1)
    print(f"roteiro: {arq}")
    if a.so_traduzir or not e["roteiro"]:
        return 0
    return rodar([(c, e)], "roteiro", {"explorar": 0, "quadros": 6}, a, "roteiro")


def html_do_tempo(v):
    """A linha do tempo de um caso ruim, com o que falhou em destaque."""
    if not v:
        return ""
    e = html.escape
    ls = "".join(f'<div class="{"alvo " if forte else ""}{e(tipo.lower())}">{ms / 1000:8.3f}  {e(tipo):5}  {e(texto)}</div>'
                 for ms, tipo, texto, forte in v)
    return f"<details open><summary>registro ({len(v)} linhas)</summary><div class=tempo>{ls}</div></details>"


def html_das_acoes(r):
    tempos = ler_tempos()
    e = html.escape
    v = sorted(r["registro"]["acoes"].items(), key=lambda x: -quantil(x[1], 0.95))[:60]
    ls = []
    for k, ms in v:
        t = tempos.get(k)
        mau = ' class="mau"' if k in r.get("lentas", {}) else ""
        ref = f"{t['mediana']} / {t['p95']} ({t['n']})" if t else "sem referência"
        ls.append(f"<tr{mau}><td>{e(k)}</td><td>{len(ms)}</td><td>{quantil(ms, 0.5)}</td><td>{quantil(ms, 0.95)}</td>"
                  f"<td>{max(ms)}</td><td>{ref}</td></tr>")
    return ("<h2>Ações (as 60 mais lentas)</h2><table><tr><th>ação</th><th>vezes</th><th>mediana ms</th><th>p95 ms</th>"
            f"<th>máx ms</th><th>referência: mediana / p95 (vezes)</th></tr>{''.join(ls)}</table>")


def gravar_html(r, caminho):
    e = html.escape
    linhas = []
    for c, d in sorted(r["cenarios"].items()):
        cor = ' class="mau"' if d["panicos"] or d["travou"] or d["falhas"] else ""
        linhas.append(f"<tr{cor}><td>{e(c)}</td><td>{d['casos']}</td><td>{d['panicos']}</td><td>{d['travou']}</td>"
                      f"<td>{d['falhas']}</td><td>{d['erros']}</td><td>{d['problemas']}</td><td>{d['encurtados']}</td>"
                      f"<td>{d['abrir_ms'] or ''}</td><td>{d['p95_ms']:.1f}</td><td>{d['max_ms']:.1f}</td>"
                      f"<td>{d['mem_mb']:.0f}</td></tr>")
    ruins = "".join(f"<tr><td>{e(x['cenario'])}</td><td>{e(str(x['caso']))}</td><td>{e(x['o_que'])}"
                    f"<details><summary>pilha</summary><pre>{e(x['pilha'])}</pre></details>{html_do_tempo(x.get('tempo'))}</td>"
                    f"<td><code>{e(x['repetir'])}</code></td></tr>" for x in r["ruins"][:300])
    probs = "".join(f"<tr><td>{e(p['tipo'])}</td><td><code>{e(p['onde'])}</code></td><td>{e(p['texto'][:120])}</td>"
                    f"<td>{p['vezes']}</td><td>{len(p['cenarios'])}: {e(', '.join(p['cenarios'][:6]))}</td>"
                    f"<td><code>{e(p['repetir'])}</code></td></tr>" for p in r["problemas"][:400])
    doc = f"""<!doctype html><meta charset="utf-8"><title>Bancada {e(r['modo'])} {e(r['quando'])}</title>
<style>body{{font:14px system-ui;margin:24px;background:#111;color:#ddd}}table{{border-collapse:collapse;margin:12px 0}}
td,th{{border:1px solid #333;padding:4px 8px;text-align:left;vertical-align:top}}th{{background:#222}}
.mau td{{background:#401818}}code{{font-size:12px;color:#9cf}}h2{{margin-top:28px}}pre{{white-space:pre-wrap;font-size:11px}}
{ESTILO_TEMPO}</style>
<h1>Bancada: modo {e(r['modo'])}</h1>
<p>{e(r['quando'])} · compilar {r['compilar_s']} s · total {r['total_s']} s · {len(r['cenarios'])} cenários ·
{sum(d['casos'] for d in r['cenarios'].values())} casos · {len(r['ruins'])} casos ruins · {len(r['problemas'])} problemas distintos</p>
<h2>Cenários</h2><table><tr><th>cenário</th><th>casos</th><th>pânicos</th><th>travou</th><th>falhas</th><th>erros</th>
<th>problemas</th><th>encurtados (máx)</th><th>abrir ms</th><th>quadro p95 ms</th><th>quadro máx ms</th><th>memória MB</th></tr>{''.join(linhas)}</table>
<h2>Casos ruins (pânico, travamento, erro)</h2><table><tr><th>cenário</th><th>caso</th><th>o quê</th><th>repetir</th></tr>{ruins}</table>
<h2>Problemas de tela (texto cortado, fora da janela)</h2><table><tr><th>tipo</th><th>onde</th><th>texto</th><th>vezes</th>
<th>cenários</th><th>repetir</th></tr>{probs}</table>{html_das_acoes(r)}"""
    with open(caminho, "w", encoding="utf8") as f:
        f.write(doc)


def conferir_lentas(exe, pasta, trabalhos, res, linhas, a):
    """Uma ação bem mais lenta que a referência roda de novo sozinha, sem os outros processos disputando a máquina: só
    reprova a que continuar lenta. No máximo duas por rodada; na CI o tempo não reprova."""
    if os.environ.get("CI") or a.sem_tempos:
        return {}
    tempos = ler_tempos()
    v = {}
    for k in lentas(do_registro(linhas)["acoes"], tempos)[:2]:
        # o processo em que ela mais demorou
        pior = max(range(len(res)), key=lambda i: max((max(l["registro"]["acoes"][k]) for l in res[i][2]
                                                        if k in (l.get("registro") or {}).get("acoes", {})), default=-1))
        ms = []
        for n in range(5):
            t = {**trabalhos[pior], "nome": f"{trabalhos[pior]['nome']}-de-novo{n}", "manter": False}
            for l in um_processo(exe, pasta, t)[2]:
                ms += (l.get("registro") or {}).get("acoes", {}).get(k, [])
        teto = teto_ms(tempos[k])
        v[k] = {"sozinha": quantil(ms, 0.5), "teto": teto, "vezes": len(ms), "reprovou": quantil(ms, 0.5) > teto}
        if v[k]["reprovou"]:
            alvo = next(l for l in res[pior][2] if k in (l.get("registro") or {}).get("acoes", {}))
            alvo["registro"]["falhas"].append({"regra": "lenta", "n": 0, "o_que":
                f"{k} levou {v[k]['sozinha']} ms sozinha; pela referência, até {teto:.0f}"})
    return v


def rodar(cenarios, modo, opcoes, a, nome_modo):
    t0 = time.time()
    t_c = 0.0 if a.sem_compilar else compilar(a.perfil_cargo)
    exe = a.exe or exe_padrao(a.perfil_cargo)
    carimbo = datetime.datetime.now().strftime("%Y-%m-%d-%H%M%S")
    pasta = os.path.join(TMP, f"execucao-{carimbo}")
    os.makedirs(pasta, exist_ok=True)
    # as bibliotecas antes (uma vez cada, em paralelo): os processos depois só copiam
    bibs = {}
    for c, _ in cenarios:
        bibs.setdefault((c["faixas"], c["semente"]), c)
    def gerar(c):
        arq = os.path.join(pasta, f"bib-{c['faixas']}-{c['semente']}.json")
        with open(arq, "w", encoding="utf8") as f:
            json.dump({"cenario": c, "perfil": os.path.join(pasta, "perfis", f"bib-{c['faixas']}-{c['semente']}"), "modo": "preparar"}, f)
        subprocess.run([exe, "--bancada-sem-janela", arq], stdout=subprocess.DEVNULL)
        shutil.rmtree(os.path.join(pasta, "perfis", f"bib-{c['faixas']}-{c['semente']}"), ignore_errors=True)
    with ThreadPoolExecutor(a.juntos) as ex:
        list(ex.map(gerar, bibs.values()))
    # sem referência gravada (a primeira vez) os erros e laços só são contados
    ref = juiz.referencia("pc")
    casos = [k for k in listar_casos(exe, pasta) if any(f in k for f in a.filtro.split("|"))]
    trabalhos = []
    for c, extra in cenarios:
        if modo == "roteiro":
            trabalhos.append({"cenario": c, "modo": modo, "casos": [], "nome": c["nome"], "opcoes": {**opcoes, **extra}})
            continue
        if "passos" in extra:
            trabalhos.append({"cenario": c, "modo": "aleatorio", "casos": [], "nome": c["nome"], "opcoes": {**opcoes, **extra}})
            continue
        for n, grupo in enumerate(repartir(c, casos)):
            trabalhos.append({"cenario": c, "modo": modo, "casos": grupo, "nome": f"{c['nome']}#{n:03d}",
                              "opcoes": {**opcoes, **extra}})
    # os demorados primeiro (as sequências, os gestos nos diálogos, as bibliotecas grandes): o tempo total é o do mais lento
    trabalhos.sort(key=lambda t: -(t["opcoes"].get("passos", 0) * 1000 + t["cenario"]["faixas"]
                                   + 40_000 * any("dialogos" in k for k in t["casos"])))
    for t in trabalhos:
        t["manter"] = a.manter
        t["ref"] = ref
    with ThreadPoolExecutor(a.juntos) as ex:
        res = list(ex.map(lambda t: um_processo(exe, pasta, t), trabalhos))
    linhas = [l for _, _, ls in res for l in ls]
    if nome_modo in ("rapido", "completo"):
        for k in fluxos_sem_prova(linhas, casos):
            linhas.append({"cenario": "todos", "caso": "bancada", "falhou": f"{k} não conferiu em cenário nenhum"})
    devagar = conferir_lentas(exe, pasta, trabalhos, res, linhas, a) if modo == "varrer" else {}
    r = resumir(linhas, [(n, s) for n, s, _ in res], nome_modo, t_c, time.time() - t0)
    r["lentas"] = devagar
    os.makedirs(RELATORIOS, exist_ok=True)
    base = os.path.join(RELATORIOS, f"bancada-{nome_modo}-{carimbo}")
    with open(base + ".json", "w", encoding="utf8") as f:
        json.dump({"resumo": r, "linhas": linhas}, f, ensure_ascii=False)
    gravar_html(r, base + ".html")
    if not a.manter:
        shutil.rmtree(pasta, ignore_errors=True)
    casos = sum(d["casos"] for d in r["cenarios"].values())
    graves = [x for x in r["ruins"] if not x["o_que"].startswith("erro:")]
    print(f"bancada {nome_modo}: {len(r['cenarios'])} cenários, {casos} casos em {r['total_s']} s "
          f"(compilar {r['compilar_s']} s); {len(graves)} pânicos/travamentos/falhas, "
          f"{len(r['ruins']) - len(graves)} casos com erro no log, {len(r['problemas'])} problemas de tela distintos")
    for x in r["ruins"][:12]:
        print(f"  RUIM {x['cenario']} | {x['caso']} | {x['o_que'][:200]}\n       {x['repetir']}")
    for p in r["problemas"][:8]:
        print(f"  tela {p['tipo']} {p['onde'][-60:]} \"{p['texto'][:50]}\" ({p['vezes']}x em {len(p['cenarios'])} cenários)")
    por_cen = {}
    for t, (_, s, _) in zip(trabalhos, res):
        por_cen[t["cenario"]["nome"]] = por_cen.get(t["cenario"]["nome"], 0) + s
    print("  tempo somado: " + ", ".join(f"{c} {s:.0f} s" for c, s in por_cen.items()) + "; mais lentos: "
          + ", ".join(f"{' '.join(t['casos'][:1]) or n} {s:.0f} s" for t, (n, s, _) in
                      sorted(zip(trabalhos, res), key=lambda x: -x[1][1])[:4]))
    g = r["registro"]
    print(f"  registro: {g['casos']} casos julgados, {sum(len(v) for v in g['acoes'].values())} ações, {len(g['erros'])} formas "
          f"de erro{'' if ref else ' (sem referência gravada: não reprovam)'}; juiz {g['juiz_s']} s somados")
    for k, x in r["lentas"].items():
        print(f"  {'LENTA' if x['reprovou'] else 'lenta só com a máquina cheia'}: {k}, {x['sozinha']} ms sozinha, teto {x['teto']:.0f} ms")
    pulos = sorted({(l["caso"], l["pulou"]) for l in linhas if l.get("pulou")})
    if pulos and nome_modo == "varrer":
        print("  não se aplicam ao cenário: " + "; ".join(f"{k} ({m})" for k, m in pulos))
    print(f"relatório: {base}.html")
    return 1 if graves else 0


# --- o canal do app de verdade ------------------------------------------------------------------

def perfil_app():
    hoje = datetime.date.today().isoformat()
    return os.path.join(TESTES, "perfis", f"{hoje}-bancada-canal")


def canal_info(perfil):
    with open(os.path.join(perfil, "bancada.json"), encoding="utf8") as f:
        return json.load(f)


def falar(perfil, pedido):
    i = canal_info(perfil)
    with socket.create_connection(("127.0.0.1", i["porta"]), timeout=130) as s:
        s.sendall((json.dumps({"senha": i["senha"], **pedido}, ensure_ascii=False) + "\n").encode("utf8"))
        b = b""
        while not b.endswith(b"\n"):
            parte = s.recv(1 << 20)
            if not parte:
                break
            b += parte
    return json.loads(b.decode("utf8"))


def mostrar_arvore(arv, tudo):
    for e in arv["elementos"]:
        vis = e["visivel"][2] >= 0.5 and e["visivel"][3] >= 0.5
        if not tudo and (not vis or not e["acoes"]):
            continue
        extra = " ".join(x for x in (
            "foco" if e.get("focado") else "", "coberto" if e.get("coberto") else "",
            f"marcado={e['marcado']}" if e.get("marcado") is not None else "",
            f"sel={e['selecionado']}" if e.get("selecionado") is not None else "") if x)
        print(f"#{e['n']:<4} {e['papel']:<10} {e['nome'][-70:]:<70} {e['texto'][:60]!r} "
              f"{[round(v) for v in e['visivel']]} {','.join(e['acoes'])} {extra}")
    for p in arv["problemas"]:
        print(f"PROBLEMA {p['tipo']} {p['onde'][-60:]} {p.get('texto', '')[:60]!r}")


def cmd_canal(a):
    perfil = a.perfil or perfil_app()
    v = a.resto
    acoes = {
        "clicar": lambda: {"acao": "clicar", "alvo": v[1]},
        "duplo": lambda: {"acao": "clicar", "alvo": v[1], "duplo": True},
        "direito": lambda: {"acao": "clicar_direito", "alvo": v[1]},
        "pairar": lambda: {"acao": "pairar", "alvo": v[1]},
        "rolar": lambda: {"acao": "rolar", "alvo": v[1], "dy": float(v[2])},
        "tocar": lambda: {"acao": "tocar", "alvo": v[1]},
        "segurar": lambda: {"acao": "segurar", "alvo": v[1]},
        "deslizar": lambda: {"acao": "deslizar", "alvo": v[1], "dx": float(v[2]), "dy": float(v[3])},
        "arrastar": lambda: {"acao": "arrastar", "alvo": v[1], "ate": v[2]},
        "digitar": lambda: {"acao": "digitar", "alvo": v[1], "texto": v[2]},
        "teclas": lambda: {"acao": "teclas", "teclas": v[1]},
    }
    if v[0] in acoes:
        r = falar(perfil, {"cmd": "acao", "acao": acoes[v[0]]()})
    elif v[0] == "acao":
        r = falar(perfil, {"cmd": "acao", "acao": json.loads(v[1])})
    elif v[0] == "esperar":
        r = falar(perfil, {"cmd": "esperar", "texto": v[1], "ms": int(v[2]) if len(v) > 2 else 5000})
    elif v[0] == "captura":
        r = falar(perfil, {"cmd": "captura", "arquivo": (v[1] if len(v) > 1 else "captura") .removesuffix(".png") + ".png"})
    else:
        r = falar(perfil, {"cmd": v[0]})
    if "arvore" in r and not a.json:
        mostrar_arvore(r["arvore"], a.tudo)
        r = {k: x for k, x in r.items() if k != "arvore"}
    print(json.dumps(r, ensure_ascii=False, indent=1))
    return 0 if r.get("ok") else 1


def cmd_app(a):
    """Monta um perfil de teste com biblioteca gerada, abre o app nele com o canal e espera o canal responder."""
    perfil = a.perfil or perfil_app()
    exe_b = exe_padrao(a.perfil_cargo)
    if not a.sem_compilar and not os.path.exists(exe_b):
        compilar(a.perfil_cargo)
    c, _ = cen("app", faixas=a.faixas)
    pedido = os.path.join(TMP, "app.pedido.json")
    os.makedirs(TMP, exist_ok=True)
    with open(pedido, "w", encoding="utf8") as f:
        json.dump({"cenario": c, "perfil": perfil, "saida": "", "modo": "preparar"}, f)
    p = subprocess.run([exe_b, "--bancada-sem-janela", pedido])
    if p.returncode:
        return p.returncode
    exe = a.exe or exe_padrao(a.perfil_cargo)
    env = {**os.environ}
    for k in ("HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"):
        env[k] = "http://127.0.0.1:9"
    subprocess.Popen([exe, "--portatil", perfil, "--bancada"], env=env, stdout=subprocess.DEVNULL,
                     stderr=subprocess.DEVNULL, creationflags=getattr(subprocess, "DETACHED_PROCESS", 0))
    t = time.time()
    while time.time() - t < 60:
        try:
            r = falar(perfil, {"cmd": "estado"})
            if r.get("ok"):
                print(f"app aberto em {time.time() - t:.1f} s; perfil {perfil}")
                return 0
        except (OSError, ValueError):
            pass
        time.sleep(0.25)
    print("o canal não respondeu em 60 s")
    return 1


# A galeria: o app de verdade (build com a feature bancada), uma captura de cada caso em cada configuração
GALERIA = [
    cen("padrao"),
    cen("minimo-960-longo", largura=960, altura=600, idioma="longo"),
    cen("fullhd-150-en", largura=1920, altura=1080, escala=1.5, idioma="en", faixas=20000),
    cen("claro-es", tema="claro", idioma="es", faixas=5000),
    cen("vazio", faixas=0),
    cen("toque", toque="sempre"),
    cen("toque-960", largura=960, altura=600, toque="sempre"),
    cen("texto-200", texto=2.0),
    cen("texto-200-960", largura=960, altura=600, texto=2.0),
    cen("contraste-escuro", contraste=True),
    cen("contraste-claro-960", contraste=True, tema="claro", largura=960, altura=600),
]


def preparar_perfil(exe_b, c, perfil):
    """Perfil de teste com a biblioteca do cenário (o mesmo mundo da varredura sem janela)."""
    pedido = perfil + ".pedido.json"
    os.makedirs(os.path.dirname(perfil), exist_ok=True)
    with open(pedido, "w", encoding="utf8") as f:
        json.dump({"cenario": c, "perfil": perfil, "saida": "", "modo": "preparar"}, f)
    p = subprocess.run([exe_b, "--bancada-sem-janela", pedido], stdout=subprocess.DEVNULL)
    os.remove(pedido)
    if p.returncode:
        raise RuntimeError(f"preparar {c['nome']}: saiu com {p.returncode}")
    if c.get("escala", 1.0) != 1.0:
        # no app de verdade a escala é o tamanho da interface da configuração
        for raiz, _, arqs in os.walk(perfil):
            if "config.toml" in arqs:
                cf = os.path.join(raiz, "config.toml")
                t = open(cf, encoding="utf8").read().replace('tamanho = "100"', f'tamanho = "{round(c["escala"] * 100)}"')
                open(cf, "w", encoding="utf8").write(t)


def abrir_app(exe, perfil, prazo=90, longo=False):
    """Abre o app no perfil com o canal ligado e a rede morta; devolve o processo quando o canal responde."""
    env = {**os.environ}
    if longo:
        env["AUDIOPHILE_BANCADA_LONGO"] = "1"
    for k in ("HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"):
        env[k] = "http://127.0.0.1:9"
    proc = subprocess.Popen([exe, "--portatil", perfil, "--bancada"], env=env, stdout=subprocess.DEVNULL,
                            stderr=subprocess.DEVNULL, creationflags=getattr(subprocess, "DETACHED_PROCESS", 0))
    t = time.time()
    while time.time() - t < prazo:
        if proc.poll() is not None:
            raise RuntimeError(f"o app saiu com {proc.returncode} antes de abrir o canal")
        try:
            if falar(perfil, {"cmd": "estado"}).get("ok"):
                return proc
        except (OSError, ValueError):
            pass
        time.sleep(0.25)
    proc.kill()
    raise RuntimeError(f"o canal não respondeu em {prazo} s")


def galeria_um(exe, c, pasta, filtro, fora):
    """Uma configuração: abre o app, passa por cada caso, captura e anota os problemas da árvore."""
    perfil = os.path.join(pasta, "perfis", c["nome"])
    preparar_perfil(exe, c, perfil)
    t0 = time.time()
    proc = abrir_app(exe, perfil, longo=c["idioma"] == "longo")
    itens = []
    real = None
    reg = []
    try:
        # pixels lógicos (o canal multiplica pela escala do Windows); a escala do cenário é a da configuração.
        # Fora da área visível (a janela continua desenhando): não atrapalha quem usa o PC
        j = falar(perfil, {"cmd": "janela", "x": -12000 if fora else 40, "y": 40,
                           "largura": c["largura"], "altura": c["altura"]})
        real = (j.get("largura"), j.get("altura"))
        if real != (c["largura"], c["altura"]):
            print(f"aviso: {c['nome']} pediu {c['largura']}×{c['altura']} e ficou {real[0]}×{real[1]}")
        casos = [k for k in falar(perfil, {"cmd": "casos"})["casos"] if any(f in k for f in filtro.split("|"))]
        for i, caso in enumerate(casos):
            r = falar(perfil, {"cmd": "ir", "caso": caso})
            nome = f"{i:03d}-{caso.replace(':', '_')}"
            item = {"caso": caso, "img": None, "problemas": [], "erro": None}
            if not r.get("ok"):
                item["erro"] = r.get("erro")
            else:
                arv = r["arvore"]
                item["problemas"] = arv.get("problemas", [])
                item["elementos"] = len(arv.get("elementos", []))
                cap = falar(perfil, {"cmd": "captura", "arquivo": nome})
                if cap.get("ok"):
                    destino = os.path.join(pasta, c["nome"], nome + ".png")
                    os.makedirs(os.path.dirname(destino), exist_ok=True)
                    shutil.move(cap["arquivo"], destino)
                    item["img"] = os.path.relpath(destino, pasta)
                    with open(os.path.join(pasta, c["nome"], nome + ".json"), "w", encoding="utf8") as f:
                        json.dump(arv, f, ensure_ascii=False)
                else:
                    item["erro"] = cap.get("erro")
            itens.append(item)
        # o app de verdade, no tempo de verdade: o registro da sessão inteira
        reg = juiz.ler(falar(perfil, {"cmd": "registro"}).get("registro", ""))
        falar(perfil, {"cmd": "sair"})
        proc.wait(20)
    finally:
        if proc.poll() is None:
            proc.kill()
        shutil.rmtree(perfil, ignore_errors=True)
    # os erros daqui (biblioteca sem arquivos, janela de verdade) não são os da varredura: contam, não reprovam
    v = juiz.julgar(reg) if reg else {"falhas": [juiz.falha("sem_registro", "o app não devolveu o registro")]}
    v["tempo"] = juiz.linha_do_tempo(reg, v["falhas"]) if v["falhas"] else []
    return {"cenario": c, "itens": itens, "s": round(time.time() - t0, 1), "tamanho_real": real, "registro": v}


def cmd_galeria(a):
    exe = a.exe or exe_padrao(a.perfil_cargo)
    t0 = time.time()
    if not a.sem_compilar:
        compilar(a.perfil_cargo)
    cens = [c for c, _ in GALERIA if not a.cenario or c["nome"] in a.cenario]
    # pedido pelo nome, serve também um cenário da varredura
    cens += [c for c, _ in todos().values() if c["nome"] in (a.cenario or []) and c["nome"] not in {x["nome"] for x in cens}]
    carimbo = datetime.datetime.now().strftime("%Y-%m-%d-%H%M%S")
    pasta = os.path.join(RELATORIOS, f"galeria-{carimbo}")
    os.makedirs(pasta, exist_ok=True)
    with ThreadPoolExecutor(min(a.juntos, 3)) as ex:
        res = list(ex.map(lambda c: galeria_um(exe, c, pasta, a.filtro, not a.visivel), cens))
    shutil.rmtree(os.path.join(pasta, "perfis"), ignore_errors=True)
    with open(os.path.join(pasta, "galeria.json"), "w", encoding="utf8") as f:
        json.dump(res, f, ensure_ascii=False, indent=1)
    casos = sorted({it["caso"] for r in res for it in r["itens"]}, key=lambda k: next(
        (i for i, it in enumerate(res[0]["itens"]) if it["caso"] == k), 999))
    por = {(r["cenario"]["nome"], it["caso"]): it for r in res for it in r["itens"]}
    e = html.escape
    linhas = []
    for k in casos:
        cel = []
        for r in res:
            it = por.get((r["cenario"]["nome"], k))
            if not it:
                cel.append("<td></td>")
                continue
            img = f'<a href="{e(it["img"])}"><img loading="lazy" src="{e(it["img"])}"></a>' if it["img"] else ""
            pr = "".join(f'<li>{e(p["tipo"])}: {e(p.get("texto", "")[:60])}</li>' for p in it["problemas"][:6])
            err = f'<p class="erro">{e(str(it["erro"]))}</p>' if it["erro"] else ""
            cel.append(f"<td>{img}{err}<ul>{pr}</ul></td>")
        linhas.append(f"<tr><th>{e(k)}</th>{''.join(cel)}</tr>")
    cab = "".join(f"<th>{e(r['cenario']['nome'])}<br><small>{r['cenario']['largura']}×{r['cenario']['altura']} "
                  f"{r['cenario'].get('escala', 1)}× {e(r['cenario']['tema'])} {e(r['cenario']['idioma'])} "
                  f"{r['cenario']['faixas']} faixas · {r['s']} s</small></th>" for r in res)
    regs = "".join(f"<h2>Registro: {e(r['cenario']['nome'])}</h2><ul>"
                   + "".join(f"<li>{e(f['regra'])}: {e(f['o_que'])}</li>" for f in r["registro"]["falhas"])
                   + f"</ul>{html_do_tempo(r['registro']['tempo'])}" for r in res if r["registro"]["falhas"])
    with open(os.path.join(pasta, "index.html"), "w", encoding="utf8") as f:
        f.write(f"""<!DOCTYPE html><meta charset="utf-8"><title>Galeria da bancada {carimbo}</title>
<style>body{{font:13px system-ui;margin:12px;background:#111;color:#ddd}}table{{border-collapse:collapse}}
td,th{{border:1px solid #333;padding:4px;vertical-align:top}}th{{text-align:left}}img{{width:300px;display:block}}{ESTILO_TEMPO}
ul{{margin:2px 0;padding-left:16px;color:#f99;max-width:300px}}.erro{{color:#f66}}thead th{{position:sticky;top:0;background:#222}}</style>
<h1>Galeria da bancada · {carimbo}</h1><table><thead><tr><th>caso</th>{cab}</tr></thead><tbody>{''.join(linhas)}</tbody></table>{regs}""")
    n = sum(len(r["itens"]) for r in res)
    imgs = sum(1 for r in res for it in r["itens"] if it["img"])
    tam = sum(os.path.getsize(os.path.join(d, x)) for d, _, xs in os.walk(pasta) for x in xs) / 2**20
    print(f"galeria: {len(res)} configurações, {n} casos, {imgs} capturas em {time.time() - t0:.1f} s ({tam:.0f} MB)")
    print(f"abra: {os.path.join(pasta, 'index.html')}")
    maus = [(r["cenario"]["nome"], f) for r in res for f in r["registro"]["falhas"]]
    for nome, f in maus[:12]:
        print(f"  RUIM {nome} | registro: {f['regra']}: {f['o_que'][:180]}")
    return 1 if maus else 0


def main():
    # o vigia de portas (docs/TESTES.md, "Só loopback"): a bancada não pode escutar fora do loopback
    if any(x in ("rapido", "completo", "varrer", "aleatorio", "galeria", "roteiro") for x in sys.argv[1:]):
        with Vigia() as vigia:
            r = principal()
        portas = vigia.relatorio()
        if portas:
            print(portas)
        return 1 if vigia.achados else r
    return principal()


def principal():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("modo", choices=["rapido", "completo", "varrer", "aleatorio", "cenarios", "canal", "app", "galeria", "referencia", "roteiro", "limpar"])
    ap.add_argument("resto", nargs="*")
    ap.add_argument("--cenario", action="append")
    ap.add_argument("--filtro", default="")
    ap.add_argument("--explorar", type=int)
    ap.add_argument("--semente", type=int)
    ap.add_argument("--passos", type=int)
    ap.add_argument("--juntos", type=int, default=max(2, (os.cpu_count() or 4) - 2))
    ap.add_argument("--perfil-cargo", default="bancada")
    ap.add_argument("--exe")
    ap.add_argument("--perfil", help="perfil do app (canal/app)")
    ap.add_argument("--faixas", type=int, default=3000)
    ap.add_argument("--sem-compilar", action="store_true")
    ap.add_argument("--manter", action="store_true", help="não apaga a pasta da execução (árvores, perfis)")
    ap.add_argument("--arvores", action="store_true", help="grava a árvore de cada caso")
    ap.add_argument("--tudo", action="store_true")
    ap.add_argument("--ultimas", type=int, default=5, help="referencia: de quantas rodadas")
    ap.add_argument("--revisada", action="store_true", help="referencia: aceita a rodada com outras falhas, já olhadas uma a uma")
    ap.add_argument("--com-varrer", action="store_true", help="referencia: conta também as rodadas `varrer`")
    ap.add_argument("--sessao", help="roteiro: qual abertura do app (padrão: a última)")
    ap.add_argument("--so-traduzir", action="store_true", help="roteiro: escreve e não roda")
    ap.add_argument("--sem-tempos", action="store_true", help="não compara o tempo das ações com a referência")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--visivel", action="store_true", help="galeria: janelas na tela (padrão: fora da área visível)")
    a = ap.parse_args()
    if a.modo == "limpar":
        # tudo o que a bancada guarda: execuções, perfis e o cache de bibliotecas (os relatórios ficam)
        shutil.rmtree(TMP, ignore_errors=True)
        print(f"apagado: {TMP}")
        return
    if a.modo == "referencia":
        return cmd_referencia(a)
    if a.modo not in ("cenarios", "canal"):
        os.makedirs(TESTES, exist_ok=True)
        livre = shutil.disk_usage(TESTES).free / 2**30
        if livre < MINIMO_LIVRE_GB:
            sys.exit(f"só {livre:.1f} GB livres (mínimo {MINIMO_LIVRE_GB}): `bancada.py limpar` e "
                     f"tools/dev/limpar-testes.ps1 liberam espaço")
    if a.modo == "roteiro":
        return cmd_roteiro(a)
    base = {"explorar": 0, "quadros": 6}
    if a.arvores:
        a.manter = True
    if a.modo == "cenarios":
        for nome, (c, e) in todos().items():
            print(nome, json.dumps({**c, **e}, ensure_ascii=False))
        return 0
    if a.modo == "canal":
        return cmd_canal(a)
    if a.modo == "app":
        return cmd_app(a)
    if a.modo == "galeria":
        return cmd_galeria(a)
    if a.modo == "rapido":
        # um cenário explora (clica em até 3 elementos por caso); os outros só olham
        lista = [(RAPIDO[0][0], {"explorar": 3})] + RAPIDO[1:] + RAPIDO_ALEATORIO
        return rodar(lista, "varrer", base, a, "rapido")
    if a.modo == "completo":
        return rodar(COMPLETO + COMPLETO_ALEATORIO, "varrer", {**base, "explorar": 10, "quadros": 10}, a,
                     "completo")
    t = todos()
    escolhidos = []
    for n in a.cenario or ["padrao"]:
        if n not in t:
            print(f"cenário {n} não existe (veja `bancada.py cenarios`)")
            return 2
        c, e = t[n]
        e = dict(e)
        if a.modo == "aleatorio":
            c = {**c, "semente": a.semente or c["semente"]}
            e["passos"] = a.passos or e.get("passos", 200)
        else:
            e.pop("passos", None)
        if a.explorar is not None:
            e["explorar"] = a.explorar
        escolhidos.append((c, e))
    opcoes = dict(base)
    if a.arvores:
        opcoes["arvores"] = os.path.join(TMP, "arvores")
    return rodar(escolhidos, "varrer", opcoes, a, a.modo)


if __name__ == "__main__":
    sys.exit(main())
