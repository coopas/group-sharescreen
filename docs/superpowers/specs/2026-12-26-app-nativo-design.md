# App nativo do Go Live em Rust + GPUI: desenho

Data: 2026-12-26. Estado: **aprovado em 2026-12-26**. Nome provisório no código: `golive-native`.

Referências: visual e comportamento em `docs/mockups/app-nativo.html` (aprovado em 2026-12-26), regras do produto em `docs/funcoes-do-golive.md`, qualidade de vídeo em `docs/qualidade-da-transmissao.md`. Onde este documento e o mockup divergirem, vale este documento.

## Para quê

Chamada e compartilhamento de tela com a qualidade do Go Live, gastando muito menos do computador que o app Electron, em uma interface mais fácil de usar. Usa o servidor oficial, com as contas, salas, planos e anúncios de lá. Só o cliente muda: do outro lado pode estar alguém no site, no Electron ou no celular.

**O que foi pedido:** Rust e GPUI; servidor oficial, com regras e vendas respeitadas; visual estilo Apple, próximo do Sintonia e do Grão; Início com a estrutura do Discord; paletas claras e escuras; sons; favoritos, últimas chamadas e chamada reorganizável; links, códigos, salas públicas e privadas; no fim, todas as funções do Go Live.

### Metas

Medidas na máquina de referência (Radeon RX 7600, CachyOS, Wayland), em build de release, com 1 tela 1080p60 sendo enviada:

| Situação | CPU do processo (100% = um núcleo) | Memória (PSS) |
|---|---|---|
| Aberto, no Início | até 1% | até 120 MB |
| Enviando para 1 pessoa | até 20% | até 180 MB |
| Enviando para 6 pessoas | até 25% | até 200 MB |
| Assistindo 1 tela e 3 câmeras | até 30% | até 200 MB |
| Chamada de 4: enviando tela, câmera e som, recebendo 1 tela e 3 câmeras | até 45% | até 250 MB |

O protótipo descartável mediu cerca de 18% de um núcleo, fora o custo de gerar a imagem de teste, e 87 a 93 MB, **sem rede**. O Electron parado usa 339 MB. As metas deixam folga para a rede, o áudio e a interface, e a Fase 0 confirma ou corrige os números. **Limite para desistir:** se enviar para 6 pessoas passar de 50% de um núcleo ou 300 MB depois de otimizado, o ganho não paga o projeto, e paramos para conversar.

**Tamanho da chamada:** as metas valem até 12 pessoas. Até 30, a chamada tem de funcionar, mesmo gastando mais. São muitas conexões (uma por pessoa, canal e sentido), então a Fase 0 mede 30 microfones. Acima do que ela provar, o app avisa antes de entrar e oferece o site.

### O que não é objetivo

- Servidor próprio, chamadas fora do Go Live, uso comercial.
- Sala protegida e ser controlado remotamente no Linux: não funcionam lá hoje nem no app oficial.
- macOS e celular.

### O que faria o projeto fracassar, mesmo funcionando

- Imagem pior que a do app oficial para quem assiste. A régua: mesma máquina, mesma cena (vídeo e texto pequeno), links de 10, 3 e 1,5 Mbps, contra o app oficial atual. Aceitamos no máximo 10% menos quadros e 1,5 dB a menos. Se o texto a 1,5 Mbps não passar, o AV1 na GPU sai da Fase 3 e entra na Fase 1.
- Esconder a marca d'água, os anúncios ou os limites dos planos.
- Botão que não faz nada. Fora da chamada, função que ainda não existe abre a página do site oficial, e diz isso antes. **Dentro da chamada**, ela não aparece, porque abrir o site colocaria a pessoa duas vezes na sala.

## Condições do dono do Go Live

