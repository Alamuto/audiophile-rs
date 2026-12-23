# Testar a 2.x no celular de verdade (uns 20 minutos, e um passeio)

Escrito para a prévia da 2.0 e ainda não feito. Vale para a 2.3.0, que é a publicada.

Atualize o PC primeiro e depois o celular. Os dois copiam a biblioteca antes de mudar qualquer coisa.

1. **Abrir.** No PC, sua biblioteca, playlists e estatísticas estão iguais? No celular, a coleção inteira do PC aparece?
2. **Ouvir em casa.** Toque um álbum que não está no celular. Começa logo? Pule cinco músicas seguidas.
3. **Liberar espaço.** O celular mostra quanto sai e quanto fica. Leia a conta antes de confirmar; se algo parecer errado, não confirme e me conte. Depois de confirmar, uma música que você pôs no celular por conta própria continua lá?
4. **Sem internet.** Modo avião: uma das mais ouvidas toca? Uma que não está baixada avisa, em vez de travar?
5. **Pedir.** Peça um álbum pelo celular. Ele fica "Pronto para ouvir" e toca?
6. **Tela apagada.** Deixe tocando do PC por 30 minutos com o celular bloqueado e o PC sem ninguém mexer.
7. **IPv6 no PC.** Em Configurações › Aparelhos › Fora de casa, a linha "IPv6" diz como está. Se disser "Desligado no
   Windows nesta placa de rede", "Ligar IPv6" resolve, e só age no seu clique. Depois de alguns segundos ela deve dizer
   "Funcionando"; se disser "sem endereço", falta ligar no roteador.
8. **Na rua, no 4G.** Este é o teste que ainda **não foi feito em aparelho de verdade**. Ouça pelo menos 20 minutos andando. Depois abra o Diagnóstico da conexão e mande uma captura: ela diz se foi direto ou pelo relay, se por IPv6 ou IPv4, e quanto demorou para começar. Se foi direto, escolha "Original" para fora de casa e ouça mais dez minutos.
9. **Trocar de rede tocando.** Saia do Wi-Fi para o 4G no meio de uma música, e volte. Ela não deve parar.
10. **Bateria e dados.** No fim do dia, veja o gasto do Audiophile na bateria do Android e os dados do mês no app.

## Se precisar voltar à 1.1.1

- **PC:** em Configurações › Avançado › Cópias da biblioteca, escolha a cópia feita antes da 2.0 e "Voltar a esta". O app fecha. Troque os arquivos pelos do zip da 1.1.1 **antes de abrir de novo**: aberta, a 2.0 atualizaria a biblioteca outra vez.
- **Celular:** o Android não instala uma versão antiga por cima; é preciso desinstalar, instalar a 1.1.1 e parear de
  novo. **Desinstalar apaga** o histórico e as notas que só existem no celular. As músicas em `Music/Audiophile` ficam;
  se o app não tinha a permissão de acesso aos arquivos, elas estão na pasta privada dele e saem junto (o PC manda de
  novo). Faça isso só se for mesmo preciso: a 2.0 no celular também funciona com o PC na 1.1.1.
