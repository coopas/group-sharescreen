# Tudo o que o Go Live Rust precisa para nascer em qualquer Linux de 2022 para cá.
# O GStreamer das distros é antigo demais, então vai o nosso, sem partes GPL.
FROM ubuntu:22.04

ENV DEBIAN_FRONTEND=noninteractive LANG=C.UTF-8
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates curl git python3-pip ninja-build nasm flex bison pkg-config clang cmake patchelf \
    file rpm desktop-file-utils zstd xz-utils squashfs-tools \
    libglib2.0-dev libssl-dev libopus-dev libpulse-dev libva-dev libdrm-dev libgudev-1.0-dev libdbus-1-dev \
    libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libfontconfig-dev libx11-xcb-dev libxcb1-dev libvulkan-dev \
    libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev \
    && rm -rf /var/lib/apt/lists/* \
    && pip3 install --no-cache-dir 'meson==1.9.1' \
    && ln -s ../lib/x86_64-linux-gnu/pkgconfig /usr/lib/pkgconfig-sistema

ENV PREFIXO=/opt/golive
ENV PKG_CONFIG_PATH=$PREFIXO/lib/pkgconfig LD_LIBRARY_PATH=$PREFIXO/lib PATH=$PREFIXO/bin:/root/.cargo/bin:$PATH

ARG FFMPEG=n7.1.6
RUN git clone -q --depth 1 -b $FFMPEG https://github.com/FFmpeg/FFmpeg /src/ffmpeg && cd /src/ffmpeg \
    && ./configure --prefix=$PREFIXO --disable-static --enable-shared --disable-programs --disable-doc --disable-autodetect \
       --disable-everything --enable-decoder=h264,hevc,vp8,vp9,aac,mp3,opus,vorbis --enable-parser=h264,hevc,vp8,vp9,aac,mpegaudio,opus,vorbis \
    && make -j"$(nproc)" && make install && install -D COPYING.LGPLv2.1 $PREFIXO/licencas/ffmpeg.txt && rm -rf /src/ffmpeg

ARG GST=1.28.10
RUN git clone -q --depth 1 -b $GST https://gitlab.freedesktop.org/gstreamer/gstreamer.git /src/gst && cd /src/gst \
    && meson setup b --prefix=$PREFIXO --libdir=lib --buildtype=release -Dauto_features=disabled -Dgpl=disabled \
       -Dgstreamer:check=enabled -Dorc=enabled \
       -Dbase=enabled -Dgood=enabled -Dbad=enabled -Dlibav=enabled -Dlibnice=enabled -Dtools=enabled \
       -Dlibnice:gstreamer=enabled -Dlibsrtp2:crypto-library=openssl \
       -Dgst-plugins-base:app=enabled -Dgst-plugins-base:audioconvert=enabled -Dgst-plugins-base:audiomixer=enabled \
       -Dgst-plugins-base:audioresample=enabled -Dgst-plugins-base:audiotestsrc=enabled -Dgst-plugins-base:opus=enabled \
       -Dgst-plugins-base:pbtypes=enabled -Dgst-plugins-base:playback=enabled -Dgst-plugins-base:typefind=enabled \
       -Dgst-plugins-base:videoconvertscale=enabled -Dgst-plugins-base:videorate=enabled \
       -Dgst-plugins-base:videotestsrc=enabled -Dgst-plugins-base:volume=enabled \
       -Dgst-plugins-good:autodetect=enabled -Dgst-plugins-good:audioparsers=enabled -Dgst-plugins-good:isomp4=enabled -Dgst-plugins-good:matroska=enabled \
       -Dgst-plugins-good:multifile=enabled -Dgst-plugins-good:pulse=enabled -Dgst-plugins-good:rtp=enabled \
       -Dgst-plugins-good:rtpmanager=enabled -Dgst-plugins-good:level=enabled -Dgst-plugins-good:debugutils=enabled \
       -Dgst-plugins-bad:webrtc=enabled -Dgst-plugins-bad:webrtcdsp=enabled -Dgst-plugins-bad:dtls=enabled \
       -Dgst-plugins-bad:srtp=enabled -Dgst-plugins-bad:sctp=enabled -Dgst-plugins-bad:va=enabled \
       -Dgst-plugins-bad:openh264=enabled -Dgst-plugins-bad:nvcodec=enabled -Dgst-plugins-bad:videoparsers=enabled \
       -Dgst-plugins-bad:audiobuffersplit=enabled -Dgst-plugins-bad:opus=enabled \
    && ninja -C b install > /src/gst.log 2>&1 || (tail -60 /src/gst.log; exit 1)
RUN install -D /src/gst/LICENSE $PREFIXO/licencas/gstreamer.txt \
    && for p in openh264 webrtc-audio-processing libnice libsrtp2 orc; do \
         f=$(ls /src/gst/subprojects/$p*/LICENSE /src/gst/subprojects/$p*/COPYING 2>/dev/null | head -1); \
         [ -z "$f" ] || cp "$f" $PREFIXO/licencas/$p.txt; done; rm -rf /src/gst

ARG PIPEWIRE=1.6.12
RUN git clone -q --depth 1 -b $PIPEWIRE https://gitlab.freedesktop.org/pipewire/pipewire.git /src/pw && cd /src/pw \
    && meson setup b --prefix=$PREFIXO --libdir=lib --buildtype=release -Dauto_features=disabled -Dsession-managers=[] \
       -Dgstreamer=enabled -Dspa-plugins=enabled -Dsupport=enabled -Daudioconvert=enabled -Daudiomixer=enabled -Dcontrol=enabled \
       -Dvideoconvert=enabled \
    && ninja -C b install && cp COPYING $PREFIXO/licencas/pipewire.txt && rm -rf /src/pw

RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal && cargo install --locked cargo-c
ARG GST_RS=gstreamer-1.28.10
RUN git clone -q --depth 1 -b $GST_RS https://gitlab.freedesktop.org/gstreamer/gst-plugins-rs.git /src/rs && cd /src/rs \
    && cargo cinstall -p gst-plugin-rtp -p gst-plugin-reqwest --release --prefix=$PREFIXO --libdir=$PREFIXO/lib \
    && cp LICENSE-MPL-2.0 $PREFIXO/licencas/gst-plugin-rtp.txt && cp LICENSE-MIT $PREFIXO/licencas/gst-plugin-reqwest.txt && rm -rf /src/rs /root/.cargo/registry
