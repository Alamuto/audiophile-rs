"""A bancada do celular no emulador (docs/BANCADA-CELULAR.md): o mesmo motor da JVM, dentro do pacote
`app.audiophile.bancada`, com o Android de verdade em volta.

  python tools/dev/bancada-emulador.py casos [--avd bancada_37] [--filtro ver:] [--semente 1]
  python tools/dev/bancada-emulador.py sistema          girar, matar, permissões, notificação, fone, chamada, memória, disco
  python tools/dev/bancada-emulador.py rede             o PC de verdade: cair, voltar, perder pacotes, sincronizar, parear
  python tools/dev/bancada-emulador.py som              tons conhecidos, decodificadores que mentem, taxas emendadas
  python tools/dev/bancada-emulador.py larguras         a letra da JVM contra a do aparelho, em 50 textos
  python tools/dev/bancada-emulador.py horas --ciclos 60   repete e mede memória, fios, arquivos e telas vivas

Só emuladores que ela mesma liga (os três de AVDS). Nunca um aparelho ligado por cabo.
"""
import argparse
import datetime
import importlib
import importlib.util
import json
import os
import re
import socket
import subprocess
import sys
import time

AQUI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, AQUI)
import juiz  # noqa: E402

_e = importlib.util.spec_from_file_location("bancada_celular", os.path.join(AQUI, "bancada-celular.py"))
bc = importlib.util.module_from_spec(_e)
_e.loader.exec_module(bc)

SDK = os.environ.get("ANDROID_SDK_ROOT") or os.path.join(os.environ.get("LOCALAPPDATA", ""), "Android", "Sdk")
ADB = os.path.join(SDK, "platform-tools", "adb" + (".exe" if os.name == "nt" else ""))
EMU = os.path.join(SDK, "emulator", "emulator" + (".exe" if os.name == "nt" else ""))
PACOTE = "app.audiophile.bancada"
APK = os.path.join(bc.REPO, "android/app/build/outputs/apk/bancada/app-bancada.apk")
# a porta diz qual é: nunca se fala com outro aparelho
AVDS = {"r11_teste": 5580, "bancada_26": 5582, "bancada_37": 5584}
MUSICA = "/storage/emulated/0/Music/Bancada"


