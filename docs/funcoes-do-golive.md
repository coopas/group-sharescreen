# Funções do Go Live e onde cada uma fica no app nativo

Levantado lendo o código deste repositório. O servidor não está aqui, então limites que só ele conhece aparecem como "servidor decide". Várias funções são liberadas aos poucos: o app precisa ler `GET /features` e respeitar `account.features`.

**No mockup:** ● dá para usar · ◐ tem lugar, mas só mostra um aviso · ○ ainda sem tela.

## Salas

| Função | Regra atual | Onde fica | Mockup |
|---|---|---|---|
| Sala privada | `priv-<nome>-<6 dígitos>`. Quem tem o link entra | Nova sala › Privada | ● |
| Sala pública | nome de até 32 caracteres, descrição de até 120, 10 categorias | Nova sala › Pública | ● |
| Entrar com link | `/watch/…`, link curto, `golive://`, nome ou código | Início › Entrar com link, e Ctrl K | ● |
| Convite de grupo e presente | `/invite/…`, `/gift/…` | mesmo campo, o app reconhece | ◐ |
| Sala que não existe | entrar criaria a sala. O app consulta `GET /rooms/:h/exists` antes | aviso com "Criar sala" | ● |
| Lista de salas públicas | só contagens, nunca nomes ou fotos | Salas públicas | ● |
| Gerenciar a sala | 13 permissões, admins, limite de 2 a 200, expulsar e banir | Mais › Gerenciar a sala | ● |
| Sala protegida | só abre no Windows (macOS parcial), nunca no Linux | Gerenciar › Sala, desligada no Linux | ◐ |
| Mapa de salas e grupos | sem login | Salas públicas | ○ |
| Transformar sala em grupo | dono, 2 ou mais pessoas | Gerenciar a sala | ○ |

## Chamada

| Função | Regra atual | Plano | Onde fica | Mockup |
|---|---|---|---|---|
| Mostrar a tela ou janela | até 1080p, 60 fps, 8 Mbps | grátis | botão principal | ● |
| 2K, 4K, 120 fps, 16 e 32 Mbps | a opção 240 existe, mas o envio para em 120 | Pro | Mostrar tela › Qualidade | ◐ |
| Várias telas | 2, 5 (Pro Max), 30 (Pro Ultra) | todos | Mostrar tela | ○ |
| Som do computador | por aplicativo, sem repetir a chamada | grátis | Mostrar tela | ● |
| Câmera, microfone, silenciar tudo | | grátis | barra | ● |
| Volume por pessoa | até 300% em transmissão | grátis | menu do quadro | ● |
| Reduzir ruído, apertar para falar | | grátis | Mais › Som e imagem | ● / ◐ |
| Efeitos de câmera | fundo próprio é Pro Max | grátis | Mais › Som e imagem | ◐ |
| Celular como câmera | QR code | grátis | Mais › Som e imagem | ◐ |
| Conversa da sala | 6.000 letras, 3 imagens, 5 arquivos | grátis | Conversa | ● texto |
| Enquete, reações | 2 a 10 opções, 12 emojis | grátis | Mais › Juntos | ● |
| Levantar a mão | hoje só aparece com os microfones travados | grátis | Mais › Juntos | ● |
| Vídeo junto, música | YouTube, Twitch, Kick, arquivo, fila de 100 | grátis | Mais › Juntos | ● simulado |
| Roleta, bloco de notas, calculadora | | grátis | Mais › Juntos | ◐ |
| Tarefas | | Pro | Mais › Juntos | ◐ |
| Código, planilha, documento | | Pro Max | Mais › Juntos | ◐ |
| Lousa, desenho na tela | | Pro Ultra | Mais › Juntos | ◐ |
| Clipe de 30 segundos | sem marca só no Pro Max | grátis | Mais › Guardar | ● simulado |
| Gravar a chamada | todos são avisados | grátis | Mais › Guardar | ● simulado |
| Transcrição, tradução | 19 idiomas | Pro Max | Mais › Guardar | ◐ |
| Modo streamer, links para o OBS | só o dono | grátis | Mais › Transmitir | ● / ◐ |
| Pedir controle do computador | quem é controlado precisa do Windows | grátis | Mais › Transmitir | ◐ |

## Pessoas e grupos

| Função | Regra atual | Onde fica | Mockup |
|---|---|---|---|
| Ver quem está na chamada | só em salas de grupo. Sala pública dá contagem, privada não dá nada | Início › Ativo agora, e na linha de cada amigo | ● |
| Chamar, atender, recusar | convite para sala só para amigos | Amigos, Conversas | ● |
| Conversas | 6.000 letras, 12 reações, visto, fixar, silenciar | Conversas | ● texto |
| Adicionar amigo, pedidos, desfazer amizade, bloquear | busca a partir de 2 letras | Início › Amigos | ● |
| Denunciar, ver bloqueados | | Amigos | ○ |
| Grupos com salas de voz e texto | cargos, categorias, convites com validade | barra lateral | ● básico |
| Cargos, webhooks, emojis, bots | | Gerenciar grupo | ○ |
| Notificações | 9 tipos, não perturbe | Você | ○ |
| Chamados | convite aberto para jogar, ver ou estudar | Salas públicas | ○ |

## Conta, planos e anúncios

| Função | Regra atual | Onde fica | Mockup |
|---|---|---|---|
| Entrar, criar conta, convidado | captcha pela página oficial `app/desktop/captcha` | primeira abertura | ○ |
| Foto própria vista pelos outros | Pro Max, até 5 MB, 1:1 em 512 px. Galeria é Pro | Você › Sua imagem | ● local |
| Planos, loja, presentes | preços só pela API, nunca fixos no app | Você › Plano Pro, loja e presentes | ◐ |
| Anúncio do parceiro | troca a cada 3 minutos, uma visualização por anúncio mostrado, só conta visível. Nunca no Início | desliza da esquerda sobre as conversas por 12 s, na sala, nos grupos e nas conversas. Pedir o anúncio ao servidor só na hora de mostrar. Falta o ok do dono: hoje o cartão fica fixo | ● |
| Pausa de anúncio na transmissão | até 30 s, o vídeo para e o áudio segue. O Pro não tem | folha própria | ● simulado |
| Tema da sala e temas da comunidade | criar é Pro, publicar ou aplicar na sala é Pro Max | Você | ○ |

## Só do nosso app, guardado no computador

Favoritos, lista de últimas chamadas, organização livre dos quadros, 24 paletas e sons de clique. Nada disso existe no Go Live nem depende do servidor.

## Limites que o desenho não resolve

- **Linux:** sem sala protegida, sem ser controlado remotamente e sem captura pelo caminho de GPU que existe no Windows.
- **Esquemas de link:** `golive-lite://` e `golive-voltnix://` são reservados para clientes Rust do dono (`lib/desktop.ts:42-62`). Vale perguntar antes de escolher o nosso.
- **Licença:** uso não comercial, com a marca d'água original sempre visível.
- **Resolução:** hoje só o cliente confere o plano. O app nativo tem de conferir também.
