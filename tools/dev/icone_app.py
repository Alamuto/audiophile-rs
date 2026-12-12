"""Retorno R9, item 25: gera o ícone do app (Monograma âmbar) em .ico e PNG, a partir das medidas de
docs/marca/7-monograma.svg (desenho 512 × 512). Uso: python tools/dev/icone_app.py"""
import os
from PIL import Image, ImageDraw

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
AMBAR, ESCURO = (0xF2, 0xA3, 0x3A, 255), (0x17, 0x15, 0x1A, 255)


def desenhar(lado=2048):
    k = lado / 512
    im = Image.new('RGBA', (lado, lado), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle([0, 0, lado - 1, lado - 1], radius=116 * k, fill=AMBAR)
    w = 44 * k
    cx, cy, r = 236 * k, 270 * k, 92 * k
    d.ellipse([cx - r - w / 2, cy - r - w / 2, cx + r + w / 2, cy + r + w / 2], fill=ESCURO)
    d.ellipse([cx - r + w / 2, cy - r + w / 2, cx + r - w / 2, cy + r - w / 2], fill=AMBAR)
    # M328 178 V330 Q328 380 370 360 L420 330
    pts = [(328, 178), (328, 330)]
    for i in range(1, 21):
        t = i / 20
        pts.append(((1 - t) ** 2 * 328 + 2 * (1 - t) * t * 328 + t * t * 370,
                    (1 - t) ** 2 * 330 + 2 * (1 - t) * t * 380 + t * t * 360))
    pts.append((420, 330))
    pts = [(x * k, y * k) for x, y in pts]
    # o traço é carimbado com círculos bem juntos: pontas e curvas redondas, sem emenda
    for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
        n = max(1, int(((x1 - x0) ** 2 + (y1 - y0) ** 2) ** 0.5 / 2))
        for i in range(n + 1):
            x, y = x0 + (x1 - x0) * i / n, y0 + (y1 - y0) * i / n
            d.ellipse([x - w / 2, y - w / 2, x + w / 2, y + w / 2], fill=ESCURO)
    return im


if __name__ == '__main__':
    grande = desenhar()
    dest = os.path.join(RAIZ, 'crates', 'ui-desktop', 'recursos')
    os.makedirs(dest, exist_ok=True)
    tamanhos = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    grande.resize((256, 256), Image.LANCZOS).save(os.path.join(dest, 'audiophile.ico'),
                                                  sizes=[(t, t) for t in tamanhos])
    grande.resize((512, 512), Image.LANCZOS).save(os.path.join(RAIZ, 'docs', 'marca', 'audiophile-512.png'))
    print('ok')