| Assunto | Regra |
|---|---|
| Marca d'água | Mesmo texto, logo e link do original, sempre visíveis, em qualquer tela e na tela cheia. Imagem embutida no app, sem mudar o desenho. |
| Uso | Não comercial, código aberto sob a mesma licença do fork (FARSL 1.0). |
| Captcha | Só pela página oficial `/desktop/captcha`. Se ela não responder, a pessoa vê o erro e pode entrar pelo site. Nunca contornar. |
| Planos | O app confere `account.features` e `GET /features` antes de oferecer qualidade ou função paga. Preço sempre vindo da API. |
| Identidade | O app se apresenta como ele mesmo no `register` (`version: "native/<versão>"`), nunca como o Electron, o site ou os clientes Rust do dono. |
| Anúncio do parceiro | Popup da esquerda, 12 s, a cada 3 minutos, na sala, nos grupos e nas conversas, nunca no Início. **Depende de ok**, porque hoje o cartão fica fixo. Sem o ok, o mesmo cartão fica fixo no pé da coluna de conversas, nas mesmas telas. |
| Pausa de anúncio na transmissão | Quem manda é o servidor (`broadcast-ad-gate`). O app manda imagem preta, sem fechar as conexões, mantém o áudio e só volta após o fluxo oficial. Parar de enviar deixaria a última imagem congelada para quem assiste. |

**O dono já tem clientes próprios em Rust.** O código cita o Go Live Lite e uma reescrita do app de computador (`golive-voltnix`) feita para substituir o Electron. Ele pode recusar um concorrente, ou preferir juntar esforços. Por isso a conversa vem cedo.

**Pedir ao dono:** permissão para um cliente alternativo; o popup do parceiro; um caminho e um protocolo de retorno nossos para o login com Google e Discord (os três que existem são dele); o que enviar em `device` e `fingerprint`, já que não somos nenhum dos clientes conhecidos.

**O que roda antes da resposta:** Fases 0 e 1, só nos computadores e contas do autor, em salas criadas por ele. Os amigos entram pelo site. A lista de salas públicas pode ser lida, mas só entramos na nossa. A Fase 2 espera a resposta.

## Caminhos considerados

| Caminho | A favor | Contra |
|---|---|---|
| **A. GStreamer com `webrtcbin`** (escolhido) | Já inclui STUN e TURN. Captura, codificação na GPU, rede e áudio no mesmo motor. Permite codificar uma vez e mandar para vários. É a base do protótipo. | Precisamos decidir a troca de nível por pessoa. Ignora o pedido de reinício de ICE (testado na 1.28), então refazemos a conexão. |
| B. `str0m` com GStreamer só para captura e codecs | Rust puro, controle total de cada pacote | Não tem TURN. Teríamos de escrever o cliente de TURN, e sem ele parte das pessoas não conecta. |
| C. `libwebrtc` do Google | O mesmo comportamento do Chrome | O caminho normal codifica por espectador. O app oficial já contorna isso trocando os quadros por dentro, com um mecanismo delicado que teríamos de refazer. Binário e compilação pesados. |

`webrtcsink`, também do GStreamer, foi descartado porque codifica por espectador: a documentação diz que a codificação não é dividida entre quem assiste.

A escolha entre A e B só fica definitiva no fim da Fase 0. O módulo de mídia esconde essa escolha do resto do app, então trocar não mexe na interface.

## Como o Go Live conversa (levantado no código do site)

- **Endereços:** WebSocket e HTTP no mesmo servidor (`lib/roomsApi.ts`). Mensagens JSON com `type`.
- **Entrada:** `register` (nome, `clientId`, `token`, `installId`, `deviceId`, `version`, `announcesLeave`), resposta `registered`, depois `join` com `room` e `turnstileToken` ou `captchaPass`. Quando o servidor manda um `captchaPass`, ele vale pelo tempo que o servidor disser e é jogado fora ao trocar de conta. O `action` do captcha muda com o uso: `login` para senha, `join_room` para sala.
- **Queda:** reconexão com espera crescente e sorteada. Quem sai de propósito manda `leave` antes. Queda do WebSocket não derruba os vídeos que já estão conectados.
- **Mídia:** malha. Cada canal (`screen`, `camera`, `mic`, `file1`…) e cada sentido tem **uma conexão própria por pessoa**. Quem transmite sempre faz a oferta; quem assiste sempre responde. Não há disputa de negociação.
- **Dentro de `signal.data`:** `{channel, role: "broadcaster" | "viewer", kind}`, com `offer`, `answer`, `ice`, `stop`, `resume`, `reconnect-request`, `quality`, `route`. Oferta com `iceRestart: true` aproveita a conexão; sem isso, quem assiste descarta a antiga e cria outra.
- **Qualidade:** quem assiste manda `quality` com um nível (`1080p60`, `720p30`, `576p15`…) conforme o tamanho em que está vendo, e `idle: true` quando não está olhando.
- **TURN:** só para contas com esse direito (Pro). As outras recebem `locked: true` e usam apenas STUN. Conexão por TURN é limitada a 1080p60 e 4.000 kbps, salvo direito `uncapped_relay`.

