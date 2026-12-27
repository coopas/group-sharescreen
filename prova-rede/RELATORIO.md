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

**Ainda sem resposta.** Em 2026-12-26, das 21:35 às 21:50, toda conexão a `wss://apigolive.nemtudo.me/ws` voltou antes do registro com:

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
