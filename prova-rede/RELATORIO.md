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
