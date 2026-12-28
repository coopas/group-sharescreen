<div align="center">

<img src="native/pacotes/icone.svg" width="96" alt="">

# Go Live Rust

**Chamadas com tela compartilhada, em um app leve de verdade.**<br>
Cliente nativo e **não oficial** do [Go Live](https://golive.nemtudo.me), feito em Rust, para Linux e Windows.

[**Baixar**](https://github.com/coopas/group-sharescreen/releases/latest) · [Comparação](#comparação-com-o-app-oficial) · [Limites](#o-que-ainda-não-está-pronto) · [Compilar](#compilar)

[![Testes no Windows](https://github.com/coopas/group-sharescreen/actions/workflows/golive-rust.yml/badge.svg)](https://github.com/coopas/group-sharescreen/actions/workflows/golive-rust.yml)

</div>

![Uma chamada com duas telas compartilhadas](docs/rust/sala.webp)

> [!IMPORTANT]
> Este é um projeto de fã, sem ligação com a equipe do Go Live. Ele usa o serviço oficial e as mesmas salas,
> mantém os anúncios e o Go Live Pro, e mostra sempre a marca do projeto original.
> O app oficial está em **[golive.nemtudo.me](https://golive.nemtudo.me)**.

## O que ele faz

- **Entra nas mesmas salas.** Cole um link ou código, procure uma sala ou comece a sua, pública ou privada. Quem está no site vê e ouve você normalmente.
- **Mostra a tela do seu jeito.** Prontos para jogo, filme, texto ou internet fraca, e ajustes técnicos para quem quiser: resolução, quadros por segundo, limite de Mbps e cursor.
- **Tira do som os apps que você quiser.** Vai tudo o que toca no computador, e você desmarca o que a sala não deve ouvir. Um app que começa a tocar depois entra sozinho. A voz da própria chamada nunca volta para a sala.
- **Mostra o que está indo.** Você vê a sua própria tela na chamada, e pode esconder.
- **Usa a sua conta.** O login é na página do próprio Go Live: usuário e senha ou Discord. O app só guarda a sessão.
- **Troca sem parar.** Mude de janela, de qualidade ou de som com a transmissão no ar.
- **Organiza a chamada.** Destaque uma tela, use a grade ou deixe **só as telas**, várias de uma vez, com as pessoas em uma faixa pequena. Feche a transmissão de uma pessoa sem sair da chamada e reabra quando quiser. A barra da esquerda encolhe (Ctrl+B) e sobra mais espaço para as telas.
- **Cuida do que sai daqui.** Você entra com o microfone desligado, a janela da transmissão diz o que a sala ouve agora, e "Sem som" corta na hora. As salas em que você entrou ficam só no seu computador e dá para apagar.
- **Cala só o que você quiser.** O botão "Vozes" cala as pessoas de uma vez, e as telas continuam com som. Cada tela, voz ou arquivo tem o seu botão de som e o seu volume, até 300%, lembrado na próxima chamada.
- **Edita o seu perfil.** Foto, nome, usuário e frase, os mesmos do site.
- **Continua no ícone perto do relógio.** Fechar a janela não derruba a chamada; o botão direito no ícone fecha de vez. Também pode abrir com o computador.
- **Se atualiza sozinho.** Baixa a versão nova fora das chamadas, confere e troca quando ninguém está usando. No botão "Atualizar agora", ele mesmo sai da chamada, troca e volta aberto.
- **Se vira em rede ruim.** Quando a imagem de alguém trava, o app percebe e pede outra sozinho, e espera mais pelos pedaços que se perdem. O botão direito em uma tela diz como ela está chegando e de que lado está o problema.
- **Tem a sua cara.** 12 paletas claras, 12 escuras e os [**seus próprios temas**](native/docs/temas.md): cada cor, cantos, fonte, tamanho do texto, degradês, animações e imagem de fundo, em um editor dentro do app. Também dá para copiar um guia, pedir o tema a uma IA e colar a resposta.
- **Muda por inteiro, se você quiser.** Com [**temas com código**](native/docs/temas-com-codigo.md), você refaz a interface toda: onde fica cada coisa, ícones, fontes, botões e menus. Já vêm três prontos para usar e mexer, e a janela muda enquanto você salva o arquivo.

| | |
| --- | --- |
| ![Escolha do que mostrar e de quais apps vai o som](docs/rust/mostrar-tela.webp) | ![Ajustes com a tela no ar](docs/rust/tela-no-ar.webp) |
| ![Só as telas, com as pessoas em uma faixa](docs/rust/so-telas.webp) | ![Edição do perfil](docs/rust/perfil.webp) |
| ![Barra encolhida e uma transmissão fechada](docs/rust/barra-curta.webp) | ![Tela inicial clara](docs/rust/inicio-claro.webp) |
| ![Editor de temas](docs/rust/editor-de-temas.webp) | ![Temas feitos pela pessoa](docs/rust/temas.webp) |
| ![Tema com código: Cyberpunk](docs/rust/tema-cyberpunk.webp) | ![Tema com código: Velho Oeste](docs/rust/tema-velho-oeste.webp) |
| ![Tema com código: Mensageiro azul](docs/rust/tema-mensageiro.webp) | ![Onde escolher um tema com código](docs/rust/temas-com-codigo.webp) |

## Instalar

Baixe na página de [**versões**](https://github.com/coopas/group-sharescreen/releases/latest). Só para computadores de 64 bits (x86-64).

| Sistema | Arquivo | Como instalar |
| --- | --- | --- |
| Windows 10 (2004) e 11 | `…-windows-x64-instalador.exe` | Abra o arquivo. Não pede senha de administrador |
| Windows, sem instalar | `…-windows-x64.zip` | Extraia e abra `bin\golive-rust.exe` |
| Ubuntu 22.04 ou mais novo, Debian 13 | `golive-rust_…_amd64.deb` | `sudo apt install ./golive-rust_*.deb` |
| Fedora 43 | `golive-rust-….x86_64.rpm` | `sudo dnf install ./golive-rust-*.rpm` |
| openSUSE Tumbleweed | `golive-rust-….x86_64.rpm` | `sudo zypper install --allow-unsigned-rpm ./golive-rust-*.rpm` |
| Arch e CachyOS | `golive-rust-bin-….pkg.tar.zst` | `sudo pacman -U golive-rust-bin-*.pkg.tar.zst` |
| Outras distros | `Go_Live_Rust-….AppImage` | `chmod +x Go_Live_Rust-*.AppImage` e abra |
| Qualquer Linux, só para você | `…-linux-x86_64.tar.gz` | Extraia e rode `./instalar.sh` |

- **No Windows**, o SmartScreen pode avisar que o programa é desconhecido, porque ele não tem assinatura digital paga. Confira o arquivo pelas somas em `SHA256SUMS` antes de continuar.
- **No Linux**, precisa de glibc 2.35 ou mais nova e do WebKitGTK 4.1, usado no login e na verificação "não sou um robô". Os pacotes .deb, .rpm e do Arch já instalam. Com AppImage ou .tar.gz, instale o `webkit2gtk-4.1` da sua distro se ele faltar.
- Para mostrar a tela no Wayland, seu ambiente precisa de um `xdg-desktop-portal` funcionando, o que já é o padrão no GNOME e no KDE.

### Atualizações

A partir da 0.2, o instalador do Windows, o .zip, o AppImage e o .tar.gz se atualizam sozinhos pelas versões deste repositório. Dá para desligar em Ajustes.
A partir da 0.4, quem usa .deb, .rpm ou o pacote do Arch também atualiza pelo botão do app: ele baixa, confere e o sistema pede a sua senha para instalar.
Se você tem a 0.1, instale a versão nova por cima uma vez.

## Comparação com o app oficial

Medido em 27/12/2026 no mesmo computador: Ryzen 7 5700X3D, Radeon RX 7600, CachyOS. App oficial 1.1.18 para Linux.

### Peso

| | Go Live Rust 0.1 | App oficial 1.1.18 |
| --- | ---: | ---: |
| Download (AppImage) | **34 MB** | 117 MB |
| Processos, aberto na tela inicial | **1** | 9 |
| Memória, aberto na tela inicial | **80 MB** | 374 MB |
| Memória de vídeo, na tela inicial | **61 MB** | 152 MB |
| Processador, na tela inicial | **0,0%** de um núcleo | 3,8 a 4,0% de um núcleo |
| Assistindo a duas telas, com vozes | 123 MB e 17,8% de um núcleo | não medido |
| Transmitindo em 1080p60 | 47 MB e 5,7 a 8,7% de um núcleo¹ | não medido |

¹ Só a parte que captura e envia, sem a janela, em uma captura real de 2 minutos. Com a janela aberta, some o consumo dela.

O nosso app rodou em um ambiente gráfico sem monitor, com a mesma placa de vídeo; o oficial, na área de trabalho comum.
A memória é a proporcional (PSS), somando todos os processos. Repita no seu com `native/uso.py nosso` e `native/uso.py oficial`.

### Imagem que chega em quem assiste

A mesma cena, na mesma rede limitada, contra um Chrome usando o código de transmissão do próprio site.
Cada célula mostra quadros por segundo e fidelidade em dB (PSNR: quanto maior, mais parecido com o original).

| Cena e internet | Go Live Rust | Site, modo clássico | Site, modo novo |
| --- | ---: | ---: | ---: |
| Vídeo, 10 Mbps | **58,8** · 40,6 dB | 54,4 · 33,4 dB | 51,7 · **42,0 dB** |
| Texto, 10 Mbps | **58,4** · 49,9 dB | 52,7 · 19,6 dB | 55,8 · **50,2 dB** |
| Vídeo, 3 Mbps | 28,4 · 32,3 dB | 53,4 · 33,2 dB | **57,0 · 40,3 dB** |
| Texto, 3 Mbps | 27,4 · 28,8 dB | **55,6** · 21,7 dB | 50,1 · **49,5 dB** |

**Em resumo:** com internet boa, a imagem fica no nível do modo novo do site, com mais quadros por segundo.
**Com 3 Mbps ou menos, o modo novo do site é claramente melhor**, porque usa um formato de vídeo mais econômico que ainda não ligamos aqui.
São medidas da versão 0.1, de uma rodada, em uma placa só. Repita com `native/comparar.sh`.

## O que ainda não está pronto

Versão 0.3: funciona, mas é nova. O que você precisa saber antes de usar:

- **Windows:** nossos testes rodam em uma máquina virtual, sem placa de vídeo. Uma pessoa com RTX 3060 transmite bem, mas a 0.1 fechava sozinha de vez em quando. A 0.2 se recupera de várias falhas de placa e driver que podem causar isso, e ainda falta confirmar que resolveu. Se cair, o app mostra um relatório para você copiar, sem enviar nada sozinho.
- **Placas NVIDIA e Intel:** nós só testamos em uma AMD. Sem placa compatível, a transmissão vai até 720p30.
- **Chamadas longas ou cheias:** os testes com pessoas de verdade foram curtos. Microfone real, muita gente e horas de uso ainda precisam de mais prova.
- **Sem um app no som, no Windows:** tirar um app também tira o programa que o abriu, quando é ele que faz som. É melhor faltar um som do que a sala ouvir o que você tirou.
- **Rede com perda:** para não travar, a imagem pode chegar até 0,4 s depois do que aconteceu.
- **Internet muito fraca (1,5 Mbps):** a imagem desce para 576p e pode engasgar de vez em quando.
- **Login com Google:** o Google pode recusar a janela de login do app. Use usuário e senha ou Discord.
- **Não tem:** mudar os quadros de lugar arrastando, enviar câmera, mostrar duas telas ao mesmo tempo, escolher o microfone dentro do app, amigos, grupos, conversas diretas, imagens no chat, ferramentas da sala e gravação. Para isso, use o app oficial.
- **Não existe para macOS nem ARM.**

Achou um problema? [Conte aqui](https://github.com/coopas/group-sharescreen/issues/new/choose). Não coloque o código da sua sala.

## Privacidade

O app fala com o serviço oficial do Go Live e, como toda chamada direta, com o computador de quem está na sala.
Também consulta as versões publicadas neste repositório do GitHub, o que dá para desligar. Ele não tem telemetria nossa. A conta fica em um arquivo que só o seu usuário lê.

## Compilar

Você precisa do Rust estável e do GStreamer 1.28 com os plugins `base`, `good`, `bad`, `libav`, `rsrtp` e `nice`, mais PipeWire e WebKitGTK 4.1 no Linux.

```sh
git clone -b rust https://github.com/coopas/group-sharescreen
cd group-sharescreen/native
cargo run --release -p golive-rust
```

Os testes não tocam som e não acessam a internet: `cargo test --workspace`. Alguns abrem um Chrome escondido.
Para provar que um pacote captura a tela em um KDE de verdade, use `native/pacotes/linux/provar-captura.sh`.

| Pasta | Conteúdo |
| --- | --- |
| [`native/app`](native/app) | Janela, telas, cores e temas (GPUI) |
| [`native/docs/temas.md`](native/docs/temas.md) | Guia de temas, para pessoas e para IAs |
| [`native/docs/temas-com-codigo.md`](native/docs/temas-com-codigo.md) | Guia dos temas com código |
| [`native/app/temas-prontos`](native/app/temas-prontos) | Os temas com código que vêm no app |
| [`native/motor`](native/motor) | Conversa com o servidor, captura, som, vídeo e adaptação à rede (GStreamer) |
| [`native/captcha`](native/captcha) | Janela do login e da verificação oficiais |
| [`native/pacotes`](native/pacotes) | Receitas dos pacotes e a prova em cada distro |

O restante do repositório é o código do projeto original, sem mudanças de funcionamento. A branch `main` acompanha o original; este app vive na branch `rust`.

## Créditos e licença

O [Go Live](https://golive.nemtudo.me) é criado por **Nem Tudo** e colaboradores: [código](https://github.com/Nem-Tudo/group-sharescreen) e [README original](docs/README-do-original.md).

Este projeto segue a mesma licença, a [FARSL 1.0](LICENSE): **uso não comercial**, com código aberto e com a marca do original sempre visível.
As bibliotecas que vão nos pacotes estão em [`native/pacotes/LICENCAS.md`](native/pacotes/LICENCAS.md).
