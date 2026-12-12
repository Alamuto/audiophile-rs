# Caminho até o lançamento (1.0)

Escrito em 12/12/2026. A R9 está aceita: o kit de imagens e texto do uso real (`R9_RETORNO.md`, 25 pontos, todos
feitos) fez o papel do vídeo do `ACEITE.md`. O resto do questionário foi aceito ("todo o restante aceito").

Quem faz cada passo: **eu** (Claude), **você** (o usuário) ou **juntos**. Os passos seguem a ordem; cada um só
começa quando o anterior está verde.

| # | Passo | Quem | Pronto quando |
| --- | --- | --- | --- |
| L1 | **Versão 1.0.0**: workspace `1.0.0`, celular `versionName 1.0.0` / `versionCode 100`, notas da versão (`docs/NOTAS-1.0.md`, em português e inglês) | eu | versões batem nos dois apps; o app mostra 1.0.0 em Sobre |
| L2 | **Chave de assinatura do celular**: hoje o release usa a chave de depuração (`build.gradle.kts`), que não serve para distribuir. Criar a chave própria do app (`app.audiophile`), fora do repositório; a senha fica num arquivo local que nunca vai para log, relatório ou commit; você guarda uma cópia (sem ela não há atualização do app no celular) | eu cria, você guarda | APK release assinado com a chave nova; `apksigner verify` ok |
| L3 | **Build do celular**: abrir o Docker Desktop (os contêineres do Immich sobem junto), recompilar o núcleo e o APK release (`tools/android/docker.sh`, depois `release`); está sem compilar desde a R8.10 e ganhou o ícone novo | eu | APK gerado; emulador: abre, toca, pareia com o PC de rascunho, sincroniza; macaco de 5 000 eventos sem queda |
| L4 | **Pacote do PC**: `tools/release/empacotar.ps1` → `dist/Audiophile-1.0.0-windows-x64.zip` + `.sha256`; conferir que o zip abre e roda num perfil de rascunho | eu | zip e SHA-256 conferidos |
| L5 | **Verificação final**: `cargo test --workspace --release`, clippy `-D warnings`, `tools/paridade.py --conferir`, orçamentos de CPU (R9.4) | eu | tudo verde, números anotados no `R9.md` |
| L6 | **Publicar** a `v1.0.0` em `Alamuto/audiophile-releases` (público): o zip do PC, o `.sha256`, o APK e as notas. Nada de código-fonte | eu | release visível; o app de rascunho acha a 1.0.0 em "Procurar atualizações" e confere o SHA-256 |
| L7 | **Instalar no seu PC**: abrir o zip, Configurações › Sistema › "Instalar neste PC". Isso conserta o "Iniciar com o Windows", que hoje aponta para a pasta de build | você | o app abre do Menu Iniciar; aparece em "Aplicativos instalados" |
| L8 | **Migração real**: com o app fechado, `audiophile migrar simular` (0 falhas) e `audiophile migrar aplicar`; anotar o ponto de volta. Desfazer: `audiophile migrar desfazer` | você (eu acompanho) | relatório sem falhas; biblioteca, playlists, uso e Soulseek no app novo |
| L9 | **Celular**: instalar o APK, parear (QR) e sincronizar; testar fora de casa (4G) e no carro (Android Auto) | você | pedido, sincronia e carro funcionando no celular real |
| L10 | **Troca**: depois de alguns dias usando só o app novo, `migrar trocar confirmar` aposenta o Dopamine, o Nicotine+, o Audiophile em Python e o Auxio (com volta) | você | só o app novo em uso; 1.0 lançada |

## Depois da 1.0

Os problemas que você achar no uso real (L7–L10) viram a 1.0.1. Depois disso vem a R10 (paridade com o SoulSync,
começando pelo Bemo), e então plugins, iOS e streaming (R-D7, R-D8, R-D10).

## Pendências conhecidas que não impedem a 1.0

- Árabe, persa e hebraico ficam escondidos no PC: o GPUI não desenha escrita da direita para a esquerda.
- Parte das traduções está marcada "a revisar".
- "Mandar diagnóstico ao PC", do celular, fica para o começo da R10.
