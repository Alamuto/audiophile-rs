"""Confere e junta todos os idiomas prontos: python -X utf8 juntar_todos.py [LANG ...]"""
import os
import subprocess
import sys

D = os.path.dirname(os.path.abspath(__file__))
RS = r'C:\Users\Alamuto\Documents\projeto audiofilo\audiophile-rs'
REVISAR = {
    'ar': '{a0} · بحاجة إلى مراجعة', 'bg': '{a0} · за преглед', 'cs': '{a0} · ke kontrole',
    'de': '{a0} · ungeprüft', 'el': '{a0} · προς έλεγχο', 'es': '{a0} · sin revisar',
    'fa': '{a0} · نیاز به بازبینی', 'fr': '{a0} · à relire', 'he': '{a0} · טעון בדיקה',
    'hr': '{a0} · za provjeru', 'it': '{a0} · da rivedere', 'ja-JP': '{a0} · 未レビュー',
    'ko': '{a0} · 검토 필요', 'ku': '{a0} · nehatiye kontrolkirin', 'nl': '{a0} · niet nagekeken',
    'pl': '{a0} · do sprawdzenia', 'pt-PT': '{a0} · a rever', 'ru': '{a0} · требует проверки',
    'sv': '{a0} · ej granskad', 'tr': '{a0} · gözden geçirilmedi', 'vi': '{a0} · chưa duyệt',
    'zh-CN': '{a0} · 待审校', 'zh-TW': '{a0} · 待校對',
}
langs = sys.argv[1:] or sorted(REVISAR)
for l in langs:
    pasta = os.path.join(D, 'saida', l)
    if not os.path.isdir(pasta) or len([f for f in os.listdir(pasta) if f.startswith('parte_')]) < 9:
        print(l, 'ainda não está pronto')
        continue
    r = subprocess.run([sys.executable, '-X', 'utf8', os.path.join(D, 'conferir.py'), l, '--juntar'],
                       capture_output=True, text=True, encoding='utf8')
    print(r.stdout.strip())
    tsv = os.path.join(D, 'saida', f'{l}.tsv')
    with open(tsv, 'a', encoding='utf8', newline='\n') as f:
        f.write(f't-06c28170\t{REVISAR[l]}\n')
    r = subprocess.run([sys.executable, '-X', 'utf8', os.path.join(RS, 'tools', 'i18n', 'extrair.py'), '--juntar', l, tsv],
                       capture_output=True, text=True, encoding='utf8', cwd=RS)
    print('  ', r.stdout.strip(), r.stderr.strip()[-300:])
