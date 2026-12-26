"""O registro conta tudo o que se faz no app do PC, e nada de pessoal? (docs/REGISTRO.md)

    python -X utf8 tools/dev/registro-prova.py [--explorar N] [--juntos N] [--sem-compilar]

A bancada abre cada tela, menu e diálogo num perfil de teste cheio de nomes difíceis (outros alfabetos, acentos, nomes
curtos e comuns) e clica no que houver. Depois, em cada perfil:
  - nenhum nome da biblioteca de teste aparece no registro;
  - toda ação tem de onde veio e no que deu.
"""
import collections
import glob
import os
import re
import shutil
import sqlite3
import subprocess
import sys

AQUI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, AQUI)
import bancada  # noqa: E402

LINHA = re.compile(r"^\d\d/\d\d [\d:.]{12} (PASSO|FEITO|app|AVISO|ERRO|QUEDA) (\w+\.\d+) (\S+)(.*)$")
CODIGO = re.compile(r"\b[a-z]+:[a-z0-9_-]{6}")


def nomes_de(perfil):
    v = set()
    c = sqlite3.connect(f"file:{perfil}/biblioteca.db?mode=ro", uri=True)
    for t, col in (("faixas", "titulo"), ("faixas", "artistas"), ("faixas", "album"), ("faixas", "nome_arquivo"), ("playlists", "nome"), ("pedidos", "titulo")):
        try:
            for (x,) in c.execute(f"select distinct {col} from {t}"):
                for p in re.split(r"[\x1f;\x00]", x or ""):
                    p = p.strip()
                    # um número ou uma letra só estão em qualquer linha
                    if len(p) > 1 and not re.fullmatch(r"[\d\W]+", p):
                        v.add(p.lower())
        except sqlite3.OperationalError:
            pass
    c.close()
    return v


def main():
    extra = [a for a in sys.argv[1:] if a not in ("--so-ler", "--lista")]
    if "--so-ler" not in sys.argv:
        for p in glob.glob(os.path.join(bancada.TMP, "execucao-*")):
            shutil.rmtree(p, ignore_errors=True)
        args = ["--explorar", "4"] if "--explorar" not in extra else []
        subprocess.run([sys.executable, "-X", "utf8", os.path.join(AQUI, "bancada.py"), "varrer", "--cenario", "padrao", "--manter", *args, *extra])
    acoes, sem_de, sem_fim, vazou, linhas, perfis = collections.Counter(), set(), collections.Counter(), collections.Counter(), 0, 0
    for log in glob.glob(os.path.join(bancada.TMP, "execucao-*", "perfis", "*", "logs", "trilha.txt")):
        perfil = os.path.dirname(os.path.dirname(log))
        perfis += 1
        nomes = nomes_de(perfil)
        abertas, vistas = {}, set()
        for f in (log, os.path.join(os.path.dirname(log), "passos.txt")):
            t = open(f, encoding="utf8", errors="replace").read()
            linhas += t.count("\n")
            limpo = CODIGO.sub(" ", t).lower()
            palavras = set(re.findall(r"[\w'’-]+", limpo))
            for n in nomes:
                # um nome de uma palavra só conta como palavra inteira
                if (n in palavras) if re.fullmatch(r"[\w'’-]+", n) else (n in limpo):
                    vazou[n] += 1
        for l in open(log, encoding="utf8", errors="replace"):
            m = LINHA.match(l)
            if not m:
                continue
            tipo, _, nome, resto = m.groups()
            op = re.search(r" op=(\d+)$", resto.rstrip())
            if tipo == "PASSO" and op:
                # outro passo da mesma ação (o ajuste que ela mudou) não é uma ação nova
                if op[1] in vistas:
                    continue
                vistas.add(op[1])
                acoes[nome] += 1
                abertas[op[1]] = nome
                if " de=" not in resto:
                    sem_de.add(nome)
            elif tipo == "FEITO" and op and " res=" in resto and "res=andando" not in resto:
                abertas.pop(op[1], None)
        sem_fim.update(abertas.values())
    print(f"registro: {perfis} perfis, {linhas} linhas, {len(acoes)} ações diferentes, {sum(acoes.values())} feitas")
    print("  nomes da biblioteca no registro:", dict(vazou.most_common(20)) or "nenhum")
    print("  sem de onde veio:", sorted(sem_de) or "nenhuma")
    print("  começaram e não acabaram (o app fechou antes):", dict(sem_fim.most_common(12)) or "nenhuma")
    if "--lista" in sys.argv:
        print("\n".join(sorted(acoes)))
    return 1 if vazou or sem_de or not acoes else 0


if __name__ == "__main__":
    sys.exit(main())
