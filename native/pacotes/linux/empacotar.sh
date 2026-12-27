#!/bin/bash
# Roda dentro da imagem `golive-base`: compila e gera .AppImage, .deb, .rpm e .tar.gz em /saida.
# O pacote do Arch sai de empacotar-arch.sh, que precisa do makepkg.
set -euo pipefail
cd /fonte/native
v=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml | head -1)
aqui=pacotes/linux
export CARGO_TARGET_DIR=/alvo
cargo build --release --locked -p golive-rust -p golive-captcha

t=$(mktemp -d)
app=$t/golive-rust
python3 $aqui/juntar.py "$PREFIXO" /alvo/release "$app"
cp ../LICENSE "$app/share/licencas/golive-rust.txt"
cp app/arte/OFL.txt "$app/share/licencas/outfit.txt"
python3 pacotes/licencas.py x86_64-unknown-linux-gnu "$app/share/licencas/rust.txt"
cp $aqui/libsrtp.txt "$app/share/licencas/"
cp pacotes/LICENCAS.md "$app/share/licencas/LEIA-ME.md"
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(date +%s)}

# .tar.gz
d=$t/golive-rust-$v-linux-x86_64
mkdir "$d"
cp -R "$app" $aqui/instalar.sh $aqui/golive-rust.desktop "$d/"
cp pacotes/icone.png "$d/golive-rust.png"
tar -C "$t" --owner=0 --group=0 -czf "/saida/$(basename "$d").tar.gz" "$(basename "$d")"

# Árvore comum aos pacotes
r=$t/raiz
mkdir -p "$r"/usr/{bin,lib,share/{applications,icons/hicolor/{256x256,scalable}/apps,doc/golive-rust}}
cp -R "$app" "$r/usr/lib/"
ln -s ../lib/golive-rust/bin/golive-rust "$r/usr/bin/golive-rust"
cp $aqui/golive-rust.desktop "$r/usr/share/applications/"
cp pacotes/icone.png "$r/usr/share/icons/hicolor/256x256/apps/golive-rust.png"
cp pacotes/icone.svg "$r/usr/share/icons/hicolor/scalable/apps/golive-rust.svg"
cp ../LICENSE "$r/usr/share/doc/golive-rust/copyright"
desktop-file-validate "$r/usr/share/applications/golive-rust.desktop"
chmod -R u=rwX,go=rX "$r"
resumo="Cliente leve e não oficial do Go Live, para chamadas com compartilhamento de tela"

# .deb
cp -R "$r" "$t/deb"
mkdir "$t/deb/DEBIAN"
cat > "$t/deb/DEBIAN/control" <<FIM
Package: golive-rust
Version: $v
Architecture: amd64
Maintainer: coopas <121844656+coopas@users.noreply.github.com>
Homepage: https://github.com/coopas/group-sharescreen
Section: net
Priority: optional
Installed-Size: $(du -sk "$r" | cut -f1)
Depends: libc6 (>= 2.35), libstdc++6, libglib2.0-0 | libglib2.0-0t64, libwebkit2gtk-4.1-0, libva2, libva-drm2, libdrm2, libgbm1, libudev1, libfontconfig1, libfreetype6, libwayland-client0, libx11-xcb1, libxcb1, libvulkan1, libegl1, xdg-utils
Recommends: mesa-vulkan-drivers, mesa-va-drivers, pipewire, xdg-desktop-portal
Description: $resumo
 Aplicativo feito por fãs, sem ligação com a equipe do Go Live.
FIM
dpkg-deb --root-owner-group -Zxz --build "$t/deb" "/saida/golive-rust_${v}_amd64.deb"

# .rpm: as dependências vão pelo nome da biblioteca, que é igual no Fedora e no openSUSE.
cat > "$t/golive.spec" <<FIM
Name: golive-rust
Version: $v
Release: 1
Summary: $resumo
License: FARSL-1.0
URL: https://github.com/coopas/group-sharescreen
AutoReqProv: no
Requires: libc.so.6(GLIBC_2.35)(64bit)
Requires: libstdc++.so.6()(64bit)
Requires: libglib-2.0.so.0()(64bit)
Requires: libwebkit2gtk-4.1.so.0()(64bit)
Requires: libva.so.2()(64bit)
Requires: libva-drm.so.2()(64bit)
Requires: libdrm.so.2()(64bit)
Requires: libgbm.so.1()(64bit)
Requires: libudev.so.1()(64bit)
Requires: libfontconfig.so.1()(64bit)
Requires: libfreetype.so.6()(64bit)
Requires: libwayland-client.so.0()(64bit)
Requires: libX11-xcb.so.1()(64bit)
Requires: libxcb.so.1()(64bit)
Requires: libvulkan.so.1()(64bit)
Requires: libEGL.so.1()(64bit)
Requires: xdg-utils
Recommends: pipewire
Recommends: xdg-desktop-portal
%global __os_install_post %{nil}
%global _build_id_links none
%global debug_package %{nil}
%description
Aplicativo feito por fãs, sem ligação com a equipe do Go Live.
%install
cp -a $r/. %{buildroot}/
%files
/usr/bin/golive-rust
/usr/lib/golive-rust
/usr/share/applications/golive-rust.desktop
/usr/share/icons/hicolor/256x256/apps/golive-rust.png
/usr/share/icons/hicolor/scalable/apps/golive-rust.svg
/usr/share/doc/golive-rust
FIM
rpmbuild -bb --quiet --define "_topdir $t/rpm" --define "_binary_payload w19.zstdio" --target x86_64 "$t/golive.spec"
cp "$t"/rpm/RPMS/x86_64/*.rpm "/saida/golive-rust-$v-1.x86_64.rpm"

# .AppImage
runtime=$t/runtime
curl -sSfL -o "$runtime" https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
echo "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d  $runtime" | sha256sum -c --quiet
a=$t/AppDir
cp -R "$r" "$a"
cp "$r/usr/share/applications/golive-rust.desktop" "$a/"
cp pacotes/icone.png "$a/golive-rust.png"
ln -s golive-rust.png "$a/.DirIcon"
ln -s usr/lib/golive-rust/bin/golive-rust "$a/AppRun"
mksquashfs "$a" "$t/a.squashfs" -root-owned -noappend -comp zstd -b 1M -quiet -no-progress
f=/saida/Go_Live_Rust-$v-x86_64.AppImage
cat "$runtime" "$t/a.squashfs" > "$f"
chmod +x "$f"

chown -R "${DONO:-0:0}" /saida
ls -l /saida
