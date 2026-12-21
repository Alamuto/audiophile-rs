# Ouvir fora de casa

O celular acha o PC sozinho, em qualquer rede, sem abrir porta no roteador. O PC precisa estar ligado, com o Audiophile
aberto. Os caminhos, do melhor para o de reserva:

1. **Rede de casa.** Mesma Wi-Fi: vai o arquivo original.
2. **Direto pela internet.** Os dois lados se ligam sem ninguém no meio, por IPv6 ou IPv4. Vai na qualidade que você
   escolher, até o arquivo original; o padrão é Opus 160, e ela desce sozinha se a rede não aguentar.
3. **Relay.** Quando as duas redes bloqueiam a ligação direta, a música passa, cifrada, por um servidor de apoio. Por ele
   só se ouve, a até 96 kbps: baixar em massa espera o caminho direto.

No celular, **Conexão com o PC › Diagnóstico da conexão** mostra por qual deles você está, por quê, e mede a velocidade.

## Ficou no relay? O que costuma resolver

- **Ligue o UPnP** (ou "NAT-PMP"/"PCP") no roteador de casa e reabra o Audiophile no PC.
- **Ligue o IPv6 nos dois lados** (veja abaixo). É o que mais ajuda quando a operadora divide o mesmo IPv4 entre clientes.
- **Tailscale** (grátis para uso pessoal): instale no PC e no celular, com a mesma conta. O endereço dele entra sozinho
  na lista do Audiophile; não há nada para configurar aqui.
- **As baixadas.** As mais ouvidas e as "Amei" ficam no celular e tocam sem rede nenhuma.

## IPv6

Com IPv6 no PC e no celular, o Audiophile tenta a conexão direta sozinho: ao conectar, quando o celular troca de rede e
enquanto estiver no relay. Se o endereço mudar ou aparecer com o app aberto, ele se atualiza. Não é preciso abrir porta: os
dois lados começam a conversa ao mesmo tempo, e cada roteador trata a do outro como resposta.

No PC, **Configurações › Aparelhos › Fora de casa** diz como está:

- **Funcionando.** Nada a fazer.
- **Desligado no Windows nesta placa de rede.** "Ligar IPv6" liga só nessa placa, com o pedido de administrador do Windows.
  O app nunca faz isso sozinho. Para desfazer: Propriedades da placa de rede do Windows, desmarque "Protocolo IP Versão 6".
- **Desligado no Windows inteiro.** Alguém mudou uma configuração do sistema; o app não mexe nela.
- **Ligado, mas sem endereço.** Quem dá o endereço é o roteador ou a operadora: procure "IPv6" na página do roteador.

No celular, o **Diagnóstico da conexão** mostra se o caminho em uso é IPv6 ou IPv4 e, no relay, de que lado falta IPv6.

## Quando a rede cai ou troca

A música tem pelo menos um minuto de reserva quando a rede é boa, e a conexão volta sozinha do ponto em que parou. Os
casos comuns (elevador, túnel, Wi-Fi para 4G, sinal que oscila, rede que bloqueia UDP, PC que reinicia ou dorme) são
testados com `bash tools/rede/reconexao.sh` e `bash tools/rede/ipv6.sh`, numa rede simulada no Docker.

## Relay próprio (avançado)

Os relays públicos são da n0, a empresa do iroh, e não têm garantia. Quem tem um servidor com IP público pode usar o seu,
com o programa livre [`iroh-relay`](https://github.com/n0-computer/iroh/tree/main/iroh-relay). Uma máquina pequena basta: a
música a 96 kbps gasta 12 KB por segundo.

> Este passo a passo segue a documentação do `iroh-relay` 1.6. O Audiophile foi testado com um relay desses rodando no
> próprio computador, mas não com uma instalação completa na nuvem.

**Você precisa de:** um servidor Linux com IP público (por exemplo, uma máquina gratuita de algum provedor de nuvem) e um
nome que aponte para ele (um domínio, ou um nome grátis de DNS dinâmico).

1. Aponte o nome para o IP do servidor.
2. Abra no firewall do provedor e do servidor: **TCP 80**, **TCP 443** e **UDP 7842**.
3. Instale o Rust e o relay:

   ```sh
   curl https://sh.rustup.rs -sSf | sh
   cargo install iroh-relay --version "^1.6" --features server
   ```

4. Crie o arquivo `relay.toml`, com o seu nome e o seu e-mail (o Let's Encrypt usa o e-mail para avisar do certificado):

   ```toml
   enable_quic_addr_discovery = true
   access = "everyone"

   [tls]
   hostname = ["relay.exemplo.org"]
   cert_mode = "LetsEncrypt"
   cert_dir = "/var/lib/iroh-relay"
   contact = "voce@exemplo.org"
   ```

   `access = "everyone"` deixa qualquer um usar o seu relay (sem ler nada: o conteúdo vai cifrado). Para fechar, troque por
   `access.allowlist = ["<ID do PC>", "<ID do celular>"]`.
5. Rode `sudo iroh-relay --config-path relay.toml` (as portas 80 e 443 pedem root). Para ficar sempre no ar, faça dele um
   serviço do systemd.
6. No PC: **Configurações › Aparelhos › Fora de casa › Relay próprio**, e cole `https://relay.exemplo.org`. A linha passa
   a dizer "ligado". Os celulares pareados recebem o endereço sozinhos, na próxima vez que falarem com o PC.

Se o seu relay parar de responder, o PC volta a usar os públicos depois de 30 segundos. As regras são as mesmas dos
públicos: por ele só se ouve, a até 96 kbps.
