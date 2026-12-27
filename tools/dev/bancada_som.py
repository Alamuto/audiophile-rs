"""O som no Android de verdade (docs/BANCADA-CELULAR.md): arquivos com tons conhecidos, decodificadores que mentem e um
medidor no que o app entrega ao Android. Quem chama é tools/dev/bancada-emulador.py.

Cada arquivo: 440 Hz no canal esquerdo e 880 Hz no direito, com pico de 0,5, por 12 s."""
import datetime
import json
import os
import re
import subprocess

from bancada_sistema import Ruim, esperar, exigir, provar

SEGUNDOS = 12
# o codificador AAC do ffmpeg põe um estalo no começo do canal esquerdo (está no arquivo: o ffmpeg o lê igual)
PICO = {"aac.m4a": 0.758}
# nome: (o que o ffmpeg faz, canais, taxa que a saída deve ver)
ARQUIVOS = {
    "flac_16_44.flac": ("-ar 44100 -sample_fmt s16 -c:a flac", 2, 44100),
    "flac_16_48.flac": ("-ar 48000 -sample_fmt s16 -c:a flac", 2, 48000),
    "flac_24_44.flac": ("-ar 44100 -sample_fmt s32 -bits_per_raw_sample 24 -c:a flac", 2, 44100),
    "flac_24_96.flac": ("-ar 96000 -sample_fmt s32 -bits_per_raw_sample 24 -c:a flac", 2, 96000),
    "flac_24_192.flac": ("-ar 192000 -sample_fmt s32 -bits_per_raw_sample 24 -c:a flac", 2, 192000),
    "flac_mono.flac": ("-ar 44100 -ac 1 -sample_fmt s16 -c:a flac", 1, 44100),
    "mp3_cbr.mp3": ("-ar 44100 -c:a libmp3lame -b:a 192k", 2, 44100),
    "mp3_vbr.mp3": ("-ar 44100 -c:a libmp3lame -q:a 4", 2, 44100),
    "aac.m4a": ("-ar 44100 -c:a aac -b:a 192k", 2, 44100),
    "opus.opus": ("-ar 48000 -c:a libopus -b:a 128k", 2, 48000),
    "vorbis.ogg": ("-ar 44100 -c:a libvorbis -q:a 5", 2, 44100),
    "wav_24.wav": ("-ar 48000 -c:a pcm_s24le", 2, 48000),
}
# o que cada mentira usa, e o que se exige: "certo" (o som sai certo assim mesmo), "avisa" (não dá para consertar, mas não
# cala nem trava: toca, ou segue para a próxima, e o registro mostra) ou "pula" (vai para a próxima da fila)
MENTIRAS = [
    ("diz_float_da_16", "flac_24_96.flac", "certo", 34), ("diz_float_da_16", "flac_24_44.flac", "certo", 34),
    ("diz_16_da_float", "flac_16_44.flac", "avisa", 34),
    ("taxa_dobrada", "flac_16_44.flac", "avisa", 0), ("taxa_metade", "flac_16_48.flac", "avisa", 0), ("mono_dito_estereo", "flac_mono.flac", "avisa", 0),
    ("tempo_parado", "flac_16_44.flac", "avisa", 0), ("tempo_dobrado", "flac_16_44.flac", "avisa", 0), ("tempo_para_tras", "flac_16_44.flac", "avisa", 0),
    ("lento", "flac_16_44.flac", "certo", 0), ("erro_no_meio", "flac_16_44.flac", "pula", 0), ("nunca_entrega", "flac_16_44.flac", "avisa", 0),
]


