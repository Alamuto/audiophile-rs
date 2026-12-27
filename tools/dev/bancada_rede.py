"""O celular e o PC de verdade, com a rede no meio (docs/BANCADA-CELULAR.md). O PC é o motor do programa, neste
computador, preso a 127.0.0.1, com uma coleção gerada; o cabo (Cabo.kt, dentro do pacote da bancada) corta, atrasa e
perde pacotes com semente. Quem chama é tools/dev/bancada-emulador.py."""
import datetime
import hashlib
import json
import os
import re
import shutil
import subprocess
import tarfile
import threading
import time

from bancada_sistema import PACOTE, Ruim, comecar, esperar, exigir, tocando

AQUI = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(AQUI))
FAIXAS = 150


class PC:
    """O PC da bancada: liga, cai e volta."""

    def __init__(self, exe, pasta):
        self.exe, self.pasta, self.p = exe, pasta, None

    def ligar(self):
        self.linhas = []
        self.p = subprocess.Popen([self.exe, "pc", self.pasta], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, encoding="utf8", errors="replace",
                                  creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        threading.Thread(target=lambda p: [self.linhas.append(l.strip()) for l in p.stdout], args=(self.p,), daemon=True).start()
        l = esperar(lambda: next((l for l in self.linhas if l.startswith("PRONTO")), None), "o PC da bancada não ligou", 60)
        _, porta, self.link = l.split(" ", 2)
        self.porta = int(porta)

    def dizer(self, o):
        n = self.linhas.count("feito")
        self.p.stdin.write(o + "\n")
        self.p.stdin.flush()
        esperar(lambda: self.linhas.count("feito") > n, f"o PC não fez: {o}", 30)

    def matar(self):
        if self.p and self.p.poll() is None:
            self.p.kill()
            self.p.wait()


def preparar(bc):
    """O PC inventado e o celular já pareado com ele, feitos neste computador."""
    alvo = os.environ.get("CARGO_TARGET_DIR") or os.path.join(REPO, "target")
    r = subprocess.run(["cargo", "build", "-q", "-p", "mobile-ffi", "--example", "bancada"], cwd=REPO, capture_output=True, encoding="utf8", errors="replace")
    if r.returncode:
        raise SystemExit(r.stderr[-3000:])
    exe = os.path.join(alvo, "debug", "examples", "bancada" + (".exe" if os.name == "nt" else ""))
    molde = os.path.join(bc.SAIDA, "pc-molde")
    marca = bc.digestao(["crates/mobile-ffi/examples", "crates/core-store/src"]) + str(FAIXAS)
    if not (os.path.exists(molde + ".de") and open(molde + ".de").read() == marca):
        r = subprocess.run([exe, "dados", molde, str(FAIXAS)], capture_output=True, encoding="utf8", errors="replace")
        if r.returncode:
            raise SystemExit(r.stderr[-3000:])
        with tarfile.open(os.path.join(bc.SAIDA, "perfil-rede.tar"), "w") as t:
            for d in ("files", "musica"):
                t.add(os.path.join(molde, d), d)
        with open(molde + ".de", "w") as f:
            f.write(marca)
    # cada rodada estraga a sua cópia
    pasta = os.path.join(bc.SAIDA, "pc-rodada")
    shutil.rmtree(pasta, ignore_errors=True)
    shutil.copytree(os.path.join(molde, "pc"), os.path.join(pasta, "pc"))
    pc = PC(exe, pasta)
    # os álbuns inteiros, prontos para o celular
    for d, _ in album_do_pc(pc):
        shutil.copytree(d, os.path.join(pasta, "pc", "prontos", os.path.relpath(d, os.path.join(pasta, "pc", "col"))))
    return pc


def pc_visto(ap):
    return ap.falar({"o": "pc"})


def ligado(ap, ate=40):
    return esperar(lambda: (lambda e: e if e["ligacao"] == "Ok" else None)(pc_visto(ap)), "não ligou ao PC", ate)


def cabo(ap, **k):
    return ap.falar({"o": "cabo", **k})


def limpo(ap):
    cabo(ap, cortado=False, perda=0, atraso=0, tremor=0)


def tentativas(ap, dir_, desde):
    """Quantas vezes o app disse que tentou o PC (o registro) desde a linha dada."""
    ap.registro(dir_)
    with open(os.path.join(dir_, "logs", "trilha.txt"), encoding="utf8", errors="replace") as f:
        v = [l for l in f if " pc.ligacao " in l]
    return len(v) - desde, len(v)


def cedo_demais(logs):
    """As tentativas que não respeitaram a espera que o app anunciou (`de_novo_em_s`): (esperou s, disse s). Um PC que não
    responde prende cada tentativa por 15 s, e só contar tentativas não vê o laço."""
    import juiz

    v, fora, falhou = [], None, False
    for l in juiz.ler_pasta(logs):
        if l.nome == "pc.ligacao":
            # ao perder uma conexão boa o app tenta na hora, de propósito: a espera vale depois de uma tentativa que falhou
            fora = l if l.campos.get("estado") == "Fora" and falhou else None
        elif l.nome in ("pc.rede_mudou", "pc.acordou"):
            fora = None
        elif fora and l.nome == "pc.chamada" and l.campos.get("qual") == "Eu" and l.sessao == fora.sessao:
            esperou, disse = (l.ms() - float(l.campos["ms"]) - fora.ms()) / 1000, float(fora.campos["de_novo_em_s"])
            if esperou < disse * 0.7:
                v.append((round(esperou, 1), disse))
            fora = None
        if l.nome == "pc.chamada" and l.campos.get("qual") == "Eu":
            falhou = l.campos.get("res") != "ok"
    return v


# ── provas ──


def conecta_direto(ap, pc):
    e = ligado(ap)
    # liga primeiro, e diz por onde logo depois
    esperar(lambda: pc_visto(ap)["caminho"] == "direto", "não ficou direto", 15)
    exigir(e["do_pc"] > 0, "a coleção do PC não aparece")


def rede_de_casa_negada(ap, pc):
    """Android 17: sem a permissão da rede local nada sai para o PC. O app pergunta ao abrir, e com o sim liga direto."""
    if ap.api < 37:
        return
    r = "android.permission.ACCESS_LOCAL_NETWORK"
    try:
        ap.sh(f"pm revoke {PACOTE} {r}")
        ap.sh(f"pm clear-permission-flags {PACOTE} {r} user-set user-fixed")
        time.sleep(1)
        ap.abrir(esperar=False)

        def permitir():
            x = ap.sh("uiautomator dump /sdcard/tela.xml >/dev/null 2>&1; cat /sdcard/tela.xml", 30)
            return re.search(r'permission_allow_button"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', x)

        m = esperar(permitir, "o app não pediu a rede de casa", 30)
        exigir(pc_visto(ap)["ligacao"] != "Ok", "ligou sem a permissão: a prova não prova nada")
        a = [int(k) for k in m.groups()]
        ap.sh(f"input tap {(a[0] + a[2]) // 2} {(a[1] + a[3]) // 2}")
        exigir(ligado(ap)["caminho"] == "direto", "não ficou direto")
    finally:
        ap.sh(f"pm grant {PACOTE} {r}")


def ouve_do_pc(ap, pc):
    ligado(ap)
    ap.falar({"o": "tocar_do_pc"})
    a = tocando(ap, 30)
    esperar(lambda: ap.estado()["ms"] > a["ms"] + 3000, "o som do PC não anda", 20)


def rede_ruim_mas_toca(ap, pc):
    """8% de perda e 120 ms de ida e volta que tremem: demora, mas toca sem parar."""
    cabo(ap, perda=80, atraso=40, tremor=40, semente=7)
    try:
        ligado(ap, 60)
        ap.falar({"o": "tocar_do_pc"})
        a = tocando(ap, 60)
        time.sleep(15)
        b = ap.estado()
        exigir(b["ms"] - a["ms"] > 9000 or b["pos"] > a["pos"], f"em 15 s andou {b['ms'] - a['ms']} ms")
    finally:
        limpo(ap)


def cai_e_volta(ap, pc):
    ligado(ap)
    cabo(ap, cortado=True)
    esperar(lambda: pc_visto(ap)["ligacao"] != "Ok", "o app não percebeu que o PC sumiu", 60)
    cabo(ap, cortado=False)
    ligado(ap, 75)


def pc_reiniciado_tocando(ap, pc):
    ligado(ap)
    comecar(ap)
    a = ap.estado()
    pc.matar()
    time.sleep(3)
    exigir(ap.estado()["tocando"], "a queda do PC parou uma música que está no celular")
    pc.ligar()
    ligado(ap, 90)
    exigir(ap.estado()["fila"] == a["fila"], "a queda do PC mexeu na fila")


def sem_laco_de_reconexao(ap, pc):
    """PC desligado por 40 s: poucas tentativas, cada vez mais espaçadas."""
    d = os.path.join(ap.dir, "laco")
    ligado(ap)
    _, n0 = tentativas(ap, d, 0)
    pc.matar()
    time.sleep(40)
    n, _ = tentativas(ap, d, n0)
    pc.ligar()
    exigir(n <= 8, f"{n} tentativas em 40 s")
    ligado(ap, 90)
    _, n1 = tentativas(ap, d, 0)
    time.sleep(20)
    n, _ = tentativas(ap, d, n1)
    exigir(n <= 2, f"ligado, mudou de estado {n} vezes em 20 s")
    # no fim: a tentativa que estava presa quando o PC voltou também já disse no que deu
    r = cedo_demais(os.path.join(d, "logs"))
    exigir(not r, f"disse que esperaria e tentou antes: {r[:3]}")


def pc_cai_no_som_que_vem_dele(ap, pc):
    """A faixa vem do PC, que morre: o app espera ou passa a uma daqui, e volta quando ele volta. Nunca cai."""
    ligado(ap)
    ap.falar({"o": "tocar_do_pc"})
    tocando(ap, 30)
    pc.matar()
    time.sleep(12)
    e = ap.estado()
    exigir("pilha_java" not in e, str(e)[:200])
    pc.ligar()
    ligado(ap, 90)
    ap.falar({"o": "tocar_do_pc"})
    tocando(ap, 40)


def pedido_espera_o_pc(ap, pc):
    ligado(ap)
    pc.matar()
    esperar(lambda: pc_visto(ap)["ligacao"] != "Ok", "o app não percebeu que o PC sumiu", 60)
    ap.falar({"o": "pc_pedir", "consulta": f"Lontra Azul {time.time():.0f}"})
    # a tentativa leva alguns segundos; quando ela desiste, a pessoa tem de ver que o pedido ficou guardado
    esperar(lambda: pc_visto(ap)["aviso"], "o pedido foi para a fila e a tela não disse nada", 60)
    esperar(lambda: pc_visto(ap)["na_fila"] == 1, "o pedido feito sem o PC não ficou na fila", 30)
    # nem fechar o app perde o pedido
    ap.sh(f"am force-stop {PACOTE}")
    ap.abrir()
    pc.ligar()
    ligado(ap, 90)
    # o PC da bancada nunca entra no Soulseek: recebe o pedido, diz o motivo, e o pedido espera à vista da pessoa
    esperar(lambda: "Soulseek" in pc_visto(ap)["motivo_fila"], "o pedido não foi quando o PC voltou", 30)
    exigir(pc_visto(ap)["na_fila"] == 1, "o pedido que o PC não pôde atender sumiu da fila")


def album_do_pc(pc):
    """Um álbum da coleção do PC que não está inteiro no celular: (artista, álbum, arquivos)."""
    col = os.path.join(pc.pasta, "pc", "col")
    for d, _, fs in sorted(os.walk(col)):
        fs = sorted(f for f in fs if f.endswith(".flac"))
        if len(fs) == 10:
            yield d, [os.path.join(d, f) for f in fs]


def etiquetas(arq):
    b = open(arq, "rb").read(200_000)

    def de(k):
        m = re.search(k.encode() + rb"=(.*?)(?:.\x00\x00\x00[A-Z]+=|[\x00-\x08]\x00\x00)", b, re.S)
        return m.group(1).decode("utf8", "ignore") if m else ""
    return de("ALBUMARTIST"), de("ALBUM")


def recebidos(ap):
    """O que o PC mandou para a pasta de música do celular: nome → resumo do conteúdo."""
    s = ap.sh("find /storage/emulated/0/Music -name '*.flac' -newer /data/local/tmp/antes -exec md5sum {} +", 120)
    return dict(reversed(l.split(None, 1)) for l in s.splitlines() if " " in l)


def sincroniza_com_o_pc_caindo(ap, pc):
    """Um álbum inteiro do PC, com a rede apertada e o PC morto no meio: chega tudo, igual byte a byte."""
    ligado(ap)
    d, arqs = list(album_do_pc(pc))[3]
    artista, album = etiquetas(arqs[0])
    exigir(artista and album, "não li a etiqueta do álbum")
    ap.sh("touch /data/local/tmp/antes; sleep 1")
    cabo(ap, atraso=60, perda=20, semente=3)
    try:
        r = ap.falar({"o": "pc_album", "artista": artista, "album": album})
        exigir("pilha_java" not in r, str(r))
        time.sleep(4)
        pc.matar()
        esperar(lambda: pc_visto(ap)["ligacao"] != "Ok", "o app não percebeu que o PC sumiu", 60)
        pc.ligar()
        ligado(ap, 90)
    finally:
        limpo(ap)
    certo = {hashlib.md5(open(a, "rb").read()).hexdigest() for a in arqs}
    # sem pedir de novo: a rodada que caiu no meio recomeça sozinha
    esperar(lambda: certo <= set(recebidos(ap).values()), f"não chegou o álbum inteiro “{album}”: {len(certo & set(recebidos(ap).values()))} de {len(certo)}", 150)
    restos = ap.sh("find /storage/emulated/0/Music -name '*.part*' -o -name '*.parte*' | head")
    exigir(not restos, f"sobrou pedaço de arquivo: {restos[:200]}")


def aviao(ap, pc):
    ligado(ap)
    comecar(ap)
    ap.sh("cmd connectivity airplane-mode enable" if ap.api >= 30 else "svc wifi disable; svc data disable")
    try:
        time.sleep(5)
        exigir(ap.estado()["tocando"], "o modo avião parou uma música que está no celular")
    finally:
        ap.sh("cmd connectivity airplane-mode disable" if ap.api >= 30 else "svc wifi enable; svc data enable")
    ligado(ap, 90)


def parear_de_novo(ap, pc):
    """Esquecer, tentar com o PC morto (diz o erro), parear com ele vivo e ser aceito."""
    ligado(ap)
    ap.falar({"o": "pc_esquecer"})
    esperar(lambda: not pc_visto(ap)["pareado"], "esquecer não esqueceu")
    link = pc.link
    pc.matar()
    r = ap.falar({"o": "pc_parear", "link": link, "porta": pc.porta}, ate=90)
    exigir(r["acabou"], "parear com o PC desligado nunca termina")
    exigir(r["erro_parear"], "parear com o PC desligado não diz o erro")
    pc.ligar()
    r = ap.falar({"o": "pc_parear", "link": pc.link, "porta": pc.porta}, ate=90)
    exigir(r["pareado"], f"não pareou: {r['erro_parear']}")
    pc.dizer("permite")
    ligado(ap, 60)


PROVAS = [conecta_direto, rede_de_casa_negada, ouve_do_pc, rede_ruim_mas_toca, cai_e_volta, pc_reiniciado_tocando, sem_laco_de_reconexao, pc_cai_no_som_que_vem_dele, pedido_espera_o_pc,
          sincroniza_com_o_pc_caindo, aviao, parear_de_novo]


def rede(a, ap):
    import juiz
    from bancada_sistema import provar
    pc = preparar(a.bc)
    pc.ligar()
    dir_ = ap.dir = os.path.join(a.saida, datetime.datetime.now().strftime("p%d%H%M%S"), ap.avd)
    os.makedirs(dir_)
    ap.dados("rede", {"sync_so_wifi": False})
    ap.escrever("files/bancada/cabo.json", json.dumps({"porta": pc.porta}))

    def antes():
        if pc.p.poll() is not None:
            pc.ligar()
        limpo(ap)

    try:
        ap.limpar_quedas()
        ap.abrir()
        return provar(a, ap, [(f.__name__, (lambda f: lambda: f(ap, pc))(f)) for f in PROVAS], dir_, "rede", antes)
    finally:
        pc.matar()
