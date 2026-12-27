"""O que só o Android faz: girar, matar, permissões, notificação, fone, chamada, foco, memória, disco, idioma e horas de
uso. Quem chama é tools/dev/bancada-emulador.py; cada prova devolve o que deu errado (docs/BANCADA-CELULAR.md)."""
import datetime
import json
import os
import re
import time

PACOTE = "app.audiophile.bancada"


class Ruim(Exception):
    pass


def exigir(sim, m):
    if not sim:
        raise Ruim(m)


def esperar(f, m, ate=15):
    t = time.time()
    while time.time() - t < ate:
        r = f()
        if r:
            return r
        time.sleep(0.25)
    raise Ruim(f"{m} (esperei {ate} s)")


def tocando(ap, ate=15):
    return esperar(lambda: (lambda e: e if e["tocando"] else None)(ap.estado()), "não começou a tocar", ate)


def comecar(ap, **k):
    ap.falar({"o": "tocar", "quantas": 6, "inicio": 1, "mais_de_ms": 40000, **k})
    return tocando(ap)


def igual(a, b, *quais):
    v = [f"{q}: era {a[q] if q != 'fila' else len(a[q])}, ficou {b[q] if q != 'fila' else len(b[q])}" for q in quais if a[q] != b[q]]
    exigir(not v, "; ".join(v))


def reabrir(ap):
    ap.abrir()
    return ap.estado()


# ── a tela ──

LUGARES_DE_GIRAR = ["aba_Biblioteca", "aba_Buscar", "aba_Voce", "album_comprido", "artista", "playlist", "estatisticas", "configuracoes", "pc", "acoes_faixa", "pede_texto", "fila", "player_letra", "para_playlist"]


def girar_em_cada_tela(ap):
    ruins = []
    for l in LUGARES_DE_GIRAR:
        a = ap.falar({"o": "abrir", "lugar": l})
        if "pilha_java" in a:
            raise Ruim(f"{l}: {a['erro']}")
        for _ in range(2):
            b = ap.falar({"o": "girar"})
            if "pilha_java" in b:
                raise Ruim(f"{l}: {b['erro']}")
            v = [q for q in ("aba", "pilha", "tela", "player", "folhas") if a[q] != b[q]]
            if v:
                ruins.append(f"{l}: " + ", ".join(f"{q} {a[q]}→{b[q]}" for q in v))
                break
    exigir(not ruins, " | ".join(ruins))


def girar_tocando(ap):
    a = comecar(ap, player=True)
    b = ap.falar({"o": "girar"})
    igual(a, b, "fila", "pos", "player", "tocando")
    c = ap.falar({"o": "girar"})
    igual(a, c, "fila", "pos", "player", "tocando")
    exigir(c["ms"] > a["ms"], "o som parou ao girar")


def minimizar_e_voltar(ap):
    a = comecar(ap)
    ap.sh("input keyevent 3")
    time.sleep(3)
    b = ap.estado()
    exigir(b["tocando"], "parou de tocar ao ir para o fundo")
    ap.sh(f"am start -W -n {PACOTE}/app.audiophile.Principal")
    igual(a, ap.falar({"o": "estado"}, ate=30, pronto=True), "fila", "pos", "aba", "pilha")


def nao_manter_atividades(ap):
    ap.sh("settings put global always_finish_activities 1")
    try:
        ap.falar({"o": "abrir", "lugar": "album_comprido"})
        a = ap.estado()
        ap.sh("input keyevent 3")
        time.sleep(2)
        ap.sh(f"am start -W -n {PACOTE}/app.audiophile.Principal")
        igual(a, ap.falar({"o": "estado"}, ate=30, pronto=True), "aba", "pilha", "tela")
    finally:
        ap.sh("settings put global always_finish_activities 0")


def morto_no_fundo(ap):
    """O Android tira o app da memória; ao voltar, a tela, a fila e o segundo."""
    a = comecar(ap)
    ap.falar({"o": "ir", "ms": 20000})
    time.sleep(1)
    ap.falar({"o": "pausar"})
    ap.falar({"o": "abrir", "lugar": "album_comprido"})
    a = ap.estado()
    ap.sh("input keyevent 3")
    time.sleep(6)
    ap.sh(f"am kill {PACOTE}")
    time.sleep(1)
    if ap.sh(f"pidof {PACOTE}"):
        ap.como_app("kill -9 $(pidof app.audiophile.bancada)")
    esperar(lambda: not ap.sh(f"pidof {PACOTE}"), "o processo não morreu")
    b = reabrir(ap)
    igual(a, b, "fila", "pos", "embaralhado", "repetir")
    exigir(abs(a["ms"] - b["ms"]) < 6000, f"o segundo mudou: {a['ms']} → {b['ms']}")
    igual(a, b, "aba", "pilha", "tela")
    exigir(not b["quer"], "voltou tocando sozinho")


