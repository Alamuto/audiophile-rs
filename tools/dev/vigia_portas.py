"""Vigia as portas abertas enquanto os testes rodam (docs/TESTES.md, "Só loopback").

Programa de teste, exemplo ou bancada que escuta fora do loopback (0.0.0.0 ou ::) faz o firewall do Windows
perguntar a cada exe novo em `target/`. Este vigia lê o `netstat -ano` em volta e anota toda porta em todas as
interfaces cujo processo roda de dentro do `target/` deste repositório. Só no Windows (no resto, não faz nada).

    with Vigia() as v:
        ...rodar os testes...
    if v.achados: falhar

Também roda sozinho, para olhar uma vez: `python -X utf8 tools/dev/vigia_portas.py`.
"""

import os
import subprocess
import sys
import threading

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TARGET = os.path.normcase(os.path.abspath(os.environ.get("CARGO_TARGET_DIR") or os.path.join(RAIZ, "target"))) + os.sep
TODAS = ("0.0.0.0:", "[::]:")


def caminho_do_processo(pid):
    """O exe de um processo (sem abrir PowerShell: é rápido o bastante para rodar a cada leitura)."""
    if os.name != "nt":
        return None
    import ctypes
    from ctypes import wintypes

    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.OpenProcess.restype = wintypes.HANDLE
    h = k.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
    if not h:
        return None
    try:
        buf = ctypes.create_unicode_buffer(32768)
        n = wintypes.DWORD(len(buf))
        if k.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(n)):
            return buf.value
        return None
    finally:
        k.CloseHandle(h)


def ler():
    """[(protocolo, endereço local, pid)] das portas que escutam em todas as interfaces."""
    p = subprocess.run(["netstat", "-ano"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True,
                       encoding="utf8", errors="replace")
    v = []
    for linha in p.stdout.splitlines():
        c = linha.split()
        if len(c) < 4 or c[0] not in ("TCP", "UDP"):
            continue
        # TCP: proto local remoto estado pid; UDP: proto local remoto pid
        if c[0] == "TCP" and (len(c) < 5 or c[3] != "LISTENING"):
            continue
        if c[1].startswith(TODAS) and c[-1].isdigit():
            v.append((c[0], c[1], int(c[-1])))
    return v


def nossos(lidos, caminhos):
    """Só os de processos que rodam de dentro do `target/` deste repositório."""
    v = []
    for proto, end, pid in lidos:
        if pid not in caminhos:
            caminhos[pid] = caminho_do_processo(pid)
        exe = caminhos[pid]
        if exe and os.path.normcase(exe).startswith(TARGET):
            v.append((proto, end, os.path.basename(exe)))
    return v


class Vigia:
    def __init__(self, intervalo=0.25):
        self.intervalo = intervalo
        self.achados = set()
        self.leituras = 0
        self._parar = threading.Event()
        self._fio = None

    def _rodar(self):
        caminhos = {}
        while not self._parar.is_set():
            lidos = ler()
            self.leituras += 1
            # os PIDs voltam a ser usados: o cache vale só para o que está aberto agora
            vivos = {pid for _, _, pid in lidos}
            caminhos = {p: c for p, c in caminhos.items() if p in vivos}
            self.achados.update(nossos(lidos, caminhos))
            self._parar.wait(self.intervalo)

    def __enter__(self):
        if os.name == "nt":
            self._fio = threading.Thread(target=self._rodar, daemon=True)
            self._fio.start()
        return self

    def __exit__(self, *_):
        self._parar.set()
        if self._fio:
            self._fio.join()

    def relatorio(self):
        """Texto para o fim da rodada: vazio quando nada escutou fora do loopback."""
        if os.name != "nt":
            return ""
        if not self.achados:
            return f"portas: nada escutou fora do loopback ({self.leituras} leituras do netstat)"
        linhas = "\n".join(f"  {p} {e} ({exe})" for p, e, exe in sorted(self.achados))
        return ("FALHOU: programas de teste escutaram em todas as interfaces (o firewall do Windows pergunta);\n"
                f"use o loopback (docs/TESTES.md, \"Só loopback\"):\n{linhas}")


if __name__ == "__main__":
    achados = nossos(ler(), {})
    for p, e, exe in achados:
        print(f"{p} {e} ({exe})")
    print(f"{len(achados)} portas fora do loopback de programas em {TARGET}")
    sys.exit(bool(achados))
