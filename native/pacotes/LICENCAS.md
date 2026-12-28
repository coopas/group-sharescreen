# Licenças

O Go Live Rust é uma modificação não oficial do [Go Live](https://github.com/Nem-Tudo/group-sharescreen)
e segue a licença dele, a FARSL 1.0 (`golive-rust.txt`): uso não comercial, com os avisos e a marca mantidos.

Os outros arquivos desta pasta são os avisos de tudo o que vai junto no pacote. `rust.txt` reúne os componentes
em Rust.

## Bibliotecas sob LGPL

São arquivos separados na pasta `lib`: você pode trocar qualquer uma por outra versão compatível.
O código usado é o publicado pelos próprios projetos, sem mudanças:

| Biblioteca | Código |
| --- | --- |
| GStreamer 1.28.10 | https://gitlab.freedesktop.org/gstreamer/gstreamer/-/tree/1.28.10 |
| FFmpeg 7.1.6 (Linux; compilado sem partes GPL) | https://github.com/FFmpeg/FFmpeg/tree/n7.1.6 |
| libnice | https://gitlab.freedesktop.org/libnice/libnice |
| Outras do Linux (PulseAudio, libsndfile…) | https://packages.ubuntu.com/source/jammy/ |
| Outras do Windows | https://gstreamer.freedesktop.org/data/pkg/windows/1.28.10/ |

## Componente modificado

O `gpui_renderer_d3d11` 0.3.0 (Windows, Apache-2.0) vai com uma mudança nossa: quando a placa de vídeo se perde, o
desenho recomeça em vez de derrubar o app. O código está em `native/terceiros/gpui_renderer_d3d11`.

## Fontes

A Outfit e as fontes dos temas prontos (Rye, Crimson Text, Rajdhani e Placa Neon, que é a Orbitron com outro nome)
seguem a SIL Open Font License 1.1. O texto dela vai na pasta `fontes` de cada tema.

A receita completa dos pacotes está em `native/pacotes`, em https://github.com/coopas/group-sharescreen.