### Contrato mínimo para uma chamada funcionar

Cada item vira teste. Sem eles o app entra, mas falha de jeitos difíceis de enxergar.

1. **Anunciar o que está ligado:** `sharing` e `mic` a cada mudança e de novo após cada reentrada.
2. **Áudio e vídeo do mesmo canal no mesmo stream** (`msid` igual). O site mostra só um stream por canal; separados, some um dos dois.
3. **Convidado:** ao receber token novo, registrar de novo na hora, sem entrar duas vezes na sala.
4. **`register` sem resposta em 10 s:** fechar e tentar de novo.
5. **Códigos de fechamento:** 4000 (outra conexão assumiu) e 4003 (banido) não reconectam.
6. **Recusas de entrada:** sala cheia, banido, nome em uso, limite de aparelhos e limite de tentativas têm mensagem própria. `other-device` é uma pergunta: a resposta "sim" manda `confirmDevice: true` e vale para as reconexões daquela sala.
7. **Oferta antes dos candidatos**, e candidatos em fila até a descrição do outro lado chegar.
8. **Tempos:** ofertas com 150 ms entre si; 15 s para conectar; nova tentativa de 2 a 30 s; um reinício de ICE com 6 s de prazo; quem assiste espera 9 s antes de refazer. Oferta perdida nunca vira "falhou" sozinha.
9. **Sala voltando depois de uma queda do servidor:** esperar 5 s antes de remover quem sumiu da lista.
10. **`stop` de quem assiste** vale até o `resume`.
11. **`quality`** repetido a cada 20 s, a cada faixa nova, e 1,5 s e 5 s depois de voltar de `idle`.
12. **`route`:** quem assiste por TURN avisa quem transmite.
13. **Paradas mandadas pelo servidor:** `guest-broadcast-limit`, `room-permission-denied` e mudança de permissão no meio da chamada desligam o que estava ligado, com explicação.
14. **Estéreo:** `stereo=1;sprop-stereo=1` na oferta e repetido na resposta.
15. **Pessoas com `role: "moderator"`** recebem mídia e não aparecem na tela.
16. **Aviso de gravação** sempre visível, desde a Fase 1.
17. **Contagem do parceiro:** `partner-view` e `partner-session-view`, só com o anúncio na tela.

## Estrutura

Fica neste fork, em `native/`, como um workspace do Cargo. `spike-rust/` é apagado no fim da Fase 0.

| Parte | Faz | Não sabe de |
|---|---|---|
| `proto` | Tipos das mensagens, leitura de links e códigos, tabela de níveis, regras de plano. Sem rede e sem estado | tudo o mais |
| `net` | WebSocket, HTTP, sessão, reconexão, `features`, TURN | mídia, interface |
| `media` | Captura, codificação, conexões, áudio, troca de nível, medições | contas, salas, interface |
| `core` | O estado do app: quem está onde, chamada atual, amigos, conversas, favoritos, anúncio. Recebe eventos e devolve comandos | GPUI, GStreamer |
| `app` | Telas em GPUI, sons, temas, atalhos | protocolo |
| `captcha` | Programa à parte, com WebKitGTK, que abre a página oficial e devolve o token | o resto |

`core` é uma máquina de estados testável sem janela nem rede: `fn handle(evento) -> Vec<Comando>`. A interface só lê um retrato do estado. `media` e `net` rodam em threads próprias e falam por canais, então um quadro atrasado nunca trava um clique.

O captcha é outro processo para a memória do WebKit ir embora quando a janela fecha. A página conversa com o app por `window.chrome.webview.postMessage`, que é a interface que ela documenta para apps nativos; o programa fornece esse objeto e só lê o que ela publica.

