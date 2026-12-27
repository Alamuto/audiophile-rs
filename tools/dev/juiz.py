"""O juiz do registro (docs/REGISTRO.md): um leitor e um conjunto de regras para o PC e o celular.

    python -X utf8 tools/dev/juiz.py ler ARQUIVO [ARQUIVO...] [--lado pc|celular]   # julga um registro ou um relato
    python -X utf8 tools/dev/juiz.py tempo ARQUIVO [--op N]                          # a linha do tempo, por ação

A bancada (tools/dev/bancada.py) chama `julgar_processo` em cada caso. O que reprova:

  mudo      um clique num elemento que o aceita não deixou nenhuma linha
  sem_fim   uma ação começou e nunca disse no que deu (ou ficou `andando` por mais de um minuto)
  calada    uma ação da pessoa falhou e a tela não mostrou nada
  erro_novo um aviso ou erro que a referência não conhece nesta condição (disco, rede, biblioteca)
  laco      a mesma linha muito mais vezes do que a referência já viu num caso

O tempo das ações é só medido aqui: quem compara e roda de novo é a bancada.
"""

import argparse
import bisect
import collections
import json
import os
import re
import sys
from datetime import datetime

AQUI = os.path.dirname(os.path.abspath(__file__))
REFERENCIAS = os.path.join(AQUI, "referencia")

LINHA = re.compile(r"^(\d\d/\d\d [\d:.]{12}) (PASSO|FEITO|app|AVISO|ERRO|QUEDA) +(\w+)\.(\d+) (.*)$")
CAMPO = re.compile(r"(?:^| )([A-Za-z_][\w.]*)=")
CODIGO = re.compile(r"\b[a-z]+:[a-z0-9_-]{6}(\(\w+\))?")
MARCA = "bancada.marca"
# medem a pressa da máquina, não um erro: vão para os tempos
DE_TEMPO = ("interface.", "quadro.", "quadros.", "fundo.demorou", "tela.presa")
# a entrada crua: não é resposta a um clique, e repete quanto a pessoa quiser
ENTRADA = ("mouse", "tecla", "dedo.gesto", MARCA)
CLIQUES = ("clicar", "duplo", "tocar")
# linhas de um tipo num caso só: abaixo disto não é laço, por pequena que seja a referência
LACO_MINIMO = 100
ANDANDO_MAX_S = 60


class Linha:
    __slots__ = ("hora", "tipo", "sessao", "n", "nome", "campos", "texto")

    def __init__(self, m):
        self.hora, self.tipo, self.sessao, self.n, self.texto = m[1], m[2], m[3], int(m[4]), m[5]
        self.nome = self.texto.split(" ", 1)[0]
        ks = list(CAMPO.finditer(self.texto, len(self.nome)))
        self.campos = {k[1]: self.texto[k.end():ks[i + 1].start() if i + 1 < len(ks) else None].strip()
                       for i, k in enumerate(ks)}

    @property
    def op(self):
        return self.campos.get("op")

    def ms(self):
        """Milissegundos desde o começo do ano (o registro não diz o ano; 2000 é bissexto)."""
        return datetime.strptime("2000/" + self.hora, "%Y/%d/%m %H:%M:%S.%f").timestamp() * 1000


def ler(texto):
    """As linhas de um registro ou de um relato, sem repetir (o relato traz os passos e o detalhe) e na ordem."""
    v, vistas = [], set()
    for l in texto.splitlines():
        m = LINHA.match(l)
        if m and (m[3], m[4]) not in vistas:
            vistas.add((m[3], m[4]))
            v.append(Linha(m))
    ordem = {}
    for l in v:
        ordem.setdefault(l.sessao, len(ordem))
    v.sort(key=lambda l: (ordem[l.sessao], l.n))
    return v


def ler_pasta(logs):
    """O registro de um perfil (`logs/trilha.txt`, e o cheio de antes)."""
    t = ""
    for nome in ("trilha.1.txt", "trilha.txt"):
        p = os.path.join(logs, nome)
        if os.path.exists(p):
            with open(p, encoding="utf8", errors="replace") as f:
                t += f.read()
    return ler(t)


# --- o que se compara -----------------------------------------------------------------------------

def valor_geral(v):
    """Um valor sem o que muda de uma vez para outra nem de um idioma para outro."""
    so = re.search(r"\(?os error (\d+)\)?|\b(0x[0-9a-fA-F]{8})\b", v)
    if so:
        return "erro do sistema " + (so[1] or so[2])
    # o PC fora de alcance chega com o motivo da rede (timed out, connection lost…), que é sorte de quem chamava na hora
    v = re.sub(r"(ErroAparelho\$Remoto: (?:sem contato com o PC|transferência caiu)).*", r"\1", v)
    v = CODIGO.sub("§", v)
    v = re.sub(r"\.(rs|kt):\d+", r".\1", v)
    return re.sub(r"\d+", "N", v)[:120]


