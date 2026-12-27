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

O programa insistia em silêncio a cada 10 s. Agora diz o motivo, respeita o `retry-after` e desiste em 401 e 403. Provado contra o servidor falso, em 17 testes de sessão.
