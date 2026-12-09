import sys, os
from PIL import Image, ImageDraw, ImageFont
S, D = sys.argv[1], sys.argv[2]
m = [("b1-player","8-player"),("b2-letra","9-letra"),("b3-fila","10-fila"),("b4-acoes","11-acoes"),("d3-playlist","12-playlist"),
     ("e1-estat","13-estatisticas"),("f1-config","14-configuracoes"),("g3-ligado","15-pc"),("g5-pedido","16-pc-pedido"),
     ("c1-notif","17-notificacao"),("h3-widget","18-widget"),("b5-origem","19-player-playlist")]
for a,b in m:
    Image.open(os.path.join(S,a+".png")).convert("RGB").save(os.path.join(D,b+".png"), optimize=True)
fs = [b for _,b in m]
W, H, cols = 270, 585, 6
rows = (len(fs)+cols-1)//cols
sheet = Image.new("RGB", (cols*W+(cols+1)*10, rows*(H+34)+10), (14,14,18))
dr = ImageDraw.Draw(sheet)
try: fnt = ImageFont.truetype("arial.ttf", 18)
except Exception: fnt = ImageFont.load_default()
for k,f in enumerate(fs):
    im = Image.open(os.path.join(D,f+".png")).resize((W,H), Image.LANCZOS)
    x = 10 + (k%cols)*(W+10); y = 10 + (k//cols)*(H+34)
    sheet.paste(im,(x,y)); dr.text((x, y+H+6), f, fill=(220,220,225), font=fnt)
sheet.save(os.path.join(D,"folha-de-contato-r6-2a9.png"), optimize=True)
print(sheet.size)