def assinatura(l, por=None):
    """A forma de um aviso ou erro: o nome, de onde veio ou por quê, e a ação que o causou. Nunca o que é da pessoa."""
    c = l.campos
    if l.nome.startswith("["):
        # do tracing: [crate] mensagem; o texto traduzido e o do sistema não servem de forma
        return f"{l.tipo} {valor_geral(l.texto)}"
    if l.nome == "pc.chamada" and str(c.get("motivo", "")).replace("_", " ").startswith("sem contato com o PC"):
        # com o PC fora falham todas as perguntas, pela mesma causa: qual delas, e quem perguntou, não muda a forma
        return f"{l.tipo} {l.nome} res=falhou motivo=sem contato com o PC"
    partes = [f"{k}={valor_geral(c[k])}" for k in ("res", "codigo", "servico", "status", "qual", "onde") if k in c]
    if "onde" not in c:
        partes += [f"{k}={valor_geral(c[k])}" for k in ("motivo", "erro") if k in c]
    if l.nome == "aviso.erro" and "texto" in c:
        # o molde da frase, sem o que é da pessoa: sem ele, conhecer um aviso de erro esconderia todos os outros
        partes.append(f"texto={valor_geral(c['texto'])}")
    if por and por != l.nome:
        partes.append("em=" + por)
    return " ".join([l.tipo, l.nome, *partes])


def donas(linhas):
    """De que ação é cada `op`: o nome da linha que a começou."""
    v = {}
    for l in linhas:
        if l.op:
            v.setdefault((l.sessao, l.op), l.nome)
    return v


def e_erro(l):
    return (l.tipo in ("AVISO", "ERRO", "QUEDA") or l.nome == "falha.contornada") and not l.nome.startswith(DE_TEMPO)


def contas(linhas):
    """Quantas linhas de cada forma, com as que o registro calou."""
    c = collections.Counter()
    for l in linhas:
        if l.nome == "repetiu":
            exemplo = l.texto.split(" como: ", 1)[-1].split(" ", 1)[0]
            n = re.search(r"\bvezes=(\d+)", l.texto)
            c[exemplo] += int(n[1]) if n else 0
        elif l.nome not in ENTRADA and l.tipo not in ("PASSO", "FEITO"):
            c[l.nome] += 1
    for e in ENTRADA:
        c.pop(e, None)
    return c


def referencia(lado):
    p = os.path.join(REFERENCIAS, f"{lado}.json")
    if not os.path.exists(p):
        return None
    with open(p, encoding="utf8") as f:
        return json.load(f)


# --- de que elemento é cada passo -------------------------------------------------------------------

def chaves_do_passo(l):
    """O que um passo tem de fixo, do mais certo ao mais largo: a ação com o que ela diz de si (`Secao artistas`), só a
    ação ou, num clique sem ação, o lugar do código."""
    if l.nome == "clique":
        return ["clique " + l.campos.get("onde", "?")]
    d = l.campos.get("dados", "")
    return [f"{l.nome} {d}", l.nome] if d and ":" not in d and len(d) < 40 else [l.nome]


def mapa_dos_cliques(linhas, gestos):
    """Os cliques da bancada, que sabe o elemento, casados com o passo que cada um deixou: {passo: {elemento: vezes}}.
    É o que traduz o passo de um relato, que não sabe."""
    por = {g["marca"]: g for g in gestos if g.get("vale") and g["gesto"] in CLIQUES}
    v, g = {}, None
    for l in linhas:
        if l.nome == MARCA:
            g = por.get(int(l.campos["n"]))
        elif g and l.tipo == "PASSO" and l.nome != "tela.mudou":
            for k in chaves_do_passo(l):
                d = v.setdefault(k, {})
                d[g["alvo"]] = d.get(g["alvo"], 0) + 1
            g = None
    return v


# --- as regras ------------------------------------------------------------------------------------

def falha(regra, o_que, l=None):
    return {"regra": regra, "o_que": o_que, "n": l.n if l else 0}


def no_resumo(linhas, i, g):
    """O que se repete depressa (o volume) sai num resumo só: o clique do meio está contado nele (`vezes=3`)."""
    nome = str(g.get("alvo", "")).split(".")[-1]
    comecou = any(l.tipo == "PASSO" and l.nome.startswith(nome + ".") for l in linhas[:i])
    return comecou and any(l.tipo == "FEITO" and l.nome.startswith(nome + ".") and int(l.campos.get("vezes", 1)) > 1 for l in linhas[i:])