## Mídia

### Enviar a tela

```
PipeWire (portal) -> escala na GPU -> codificador do nível -> quadros prontos
                                                               |-> pessoa 1: empacota, cifra, envia
                                                               |-> pessoa 2: ...
```

- **Uma codificação por nível, no máximo 3 por tela** (4 no perfil Texto com miniaturas)**:** o escolhido por quem transmite, um do meio e `576p30`. O do meio é 1080p quando o escolhido passa disso; senão, 720p. Nível sem ninguém assistindo não codifica. Tamanho de quadro decide resolução, nunca fluidez: miniatura recebe 30 quadros por segundo.
- **Quem recebe qual:** o menor nível que cobre o pedido em `quality`, com altura e fluidez limitadas separadamente, como o site faz. Se a conexão não aguenta, o de baixo.
- **Banda de cada pessoa:** retorno `transport-cc` com o estimador `rtpgccbwe` (pacote `gst-plugin-rsrtp`).
- **Bits de cada nível:** seguem a conexão mais fraca daquele nível, com o mesmo teto do site e piso de 60% do valor de tabela (`lib/videoQuality.ts`). Quem precisar de menos desce de nível, em vez de piorar a imagem dos outros. Quem está por TURN conta como 4.000 kbps no máximo.
- **Descer:** só com quadros perdidos por 4 s (8 s no perfil Texto), nunca nos primeiros 8 s. Se a estimativa cair abaixo da metade do necessário, desce de uma vez. **Subir:** 15 s de folga; se cair de novo, a espera dobra, até 5 min.
- **Perfil Texto:** o nível de baixo é 720p, não 576p, e falta de banda corta quadros antes de cortar resolução. Só miniatura pequena recebe 576p.
- **`idle`** para o envio para aquela pessoa.
- **Quadro-chave** serve a todos que pediram. Mínimo de 1 s entre eles, crescendo até 2,5 s com mais de 3 pessoas.
- **Codec:** H.264 na GPU, `packetization-mode=1`, perfil que todo navegador aceita, SPS e PPS em cada quadro-chave, lados sempre pares. Quem não aceita H.264 recebe VP8 pelo processador, em 720p30, uma codificação para todos esses.
- **Sem codificador na GPU:** OpenH264 limitado a 720p30, com aviso.
- **Tela parada:** o último quadro é repetido a 5 por segundo, para quem chega depois ter imagem e para o codificador da AMD não falhar.
- **Codificador da AMD:** depois de uma pausa nasce um novo, em vez de religar o antigo, e todos começam em 1,5 Mbps por 1,5 s. São defeitos medidos pelo site em outra placa; a Fase 0 confirma se valem aqui.
- **Limite do plano** aplicado antes de iniciar a captura.
- **Câmera:** o mesmo mecanismo, com dois níveis (720p30 e 576p30) fora da conta dos três da tela.

O custo dessa escolha: o site ajusta a imagem para cada pessoa; nós ajustamos para três grupos. Uma tela 1440p vista em 720p recebe 1080p, gastando mais banda que o necessário. Se a conexão não aguentar, recebe 576p, ou 720p no perfil Texto.

### Receber

- Responde à oferta pondo H.264 primeiro. AV1 só fica na resposta se a GPU decodifica.
- Envia `quality` seguindo a regra do site: pedir mais é imediato, pedir menos espera.
- Só o último quadro interessa: se a janela atrasar, os do meio são descartados.
- Quadro fora da tela ou janela minimizada por 8 s: envia `idle` e para de decodificar vídeo. O áudio segue. Na volta, pede na hora.
- **Canais que ainda não sabemos enviar, sabemos receber:** segunda tela, várias câmeras e arquivo tocado na sala usam o mesmo mecanismo, então aparecem desde a Fase 1. Ferramentas que não são vídeo (enquete, música, bloco de notas) viram uma linha: "Lia abriu uma enquete. Este app ainda não mostra."

### Áudio

- Microfone: PipeWire, cancelamento de eco, redução de ruído, Opus. Uma codificação para todos.
- Som do computador: só dos aplicativos escolhidos, sem o som do próprio app, para não repetir a chamada. Vai no canal da tela, em estéreo.
- Volume por pessoa até 300%, com limitador para não estourar.