def morto_tocando(ap):
    comecar(ap)
    ap.falar({"o": "ir", "ms": 15000})
    time.sleep(12)
    a = ap.estado()
    ap.como_app("kill -9 $(pidof app.audiophile.bancada)")
    time.sleep(2)
    b = reabrir(ap)
    igual(a, b, "fila", "pos")
    exigir(abs(a["ms"] - b["ms"]) < 15000, f"perdeu o segundo: {a['ms']} → {b['ms']}")


def idioma_letra_e_tema_do_sistema(ap):
    comecar(ap, player=False)
    a = ap.falar({"o": "abrir", "lugar": "artista"})
    try:
        for c in ("settings put system font_scale 1.5", "cmd uimode night yes", "cmd uimode night no", "settings put system font_scale 1.0"):
            ap.sh(c)
            time.sleep(2)
            igual(a, ap.falar({"o": "estado"}, ate=20, pronto=True), "fila", "aba", "pilha")
        if ap.api >= 33:
            for x in ("ar", "ja", "pt-BR"):
                ap.sh(f"cmd locale set-app-locales {PACOTE} --locales {x}")
                time.sleep(2)
                ap.falar({"o": "estado"}, ate=20, pronto=True)
    finally:
        ap.sh("settings put system font_scale 1.0")


# ── permissões ──


def sem_permissao(ap):
    """Tirada nos Ajustes: o Android mata o app, e ele tem de abrir sem cair e pedir de novo."""
    p = "READ_MEDIA_AUDIO" if ap.api >= 33 else "READ_EXTERNAL_STORAGE"
    try:
        if ap.api >= 30:
            ap.sh(f"appops set {PACOTE} MANAGE_EXTERNAL_STORAGE default")
        ap.sh(f"pm revoke {PACOTE} android.permission.{p}")
        if ap.api < 33:
            ap.sh(f"pm revoke {PACOTE} android.permission.WRITE_EXTERNAL_STORAGE")
        time.sleep(1)
        ap.abrir(esperar=False)
        time.sleep(4)
        esperar(lambda: ap.sh(f"pidof {PACOTE}"), "o app caiu sem a permissão")
        e = ap.falar({"o": "estado"}, ate=30)
        exigir("pilha_java" not in e, str(e)[:200])
        exigir(not e["permissao"], "o app não percebeu que perdeu a permissão")
        n0 = e["faixas"]
    finally:
        ap.sh(f"pm grant {PACOTE} android.permission.{p}")
        if ap.api < 33:
            ap.sh(f"pm grant {PACOTE} android.permission.WRITE_EXTERNAL_STORAGE")
        if ap.api >= 30:
            ap.sh(f"appops set {PACOTE} MANAGE_EXTERNAL_STORAGE allow")
    ap.sh("input keyevent 4")
    b = reabrir(ap)
    esperar(lambda: ap.estado()["faixas"] >= 100, f"a coleção não voltou com a permissão (sem ela {n0}, agora {b['faixas']})", 40)


# ── por fora do app ──


def sessao(ap):
    s = ap.sh("dumpsys media_session")
    i = s.find(PACOTE + "/")
    return s[i:i + 3000] if i >= 0 else ""


def tecla(ap, c, n=1):
    ap.sh("; ".join([f"input keyevent {c}"] * n))


def botoes_da_notificacao(ap):
    a = comecar(ap)
    esperar(lambda: PACOTE in ap.sh("dumpsys notification --noredact | grep 'pkg=' "), "não há notificação tocando")
    tecla(ap, 127)
    esperar(lambda: not ap.estado()["quer"], "pausar não pausou")
    tecla(ap, 126)
    tocando(ap)
    tecla(ap, 87)
    b = esperar(lambda: (lambda e: e if e["pos"] == a["pos"] + 1 else None)(ap.estado()), "próxima não foi para a próxima")
    m = esperar(lambda: re.search(r"description=(.*)", sessao(ap)), "a sessão não diz a faixa")
    t1 = m.group(1)
    tecla(ap, 88)
    time.sleep(1)
    tecla(ap, 88)
    esperar(lambda: ap.estado()["pos"] <= a["pos"], "anterior não voltou")
    time.sleep(1)
    m = re.search(r"description=(.*)", sessao(ap))
    exigir(m and m.group(1) != t1, "a notificação ficou com a faixa anterior")
    certo = ap.estado()["titulo"]
    exigir(certo and m.group(1).startswith(certo), f"toca “{certo}” e a notificação diz “{m.group(1)[:80]}”")
    exigir(b["fila"] == a["fila"], "os botões mexeram na fila")


