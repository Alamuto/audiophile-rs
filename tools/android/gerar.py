"""Gera o lado Kotlin do design system a partir das fontes únicas (R6.1).

    python tools/android/gerar.py

- design/tokens.toml            -> android/app/src/main/java/app/audiophile/tema/Tokens.kt
- crates/ui-desktop/assets/icons (Lucide, ISC) -> .../tema/Icones.kt (ImageVector, só os usados)
- crates/ui-desktop/assets/fonts (Figtree, OFL)  -> android/app/src/main/res/font/

Ninguém edita os .kt gerados à mão; `--conferir` falha se estiverem desatualizados (para o CI).
"""

import re
import shutil
import sys
import tomllib
import xml.etree.ElementTree as ET
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[2]
TEMA = RAIZ / "android/app/src/main/java/app/audiophile/tema"
FONTES = RAIZ / "android/app/src/main/res/font"
ICONES = RAIZ / "crates/ui-desktop/assets/icons"

# Os ícones que o app usa (o mesmo conjunto Lucide do desktop). Os de `CHEIOS` são preenchidos.
USADOS = [
    "graduation-cap", "list-checks", "bug", "lightbulb", "message-square-heart", "star", "house", "languages", "search", "library", "pin-off", "circle-user-round", "copy", "megaphone", "play", "pause", "skip-back", "skip-forward", "shuffle", "repeat",
    "repeat-1", "heart", "heart-fill", "ellipsis", "chevron-down", "chevron-right", "chevron-left",
    "arrow-left", "x", "list-music", "disc-3", "user-round", "users", "music", "settings", "clock",
    "history", "sparkles", "folder-open", "refresh-cw", "monitor", "smartphone", "laptop",
    "audio-waveform", "audio-lines", "list-plus", "list-end", "list-start", "download", "send",
    "tags", "layout-grid", "list", "arrow-up-down", "star-fill", "flame", "radio", "mic-vocal",
    "headphones", "wifi-off", "speaker", "volume-2", "check", "plus", "trash-2", "text-quote",
    "share-2", "external-link", "eye",
    # R7.4+
    "pin", "chevron-up", "compass", "bookmark", "bookmark-check",
    # R6.2+: player cheio, ações, PC, configurações
    "grip-vertical", "info", "pencil", "moon", "palette", "bell", "qr-code", "link", "chart-bar",
    "calendar", "folder-plus", "eye-off", "file-music", "sun", "circle-alert", "volume-x", "zap", "upload",
    "sliders-horizontal", "timer", "clipboard-paste", "folder-x", "wifi", "plug", "circle-check",
    "loader-circle", "lock", "rotate-ccw",
    # R7.8: tocando agora e mini-player
    "circle-plus",
    # R11: a coleção do PC
    "cloud", "cloud-off", "circle-arrow-down", "gauge", "hard-drive", "activity", "globe",
]
CHEIOS = {"play", "pause", "skip-back", "skip-forward", "heart-fill", "star-fill"}


def cor(h: str) -> str:
    h = h.lstrip("#")
    if len(h) == 6:
        h += "FF"
    rgb, a = h[:6], h[6:]
    return f"Color(0x{(a + rgb).upper()})"


def _linear(v: float) -> float:
    return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4


def _gama(v: float) -> float:
    v = min(max(v, 0.0), 1.0)
    return 12.92 * v if v <= 0.0031308 else 1.055 * v ** (1 / 2.4) - 0.055


def _rgb(h: str) -> list[float]:
    h = h.lstrip("#")
    return [int(h[i : i + 2], 16) / 255 for i in (0, 2, 4)]


def contraste(a: str, b: str) -> float:
    x, y = (sum(k * _linear(v) for k, v in zip((0.2126, 0.7152, 0.0722), _rgb(c))) for c in (a, b))
    return (max(x, y) + 0.05) / (min(x, y) + 0.05)


def legivel(c: str, fundo: str, minimo: float) -> str:
    """O mesmo tom, mais claro ou mais escuro até se ler sobre `fundo` (o `legivel` do PC, cor.rs)."""
    r, g, b = map(_linear, _rgb(c))
    l = (0.41222146 * r + 0.53633255 * g + 0.051445995 * b) ** (1 / 3)
    m = (0.2119035 * r + 0.6806995 * g + 0.10739696 * b) ** (1 / 3)
    s = (0.08830246 * r + 0.28171885 * g + 0.6299787 * b) ** (1 / 3)
    luz = 0.21045426 * l + 0.7936178 * m - 0.004072047 * s
    a = 1.9779985 * l - 2.4285922 * m + 0.4505937 * s
    z = 0.025904037 * l + 0.78277177 * m - 0.80867577 * s
    passo = 0.01 if contraste(fundo, "#000000") < 4.6 else -0.01
    while contraste(c, fundo) < minimo and 0 < luz < 1:
        luz += passo
        l, m, s = ((luz + k * a + j * z) ** 3 for k, j in ((0.39633778, 0.21580376), (-0.105561346, -0.06385417), (-0.08948418, -1.2914855)))
        tom = (4.0767417 * l - 3.3077116 * m + 0.23096994 * s, -1.268438 * l + 2.6097574 * m - 0.34131938 * s, -0.0041960863 * l - 0.7034186 * m + 1.7076147 * s)
        c = "#" + "".join(f"{round(_gama(v) * 255):02X}" for v in tom)
    return c