def regra_mudo(linhas, gestos):
    """Um clique que chegou a um elemento que o aceita, e nada respondeu."""
    onde = {int(l.campos["n"]): i for i, l in enumerate(linhas) if l.nome == MARCA}
    v = []
    for g in gestos:
        if not g.get("vale") or g["gesto"] not in CLIQUES or g["marca"] not in onde:
            continue
        # um diálogo aberto segura o que é de fora dele: ali o silêncio é o certo
        if g.get("dialogo") and not str(g.get("alvo", "")).startswith("dialogo"):
            continue
        if FORA_DO_APP.search(str(g.get("alvo", ""))):
            continue
        i = onde[g["marca"]]
        f = min((x for m, x in onde.items() if m > g["marca"]), default=len(linhas))
        if all(l.nome in ENTRADA for l in linhas[i + 1:f]) and not no_resumo(linhas, i, g):
            v.append(falha("mudo", f"{g['gesto']} em {g.get('alvo') or '?'} não deixou nada no registro", linhas[i]))
    return v


# a janela de escolher arquivo ou pasta é do sistema: a ação espera a pessoa o tempo que ela quiser
ESPERA_A_PESSOA = re.compile(r"\.(Escolher\w*|Arquivo)$")
# o olho que mostra a senha é da biblioteca de peças: não é uma ação do app
FORA_DO_APP = re.compile(r"\.suffix\.toggle-mask$")


def regra_sem_fim(linhas):
    """Quem começou e nunca disse no que deu."""
    aberta, andando = {}, {}
    vistas = set()
    for l in linhas:
        op = (l.sessao, l.op)
        if not l.op:
            continue
        if op not in vistas:
            vistas.add(op)
            if l.tipo == "PASSO":
                aberta[op] = l
        elif l.campos.get("res") == "andando":
            aberta.pop(op, None)
            andando[op] = l
        elif "res" in l.campos or (l.tipo == "FEITO" and "vezes" in l.campos):
            aberta.pop(op, None)
            andando.pop(op, None)
    v = [falha("sem_fim", f"{l.nome} começou e não disse no que deu", l) for l in aberta.values()]
    if linhas:
        fim = {}
        for l in linhas:
            fim[l.sessao] = l
        for (s, _), l in andando.items():
            # a bancada do celular esperou por elas antes de fechar: quem ainda anda não acaba mais
            acabou = fim[s].nome == "bancada.acabou"
            if (acabou or fim[s].ms() - l.ms() > ANDANDO_MAX_S * 1000) and not ESPERA_A_PESSOA.search(l.nome):
                v.append(falha("sem_fim", f"{l.nome} ainda andava depois de {ANDANDO_MAX_S} s", l))
    return v


def mostrou(l):
    """Uma linha que quer dizer: a pessoa viu alguma coisa."""
    return l.nome in ("tela.erro", "tela.aviso", "aviso.mostrou") or (
        re.search(r"(aviso|dialogo|erro|tela|folha):", l.campos.get("mudou", "")) is not None) or (
        l.nome == "tela.mudou") or (
        # o cartão da atualização diz "Procurando…" e depois o que deu
        l.nome == "versao.procurou" and l.campos.get("sozinho") == "nao")


def regra_calada(linhas, inteiro):
    """Uma ação da pessoa que falhou sem nada na tela (olha a ação inteira e o segundo e meio seguinte)."""
    v = []
    # o aviso repetido é calado no registro: vale já ter saído do mesmo lugar do código
    lugares = {l.campos["onde"] for l in inteiro if "onde" in l.campos and mostrou(l)}
    lugares |= {l.campos["onde"] for l in inteiro if l.nome == "repetiu" and " como: tela." in l.texto and "onde" in l.campos}
    for i, l in enumerate(linhas):
        if l.tipo != "FEITO" or l.campos.get("res") not in ("falhou", "recusada") or not l.op:
            continue
        if l.campos.get("motivo") in lugares:
            continue
        t = l.ms()
        perto = (x for x in linhas[max(0, i - 400):i + 60]
                 if x.sessao == l.sessao and (x.op == l.op or 0 <= x.ms() - t <= 1500))
        if not any(mostrou(x) for x in perto):
            v.append(falha("calada", f"{l.nome} deu {l.campos['res']} e a tela não mostrou nada "
                                     f"({valor_geral(l.campos.get('motivo', 'sem motivo'))})", l))
    return v