def fone_um_dois_tres(ap):
    a = comecar(ap)
    tecla(ap, 79)
    esperar(lambda: not ap.estado()["quer"], "um toque no fone não pausou")
    tecla(ap, 79)
    tocando(ap)
    time.sleep(1)
    tecla(ap, 79, 2)
    esperar(lambda: ap.estado()["pos"] == a["pos"] + 1, "dois toques não foram para a próxima")
    time.sleep(1)


def fone_tirado(ap):
    comecar(ap)
    r = ap.sh("su 0 am broadcast -a android.media.AUDIO_BECOMING_NOISY 2>&1 || am broadcast -a android.media.AUDIO_BECOMING_NOISY 2>&1")
    exigir("Broadcast completed" in r, f"não deu para fingir o fone tirado: {r[-200:]}")
    esperar(lambda: not ap.estado()["quer"], "tirar o fone não pausou")
    time.sleep(3)
    exigir(not ap.estado()["quer"], "voltou a tocar sozinho no alto-falante")


def chamada(ap):
    comecar(ap)
    ap.adb("emu", "gsm", "call", "5550100")
    try:
        esperar(lambda: not ap.estado()["tocando"], "a chamada não parou o som")
        time.sleep(2)
    finally:
        ap.adb("emu", "gsm", "cancel", "5550100")
    tocando(ap, 20)
    # pausado antes da chamada: não volta sozinho depois dela
    ap.falar({"o": "pausar"})
    ap.adb("emu", "gsm", "call", "5550100")
    time.sleep(3)
    ap.adb("emu", "gsm", "cancel", "5550100")
    time.sleep(4)
    exigir(not ap.estado()["quer"], "voltou a tocar sozinho depois da chamada")


def outro_app_no_som(ap):
    comecar(ap)
    ap.falar({"o": "foco", "como": "instante"})
    esperar(lambda: not ap.estado()["tocando"], "não deu lugar a outro app por um instante")
    ap.falar({"o": "foco", "como": "solta"})
    tocando(ap)
    ap.falar({"o": "foco", "como": "baixar"})
    time.sleep(1)
    exigir(ap.estado()["tocando"], "parou quando só devia abaixar")
    ap.falar({"o": "foco", "como": "solta"})
    ap.falar({"o": "foco", "como": "ganho"})
    esperar(lambda: not ap.estado()["quer"], "outro app tomou o som de vez e este seguiu querendo tocar")
    ap.falar({"o": "foco", "como": "solta"})
    time.sleep(3)
    exigir(not ap.estado()["quer"], "voltou a tocar sozinho depois de perder o som de vez")


def links(ap):
    """Endereço estranho, texto compartilhado e o par errado: nada disso derruba."""
    for c in (f'am start -a android.intent.action.SEND -t text/plain --es android.intent.extra.TEXT "https://exemplo.test/x" -n {PACOTE}/app.audiophile.Principal',
              f'am start -a android.intent.action.SEND -t text/plain -n {PACOTE}/app.audiophile.Principal',
              f'am start -a android.intent.action.VIEW -d "audiophile://parear?x=lixo" -n {PACOTE}/app.audiophile.Principal',
              f'am start -a android.intent.action.VIEW -d "audiophile://" -n {PACOTE}/app.audiophile.Principal'):
        ap.sh(c)
        time.sleep(1.5)
        exigir("pilha_java" not in ap.falar({"o": "olhar"}, ate=40), f"não respondeu depois de: {c[:80]}")
    ap.sh("input keyevent 4")


# ── recursos ──


def memoria_no_fim(ap):
    a = comecar(ap)
    for n in ("RUNNING_MODERATE", "RUNNING_LOW", "RUNNING_CRITICAL"):
        ap.sh(f"am send-trim-memory {PACOTE} {n}")
        time.sleep(0.5)
    ap.sh("input keyevent 3")
    time.sleep(2)
    for n in ("HIDDEN", "BACKGROUND", "COMPLETE"):
        ap.sh(f"am send-trim-memory {PACOTE} {n}")
        time.sleep(0.5)
    ap.sh(f"am start -W -n {PACOTE}/app.audiophile.Principal")
    b = ap.falar({"o": "estado"}, ate=30, pronto=True)
    igual(a, b, "fila", "tocando")
    exigir("pilha_java" not in ap.falar({"o": "olhar"}, ate=40), "a tela não voltou")