## Interface

O mockup é a referência de tela, texto e comportamento. Aqui só o que muda por ser nativo:

- **Tudo acontece no lugar:** nada de abrir navegador para funções prontas.
- **Animação só com posição, escala, recorte e opacidade**, interrompível, desligada pelo teclado e trocada por esmaecer quando o sistema pede menos movimento. Nada anima parado.
- **Janela mínima de 960×640.** Abaixo de 1180 px as colunas encolhem como no mockup.
- **Teclado e leitor de tela:** toda ação alcançável por teclado, foco visível, nomes nos botões. O que o GPUI não expuser ao leitor de tela fica anotado como limitação.
- **Texto** em português primeiro, em arquivo próprio, com inglês e espanhol depois.

### Regras que o mockup ensinou

A revisão do mockup achou defeitos que seriam copiados para o app. Cada linha vira teste em `core`.

- **O que é da sala acaba com ela:** gravação, mão levantada, música, vídeo e sala silenciada desligam ao sair **e** ao trocar de sala.
- **Botão de aviso faz o que está escrito:** "Fechar" o microfone só fecha, nunca alterna. O aviso some quando o microfone muda por outro caminho.
- **Cada chamada tem identidade própria**, e sala criada pela pessoa nunca usa a mesma chave de uma sala de grupo.
- **Tudo que vem do disco é conferido.** Valor errado ou velho vira o padrão, sem impedir o app de abrir.
- **Sempre há um quadro visível**, mesmo com um layout salvo que escondia todos.
- **Chamada recebida fica acima de qualquer diálogo**, não rouba o foco de quem está digitando e vira "chamada perdida" depois de 30 s.
- **Redesenhar uma lista não derruba o foco do teclado**, e segurar uma tecla de atalho vale uma vez só.
- **Amigo offline pode ser chamado**, como no site.
- **Copiar só diz que copiou quando copiou.**
- **Nenhum menu cobre a marca d'água.**

### Guardado no computador

Favoritos, últimas chamadas, organização de cada sala, paleta, sons e volumes, em `$XDG_CONFIG_HOME`, com troca atômica do arquivo. O token da conta fica no cofre de senhas do sistema. Sem cofre, a pessoa escolhe entre entrar a cada vez ou guardar em arquivo só dela.

## Quando algo dá errado

| Situação | O que a pessoa vê | O que o app faz |
|---|---|---|
| Internet caiu | "Reconectando…", a sala continua na tela | Reconecta com espera crescente e refaz a entrada |
| Uma pessoa não conecta | Aviso só no quadro dela, com "Tentar de novo" | Refaz aquela conexão sem tocar nas outras |
| Captcha falhou ou expirou | "Não deu para confirmar. Tentar de novo ou entrar pelo site" | Pede outro token, sem repetir sozinho |
| Sistema negou a captura | Explica e oferece tentar de novo | Continua na chamada |
| Janela capturada foi fechada | "A janela foi fechada" | Para de mostrar, segue na chamada |
| Codificador da GPU falhou | Nada, se a troca der certo | Passa para o processador e avisa se a qualidade cair |
| Microfone sumiu | Aviso e lista de microfones | Muda para o padrão do sistema, sem som até lá |
| Mensagem desconhecida do servidor | Nada | Ignora e registra o tipo, nunca o conteúdo |
| Já está na sala em outro aparelho | Pergunta se quer entrar assim mesmo | Só entra com o sim |
| Outra janela assumiu a sessão | "Você entrou por outro lugar", com botão para voltar para cá | Não reconecta sozinho |
| Convidado passou do tempo de transmissão | Explica o limite | Para de mostrar, segue na chamada |

Registros ficam só no computador, sem token, mensagem ou link de sala privada.

## Fases

Cada fase tem plano próprio e só começa com a anterior aprovada.