def legiveis(tema: dict) -> dict:
    """Os textos secundários com contraste sobre todas as superfícies, com os mesmos mínimos do PC (acesso_ui.rs)."""
    tema = dict(tema)
    for papel, minimo in (("text-muted", 6.2), ("text-faint", 5.4)):
        for f in ("bg", "surface", "surface-raised", "surface-overlay"):
            tema[papel] = legivel(tema[papel], tema[f], minimo)
    return tema


def camelo(s: str) -> str:
    p = re.split(r"[-_ ]", s)
    return p[0] + "".join(x[:1].upper() + x[1:] for x in p[1:])


def pascal(s: str) -> str:
    c = camelo(s)
    return c[:1].upper() + c[1:]


def tokens() -> str:
    t = tomllib.loads((RAIZ / "design/tokens.toml").read_text("utf-8"))
    o = [
        "// GERADO por tools/android/gerar.py a partir de design/tokens.toml. Não edite à mão.",
        "package app.audiophile.tema",
        "",
        "import androidx.compose.animation.core.CubicBezierEasing",
        "import androidx.compose.animation.core.SpringSpec",
        "import androidx.compose.animation.core.spring",
        "import androidx.compose.ui.graphics.Color",
        "import androidx.compose.ui.unit.dp",
        "import androidx.compose.ui.unit.sp",
        "import kotlin.math.PI",
        "",
        "/** Os papéis de cor de um tema. */",
        "data class Cores(",
    ]
    papeis = list(t["theme"]["dark"].keys())
    o += [f"    val {camelo(p)}: Color," for p in papeis]
    o += [
        ") {",
        "    /**",
        "     * O fundo do que se toca dentro de um cartão (pílula, interruptor desligado, trilho de progresso). No tema claro",
        "     * o `surfaceOverlay` é branco como o cartão, e essas peças sumiam.",
        "     */",
        "    val peca: Color get() = if (surfaceOverlay == surfaceRaised) androidx.compose.ui.graphics.lerp(surfaceRaised, outline, 0.75f) else surfaceOverlay",
        "}",
        "",
        "object Tokens {",
    ]
    for nome, tema in t["theme"].items():
        tema = legiveis(tema)
        args = ", ".join(f"{camelo(p)} = {cor(tema[p])}" for p in papeis)
        o.append(f"    val tema{pascal(nome)} = Cores({args})")
    o.append("")
    for k, v in t["tone"].items():
        if v.startswith("#"):
            o.append(f"    val tom{pascal(k)} = {cor(v)}")
    a = t["accent"]
    o += [
        f"    val acentoPadrao = {cor(a['default'])}",
        f"    const val acentoDaCapa = {str(a['from-cover']).lower()}",
        f"    const val contrasteTexto = {a['min-contrast-text']}f",
        f"    const val contrasteUi = {a['min-contrast-ui']}f",
        f"    const val cromaMinima = {a['min-chroma']}f",
        "",
    ]
    for k, v in t["space"].items():
        o.append(f"    val {k} = {v}.dp")
    for k, v in t["radius"].items():
        o.append(f"    val raio{pascal(k)} = {min(v, 1000)}.dp")
    for k, v in t["stroke"].items():
        o.append(f"    val traco{pascal(k)} = {v}.dp")
    o.append(f"    val alvoMin = {t['target']['mobile-min']}.dp")
    o.append("")
    o.append("    // tipografia: tamanho sp do celular, altura de linha proporcional, peso, tracking em em")
    for k, (px, lh, peso, tr, sp) in ((k, v) for k, v in t["type"].items() if isinstance(v, list) and len(v) == 5):
        alt = round(lh * sp / px, 1)
        o.append(f"    val tipo{pascal(k)} = Degrau({sp}.sp, {alt}.sp, {peso}, {tr}f)")
    o.append("")
    for k, v in t["duration"].items():
        o.append(f"    const val ms{pascal(k)} = {v}")
    for k, (a1, b1, c1, d1) in t["curve"].items():
        o.append(f"    val curva{pascal(k)} = CubicBezierEasing({a1}f, {b1}f, {c1}f, {d1}f)")
    o.append("")
    o.append("    /** Mola do design system: (resposta s, fração) → rigidez (2π/resp)², massa 1. */")
    o.append("    /**")
    o.append('     * R7.11: "Menos movimento" (Configurações) ou animações desligadas no sistema: as molas de espaço')
    o.append("     * chegam quase na hora e sem quicar (a cor do acento continua suave, como no PC).")
    o.append("     */")
    o.append("    @Volatile var reduzido = false")
    o.append("")
    o.append("    private fun <V> mola(resposta: Float, fracao: Float): SpringSpec<V> {")
    o.append("        if (reduzido) return spring(dampingRatio = 1f, stiffness = 20_000f)")
    o.append("        val w = 2f * PI.toFloat() / resposta")
    o.append("        return spring(dampingRatio = fracao, stiffness = w * w)")
    o.append("    }")
    for k, (r, f) in t["spring"].items():
        o.append(f"    fun <V> {camelo(k)}(): SpringSpec<V> = mola({r}f, {f}f)")
    o.append("")
    for k, v in t["haptic"].items():
        o.append(f'    const val tato{pascal(k)} = "{v}"')
    m = t["material"]
    o.append(f"    const val capaFundoDesfoque = {m['cover-backdrop-blur']}")
    o.append(f"    const val capaFundoEscurecer = {m['cover-backdrop-dim']}f")
    o.append("}")
    o.append("")
    o.append("/** Um degrau da escala tipográfica. */")
    o.append("data class Degrau(")
    o.append("    val tamanho: androidx.compose.ui.unit.TextUnit,")
    o.append("    val altura: androidx.compose.ui.unit.TextUnit,")
    o.append("    val peso: Int,")
    o.append("    val tracking: Float,")
    o.append(")")
    return "\n".join(o) + "\n"