def disco_cheio(ap):
    """Sem espaço nenhum: tocar o que está no aparelho segue, nada cai, e o que se perdeu é dito."""
    comecar(ap)
    livre = int(ap.sh("df -k /data | tail -1").split()[3])
    ap.sh(f"fallocate -l {max(0, livre - 64) * 1024} /data/local/tmp/cheio; dd if=/dev/zero of=/data/local/tmp/cheio2 bs=4096 2>/dev/null; sync", 300)
    try:
        # o Android esvazia caches assim que o espaço acaba: enche de novo até não sobrar o que esvaziar
        for i in range(3, 9):
            resta = int(ap.sh("df -k /data | tail -1").split()[3])
            if resta < 40_000:
                break
            ap.sh(f"dd if=/dev/zero of=/data/local/tmp/cheio{i} bs=4096 2>/dev/null; sync", 300)
            # o Android 8 dá uma cota a cada programa: o que falta quem ocupa é o próprio app
            ap.como_app(f"dd if=/dev/zero of=files/cheio{i} bs=4096 2>/dev/null; sync", 300)
        exigir(resta < 40_000, f"não deu para encher o disco (restam {resta} KB)")
        r = ap.falar({"o": "caso", "caso": "fluxo:amar"}, ate=120)
        ap.disco = r
        exigir("panico" not in r and "travou" not in r, str(r)[:300])
        comecar(ap)
        exigir(ap.sh(f"pidof {PACOTE}"), "o app caiu com o disco cheio")
    finally:
        ap.sh("rm -f /data/local/tmp/cheio*; sync", 120)
        ap.como_app("rm -f files/cheio*; sync", 120)
    ap.sh("sleep 1")
    r = ap.falar({"o": "caso", "caso": "fluxo:amar"}, ate=120)
    exigir("falhou" not in r and "panico" not in r, f"com espaço de novo, não voltou ao normal: {r.get('falhou', r)}")


def musica_some(ap):
    """O arquivo que toca é apagado por outro programa: a fila segue."""
    a = comecar(ap)
    alvo = a["fila"][a["pos"] + 1]
    ap.sh(f'mv "{alvo}" /data/local/tmp/guardada')
    try:
        ap.falar({"o": "tocar", "quantas": 6, "inicio": a["pos"] + 1, "mais_de_ms": 40000})
        # o erro aparece antes de a seguinte começar: o que vale é onde ela chega
        esperar(lambda: ap.estado()["tocando"], "parou na faixa que sumiu", 15)
        e = ap.estado()
        exigir(e["fila"][e["pos"]] != alvo, "diz que toca o arquivo que não existe")
    finally:
        ap.sh(f'mv /data/local/tmp/guardada "{alvo}"')


PROVAS = [girar_em_cada_tela, girar_tocando, minimizar_e_voltar, nao_manter_atividades, morto_no_fundo, morto_tocando, idioma_letra_e_tema_do_sistema, sem_permissao,
          botoes_da_notificacao, fone_um_dois_tres, fone_tirado, chamada, outro_app_no_som, links, memoria_no_fim, disco_cheio, musica_some]