def regra_erro_novo(linhas, condicao, ref, inteiro):
    v, vistas = [], set()
    dona = donas(inteiro) if any(map(e_erro, linhas)) else {}
    for l in linhas:
        if not e_erro(l):
            continue
        a = assinatura(l, dona.get((l.sessao, l.op)))
        if a in vistas:
            continue
        vistas.add(a)
        if ref is not None and condicao not in ref["erros"].get(a, ()):
            outra = " (só era conhecido em outra condição)" if a in ref["erros"] else ""
            v.append(falha("erro_novo", a + outra, l))
    return v, vistas


def regra_laco(c, ref, escala=1.0):
    """`escala`: quantas vezes este caso é maior do que os da referência (mais passos, mais minutos)."""
    if ref is None:
        return []
    v = []
    for nome, n in c.items():
        teto = max(LACO_MINIMO, 3 * ref["repete"].get(nome, 0)) * max(1.0, escala)
        if n > teto:
            v.append(falha("laco", f"{nome} saiu {n} vezes (o mais que se viu: {ref['repete'].get(nome, 0)})"))
    return v


def acoes(linhas):
    """Quanto levou cada ação que acabou: {nome: [ms]}."""
    v = collections.defaultdict(list)
    for l in linhas:
        ms = l.campos.get("ms", "")
        if l.tipo == "FEITO" and l.op and ms.isdigit() and l.campos.get("res") not in (None, "andando"):
            v[l.nome].append(int(ms))
    return dict(v)


def julgar(linhas, gestos=(), condicao="normal", ref=None, escala=1.0, inteiro=None):
    """`inteiro`: o registro do processo, quando `linhas` é só um pedaço (o fim de uma ação pode vir depois)."""
    tudo = inteiro or linhas
    novos, formas = regra_erro_novo(linhas, condicao, ref, tudo)
    c = contas(linhas)
    daqui = {(l.sessao, l.n) for l in linhas}
    s = linhas[0].sessao if linhas else ""
    falhas = regra_mudo(linhas, gestos) + regra_calada(linhas, tudo) + novos + regra_laco(c, ref, escala)
    falhas += [f for f in regra_sem_fim(tudo) if (s, f["n"]) in daqui]
    return {"falhas": falhas, "acoes": acoes(linhas), "erros": sorted(formas),
            "repete": {k: n for k, n in c.items() if n > 5}}


# --- a linha do tempo -----------------------------------------------------------------------------

def linha_do_tempo(linhas, falhas=(), quantas=160):
    """O que se mostra ao lado de uma falha: [quando em ms, tipo, texto, em destaque]. As de perto do fim ficam."""
    marcadas = {f["n"] for f in falhas}
    v = [l for l in linhas if l.nome != MARCA]
    if len(v) > quantas:
        # as marcadas ficam sempre, mesmo as do começo
        fica = {l.n for l in v[-quantas:]} | marcadas
        v = [l for l in v if l.n in fica]
    if not v:
        return []
    t0 = v[0].ms()
    return [[round(l.ms() - t0), l.tipo, l.texto[:400], l.n in marcadas or l.tipo in ("ERRO", "QUEDA")] for l in v]


def tempo_em_texto(linhas, op=None):
    out = []
    t0 = None
    for l in linhas:
        if l.nome == MARCA or (op and l.op != str(op) and l.campos.get("dentro_de") != str(op)):
            continue
        t0 = t0 if t0 is not None else l.ms()
        recuo = "    " if l.tipo != "PASSO" else ""
        out.append(f"{(l.ms() - t0) / 1000:9.3f}  {l.tipo:5} {recuo}{l.texto}")
    return "\n".join(out)


# --- a bancada ------------------------------------------------------------------------------------

def condicao_de(cenario, opcoes):
    """O que muda os erros que se esperam: o disco, a rede, o Soulseek falso, a biblioteca vazia, um aparelho Android de verdade."""
    p = []
    if opcoes.get("aparelho"):
        p.append("aparelho")
    if cenario.get("disco", "normal") != "normal":
        p.append("disco " + cenario["disco"])
    if opcoes.get("rede", "cortada") != "cortada":
        p.append("rede " + opcoes["rede"])
    if opcoes.get("soulseek_falso"):
        p.append("soulseek")
    if cenario.get("memoria_mb"):
        p.append("pouca memoria")
    if cenario.get("faixas") == 0:
        p.append("vazia")
    return ", ".join(p) or "normal"