def num(s) -> float:
    return float(s or 0)


def d_de(el) -> str:
    tag = el.tag.split("}")[-1]
    g = el.attrib.get
    if tag == "path":
        return g("d")
    if tag in ("circle", "ellipse"):
        cx, cy = num(g("cx")), num(g("cy"))
        rx = num(g("r") or g("rx"))
        ry = num(g("r") or g("ry"))
        return f"M{cx - rx} {cy}a{rx} {ry} 0 1 0 {2 * rx} 0a{rx} {ry} 0 1 0 {-2 * rx} 0z"
    if tag == "line":
        return f"M{g('x1')} {g('y1')}L{g('x2')} {g('y2')}"
    if tag in ("polyline", "polygon"):
        p = g("points").split()
        d = "M" + p[0] + "".join("L" + q for q in p[1:])
        return d + ("z" if tag == "polygon" else "")
    if tag == "rect":
        x, y, w, h = num(g("x")), num(g("y")), num(g("width")), num(g("height"))
        rx = num(g("rx") or g("ry"))
        ry = num(g("ry") or g("rx"))
        if not rx:
            return f"M{x} {y}h{w}v{h}h{-w}z"
        return (
            f"M{x + rx} {y}h{w - 2 * rx}a{rx} {ry} 0 0 1 {rx} {ry}v{h - 2 * ry}"
            f"a{rx} {ry} 0 0 1 {-rx} {ry}h{-(w - 2 * rx)}a{rx} {ry} 0 0 1 {-rx} {-ry}"
            f"v{-(h - 2 * ry)}a{rx} {ry} 0 0 1 {rx} {-ry}z"
        )
    raise ValueError(tag)


def icones() -> str:
    o = [
        "// GERADO por tools/android/gerar.py a partir dos ícones Lucide (ISC) do desktop. Não edite à mão.",
        "package app.audiophile.tema",
        "",
        "import androidx.compose.ui.graphics.Color",
        "import androidx.compose.ui.graphics.SolidColor",
        "import androidx.compose.ui.graphics.StrokeCap",
        "import androidx.compose.ui.graphics.StrokeJoin",
        "import androidx.compose.ui.graphics.vector.ImageVector",
        "import androidx.compose.ui.graphics.vector.addPathNodes",
        "import androidx.compose.ui.unit.dp",
        "",
        "/** O que aponta para trás ou para a frente vira de lado em árabe, hebraico, persa e urdu, como o resto da tela. */",
        'private val VIRAM = setOf("arrow-left", "chevron-left", "chevron-right", "send")',
        "",
        "private fun icone(nome: String, cheio: Boolean, vararg d: String): ImageVector {",
        "    val b = ImageVector.Builder(nome, 24.dp, 24.dp, 24f, 24f, autoMirror = nome in VIRAM)",
        "    for (p in d) {",
        "        b.addPath(",
        "            pathData = addPathNodes(p),",
        "            fill = if (cheio) SolidColor(Color.Black) else null,",
        "            stroke = SolidColor(Color.Black),",
        "            strokeLineWidth = 2f,",
        "            strokeLineCap = StrokeCap.Round,",
        "            strokeLineJoin = StrokeJoin.Round,",
        "        )",
        "    }",
        "    return b.build()",
        "}",
        "",
        "object Icones {",
    ]
    for nome in sorted(set(USADOS)):
        raiz = ET.parse(ICONES / f"{nome}.svg").getroot()
        ds = [d_de(e) for e in raiz]
        cheio = nome in CHEIOS or raiz.attrib.get("fill") == "currentColor"
        args = ", ".join(f'"{d}"' for d in ds)
        o.append(f'    val {camelo(nome)} by lazy {{ icone("{nome}", {str(cheio).lower()}, {args}) }}')
    o.append("}")
    return "\n".join(o) + "\n"


