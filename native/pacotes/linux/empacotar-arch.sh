#!/bin/bash
# Roda em um container do Arch, a partir do .tar.gz já pronto em /saida.
set -euo pipefail
v=$(sed -n 's/^version = "\(.*\)"/\1/p' /fonte/native/app/Cargo.toml | head -1)
id -u montador >/dev/null 2>&1 || useradd -m montador
t=/home/montador/pacote
rm -rf $t; mkdir $t
cp "/saida/golive-rust-$v-linux-x86_64.tar.gz" /fonte/native/pacotes/icone.svg /fonte/LICENSE $t/
cat > $t/PKGBUILD <<FIM
pkgname=golive-rust-bin
pkgver=$v
pkgrel=1
pkgdesc='Cliente leve e não oficial do Go Live, para chamadas com compartilhamento de tela'
arch=(x86_64)
url='https://github.com/coopas/group-sharescreen'
license=('LicenseRef-FARSL-1.0')
depends=(glibc libstdc++ glib2 webkit2gtk-4.1 libva libdrm mesa systemd-libs fontconfig freetype2 wayland libx11 libxcb vulkan-icd-loader libglvnd xdg-utils)
optdepends=('pipewire: som do computador e captura de tela' 'xdg-desktop-portal: escolher a tela no Wayland')
provides=(golive-rust)
conflicts=(golive-rust)
options=(!strip !debug)
source=(golive-rust-$v-linux-x86_64.tar.gz icone.svg LICENSE)
sha256sums=(SKIP SKIP SKIP)
package() {
    cd golive-rust-$v-linux-x86_64
    install -d "\$pkgdir/usr/lib" "\$pkgdir/usr/bin"
    cp -a golive-rust "\$pkgdir/usr/lib/"
    ln -s ../lib/golive-rust/bin/golive-rust "\$pkgdir/usr/bin/golive-rust"
    install -Dm644 golive-rust.desktop -t "\$pkgdir/usr/share/applications"
    install -Dm644 golive-rust.png -t "\$pkgdir/usr/share/icons/hicolor/256x256/apps"
    install -Dm644 ../icone.svg "\$pkgdir/usr/share/icons/hicolor/scalable/apps/golive-rust.svg"
    install -Dm644 ../LICENSE -t "\$pkgdir/usr/share/licenses/golive-rust-bin"
}
FIM
chown -R montador $t
su montador -c "cd $t && PKGEXT=.pkg.tar.zst makepkg -f --nodeps"
install -o "${DONO%:*}" -g "${DONO#*:}" -m644 $t/*.pkg.tar.zst /saida/