class Aparelho:
    def __init__(self, avd):
        self.avd, self.porta = avd, AVDS[avd]
        self.serie = f"emulator-{self.porta}"
        self.canal = None
        self.liguei = None

    def adb(self, *a, prazo=60, **k):
        return subprocess.run([ADB, "-s", self.serie, *a], encoding="utf8", errors="replace", capture_output=True, timeout=prazo, **k)

    def sh(self, c, prazo=60):
        return self.adb("shell", c, prazo=prazo).stdout.replace("\r", "").strip()

    def como_app(self, c, prazo=60):
        return self.sh(f"run-as {PACOTE} sh -c '{c}'", prazo)

    # ── ligar ──

    def ligar(self, janela=False):
        if self.serie not in subprocess.run([ADB, "devices"], capture_output=True, text=True).stdout:
            a = [EMU, "-avd", self.avd, "-port", str(self.porta), "-no-snapshot-save", "-no-boot-anim", "-gpu", "swiftshader_indirect", "-netdelay", "none", "-netspeed", "full"]
            if not janela:
                a.append("-no-window")
            log = open(os.path.join(bc.SAIDA, f"emulador-{self.avd}.txt"), "w", encoding="utf8")
            self.liguei = subprocess.Popen(a, stdout=log, stderr=subprocess.STDOUT, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        t = time.time()
        while time.time() - t < 420:
            try:
                if self.sh("getprop sys.boot_completed", 10) == "1" and "package:" in self.sh("pm path android", 20):
                    break
            except subprocess.TimeoutExpired:
                pass
            if self.liguei and self.liguei.poll() is not None:
                raise SystemExit(f"o emulador {self.avd} não ligou: veja emulador-{self.avd}.txt")
            time.sleep(2)
        else:
            raise SystemExit(f"o emulador {self.avd} não acabou de ligar em 7 min")
        nome = self.adb("emu", "avd", "name").stdout.split()
        if not nome or nome[0] != self.avd:
            raise SystemExit(f"na porta {self.porta} está {nome[:1]}, e não {self.avd}")
        self.api = int(self.sh("getprop ro.build.version.sdk"))
        for c in ("settings put global hidden_api_policy 1", "settings put global hidden_api_policy_pre_p_apps 1", "settings put global hidden_api_policy_p_apps 1",
                  "settings put system screen_off_timeout 1800000", "svc power stayon true", "input keyevent 224", "wm dismiss-keyguard",
                  "settings put secure immersive_mode_confirmations confirmed", "settings put system accelerometer_rotation 0"):
            self.sh(c)
        return time.time() - t

    def desligar(self):
        if self.liguei:
            self.adb("emu", "kill")
            try:
                self.liguei.wait(30)
            except subprocess.TimeoutExpired:
                self.liguei.kill()

    # ── o app ──

    def instalar(self):
        self.adb("uninstall", PACOTE)
        r = self.adb("install", "-r", "-g", "-t", APK, prazo=240)
        if "Success" not in r.stdout:
            raise SystemExit(f"não instalou: {r.stdout[-400:]} {r.stderr[-400:]}")

    def dados(self, perfil="aparelho", prefs=None):
        """Põe o perfil pronto (o banco, a chave, a música) e as preferências, com o app parado."""
        self.sh(f"am force-stop {PACOTE}")
        tar = os.path.join(bc.SAIDA, f"perfil-{perfil}.tar")
        marca = f"{perfil}-{int(os.path.getmtime(tar))}"
        if self.sh(f"cat {MUSICA}/marca 2>/dev/null") != marca:
            self.sh(f"rm -rf {MUSICA} /sdcard/Music/Audiophile; mkdir -p {MUSICA}")
            self.adb("push", tar, "/data/local/tmp/perfil.tar", prazo=300)
            # o tar do Android 8 não sabe tirar a primeira pasta
            self.sh(f"cd {MUSICA} && tar xf /data/local/tmp/perfil.tar musica 2>/dev/null; mv musica/* . && rmdir musica", 300)
            n = self.sh(f"find {MUSICA} -name '*.flac' | wc -l", 120)
            if int(n or 0) < 50:
                raise SystemExit(f"a música não chegou ao aparelho: {n} arquivos")
            self.sh("mkdir -p /data/local/tmp/files; cd /data/local/tmp && rm -rf files && tar xf perfil.tar files; chmod -R 777 files; rm perfil.tar", 120)
            self.sh(f"echo {marca} > {MUSICA}/marca")
        self.sh(f"rm -rf {MUSICA}/Audiophile")  # o que o PC mandou numa rodada anterior
        self.como_app("rm -rf files shared_prefs; mkdir -p shared_prefs; cp -r /data/local/tmp/files files", 120)
        p = {"idioma": "pt-BR", "boas_vindas_vistas": True, "letras_online": False, "atualizar_ao_abrir": False, "guia_lembrete_visto": True, "pastas": MUSICA, **(prefs or {})}
        x = "<?xml version=\"1.0\" encoding=\"utf-8\"?><map>" + "".join(
            f"<boolean name=\"{k}\" value=\"{str(v).lower()}\" />" if isinstance(v, bool) else f"<int name=\"{k}\" value=\"{v}\" />" if isinstance(v, int) else f"<string name=\"{k}\">{v}</string>"
            for k, v in p.items()) + "</map>"
        self.escrever("shared_prefs/configuracoes.xml", x)
        if self.api >= 30:
            self.sh(f"appops set {PACOTE} MANAGE_EXTERNAL_STORAGE allow")

    def escrever(self, onde, texto):
        self.como_app(f"mkdir -p {os.path.dirname(onde)}")
        subprocess.run([ADB, "-s", self.serie, "shell", f"run-as {PACOTE} sh -c 'cat > {onde}'"], input=texto.encode(), timeout=30)

    def abrir(self, esperar=True):
        self.soltar()
        t = time.time()
        try:
            self.sh(f"am start -W -n {PACOTE}/app.audiophile.Principal", 20)
        except subprocess.TimeoutExpired:
            pass  # o -W do Android 8 às vezes não volta; quem diz se o app abriu é o canal, logo abaixo
        if esperar:
            self.falar({"o": "estado"}, ate=60, pronto=True)
        return time.time() - t

    def soltar(self):
        if self.canal:
            self.canal[0].close()
            self.canal = None

    def fechar_do_sistema(self):
        """O voltar de verdade, só quando a janela da frente não é do app."""
        foco = self.sh("dumpsys window | grep mCurrentFocus")
        if "null" not in foco and PACOTE not in foco:
            self.sh("input keyevent 4")

    def falar(self, j, ate=120, pronto=False):
        """Uma linha vai, uma volta. Com `pronto`, insiste até o app estar com a coleção na tela."""
        t = time.time()
        while True:
            try:
                if not self.canal:
                    porta = self.adb("forward", "tcp:0", "localabstract:audiophile-bancada").stdout.strip()
                    s = socket.create_connection(("127.0.0.1", int(porta)), 10)
                    self.canal = (s, s.makefile("r", encoding="utf8"))
                s, f = self.canal
                s.settimeout(ate)
                s.sendall((json.dumps(j) + "\n").encode())
                l = f.readline()
                if not l:
                    raise ConnectionError("o app fechou o canal")
                r = json.loads(l)
                while "pede" in r:
                    self.fechar_do_sistema()
                    r = json.loads(f.readline())
            except (OSError, ValueError) as x:
                self.soltar()
                if not pronto:
                    raise ConnectionError(str(x)) from x
            else:
                # um pedido que o canal não soube cumprir é erro da prova, nunca silêncio
                if "pilha_java" in r and j["o"] != "caso":
                    raise RuntimeError(f"{j['o']}: {r['erro']}")
                if not pronto or r.get("pronto"):
                    return r
            if time.time() - t > ate:
                raise ConnectionError(f"o app não ficou pronto em {ate} s: {self.queda()[:600]}")
            time.sleep(0.3)

    def estado(self):
        return self.falar({"o": "estado"})

    def queda(self):
        return self.adb("logcat", "-d", "-b", "crash", "-v", "brief").stdout[-4000:]

    def limpar_quedas(self):
        self.adb("logcat", "-c", "-b", "crash")

    def registro(self, dir_):
        """O registro do app, para o juiz."""
        try:
            self.falar({"o": "gravar"}, ate=20)
        except ConnectionError:
            pass
        os.makedirs(os.path.join(dir_, "logs"), exist_ok=True)
        for n in ("trilha.1.txt", "trilha.txt"):
            r = subprocess.run([ADB, "-s", self.serie, "exec-out", "run-as", PACOTE, "cat", f"files/logs/{n}"], capture_output=True, timeout=60).stdout
            if r and b"No such file" not in r[:200]:
                with open(os.path.join(dir_, "logs", n), "wb") as f:
                    f.write(r)

    def fotos(self, dir_):
        for n in self.como_app("ls files/bancada 2>/dev/null").split():
            if n.endswith(".png"):
                with open(os.path.join(dir_, n), "wb") as f:
                    f.write(subprocess.run([ADB, "-s", self.serie, "exec-out", "run-as", PACOTE, "cat", f"files/bancada/{n}"], capture_output=True, timeout=60).stdout)


def perfil_do_aparelho():
    """O perfil com os caminhos do Android, num .tar (o gerador roda no Docker)."""
    tar = os.path.join(bc.SAIDA, "perfil-aparelho.tar")
    marca = bc.digestao(["crates/mobile-ffi/examples", "crates/core-store/src"])
    if os.path.exists(tar) and os.path.exists(tar + ".de") and open(tar + ".de").read() == marca:
        return
    r = bc.bash("dados-aparelho", "600", stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    if r.returncode or not os.path.exists(tar):
        raise SystemExit(r.stdout[-3000:])
    with open(tar + ".de", "w") as f:
        f.write(marca)


def preparar():
    os.makedirs(bc.SAIDA, exist_ok=True)
    nucleo = bc.digestao(["crates", "Cargo.lock", "vendor"])
    m = os.path.join(bc.SAIDA, "nucleo-aparelho.de")
    if not (os.path.exists(m) and open(m).read() == nucleo):
        r = bc.bash("nucleo-aparelho", stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        if r.returncode:
            raise SystemExit(r.stdout[-4000:])
        with open(m, "w") as f:
            f.write(nucleo)
    marca = bc.digestao(["android/app/src", "android/app/build.gradle.kts"]) + nucleo
    m = APK + ".de"
    if not (os.path.exists(APK) and os.path.exists(m) and open(m).read() == marca):
        r = bc.bash("apk", stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        if r.returncode:
            raise SystemExit(r.stdout[-4000:])
        with open(m, "w") as f:
            f.write(marca)
    perfil_do_aparelho()


def rodar_casos(ap, casos, dir_, ref):
    """Os casos no app aberto; o que cai ou trava é contado e o app reabre para o resto."""
    res = []
    ap.limpar_quedas()
    ap.abrir()
    for c in casos:
        try:
            # o caso anterior pode ter acabado fora do app
            if not ap.falar({"o": "estado"}, ate=60)["pronto"]:
                ap.sh("input keyevent 4")
                ap.abrir()
            r = ap.falar({"o": "caso", "caso": c}, ate=240)
            if "pilha_java" in r:
                r = {"caso": c, "ms": 0, "falhou": r["erro"], "pilha": r["pilha_java"]}
        except ConnectionError as x:
            q = ap.queda()
            r = {"caso": c, "ms": 0, "panico" if PACOTE in q else "travou": f"o app caiu: {x}", "pilha": q}
            ap.limpar_quedas()
            ap.sh(f"am force-stop {PACOTE}")
            ap.abrir()
        res.append(r)
        if len(res) % 20 == 0:
            print(f"  {len(res)} de {len(casos)}")
    ap.registro(dir_)
    ap.fotos(dir_)
    juiz.julgar_processo(os.path.join(dir_, "logs"), res, {"faixas": 600}, {"aparelho": True}, ref)
    for l in res:
        l["cenario"] = f"android{ap.api}"
        if l["caso"] == "fluxo:fila_sorteada" and "registro" in l:
            l["registro"]["falhas"] = [x for x in l["registro"].get("falhas", []) if x["regra"] != "laco"]
        l["pasta"] = os.path.relpath(dir_, bc.SAIDA).replace("\\", "/")
    return res


def casos(a, ap):
    c = {"nome": "comum", "perfil": "aparelho"}
    v = [x for x in bc.casos_de(c, a.modo_casos, a.semente) if a.filtro in x]
    if a.max:
        v = v[:: max(1, len(v) // a.max)]
    if "girar_no_player" not in " ".join(v) and a.filtro in "fluxo:girar_no_player":
        v.append("fluxo:girar_no_player")
    dir_ = os.path.join(bc.SAIDA, datetime.datetime.now().strftime("e%d%H%M%S"), ap.avd)
    os.makedirs(dir_)
    ref = juiz.referencia("celular") or {"erros": {}, "repete": {}}
    t = time.time()
    ap.dados()
    res = rodar_casos(ap, v, dir_, ref)
    return bc.resumir(res, [], time.time() - t, f"emulador-{ap.api}")


TEXTOS = ["Início", "Sua biblioteca", "Lontra Azul", "Ágata Ñandú e os Çabiás", "Paralelepipedonanicomicroscopicossilicovulcanico", "青いカワウソと雲を数える会", "قطة زرقاء تعد النجوم",
          "חתול כחול סופר עננים", "🦦🎧 Emoji 🎶🔥", "X", "…", "Синяя выдра считает облака", "파란 수달 밴드", "นากสีฟ้านับเมฆ", "Sinal & Ruído / Lado \"B\" <3 100%", "e\u0301cole de\u0301compose\u0301e", "Zé"]
TEXTOS += [f"{t} {n}" for n, t in enumerate(TEXTOS)] + ["0123456789", "-3:21", "FLAC 24/192", "1.234 faixas", "AVAW To Ty", "fi fl ffi", "Ligação", "Œuvre", "ẞtraße", "ǅ ǆ", "a b", "  ", "—–-", "“aspas”", "½ ⅓", "№ 5"]


def larguras(a, ap):
    """Risco do 1º dia: a JVM mede o texto igual ao aparelho?"""
    ap.dados()
    ap.abrir()
    la = ap.falar({"o": "larguras", "textos": TEXTOS})["larguras"]
    lj = bc.larguras(TEXTOS)
    dif = [(t, x, y) for t, x, y in zip(TEXTOS, la, lj) if abs(x - y) > 1]
    print(f"larguras: {len(TEXTOS)} textos, {len(dif)} diferem em mais de 1 px (Android {ap.api})")
    for t, x, y in dif:
        print(f"  “{t}”: aparelho {x}, JVM {y}")
    return 1 if dif else 0


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("modo", choices=["casos", "sistema", "rede", "som", "larguras", "horas"])
    ap.add_argument("--avd", default="bancada_37", choices=list(AVDS))
    ap.add_argument("--filtro", default="")
    ap.add_argument("--semente", default="1")
    ap.add_argument("--max", type=int, default=0)
    ap.add_argument("--ciclos", type=int, default=60)
    ap.add_argument("--vezes", type=int, default=5, help="rodadas de `som --filtro velocidade`")
    ap.add_argument("--ms", type=int, default=2500, help="janela de cada medida de `som --filtro velocidade`")
    ap.add_argument("--modo-casos", default="completo")
    ap.add_argument("--janela", action="store_true")
    ap.add_argument("--fica", action="store_true", help="não desliga o emulador no fim")
    a = ap.parse_args()
    a.saida, a.relatorios = bc.SAIDA, bc.RELATORIOS
    preparar()
    x = Aparelho(a.avd)
    try:
        print(f"  {a.avd}: ligado em {x.ligar(a.janela):.0f} s, Android {x.api}")
        x.instalar()
        if a.modo in ("sistema", "horas"):
            import bancada_sistema
            return getattr(bancada_sistema, a.modo)(a, x)
        a.bc, a.musica = bc, MUSICA
        if a.modo in ("rede", "som"):
            m = importlib.import_module(f"bancada_{a.modo}")
            return getattr(m, a.modo)(a, x)
        return {"casos": casos, "larguras": larguras}[a.modo](a, x)
    finally:
        if not a.fica:
            x.desligar()


if __name__ == "__main__":
    for s in (sys.stdout, sys.stderr):
        s.reconfigure(encoding="utf8", line_buffering=True)
    raise SystemExit(main())