def julgar_processo(logs, linhas, cenario, opcoes, ref):
    """Julga cada caso (linha JSON da bancada) de um processo e troca o `registro` dele pelo veredito."""
    casos = [l for l in linhas if isinstance(l.get("registro"), dict) and "ate" in l["registro"]]
    if not casos:
        return
    reg = ler_pasta(logs)
    if not reg:
        # uma bancada que não acha o registro não pode dizer que ele está bom
        casos[0]["registro"] = {"falhas": [falha("sem_registro", "o processo não deixou registro")]}
        return
    onde = {int(l.campos["n"]): i for i, l in enumerate(reg) if l.nome == MARCA}
    marcas = sorted(onde)

    def comeca(n):
        """Onde começa a marca `n`; se ela se perdeu no giro do arquivo, a seguinte que sobrou."""
        k = bisect.bisect_left(marcas, n)
        return onde[marcas[k]] if k < len(marcas) else len(reg)

    cond = condicao_de(cenario, opcoes)
    escala = opcoes.get("passos", 0) / 120
    for k, c in enumerate(casos):
        r = c["registro"]
        # do fim do caso anterior ao fim deste; o que sobra no arquivo é do último
        i = comeca(r["de"]) if k else 0
        f = len(reg) if k + 1 == len(casos) else comeca(casos[k + 1]["registro"]["de"])
        pedaco = reg[i:f]
        quebrou = "panico" in c or "travou" in c
        v = julgar(pedaco, r["gestos"], cond, ref, escala, reg)
        if cenario.get("reduzido") is False:
            # com as animações ligadas o clique pode cair na página que está saindo
            v["falhas"] = [x for x in v["falhas"] if x["regra"] != "mudo"]
        if quebrou:
            # quem caiu no meio não terminou nada: a queda é a falha, o resto é consequência
            v["falhas"] = [x for x in v["falhas"] if x["regra"] == "laco"]
        ruim = quebrou or v["falhas"] or c.get("falhou") or c.get("acesso")
        if ruim:
            v["tempo"] = linha_do_tempo(pedaco, v["falhas"])
        v["condicao"] = cond
        v["mapa"] = mapa_dos_cliques(pedaco, r["gestos"])
        c["registro"] = v


def julgar_rodada(logs, cond, ref):
    """As provas do emulador não têm um caso por marca: julga o registro inteiro da rodada. Devolve (falhas, medidas): a tela
    parada depende do peso da máquina, e a medida é só dita."""
    reg = ler_pasta(logs)
    if not reg:
        return [falha("sem_registro", "a rodada não deixou registro")], []
    f = regra_sem_fim(reg) + regra_calada(reg, reg) + regra_erro_novo(reg, cond, ref, reg)[0]
    lenta = [x for x in f if re.search(r"AVISO tela\.(parada|voltou)", x["o_que"])]
    return [x for x in f if x not in lenta], lenta


# --- sozinho --------------------------------------------------------------------------------------

def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("modo", choices=["ler", "tempo"])
    ap.add_argument("arquivos", nargs="+")
    ap.add_argument("--lado", choices=["pc", "celular"], default="pc")
    ap.add_argument("--op")
    a = ap.parse_args()
    t = ""
    for p in a.arquivos:
        with open(p, encoding="utf8", errors="replace") as f:
            t += f.read() + "\n"
    linhas = ler(t)
    if not linhas:
        print("nenhuma linha de registro nesse arquivo")
        return 2
    if a.modo == "tempo":
        print(tempo_em_texto(linhas, a.op))
        return 0
    # um registro de uso de verdade: sem referência da condição, os erros são só contados
    v = julgar(linhas)
    dona = donas(linhas)
    erros = collections.Counter(assinatura(l, dona.get((l.sessao, l.op))) for l in linhas if e_erro(l))
    print(f"{len(linhas)} linhas, {len({l.sessao for l in linhas})} sessões, "
          f"{sum(len(x) for x in v['acoes'].values())} ações terminadas")
    for f in v["falhas"]:
        print(f"  {f['regra']:9} {f['o_que']}  (linha {f['n']})")
    ref = referencia(a.lado)
    for e, n in erros.most_common(30):
        print(f"  {n:4}x {e}{'' if ref is None or e in ref['erros'] else '   <- novo'}")
    for nome, n in sorted(v["repete"].items(), key=lambda x: -x[1])[:8]:
        print(f"  {nome} saiu {n} vezes")
    lentas = sorted(((max(x), k, len(x)) for k, x in v["acoes"].items()), reverse=True)[:8]
    print("  mais lentas: " + ", ".join(f"{k} {m} ms ({n}x)" for m, k, n in lentas))
    return 1 if v["falhas"] else 0


if __name__ == "__main__":
    sys.exit(main())