def gerar(bc):
    dir_ = os.path.join(bc.TESTES, "bancada-celular", "sons")
    os.makedirs(dir_, exist_ok=True)
    for n, (como, canais, _) in ARQUIVOS.items():
        f = os.path.join(dir_, n)
        if os.path.exists(f):
            continue
        onda = f"aevalsrc=0.5*sin(2*PI*440*t){'|0.5*sin(2*PI*880*t)' if canais == 2 else ''}:s=192000:d={SEGUNDOS}"
        r = subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", onda, "-metadata", f"title={n}", "-metadata", "artist=Bancada", "-metadata", "album=Sons", *como.split(), f], capture_output=True, encoding="utf8")
        if r.returncode:
            raise SystemExit(f"{n}: {r.stderr[-600:]}")
    inteiro = open(os.path.join(dir_, "flac_16_44.flac"), "rb").read()
    with open(os.path.join(dir_, "cortado.flac"), "wb") as f:
        f.write(inteiro[: len(inteiro) // 3])
    # ALAC: o Android não traz quem o leia
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", os.path.join(dir_, "flac_16_44.flac"), "-c:a", "alac", os.path.join(dir_, "sem_leitor.m4a")], check=True)
    # um FLAC com nome de MP3: o tipo vem do conteúdo
    with open(os.path.join(dir_, "nome_errado.mp3"), "wb") as f:
        f.write(inteiro)
    # etiqueta que não é UTF-8
    with open(os.path.join(dir_, "tag_errada.flac"), "wb") as f:
        f.write(inteiro.replace(b"Bancada", b"\xff\xfe\xfdcada"))
    return dir_


def juntar(r):
    """O trecho com mais som."""
    v = sorted(r["trechos"], key=lambda x: -x["quadros"])
    exigir(v and v[0]["quadros"] > 0, f"não saiu som nenhum ({r['erro'] or 'sem erro dito'})")
    return v[0]


def velocidade_de(r):
    """Quanto a música anda por segundo de relógio. Com 5 s ou mais de medida, o meio de todos os trechos de 4 s para cima:
    a posição do Android vem aos saltos, e um salto pesa pouco num trecho comprido; uma velocidade errada pesa igual."""
    p = r["pontos"]
    if p[-1][0] >= 5_000:
        x = sorted((b[1] - a[1]) / (b[0] - a[0]) for a in p for b in p if b[0] - a[0] >= 4_000)
        return x[len(x) // 2]
    return r["andou"] / r["passou"]


def som_certo(r, nome, canais, taxa):
    t = juntar(r)
    ruins = []
    for k in range(canais):
        certo = 440 if k == 0 else 880
        if abs(t["hz"][k] - certo) > certo * 0.02:
            ruins.append(f"canal {k}: {t['hz'][k]:.0f} Hz em vez de {certo}")
        # em 16 bits, e em todos antes do Android 14 (sem saída em float), o ganho entra depois do medidor; no resto o pico já vem com ele
        pico = PICO.get(nome, 0.5) * (1 if t["codificacao"] == "16" or not r["em_float"] else 10 ** (r["ganho_db"] / 20))
        if not 0.88 < t["pico"][k] / pico < 1.16 and not (nome in PICO and 0.44 < t["pico"][k] < 0.58):
            ruins.append(f"canal {k}: pico {t['pico'][k]:.3f} em vez de {pico:.3f}")
    if t["invalidas"]:
        ruins.append(f"{t['invalidas']} amostras impossíveis")
    if not 0.97 < t["ritmo"] < 1.03:
        ruins.append(f"ritmo {t['ritmo']:.0%}")
    if t["taxa"] != taxa:
        ruins.append(f"taxa {t['taxa']} em vez de {taxa}")
    v = velocidade_de(r)
    if not 0.97 < v < 1.03:
        ruins.append(f"a música anda a {v:.0%} do tempo real")
    exigir(not ruins, f"{nome} ({t['codificacao']}/{t['taxa']}/{t['canais']}): " + "; ".join(ruins))


def trechos_da_posicao(r):
    """A velocidade em cada pedaço de meio segundo, e o maior salto fora do ritmo (ms)."""
    p = r["pontos"]
    v, salto = [], 0
    for (t0, x0), (t1, x1) in zip(p, p[1:]):
        salto = max(salto, abs((x1 - x0) - (t1 - t0)))
    for i in range(0, len(p) - 5, 5):
        (t0, x0), (t1, x1) = p[i], p[i + 5]
        v.append((x1 - x0) / max(1, t1 - t0))
    return v, salto


def velocidade(a, tocar):
    """Diagnóstico: a emenda de taxas repetida, com a posição lida a cada 100 ms. Diz se anda depressa ou se dá um salto."""
    v = ["flac_24_96.flac", "mp3_cbr.mp3", "flac_16_48.flac", "opus.opus", "flac_24_192.flac"]
    tudo = []
    for i in range(a.vezes):
        for x in v + v[::-1]:
            r = tocar(x, ms=a.ms)
            ps, salto = trechos_da_posicao(r)
            tudo.append({"arquivo": x, "rodada": i, "salto_ms": salto, "pedacos": ps, "total": r["andou"] / r["passou"], "hz": juntar(r)["hz"], "ritmo": juntar(r)["ritmo"], "pontos": r["pontos"]})
            if not 0.95 < tudo[-1]["total"] < 1.05:
                print(f"  rodada {i} {x}: {tudo[-1]['total']:.1%}; pedaços {' '.join(f'{y:.0%}' for y in ps)}; maior salto {salto} ms")
    t = sorted(x["total"] for x in tudo)
    print(f"velocidade: {len(t)} medidas, de {t[0]:.1%} a {t[-1]:.1%}, no meio {t[len(t) // 2]:.1%}; fora de 93–107%: {sum(not 0.93 < x < 1.07 for x in t)}")
    with open(os.path.join(a.relatorios, f"bancada-celular-velocidade-{a.avd}-{datetime.datetime.now():%Y-%m-%d-%H%M%S}.json"), "w", encoding="utf8") as f:
        json.dump(tudo, f)
    return 0


def som(a, ap):
    dir_ = os.path.join(a.saida, datetime.datetime.now().strftime("o%d%H%M%S"), ap.avd)
    os.makedirs(dir_)
    sons = gerar(a.bc)
    ap.dados(prefs={"bit_perfeito": True})
    from_ = f"{a.musica}/sons"
    ap.sh(f"mkdir -p {from_}")
    ap.adb("push", sons + "/.", from_, prazo=300)
    ap.limpar_quedas()
    ap.abrir()
    n = len(os.listdir(sons))
    esperar(lambda: ap.estado()["faixas"] >= 600 and ap.falar({"o": "tem", "pasta": "/sons/"})["quantas"] >= n - 1, "os sons não entraram na coleção", 90)

    def tocar(*arqs, mentira="", ms=2500, **k):
        r = ap.falar({"o": "som", "arquivos": [f"{from_}/{x}" for x in arqs], "mentira": mentira, "ms": ms, **k}, ate=60)
        if "pilha_java" in r:
            raise Ruim(r["erro"])
        return r

    if a.filtro == "velocidade":
        return velocidade(a, tocar)

    provas = [(f"som_{n.replace('.', '_')}", (lambda n, c, t: lambda: som_certo(tocar(n), n, c, t))(n, c, t)) for n, (_, c, t) in ARQUIVOS.items()]

    def mentira(m, n, exige):
        _, canais, taxa = ARQUIVOS[n]
        r = tocar(n, "flac_16_48.flac", mentira=m, ms=4000 if exige != "pula" else 6000, espera=60)
        if exige == "certo":
            return som_certo(r, f"{m} com {n}", canais, taxa)
        if exige == "pula":
            # um decodificador novo que segue de onde estava também serve: o que não pode é calar
            exigir(r["item"] == 1 or r["erro"] or r["andou"] > 0.8 * r["passou"], f"parou calado no erro do decodificador: {r}")
            return None
        # não dá para saber que o decodificador mente: o app não pode cair nem travar, e a próxima faixa tem de tocar certa
        exigir("pilha_java" not in ap.falar({"o": "olhar"}, ate=30), "a tela travou")
        # outro formato no meio: o decodificador que mente é largado, e não reaproveitado
        tocar("mp3_cbr.mp3", ms=300)
        return som_certo(tocar("flac_16_44.flac"), f"depois de {m}", 2, 44100)

    provas += [(f"mente_{m}_{n.split('.')[0]}", (lambda m, n, e: lambda: mentira(m, n, e))(m, n, e)) for m, n, e, api in MENTIRAS if ap.api >= api]

    def emendar():
        """Quatro taxas numa fila, trocando na mão: cada uma sai certa."""
        v = ["flac_24_96.flac", "mp3_cbr.mp3", "flac_16_48.flac", "opus.opus", "flac_24_192.flac"]
        for x in v + v[::-1]:
            _, c, t = ARQUIVOS[x]
            som_certo(tocar(x, ms=2500), f"emendado {x}", c, t)

    def cortado():
        r = tocar("cortado.flac", "flac_16_48.flac", ms=7000)
        exigir(r["item"] == 1 or r["erro"], f"um arquivo cortado parou a fila calado: {r}")

    def sem_leitor():
        """Um formato que o aparelho não lê: diz e segue, nunca "toca" mudo."""
        r = tocar("sem_leitor.m4a", "flac_16_48.flac", ms=4000)
        exigir(r["item"] == 1 or r["erro"], f"o app fingiu tocar um formato que não lê: {r}")
        r = tocar("sem_leitor.m4a", ms=3000)
        exigir(r["erro"], f"sozinho na fila, o formato que não lê ficou mudo e calado: {r}")
        r = tocar("sem_leitor.m4a", "sem_leitor.m4a", "sem_leitor.m4a", ms=3000, repetir=True)
        exigir(r["erro"] and r["estado"] == 1, f"repetindo uma fila que ninguém lê, não parou: {r}")

    def nome_errado():
        som_certo(tocar("nome_errado.mp3"), "FLAC com nome de MP3", 2, 44100)
        som_certo(tocar("tag_errada.flac"), "etiqueta que não é UTF-8", 2, 44100)

    def ganho_de_volta():
        """A medida do registro e a da bancada têm de concordar."""
        tocar("flac_16_44.flac", ms=2500)
        d = os.path.join(dir_, "medida")
        ap.registro(d)
        with open(os.path.join(d, "logs", "trilha.txt"), encoding="utf8", errors="replace") as f:
            m = [l for l in f if " som.medido " in l]
        exigir(m, "o registro não mediu o som")
        x = re.search(r"pico[ _](\d\.\d+).*?dura[^ _]*[ _](\d+)%.*?(\d+)[ _]Hz", m[-1])
        exigir(x, f"não li a medida: {m[-1][:200]}")
        exigir(abs(float(x[1]) - 0.5) < 0.05 and 97 <= int(x[2]) <= 103 and abs(int(x[3]) - 440) < 10, f"o registro diz {x.groups()}")

    provas += [("emendar_taxas", emendar), ("arquivo_cortado", cortado), ("sem_leitor", sem_leitor), ("nome_errado", nome_errado), ("registro_concorda", ganho_de_volta)]
    return provar(a, ap, provas, dir_, "som")