# Drawables do sistema (atalhos do ícone, notificação, widget): Lucide em XML de vetor do Android.
RES = RAIZ / "android/app/src/main/res/drawable"
DRAWABLES = {
    # nome: (ícone, fundo redondo no acento?, cor do traço)
    # sobre o âmbar, o traço escuro é o que contrasta (o branco fica abaixo de 2:1)
    "atalho_embaralhar": ("shuffle", True, "#17151A"),
    "atalho_amadas": ("heart-fill", True, "#17151A"),
    "atalho_pedir": ("download", True, "#17151A"),
    # media3_notification_small_icon: o "a" do Monograma, feito à mão (não é um ícone Lucide)
    "w_tocar": ("play", False, "#17151A"),
    "w_pausar": ("pause", False, "#17151A"),
    "w_proxima": ("skip-forward", False, "#FFFFFF"),
    "w_anterior": ("skip-back", False, "#FFFFFF"),
    "w_disco": ("disc-3", False, "#A3A8B3"),
}


def drawable(icone: str, redondo: bool, cor: str) -> str:
    raiz = ET.parse(ICONES / f"{icone}.svg").getroot()
    cheio = icone in CHEIOS or raiz.attrib.get("fill") == "currentColor"
    # o acento padrão dos tokens (fora do app não há capa tocando)
    acento = tomllib.loads((RAIZ / "design/tokens.toml").read_text("utf-8"))["accent"]["default"]
    o = [
        '<?xml version="1.0" encoding="utf-8"?>',
        f"<!-- GERADO por tools/android/gerar.py (Lucide {icone}, ISC). Não edite à mão. -->",
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"',
        '    android:width="24dp" android:height="24dp" android:viewportWidth="24" android:viewportHeight="24">',
    ]
    if redondo:
        o.append(f'    <path android:fillColor="{acento}" android:pathData="M12 0a12 12 0 1 1 0 24a12 12 0 1 1 0-24z" />')
        o.append('    <group android:scaleX="0.55" android:scaleY="0.55" android:pivotX="12" android:pivotY="12">')
    for e in raiz:
        d = d_de(e)
        enche = f' android:fillColor="{cor}"' if cheio else ""
        o.append(
            f'        <path android:pathData="{d}"{enche} android:strokeColor="{cor}" android:strokeWidth="2"'
            ' android:strokeLineCap="round" android:strokeLineJoin="round" />'
        )
    if redondo:
        o.append("    </group>")
    o.append("</vector>")
    return "\n".join(o) + "\n"


def main() -> int:
    conferir = "--conferir" in sys.argv
    saidas = {TEMA / "Tokens.kt": tokens(), TEMA / "Icones.kt": icones()}
    for nome, (ic, red, cor) in DRAWABLES.items():
        saidas[RES / f"{nome}.xml"] = drawable(ic, red, cor)
    velho = False
    for p, txt in saidas.items():
        atual = p.read_text("utf-8") if p.exists() else ""
        if atual != txt:
            velho = True
            if not conferir:
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text(txt, "utf-8", newline="\n")
                print("escrito", p.relative_to(RAIZ))
    if conferir:
        print("desatualizado" if velho else "em dia")
        return 1 if velho else 0
    FONTES.mkdir(parents=True, exist_ok=True)
    for velho in FONTES.glob("inter_*"):
        velho.unlink()
    for peso in ("Regular", "Medium", "SemiBold", "Bold"):
        shutil.copyfile(RAIZ / "crates/ui-desktop/assets/fonts" / f"Figtree-{peso}.ttf", FONTES / f"figtree_{peso.lower()}.ttf")
    # as licenças vão junto (Figtree: OFL; Lucide: ISC)
    lic = RAIZ / "android/licencas"
    lic.mkdir(exist_ok=True)
    (lic / "Inter-LICENSE").unlink(missing_ok=True)
    shutil.copyfile(RAIZ / "crates/ui-desktop/assets/fonts/Figtree-LICENSE", lic / "Figtree-LICENSE")
    shutil.copyfile(ICONES / "LICENSE-LUCIDE", lic / "LICENSE-LUCIDE")
    return 0


if __name__ == "__main__":
    sys.exit(main())
