# Prova de rede: relatório

Preenchido conforme cada tarefa termina. Nenhum token, código de sala ou endereço de pessoa entra aqui.

## 1. O captcha oficial funciona numa janela Linux?

**Sim, com uma ressalva.** Página oficial, janela WebKitGTK 2.54.6, User-Agent padrão, perfil temporário, sem cópia de navegador.

| Rodada | Resultado | Tempo |
|---|---|---|
| 1 a 4 | token entregue, sem pedir clique | 2,6 a 3,0 s |
| 5 | erro 600010 da página | 0,9 s |

Uma sexta rodada, depois do ajuste abaixo, também entregou o token (2,7 s). Passou no critério (pelo menos 4 de 5). Na rodada 5 o programa fechava a janela no primeiro erro, sem dar tempo para a página tentar de novo. Agora ele espera até 20 s, sem recarregar nem reabrir.

**Sem prova ainda:** que a página se recupera de fato de um 600010 nessa espera (o erro não se repetiu), e que o servidor aceita o token (isso é a Tarefa 3).

Repetir: `cargo run --release -p golive-captcha -- --action join_room --lang pt --theme light | wc -c`

## 2. O servidor aceita o nosso app?

**Sim.** Passada a instabilidade, o app se registrou com o próprio nome, entrou em uma sala do serviço oficial e uma pessoa
em outra rede viu a tela transmitida por ele. Foi um teste manual e curto. O que segue é o histórico das recusas daquela noite.

Em 2026-12-26, das 21:35 às 21:50, toda conexão a `wss://apigolive.nemtudo.me/ws` voltou antes do registro com:

> HTTP 429, `retry-after: 30`, "Too many open WebSocket connections for this domain"

- É um limite de quantidade. O cabeçalho `x-square-cloud-id` indica que vem da hospedagem, e não do código do Go Live. Isso é dedução.
- Não sabemos se o limite é do domínio inteiro ou por endereço de internet.
- O servidor não chegou a ver nome, versão nem captcha. Logo, isto não prova que ele aceita nem que recusa o app.

**Mais tarde, no mesmo dia (21:58 a 22:26):**

- Com o app oficial fechado e só o navegador na sala: 4 de 4 barradas. O app aberto junto com o navegador não era a causa.
- Uma janela anônima no mesmo computador, na mesma internet, conseguiu conectar depois de um tempo tentando: ela recebeu do servidor o aviso de "outro aparelho".
- Aperto de mão puro, alternando sem nome e com `User-Agent: golive-native/0.0.0`, a cada 16 s: 8 de 8 barradas.

- Com app e navegador fechados no computador: 4 de 4 barradas. Um celular no 3G entrou.
- Logo depois, o navegador do mesmo computador também não conseguiu abrir a sala, em 4 recargas. As páginas do site respondiam 200 em menos de 1 s; o que não completava era a sala. **Isso favorece lotação ou limite, e enfraquece a ideia de filtro contra o nosso programa.**
- O fork não altera nenhum arquivo do original e está em dia com ele. O repositório do servidor (`group-sharescreen-api`), citado no README, não está público, então não dá para ler a regra nem rodar o servidor real aqui.

- Mais tarde na mesma noite, o próprio Go Live publicou um aviso de instabilidade, citando lentidão e erros ao criar salas, com a equipe já ciente. **É a explicação mais provável.** Falta repetir o teste quando normalizar.

Antes do aviso, sobravam duas explicações, e nenhuma estava provada: vagas raras que o navegador pega por insistir mais, ou um tratamento diferente para quem não é navegador. O que ainda nos separa de um navegador é não mandar `Origin` e a assinatura da conexão segura. **Não vamos imitar nenhum dos dois**: a resposta tem de vir do dono do Go Live.

O programa insistia em silêncio a cada 10 s. Agora diz o motivo, respeita o `retry-after` e desiste em 401 e 403. Provado contra o servidor falso, em 17 testes de sessão.

## 3. Imagem que chega, versão 0.1

`native/comparar.sh`, 2026-12-27, uma rodada por linha, RX 7600. "clássico" e "novo" são os dois controles de qualidade do site, em um Chrome.

| Cena | Rede | Quem | Quadros/s | kbps | PSNR médio | Pior |
|---|---|---|---:|---:|---:|---:|
| vídeo | 10 Mbps | app (H.264) | 58,8 | 6025 | 40,64 | 39,01 |
| vídeo | 10 Mbps | app (AV1, desligado na 0.1) | 58,9 | 3421 | 41,73 | 39,69 |
| vídeo | 10 Mbps | clássico | 54,4 | 3743 | 33,37 | 30,47 |
| vídeo | 10 Mbps | novo | 51,7 | 4789 | 41,95 | 40,20 |
| vídeo | 3 Mbps | app (H.264) | 28,4 | 1775 | 32,26 | 28,89 |
| vídeo | 3 Mbps | app (AV1, desligado na 0.1) | 44,2 | 1213 | 39,57 | 38,03 |
| vídeo | 3 Mbps | clássico | 53,4 | 2374 | 33,18 | 32,07 |
| vídeo | 3 Mbps | novo | 57,0 | 2079 | 40,34 | 37,43 |
| vídeo | 1,5 Mbps | app (H.264) | 27,1 | 891 | 31,70 | 30,43 |
| vídeo | 1,5 Mbps | app (AV1, desligado na 0.1) | 51,3 | 842 | 39,17 | 36,95 |
| texto | 10 Mbps | app (H.264) | 58,4 | 6006 | 49,89 | 45,38 |
| texto | 10 Mbps | clássico | 52,7 | 4002 | 19,55 | 18,73 |
| texto | 10 Mbps | novo | 55,8 | 1153 | 50,16 | 41,68 |
| texto | 3 Mbps | app (H.264) | 27,4 | 2112 | 28,75 | 20,39 |
| texto | 3 Mbps | clássico | 55,6 | 1772 | 21,65 | 20,70 |
| texto | 3 Mbps | novo | 50,1 | 1113 | 49,51 | 37,96 |

O AV1 resolve a rede fraca nesta placa. Fica desligado até ser provado em outras placas e em quem assiste sem decodificador próprio.