**Fase 0, a prova de rede (descartável).** Na ordem do que pode parar o projeto mais cedo:
1. **Captcha oficial em WebKitGTK**, e entrar em uma sala privada real. A página foi feita para Windows. Se o Cloudflare não aceitar, paramos e falamos com o dono: sem captcha não há app.
2. Mandar a tela real, por `webrtcbin`, para Chrome e Firefox no site, uma codificação para duas pessoas, com som.
3. Trocar uma pessoa de nível, voltar de uma pausa de 30 s e trocar de rede no meio, sem travar a imagem. O `webrtcbin` não reinicia o ICE, então refazer a conexão tem de levar menos de 3 s.
4. Receber tela e microfone do site.
5. Conectar por um servidor TURN nosso, na mesma máquina, com a conexão direta bloqueada. O TURN do Go Live depende do plano da conta, e a falta dele não diz nada sobre o `webrtcbin`.
6. Trinta conexões de microfone ao mesmo tempo, em teste local.
7. Falar sem eco.
8. Medir a tabela de metas e a régua de imagem.

Se 2, 3, 5 ou 6 falharem no `webrtcbin`, a Fase 0 testa o caminho B antes de seguir. Se 7 falhar no GStreamer, usa o cancelamento de eco do PipeWire.

**Fase 1, a chamada.** Entrar com senha ou como convidado; Início, favoritos, últimas chamadas; entrar por link e código; criar sala; salas públicas; mostrar tela, câmera, microfone, som do computador; todos os layouts e o arrasto; conversa da sala; gerenciar a sala; anúncios; paletas e sons. Pronta quando uma chamada de 1 hora com 4 participantes (dois apps nativos em computadores do autor, um deles como convidado, e duas pessoas no site) terminar sem queda, dentro das metas e com a régua de imagem cumprida.

**Fase 2, as pessoas.** Amigos, pedidos, bloqueio, denúncia, conversas, chamar e receber, grupos com salas e canais, notificações do sistema, login com Google e Discord. Até ela chegar, o Início mostra favoritos, últimas chamadas e "Mostrar minha tela", sem a lista de amigos vazia.

**Fase 3, as ferramentas.** O que falta em `docs/funcoes-do-golive.md`: enviar várias telas, vídeo junto, música, enquete, clipe, gravação, transcrição, lousa, AV1, efeitos de câmera.

**Fase 4, distribuição.** Pacote para Arch e Flatpak, atualização, e Windows. Só com o ok do dono.

## Testes

- **`proto` e `core`:** testes de unidade. As regras que o site já testa (links, níveis) usam os mesmos casos, copiados dos arquivos `*.test.mts`.
- **Rede:** um servidor de mentira que repete conversas gravadas, com quedas e mensagens fora de ordem.
- **Mídia:** o app contra um Chrome e um Firefox sem janela, em uma página de teste que segue o mesmo contrato, com perda e banda limitadas. Confere quadros, resolução e que existe uma codificação por nível.
- **Interface:** estado montado à mão e captura comparada com o mockup nos três tamanhos de janela, em 2 paletas claras e 2 escuras.
- **Desempenho:** a tabela de metas roda por comando e falha se passar do limite.
- **Servidor oficial:** só teste manual, em sala privada do autor. Nenhum teste automático bate nele.

## Fica com quem constrói

Nomes internos, bibliotecas de WebSocket e HTTP, formato do arquivo de configuração, organização das telas em GPUI, como guardar as gravações de teste.

## Decisões minhas, para você conferir

1. Linux primeiro; Windows só na Fase 4.
2. H.264 em três níveis, no lugar de um ajuste por pessoa, com a régua de imagem para provar que não piorou.
3. Login com Google e Discord só na Fase 2, porque depende do dono.
4. A lista de amigos do Início chega na Fase 2.
5. O código fica neste fork, em `native/`.
6. Metas até 12 pessoas, funcionando até 30; acima disso, aviso e site.
7. A Fase 2 só começa com a resposta do dono.

## Revisão

Revisado em 2026-12-26 por três leitores independentes: um tentando planejar só com este texto, um conferindo as afirmações no código do site e um testando o mockup. Entraram por causa deles: o contrato mínimo, a régua de imagem, o limite para desistir, o teste do captcha em primeiro lugar as regras que o mockup ensinou e a correção dos níveis (a versão anterior mandaria miniaturas a 15 quadros por segundo).
