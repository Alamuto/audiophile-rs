"""Copia ícones Lucide do gpui-kit-assets para o ui-desktop e lista no ICONES de assets.rs.
Uso: python icones.py nome1 nome2 ..."""
import os
import shutil
import sys

RAIZ = r"C:\Users\Alamuto\Documents\projeto audiofilo\audiophile-rs"
FONTE = os.path.expanduser(r"~\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\gpui-kit-assets-0.12.0\assets\icons")
DEST = os.path.join(RAIZ, r"crates\ui-desktop\assets\icons")
ASSETS = os.path.join(RAIZ, r"crates\ui-desktop\src\assets.rs")

s = open(ASSETS, encoding="utf-8", newline="").read()
nl = "\r\n" if "\r\n" in s else "\n"
fim = s.index("];", s.index("ICONES"))
novos = []
for n in sys.argv[1:]:
    chave = f'"icons/{n}.svg"'
    if chave in s:
        print("já tem", n)
        continue
    if not os.path.exists(os.path.join(FONTE, n + ".svg")):
        print("NAO EXISTE", n)
        continue
    shutil.copyfile(os.path.join(FONTE, n + ".svg"), os.path.join(DEST, n + ".svg"))
    novos.append(f'    ({chave}, include_bytes!("../assets/icons/{n}.svg")),{nl}')
    print("novo", n)
s = s[:fim] + "".join(novos) + s[fim:]
open(ASSETS, "w", encoding="utf-8", newline="").write(s)