def provar(a, ap, provas, dir_, nome, antes=lambda: None):
    """Cada prova, com uma segunda chance: a que só passa na segunda não reprova, mas aparece no relatório."""
    import juiz
    res, t0 = [], time.time()
    for quem, f in provas:
        if a.filtro and a.filtro not in quem:
            continue
        t = time.time()
        r = {"prova": quem}
        for vez in range(2):
            try:
                antes()
                f()
                if "ruim" in r:
                    r["primeira"] = r.pop("ruim")
                break
            except (Ruim, RuntimeError, ConnectionError, KeyError, ValueError, IndexError) as x:
                r["ruim"] = str(x) if isinstance(x, Ruim) else f"{type(x).__name__}: {x}"
                r["vezes"] = vez + 1
                q = ap.queda()
                if PACOTE in q:
                    r["queda"] = q
                    ap.limpar_quedas()
                ap.registro(os.path.join(dir_, f"{quem}-{vez}"))
                ap.sh(f"am force-stop {PACOTE}")
                ap.abrir()
        q = ap.queda()
        if PACOTE in q:
            r["queda"] = q
            ap.limpar_quedas()
        r["s"] = round(time.time() - t, 1)
        res.append(r)
        print(f"  {'RUIM ' if 'ruim' in r or 'queda' in r else 'ok   '}{quem} {r['s']} s {'(só na 2ª vez: ' + r['primeira'][:120] + ') ' if 'primeira' in r else ''}{r.get('ruim', '')[:400]}")
        if "queda" in r:
            print("       " + " ⏎ ".join(x.split(": ", 1)[-1].strip() for x in r["queda"].splitlines()[:14])[:700])
        try:
            ap.estado()
        except ConnectionError:
            ap.abrir()
    ap.registro(dir_)
    # o registro da rodada: ação sem fim, falha muda, laço
    cond = juiz.condicao_de({}, {"aparelho": True, "rede": "cai"} if nome == "rede" else {"aparelho": True})
    falhas, lentas = juiz.julgar_rodada(os.path.join(dir_, "logs"), cond, juiz.referencia("celular"))
    for x in falhas:
        print(f"  RUIM registro ({cond}): {x['regra']}: {x['o_que'][:300]}")
    if lentas:
        print(f"  medida: a tela ficou parada {len(lentas)}× (depende do peso da máquina)")
    if falhas:
        res.append({"prova": "registro", "s": 0, "ruim": "; ".join(sorted({x["regra"] for x in falhas})), "falhas": falhas})
    ruins = [r for r in res if "ruim" in r or "queda" in r]
    print(f"{nome}, Android {ap.api}: {len(res)} provas em {time.time() - t0:.0f} s, {len(ruins)} ruins; {dir_}")
    with open(os.path.join(a.relatorios, f"bancada-celular-{nome}-{ap.api}-{datetime.datetime.now():%Y-%m-%d-%H%M%S}.json"), "w", encoding="utf8") as f:
        json.dump(res, f, ensure_ascii=False, indent=1)
    return 1 if ruins else 0


def sistema(a, ap):
    dir_ = os.path.join(a.saida, datetime.datetime.now().strftime("s%d%H%M%S"), ap.avd)
    os.makedirs(dir_)
    ap.dados()
    ap.limpar_quedas()
    ap.abrir()
    return provar(a, ap, [(f.__name__, (lambda f: lambda: f(ap))(f)) for f in PROVAS], dir_, "sistema")


# ── horas de uso ──


def inclinacao(v):
    """Quanto cresce por ciclo (mínimos quadrados)."""
    n = len(v)
    mx, my = (n - 1) / 2, sum(v) / n
    d = sum((i - mx) ** 2 for i in range(n))
    return sum((i - mx) * (y - my) for i, y in enumerate(v)) / d if d else 0


def horas(a, ap):
    """Repete o dia a dia e mede. Reprova pela tendência depois do aquecimento, nunca por um pico."""
    ap.dados()
    ap.limpar_quedas()
    ap.abrir()
    med, t0 = [], time.time()
    for i in range(a.ciclos):
        for l in ("aba_Inicio", "album_comprido", "artista", "aba_Biblioteca", "aba_Buscar", "aba_Voce", "acoes_faixa", "detalhes", "fila"):
            ap.falar({"o": "abrir", "lugar": l})
        comecar(ap, inicio=i % 5, player=True)
        ap.falar({"o": "girar"})
        ap.falar({"o": "girar"})
        tecla(ap, 87)
        ap.falar({"o": "voltar"})
        ap.sh("input keyevent 3")
        ap.sh(f"am start -W -n {PACOTE}/app.audiophile.Principal")
        ap.falar({"o": "estado"}, ate=30, pronto=True)
        med.append(ap.falar({"o": "medir"}))
        if i % 10 == 9:
            print(f"  {i + 1} ciclos, {time.time() - t0:.0f} s: {med[-1]}")
    quentes = med[max(5, len(med) // 4):]
    ruins = []
    # por ciclo: o que é ruído de coleta de lixo fica bem abaixo disto
    for k, teto in {"java_kb": 60, "nativo_kb": 80, "pss_kb": 250, "fios": 0.15, "arquivos": 0.3, "telas": 0.1}.items():
        v = [m[k] for m in quentes]
        x = inclinacao(v)
        print(f"  {k}: {v[0]} → {v[-1]}, {x:+.2f} por ciclo")
        if x > teto:
            ruins.append(k)
    if PACOTE in ap.queda():
        ruins.append("queda")
        print(ap.queda()[:1500])
    print(f"horas, Android {ap.api}: {len(med)} ciclos em {time.time() - t0:.0f} s; {'cresce: ' + ', '.join(ruins) if ruins else 'nada cresce'}")
    with open(os.path.join(a.relatorios, f"bancada-celular-horas-{ap.api}-{datetime.datetime.now():%Y-%m-%d-%H%M%S}.json"), "w", encoding="utf8") as f:
        json.dump(med, f)
    return 1 if ruins else 0
