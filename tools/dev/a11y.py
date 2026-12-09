"""Clicáveis sem nome (nem texto, nem content-desc, nem nos filhos)."""
import sys, xml.etree.ElementTree as ET
from ui import adb
import time
adb("shell","uiautomator","dump","/sdcard/ui.xml"); x=adb("exec-out","cat","/sdcard/ui.xml").decode("utf-8","replace")
r=ET.fromstring(x[x.index("<hierarchy"):])
def nome(n):
    if n.get("text") or n.get("content-desc"): return True
    return any(nome(c) for c in n)
for n in r.iter("node"):
    if (n.get("clickable")=="true" or n.get("long-clickable")=="true") and not nome(n):
        print(sys.argv[1] if len(sys.argv)>1 else "", n.get("class"), n.get("bounds"))
