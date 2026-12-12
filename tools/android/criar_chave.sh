#!/bin/bash
# L2 (docs/SHIP.md): cria a chave de lançamento do app do celular, uma vez só, fora do repositório.
# Uso (Git Bash):  bash tools/android/criar_chave.sh   (precisa do Docker aberto)
# A senha é aleatória e fica só em assinatura.properties; nada é mostrado na tela.
# Guarde uma cópia da pasta: sem ela não dá para atualizar o app instalado nos celulares.
set -euo pipefail
A="${AUDIOPHILE_ASSINATURA:-$HOME/.audiophile-assinatura}"
if [ -f "$A/audiophile-lancamento.jks" ]; then echo "a chave já existe em $A (nada feito)"; exit 0; fi
mkdir -p "$A"
python -c "import secrets,sys; open(sys.argv[1],'w',newline='\n').write('arquivo=audiophile-lancamento.jks\nalias=audiophile\nsenha='+secrets.token_urlsafe(24)+'\n')" "$A/assinatura.properties"
W="$(cd "$A" && pwd -W 2>/dev/null || pwd)"
MSYS_NO_PATHCONV=1 docker run --rm -v "$W:/assinatura" audiophile-android bash -c '
  s=$(grep "^senha=" /assinatura/assinatura.properties | cut -d= -f2- | tr -d "\r")
  keytool -genkeypair -keystore /assinatura/audiophile-lancamento.jks -storetype PKCS12 -alias audiophile \
    -keyalg RSA -keysize 4096 -validity 36500 -storepass "$s" -keypass "$s" \
    -dname "CN=Audiophile, O=Audiophile" >/dev/null 2>&1 && echo "chave criada"'
