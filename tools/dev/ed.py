"""Edições exatas em arquivos, respeitando CRLF/LF do arquivo. Uso: from ed import ed; ed(p, [(a, b), ...])."""


def ed(p, pares, todas=False):
    s = open(p, encoding="utf-8", newline="").read()
    crlf = "\r\n" in s
    for a, b in pares:
        if crlf:
            a = a.replace("\r\n", "\n").replace("\n", "\r\n")
            b = b.replace("\r\n", "\n").replace("\n", "\r\n")
        n = s.count(a)
        assert n >= 1, (p, a[:80])
        assert todas or n == 1, (p, "mais de uma vez", a[:80])
        s = s.replace(a, b)
    open(p, "w", encoding="utf-8", newline="").write(s)
